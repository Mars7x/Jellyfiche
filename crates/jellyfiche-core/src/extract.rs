//! Bounded Rust extraction into a private staging directory, published without replacement.
use rustix::fs::{self, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};
const TOTAL: u64 = 32 << 30;
const FILE_LIMIT: u64 = 8 << 30;
const COUNT: usize = 100_000;
/// An archive that's encrypted: none was given (`wrong` false), or the one
/// given isn't right.
#[derive(Debug)]
pub struct PasswordNeeded {
    pub wrong: bool,
}

impl std::fmt::Display for PasswordNeeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.wrong {
            "That password isn’t right"
        } else {
            "This archive is protected by a password"
        })
    }
}

impl std::error::Error for PasswordNeeded {}

fn password_needed_error(wrong: bool) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, PasswordNeeded { wrong })
}

/// Whether `error` is an archive asking for its password: `Some(true)` when
/// the one given was wrong, `Some(false)` when none was.
pub fn password_needed(error: &io::Error) -> Option<bool> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<PasswordNeeded>())
        .map(|needed| needed.wrong)
}

/// A RAR reader's error as Jellyfiche reports it: a wrong password asked again.
fn rar_error(e: unrar_rs::RarError) -> io::Error {
    match e {
        unrar_rs::RarError::InvalidPassword | unrar_rs::RarError::WrongPassword { .. } => {
            password_needed_error(true)
        }
        e => io::Error::other(e),
    }
}

fn error(text: &str) -> io::Error {
    io::Error::other(text)
}
pub(crate) fn format(name: &OsStr) -> Option<(&'static str, usize)> {
    let name = name.to_string_lossy().to_ascii_lowercase();
    [
        (".tar.zst", "zst"),
        (".tar.bz2", "bz2"),
        (".tar.xz", "xz"),
        (".tar.lzma", "lzma"),
        (".tar.lz4", "lz4"),
        (".tbz2", "bz2"),
        (".tbz", "bz2"),
        (".txz", "xz"),
        (".tlz", "lzma"),
        (".7z", "7z"),
        (".rar", "rar"),
        (".zipx", "zip"),
        (".tar.gz", "gz"),
        (".gz", "single-gz"),
        (".bz2", "single-bz2"),
        (".xz", "single-xz"),
        (".zst", "single-zst"),
        (".lzma", "single-lzma"),
        (".lz4", "single-lz4"),
        (".tzst", "zst"),
        (".tgz", "gz"),
        (".zip", "zip"),
        (".tar", "tar"),
    ]
    .into_iter()
    .find_map(|(suffix, kind)| name.ends_with(suffix).then_some((kind, suffix.len())))
}
pub fn supported(name: &OsStr) -> bool {
    format(&crate::archive_input::base_name(name)).is_some()
}
fn safe_path(path: &Path) -> io::Result<PathBuf> {
    // A colon or a backslash is as good as any other character here.
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() > 4096 || bytes.contains(&0) {
        return Err(error("Unsafe archive path"));
    }
    let mut out = PathBuf::new();
    let mut depth = 0;
    for part in path.components() {
        match part {
            Component::Normal(p) => {
                depth += 1;
                if depth > 64 {
                    return Err(error("Archive nesting limit exceeded"));
                }
                out.push(p);
            }
            Component::CurDir => (),
            _ => return Err(error("Archive path escapes its extraction folder")),
        }
    }
    Ok(out)
}
fn parent(root: &File, path: &Path) -> io::Result<File> {
    let mut dir = root.try_clone()?;
    for part in path.parent().unwrap_or(Path::new("")).components() {
        let Component::Normal(name) = part else {
            return Err(error("Unsafe archive path"));
        };
        match fs::mkdirat(&dir, name, Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => (),
            Err(e) => return Err(e.into()),
        }
        dir = File::from(fs::openat(
            &dir,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
    }
    Ok(dir)
}
struct Sink<'a> {
    root: File,
    total: u64,
    count: usize,
    links: Vec<(PathBuf, PathBuf)>,
    hardlinks: Vec<(PathBuf, PathBuf)>,
    cancel: &'a dyn Fn() -> bool,
}
impl Sink<'_> {
    fn check(&self) -> io::Result<()> {
        if (self.cancel)() {
            Err(error("Extraction cancelled"))
        } else {
            Ok(())
        }
    }
    fn entry(
        &mut self,
        path: &Path,
        directory: bool,
        length: u64,
        input: &mut (impl Read + ?Sized),
    ) -> io::Result<()> {
        self.check()?;
        self.count += 1;
        if self.count > COUNT {
            return Err(error("Archive entry limit exceeded"));
        }
        let path = safe_path(path)?;
        if path.as_os_str().is_empty() {
            return if directory {
                Ok(())
            } else {
                Err(error("Empty archive filename"))
            };
        }

        let dir = parent(&self.root, &path)?;
        let name = path.file_name().unwrap();
        if directory {
            match fs::mkdirat(&dir, name, Mode::from_raw_mode(0o700)) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
            fs::openat(
                &dir,
                name,
                OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
        } else {
            self.write_file(&path, length, |out| {
                let mut buffer = [0; 65536];
                loop {
                    let n = input.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buffer[..n])?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    fn write_file(
        &mut self,
        path: &Path,
        length: u64,
        decode: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<()> {
        let path = safe_path(path)?;
        if path.as_os_str().is_empty() {
            return Err(error("Empty archive filename"));
        }
        if length != u64::MAX && (length > FILE_LIMIT || self.total.saturating_add(length) > TOTAL)
        {
            return Err(error("Archive exceeds extraction size limit"));
        }
        let dir = parent(&self.root, &path)?;
        let mut file = File::from(fs::openat(
            &dir,
            path.file_name().unwrap(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?);
        let mut output = Output {
            file: &mut file,
            written: 0,
            limit: length.min(FILE_LIMIT).min(TOTAL - self.total),
            cancel: self.cancel,
        };
        decode(&mut output)?;
        if length != u64::MAX && output.written != length {
            return Err(error("Truncated archive entry"));
        }
        let written = output.written;
        self.total += written;
        crate::settle::file(&file, written)
    }
    fn executable(&self, path: &Path, mode: u32) -> io::Result<()> {
        if mode & 0o111 == 0 {
            return Ok(());
        }
        let path = safe_path(path)?;
        let dir = parent(&self.root, &path)?;
        let file = fs::openat(
            &dir,
            path.file_name()
                .ok_or_else(|| error("Empty archive filename"))?,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        fs::fchmod(file, Mode::from_raw_mode(0o600 | (mode & 0o111)))?;
        Ok(())
    }
    fn hardlink(&mut self, path: &Path, target: &Path) -> io::Result<()> {
        self.check()?;
        self.count += 1;
        if self.count > COUNT {
            return Err(error("Archive entry limit exceeded"));
        }
        let path = safe_path(path)?;
        let target = safe_path(target)?;
        if path.as_os_str().is_empty() || target.as_os_str().is_empty() {
            return Err(error("Empty archive hard link"));
        }

        self.hardlinks.push((path, target));
        Ok(())
    }
    fn link(&mut self, path: &Path, target: &Path) -> io::Result<()> {
        self.check()?;
        self.count += 1;
        if self.count > COUNT {
            return Err(error("Archive entry limit exceeded"));
        }
        let path = safe_path(path)?;
        let to = target.as_os_str().as_bytes();
        if path.as_os_str().is_empty() || to.is_empty() || to.len() > 4096 || to.contains(&0) {
            return Err(error("Unsafe archive link"));
        }

        self.links.push((path, target.to_owned()));
        Ok(())
    }
    /// Makes the links, last, so nothing's written through one. Gives those
    /// left out, as they lead out of the folder.
    fn finish(&self) -> io::Result<Vec<PathBuf>> {
        // Validate every symbolic-link chain before creating any links.
        let links: std::collections::HashMap<_, _> = self.links.iter().cloned().collect();
        if links.len() != self.links.len() {
            return Err(error("Duplicate archive symbolic link"));
        }
        // One that leads through another that's left out fails too.
        let (safe, out): (Vec<_>, Vec<_>) = self.links.iter().partition(|(path, target)| {
            resolve_link(path.parent().unwrap(), target, &links).is_ok()
        });
        let mut pending: Vec<_> = self.hardlinks.iter().map(|(a, b)| (a, b)).collect();
        while !pending.is_empty() {
            self.check()?;
            let before = pending.len();
            let mut next = Vec::new();
            for (path, target) in pending {
                let src = parent(&self.root, target)?;
                let fd = match fs::openat(
                    &src,
                    target.file_name().unwrap(),
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                    Mode::empty(),
                ) {
                    Ok(fd) => File::from(fd),
                    Err(rustix::io::Errno::NOENT) => {
                        next.push((path, target));
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                };
                if !fd.metadata()?.is_file() {
                    return Err(error("Archive hard link does not target a regular file"));
                }
                let dst = parent(&self.root, path)?;
                fs::linkat(
                    &src,
                    target.file_name().unwrap(),
                    &dst,
                    path.file_name().unwrap(),
                    fs::AtFlags::empty(),
                )?;
            }
            if next.len() == before {
                return Err(error("Archive has missing or circular hard links"));
            }
            pending = next;
        }
        for (path, target) in safe {
            self.check()?;
            let dir = parent(&self.root, path)?;
            fs::symlinkat(target, &dir, path.file_name().unwrap())?;
        }
        crate::settle::folder(&self.root)?;
        Ok(out.into_iter().map(|(path, _)| path.clone()).collect())
    }
}
struct Output<'a> {
    file: &'a mut File,
    written: u64,
    limit: u64,
    cancel: &'a dyn Fn() -> bool,
}
impl Write for Output<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if (self.cancel)() {
            return Err(error("Extraction cancelled"));
        }
        if self.written.saturating_add(data.len() as u64) > self.limit {
            return Err(error("Archive exceeds extraction size limit"));
        }
        let n = self.file.write(data)?;
        self.written += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
fn resolve_link(
    parent: &Path,
    target: &Path,
    links: &std::collections::HashMap<PathBuf, PathBuf>,
) -> io::Result<()> {
    let mut path = parent.to_owned();
    let mut queue: std::collections::VecDeque<_> = target
        .components()
        .map(|p| p.as_os_str().to_owned())
        .collect();
    let mut traversals = 0;
    while let Some(component) = queue.pop_front() {
        if component == "." {
            continue;
        }
        if component == ".." {
            if !path.pop() {
                return Err(error("Archive link escapes extraction folder"));
            }
            continue;
        }
        if Path::new(&component).is_absolute() {
            return Err(error("Absolute archive link"));
        }
        path.push(component);
        if let Some(target) = links.get(&path) {
            traversals += 1;
            if traversals > 64 {
                return Err(error("Circular or excessive archive link chain"));
            }
            path.pop();
            for p in target.components().rev() {
                queue.push_front(p.as_os_str().to_owned());
            }
        }
    }
    Ok(())
}
pub(crate) fn pax(input: &[u8]) -> io::Result<std::collections::HashMap<Vec<u8>, Vec<u8>>> {
    let mut result = std::collections::HashMap::new();
    let mut at = 0;
    while at < input.len() {
        let space = input[at..]
            .iter()
            .position(|b| *b == b' ')
            .ok_or_else(|| error("Invalid PAX record"))?;
        let length = std::str::from_utf8(&input[at..at + space])
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or_else(|| error("Invalid PAX length"))?;
        if length <= space + 2 || length > input.len() - at || input[at + length - 1] != b'\n' {
            return Err(error("Truncated PAX metadata"));
        }
        let record = &input[at + space + 1..at + length - 1];
        let eq = record
            .iter()
            .position(|b| *b == b'=')
            .ok_or_else(|| error("Invalid PAX metadata"))?;
        if record[..eq].starts_with(b"GNU.sparse") {
            return Err(error("Sparse TAR entries are not supported"));
        }
        if matches!(&record[..eq], b"path" | b"linkpath" | b"size") {
            result.insert(record[..eq].to_vec(), record[eq + 1..].to_vec());
        }
        at += length;
    }
    Ok(result)
}

struct Cancellable<'a, R> {
    reader: R,
    cancel: &'a dyn Fn() -> bool,
}
impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if (self.cancel)() {
            return Err(error("Archive operation cancelled"));
        }
        self.reader.read(out)
    }
}
fn untar(reader: impl Read, sink: &mut Sink<'_>) -> io::Result<()> {
    let mut archive = tar::Archive::new(
        Cancellable {
            reader,
            cancel: sink.cancel,
        }
        .take(TOTAL + (512 << 20)),
    );
    let mut long_path = None;
    let mut long_link = None;
    let mut records = 0usize;
    let mut global = std::collections::HashMap::new();
    let mut local = std::collections::HashMap::new();
    for entry in archive.entries()?.raw(true) {
        sink.check()?;
        records += 1;
        if records > COUNT * 3 {
            return Err(error("Too many TAR records"));
        }
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if kind.is_pax_local_extensions() || kind.is_pax_global_extensions() {
            if entry.size() > 1 << 20 {
                return Err(error("TAR metadata exceeds extraction budget"));
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            let values = pax(&bytes)?;
            if kind.is_pax_global_extensions() {
                global.extend(values);
            } else {
                local.extend(values);
            }
            continue;
        }
        if kind.is_gnu_longname() || kind.is_gnu_longlink() {
            if entry.size() > 4097 {
                return Err(error("TAR extended name is too long"));
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            if bytes.last() == Some(&0) {
                bytes.pop();
            }
            let path = PathBuf::from(OsStr::from_bytes(&bytes));
            if kind.is_gnu_longname() {
                safe_path(&path)?;
            }
            let slot = if kind.is_gnu_longname() {
                &mut long_path
            } else {
                &mut long_link
            };
            if slot.replace(path).is_some() {
                return Err(error("Duplicate TAR extended name"));
            }
            continue;
        }
        let mut metadata = global.clone();
        metadata.extend(std::mem::take(&mut local));
        if let Some(value) = metadata.get(b"path".as_slice()) {
            long_path = Some(PathBuf::from(OsStr::from_bytes(value)));
        }
        if let Some(value) = metadata.get(b"linkpath".as_slice()) {
            long_link = Some(PathBuf::from(OsStr::from_bytes(value)));
        }
        if let Some(value) = metadata.get(b"size".as_slice()) {
            let size = std::str::from_utf8(value)
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .ok_or_else(|| error("Invalid PAX file size"))?;
            if size != entry.size() {
                return Err(error(
                    "PAX size override is not supported for this TAR entry",
                ));
            }
        }
        let path = long_path
            .take()
            .map_or_else(|| entry.path().map(|p| p.into_owned()), Ok)?;
        if kind.is_symlink() || kind.is_hard_link() {
            let target = match long_link.take() {
                Some(target) => target,
                None => entry
                    .link_name()?
                    .ok_or_else(|| error("Missing archive link target"))?
                    .into_owned(),
            };
            if kind.is_hard_link() {
                sink.hardlink(&path, &target)?;
            } else {
                sink.link(&path, &target)?;
            }
        } else if kind.is_file() || kind.is_dir() {
            let size = entry.size();
            let mode = entry.header().mode()?;
            sink.entry(&path, kind.is_dir(), size, &mut entry)?;
            if kind.is_file() {
                sink.executable(&path, mode)?;
            }
        } else {
            return Err(error(
                "Archive contains unsupported sparse files or special entries",
            ));
        }
    }
    if long_path.is_some() || long_link.is_some() {
        return Err(error("TAR extended name has no matching entry"));
    }
    let mut remainder = archive.into_inner();
    let mut buffer = [0; 65536];
    loop {
        sink.check()?;
        if remainder.read(&mut buffer)? == 0 {
            break;
        }
    }
    if remainder.limit() == 0 {
        return Err(error("TAR stream exceeds extraction budget"));
    }
    Ok(())
}
/// ruzstd's reader handles one frame. Jellyfiche's writer emits concatenated frames.
struct Zstd<R: Read> {
    decoder: Option<ruzstd::decoding::StreamingDecoder<Peeked<R>, ruzstd::decoding::FrameDecoder>>,
}
/// A reader whose next few bytes can be looked at first, wherever its buffer
/// happens to end.
struct Peeked<R> {
    input: std::io::BufReader<R>,
    next: Vec<u8>,
}
impl<R: Read> Peeked<R> {
    /// The next bytes, as many as the longest start of a frame has, or all
    /// that are left.
    fn peek(&mut self) -> io::Result<&[u8]> {
        const START: usize = 18;
        let short = START.saturating_sub(self.next.len()) as u64;
        self.input
            .by_ref()
            .take(short)
            .read_to_end(&mut self.next)?;
        Ok(&self.next)
    }
}
impl<R: Read> Read for Peeked<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.next.is_empty() {
            return self.input.read(out);
        }
        let n = out.len().min(self.next.len());
        out[..n].copy_from_slice(&self.next[..n]);
        self.next.drain(..n);
        Ok(n)
    }
}
impl<R: Read> Zstd<R> {
    fn new(input: R) -> io::Result<Self> {
        let mut input = Peeked {
            input: std::io::BufReader::new(input),
            next: Vec::new(),
        };
        zstd_budget(input.peek()?)?;
        Ok(Self {
            decoder: Some(
                ruzstd::decoding::StreamingDecoder::new(input).map_err(io::Error::other)?,
            ),
        })
    }
}
impl<R: Read> Read for Zstd<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        loop {
            let Some(decoder) = &mut self.decoder else {
                return Ok(0);
            };
            let n = decoder.read(out)?;
            if n != 0 {
                return Ok(n);
            }
            let mut input = self.decoder.take().unwrap().into_inner();
            let next = input.peek()?;
            if next.is_empty() {
                return Ok(0);
            }
            zstd_budget(next)?;
            self.decoder =
                Some(ruzstd::decoding::StreamingDecoder::new(input).map_err(io::Error::other)?);
        }
    }
}
/// What's in a file that's squeezed one way or another.
pub(crate) fn unpacked<'a>(
    compression: &str,
    input: impl Read + 'a,
) -> io::Result<Box<dyn Read + 'a>> {
    const MEMORY: u32 = 128 * 1024;
    Ok(match compression {
        "gz" => Box::new(flate2::read::MultiGzDecoder::new(input)),
        "bz2" => Box::new(bzip2::read::MultiBzDecoder::new(input)),
        "xz" => Box::new(lzma_rust2::XzReader::new_mem_limit(input, true, MEMORY)),
        "lzma" => Box::new(lzma_rust2::LzmaReader::new_mem_limit(input, MEMORY, None)?),
        "lz4" => Box::new(crate::lz4::Frames::new(input)),
        "zst" => Box::new(Zstd::new(input)?),
        _ => return Err(error("Unsupported archive compression")),
    })
}
pub(crate) fn zip_budget(file: &mut (impl Read + Seek)) -> io::Result<()> {
    let length = file.seek(SeekFrom::End(0))?;
    let tail_len = length.min(65557) as usize;
    file.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0; tail_len];
    file.read_exact(&mut tail)?;
    let at = (0..tail_len.saturating_sub(21))
        .rev()
        .find(|&i| {
            tail[i..i + 4] == *b"PK\x05\x06"
                && i + 22 + u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize == tail_len
        })
        .ok_or_else(|| error("Missing ZIP directory"))?;
    let mut count = u16::from_le_bytes(tail[at + 10..at + 12].try_into().unwrap()) as u64;
    let mut bytes = u32::from_le_bytes(tail[at + 12..at + 16].try_into().unwrap()) as u64;
    if count == 65535 || bytes == u32::MAX as u64 {
        let eocd = length - tail_len as u64 + at as u64;
        if eocd < 20 {
            return Err(error("Invalid ZIP64 directory"));
        }
        file.seek(SeekFrom::Start(eocd - 20))?;
        let mut locator = [0; 20];
        file.read_exact(&mut locator)?;
        if &locator[..4] != b"PK\x06\x07" {
            return Err(error("Missing ZIP64 locator"));
        }
        let offset = u64::from_le_bytes(locator[8..16].try_into().unwrap());
        file.seek(SeekFrom::Start(offset))?;
        let mut header = [0; 56];
        file.read_exact(&mut header)?;
        if &header[..4] != b"PK\x06\x06" {
            return Err(error("Invalid ZIP64 header"));
        }
        count = u64::from_le_bytes(header[32..40].try_into().unwrap());
        bytes = u64::from_le_bytes(header[40..48].try_into().unwrap());
    }
    if count > COUNT as u64 || bytes > 64 << 20 {
        return Err(error("ZIP directory exceeds extraction budget"));
    }
    file.rewind()?;
    Ok(())
}
fn zstd_budget(bytes: &[u8]) -> io::Result<()> {
    if bytes.len() < 5 || bytes[..4] != [0x28, 0xb5, 0x2f, 0xfd] {
        return Err(error("Unsupported Zstandard frame"));
    }
    let descriptor = bytes[4];
    let single = descriptor & 32 != 0;
    let window = if single {
        let dict = [0, 1, 2, 4][(descriptor & 3) as usize];
        let size = [1, 2, 4, 8][(descriptor >> 6) as usize];
        let start = 5 + dict;
        if bytes.len() < start + size {
            return Err(error("Truncated Zstandard header"));
        }
        let mut value = [0; 8];
        value[..size].copy_from_slice(&bytes[start..start + size]);
        u64::from_le_bytes(value) + if size == 2 { 256 } else { 0 }
    } else {
        if bytes.len() < 6 {
            return Err(error("Truncated Zstandard header"));
        }
        let base = 1u64 << (10 + (bytes[5] >> 3));
        base + base / 8 * (bytes[5] & 7) as u64
    };
    if window > 128 << 20 {
        return Err(error("Zstandard window exceeds extraction memory budget"));
    }
    Ok(())
}
fn sevenz(
    input: &mut crate::archive_input::Input,
    sink: &mut Sink<'_>,
    password: Option<&str>,
) -> io::Result<()> {
    // Asked for one, or given a wrong one, the archive asks for its password.
    let sevenz_error = |e: sevenz_rust2::Error| match e {
        sevenz_rust2::Error::PasswordRequired => password_needed_error(password.is_some()),
        sevenz_rust2::Error::MaybeBadPassword(_) if password.is_some() => {
            password_needed_error(true)
        }
        e => io::Error::other(e),
    };
    let mut archive = sevenz_rust2::ArchiveReader::new_with_memory_limit(
        input,
        password.map_or_else(sevenz_rust2::Password::empty, sevenz_rust2::Password::from),
        128 * 1024,
    )
    .map_err(sevenz_error)?;
    archive.set_thread_count(1);
    if archive.archive().files.len() > COUNT {
        return Err(error("Archive entry limit exceeded"));
    }
    archive
        .for_each_entries(|entry, reader| {
            sink.check()?;
            if entry.is_anti_item {
                return Err(error("7z deletion entries are not supported").into());
            }
            let path = Path::new(&entry.name);
            let mode = entry.windows_attributes >> 16;
            if mode & 0o170000 == 0o120000 {
                if entry.size > 4096 {
                    return Err(error("Archive link target is too long").into());
                }
                let mut bytes = Vec::new();
                reader.take(4097).read_to_end(&mut bytes)?;
                if bytes.len() > 4096 {
                    return Err(error("Archive link target is too long").into());
                }
                sink.link(path, Path::new(OsStr::from_bytes(&bytes)))?;
            } else {
                if !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000) {
                    return Err(error("7z contains a special file").into());
                }
                sink.entry(path, entry.is_directory, entry.size, reader)?;
                if !entry.is_directory {
                    sink.executable(path, mode)?;
                }
            }
            Ok(true)
        })
        .map_err(sevenz_error)
}
fn rar(
    input: &crate::archive_input::Input,
    sink: &mut Sink<'_>,
    password: Option<&str>,
) -> io::Result<()> {
    let mut archive = unrar_rs::RarArchive::open_volumes(input.volumes()?).map_err(rar_error)?;
    if let Some(password) = password {
        archive.set_password(password);
    }
    if archive.more_volumes() {
        return Err(error(
            "The final RAR part is missing. Put every part in the same folder and try again.",
        ));
    }
    archive.set_decode_mode(unrar_rs::DecodeMode::Serial);
    let mut limits = unrar_rs::Limits::default();
    limits.max_dict_size = 128 << 20;
    limits.max_allocated_dict_size = 128 << 20;
    limits.max_ppmd_arena_size = 128 << 20;
    limits.max_heap_ppmd_arena_size = 128 << 20;
    limits.max_unpacked_size = FILE_LIMIT;
    limits.max_data_segment = TOTAL;
    archive.set_limits(limits);
    if archive.len() > COUNT {
        return Err(error("Archive entry limit exceeded"));
    }
    for index in 0..archive.len() {
        sink.check()?;
        let member = archive.by_index(index).map_err(rar_error)?;
        let info = member.info().clone();
        if info.is_encrypted && password.is_none() {
            return Err(password_needed_error(false));
        }
        let path = PathBuf::from(info.raw_name.replace('\\', "/"));
        if info.is_file_copy {
            return Err(error(
                "RAR file-copy records require an external archive application",
            ));
        }
        if info.is_symlink || info.is_hardlink {
            let target = if let Some(target) = info.link_target.as_ref() {
                PathBuf::from(target)
            } else if info.is_symlink {
                if info.unpacked_size.is_none_or(|n| n > 4096) || info.compressed_size > 4096 {
                    return Err(error("Archive link target is too long"));
                }
                // Only the legacy link decoder needs a path. It receives one fixed,
                // private scratch name, never an archive-controlled output path.
                let scratch = tempfile::tempdir_in(crate::linux::fd_path(&sink.root))?;
                let target_path = scratch.path().join("link");
                member.unpack_to(&target_path).map_err(rar_error)?;
                std::fs::read_link(target_path)?
            } else {
                return Err(error("RAR hard link has no target"));
            };
            if info.is_symlink {
                sink.link(&path, &target)?;
            } else {
                sink.hardlink(&path, &target)?;
            }
        } else if info.is_directory {
            sink.entry(&path, true, 0, &mut io::empty())?;
        } else {
            sink.count += 1;
            if sink.count > COUNT {
                return Err(error("Archive entry limit exceeded"));
            }
            sink.write_file(&path, info.unpacked_size.unwrap_or(u64::MAX), |out| {
                member.copy_to(out).map(|_| ()).map_err(rar_error)
            })?;
            if matches!(info.host_os, unrar_rs::HostOs::Unix) {
                sink.executable(&path, info.attributes.0 as u32)?;
            }
        }
    }
    Ok(())
}

/// Extracts the archive at `path` into a new folder beside it, named for it
/// (with a number if that's taken), and gives that folder's path.
pub fn extract(path: &Path, inode: u64, cancel: impl Fn() -> bool) -> io::Result<PathBuf> {
    extract_with(path, inode, None, cancel)
}

/// As [`extract`], with the archive's `password` where it has one. An
/// encrypted archive given none, or a wrong one, fails with
/// [`PasswordNeeded`] ([`password_needed`]) before anything is written.
pub fn extract_with(
    path: &Path,
    inode: u64,
    password: Option<&str>,
    cancel: impl Fn() -> bool,
) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| error("Archive has no filename"))?;

    let parent_dir = File::from(fs::open(
        path.parent()
            .ok_or_else(|| error("Archive has no parent"))?,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let plan = crate::archive_input::plan(&parent_dir, name, &cancel)?;
    let (kind, suffix) = format(&plan.name).ok_or_else(|| error("Unsupported archive format"))?;
    let mut input = crate::archive_input::Input::open(&parent_dir, &plan, name, inode)?;
    // The folder it becomes shows as it fills, by how far into the archive we are.
    // The folder's name, numbered from (2) if that's taken: the archive's
    // name without its suffix, or "Extracted archive" for one that's all suffix.
    let destination = |number: usize| {
        let stem = &plan.name.as_bytes()[..plan.name.as_bytes().len() - suffix];
        let mut name = OsStr::from_bytes(if stem.is_empty() {
            b"Extracted archive".as_slice()
        } else {
            stem
        })
        .to_os_string();
        if number > 0 {
            name.push(format!(" ({})", number + 1));
        }
        name
    };
    if let Some(dir) = path.parent() {
        let free = (0..1000).map(destination).find(|d| {
            fs::statat(&parent_dir, d.as_os_str(), fs::AtFlags::SYMLINK_NOFOLLOW).is_err()
        });
        crate::progress::plan(vec![crate::progress::Item {
            dir: dir.to_path_buf(),
            name: free.unwrap_or_default(),
            directory: true,
            total: input.length,
            done: 0,
            finished: false,
            zip: Some(crate::progress::Zip::Opening(crate::file_types::type_key(
                &plan.name,
            ))),
        }]);
        crate::progress::enter(0);
    }
    if plan.split_zip {
        input.normalize_zip()?;
    }
    // Named for this run and noted, so if Jellyfiche stops partway the next start
    // clears it away.
    if let Ok(path) = std::fs::read_link(crate::linux::fd_path(&parent_dir)) {
        crate::leftovers::note(&path);
    }
    let stage = tempfile::Builder::new()
        .prefix(&format!(".jellyfiche-extract-{}-", crate::leftovers::id()))
        .tempdir_in(crate::linux::fd_path(&parent_dir))?;
    let root = File::open(stage.path())?;
    let mut sink = Sink {
        root,
        total: 0,
        count: 0,
        links: Vec::new(),
        hardlinks: Vec::new(),
        cancel: &cancel,
    };
    sink.check()?;
    match kind {
        "zip" => {
            zip_budget(&mut input)?;
            let mut zip = zip::ZipArchive::new(&mut input).map_err(io::Error::other)?;
            if zip.len() > COUNT {
                return Err(error("Archive entry limit exceeded"));
            }
            for index in 0..zip.len() {
                sink.check()?;
                let encrypted = zip
                    .by_index_raw(index)
                    .map_err(io::Error::other)?
                    .encrypted();
                let file = match (encrypted, password) {
                    (false, _) => zip.by_index(index),
                    (true, None) => return Err(password_needed_error(false)),
                    (true, Some(password)) => zip.by_index_decrypt(index, password.as_bytes()),
                };
                let mut file = file.map_err(|e| match e {
                    zip::result::ZipError::InvalidPassword => password_needed_error(true),
                    e => io::Error::other(e),
                })?;
                let path = file
                    .enclosed_name()
                    .ok_or_else(|| error("Unsafe ZIP path"))?;
                let mode = file.unix_mode().unwrap_or(0) & 0o170000;
                if mode == 0o120000 {
                    if file.size() > 4096 {
                        return Err(error("Archive link target is too long"));
                    }
                    let mut target = String::new();
                    file.by_ref().take(4097).read_to_string(&mut target)?;
                    sink.link(&path, Path::new(&target))?;
                } else if matches!(mode, 0 | 0o100000 | 0o040000) {
                    let dir = file.is_dir();
                    let size = file.size();
                    sink.entry(&path, dir, size, &mut file)?;
                    if !dir {
                        sink.executable(&path, file.unix_mode().unwrap_or(0))?;
                    }
                } else {
                    return Err(error("ZIP contains a special file"));
                }
            }
        }
        "7z" => sevenz(&mut input, &mut sink, password)?,
        "rar" => rar(&input, &mut sink, password)?,
        "tar" => untar(&mut input, &mut sink)?,
        kind => {
            let single = kind.starts_with("single-");
            let compression = kind.strip_prefix("single-").unwrap_or(kind);
            let mut decoder = unpacked(compression, &mut input)?;
            if single {
                let stem = &plan.name.as_bytes()[..plan.name.as_bytes().len() - suffix];
                sink.entry(
                    Path::new(OsStr::from_bytes(stem)),
                    false,
                    u64::MAX,
                    &mut decoder,
                )?;
            } else {
                untar(decoder, &mut sink)?;
            }
        }
    }
    let left_out = sink.finish()?;
    input.verify()?;
    crate::settle::before_naming(&parent_dir)?;
    for number in 0..1000 {
        sink.check()?;
        let destination = destination(number);
        match crate::linux::rename_noreplace(
            &parent_dir,
            stage.path().file_name().unwrap(),
            &parent_dir,
            destination.as_os_str(),
        ) {
            Ok(()) => {
                crate::undo::created(&parent_dir, &destination);
                crate::settle::folder(&parent_dir)?;
                let made = path.with_file_name(&destination);
                crate::progress::skipped(left_out.iter().map(|link| crate::progress::Skipped {
                    source: made.join(link),
                    into: PathBuf::new(),
                    doing: crate::progress::Doing::Extracting,
                    reason: "A link to something outside the archive".into(),
                }));
                return Ok(made);
            }
            Err(rustix::io::Errno::EXIST | rustix::io::Errno::NOTEMPTY) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(error("No available extraction folder name"))
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    fn run(path: &Path) -> io::Result<()> {
        extract(path, std::fs::metadata(path)?.ino(), || false).map(|_| ())
    }
    #[test]
    fn a_password_protected_zip_asks_for_its_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locked.zip");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        writer
            .start_file(
                "secret.txt",
                zip::write::SimpleFileOptions::default()
                    .with_aes_encryption(zip::AesMode::Aes256, "hunter2"),
            )
            .unwrap();
        writer.write_all(b"the contents").unwrap();
        writer.finish().unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        let asked = |password: Option<&str>| {
            extract_with(&path, inode, password, || false)
                .err()
                .and_then(|e| password_needed(&e))
        };
        // None given, it asks; a wrong one, it asks again, saying so.
        assert_eq!(asked(None), Some(false));
        assert_eq!(asked(Some("wrong")), Some(true));
        // Nothing is left behind by either.
        assert!(!dir.path().join("locked").exists());
        // The right one extracts it.
        let folder = extract_with(&path, inode, Some("hunter2"), || false).unwrap();
        assert_eq!(
            std::fs::read(folder.join("secret.txt")).unwrap(),
            b"the contents"
        );
    }
    #[test]
    fn jellyfiche_archives_roundtrip_frames_links_and_collision_names() {
        let dir = tempfile::tempdir().unwrap();
        let bytes: Vec<u8> = (0..2_500_000).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.path().join("payload"), &bytes).unwrap();
        std::os::unix::fs::symlink("payload", dir.path().join("alias")).unwrap();
        for (format, name) in [
            (crate::archive::Format::Zip, "bundle.zip"),
            (crate::archive::Format::TarZst, "bundle.tar.zst"),
        ] {
            let items = ["payload", "alias"].map(|n| {
                (
                    std::ffi::OsString::from(n),
                    std::fs::symlink_metadata(dir.path().join(n)).unwrap().ino(),
                )
            });
            crate::archive::create(dir.path(), &items, name.as_ref(), format, || false).unwrap();
            let progress = crate::progress::Shared::default();
            crate::progress::run(&progress, || run(&dir.path().join(name))).unwrap();
            let label = if name.ends_with(".zip") {
                "ZIP"
            } else {
                "TAR.ZST"
            };
            assert_eq!(
                progress.lock().unwrap().items[0].zip,
                Some(crate::progress::Zip::Opening(label.into()))
            );
        }
        for name in ["bundle", "bundle (2)"] {
            assert_eq!(
                std::fs::read(dir.path().join(name).join("payload")).unwrap(),
                bytes
            );
            assert_eq!(
                std::fs::read_link(dir.path().join(name).join("alias")).unwrap(),
                Path::new("payload")
            );
        }
    }
    #[test]
    fn tar_and_gzip_extract_without_external_programs() {
        let d = tempfile::tempdir().unwrap();
        let mut archive = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(5);
        header.set_mode(0o644);
        header.set_cksum();
        archive
            .append_data(&mut header, "nested/text.txt", &b"hello"[..])
            .unwrap();
        let bytes = archive.into_inner().unwrap();
        std::fs::write(d.path().join("plain.tar"), &bytes).unwrap();
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(&bytes).unwrap();
        std::fs::write(d.path().join("compressed.tar.gz"), gzip.finish().unwrap()).unwrap();
        for name in ["plain.tar", "compressed.tar.gz"] {
            run(&d.path().join(name)).unwrap();
        }
        for name in ["plain", "compressed"] {
            assert_eq!(
                std::fs::read(d.path().join(name).join("nested/text.txt")).unwrap(),
                b"hello"
            );
        }
    }
    #[test]
    fn traversal_links_and_cancel_leave_no_published_output() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("bad.zip");
        let mut writer = zip::ZipWriter::new(File::create(&zip).unwrap());
        writer
            .start_file("../escape", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"bad").unwrap();
        writer.finish().unwrap();
        assert!(run(&zip).is_err());
        assert!(!d.path().join("bad").exists());
        let mut sink = Sink {
            root: File::open(d.path()).unwrap(),
            total: 0,
            count: 0,
            links: Vec::new(),
            hardlinks: Vec::new(),
            cancel: &|| false,
        };
        sink.link(Path::new("link"), Path::new("../escape"))
            .unwrap();
        assert_eq!(sink.finish().unwrap(), [Path::new("link")]);
        assert!(std::fs::symlink_metadata(d.path().join("link")).is_err());
        assert!(extract(&zip, std::fs::metadata(&zip).unwrap().ino(), || true).is_err());
        assert!(std::fs::read_dir(d.path()).unwrap().all(|e| {
            !e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".jellyfiche-extract-")
        }));
    }
    #[test]
    fn tar_extended_names_are_bounded_and_supported() {
        let d = tempfile::tempdir().unwrap();
        let name = "a".repeat(180);
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o600);
        header.set_cksum();
        builder.append_data(&mut header, &name, &b"x"[..]).unwrap();
        let path = d.path().join("long.tar");
        std::fs::write(&path, builder.into_inner().unwrap()).unwrap();
        run(&path).unwrap();
        assert_eq!(
            std::fs::read(d.path().join("long").join(name)).unwrap(),
            b"x"
        );
        let mut header = tar::Header::new_gnu();
        header.set_path("././@LongLink").unwrap();
        header.set_entry_type(tar::EntryType::GNULongName);
        header.set_size(1 << 30);
        header.set_cksum();
        let path = d.path().join("oversized.tar");
        std::fs::write(&path, header.as_bytes()).unwrap();
        let error = run(&path).unwrap_err();
        assert!(error.to_string().contains("extended name is too long"));
        assert!(!d.path().join("oversized").exists());
    }
    #[test]
    fn zstd_window_is_checked_before_decoder_allocation() {
        // A single-segment frame advertising a 2^63-byte history window.
        let mut header = vec![0x28, 0xb5, 0x2f, 0xfd, 0xe0];
        header.extend_from_slice(&(1u64 << 63).to_le_bytes());
        assert!(Zstd::new(std::io::Cursor::new(header)).is_err());
    }
    #[test]
    fn pax_gzip_hardlinks_relative_links_and_executable_bits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pax.tar.gz");
        std::fs::write(
            &path,
            include_bytes!("../../../tests/fixtures/archives/pax-links.tar.gz"),
        )
        .unwrap();
        run(&path).unwrap();
        let root = dir.path().join("pax");
        let original = root.join("folder").join("a".repeat(130));
        assert_eq!(
            std::fs::metadata(&original).unwrap().ino(),
            std::fs::metadata(root.join("folder/hard")).unwrap().ino()
        );
        assert_eq!(
            std::fs::read(root.join("links/relative")).unwrap(),
            b"One file reconstructed from two archive parts.\n"
        );
        assert_ne!(std::fs::metadata(original).unwrap().mode() & 0o100, 0);
    }
    #[test]
    fn rar_parts_open_from_second_part_and_require_first() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("joined.part1.rar");
        let second = dir.path().join("joined.part2.rar");
        std::fs::write(
            &first,
            include_bytes!("../../../tests/fixtures/archives/joined.part1.rar"),
        )
        .unwrap();
        std::fs::write(
            &second,
            include_bytes!("../../../tests/fixtures/archives/joined.part2.rar"),
        )
        .unwrap();
        run(&second).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("joined/joined.txt")).unwrap(),
            b"One file reconstructed from two archive parts.\n"
        );
        std::fs::remove_file(first).unwrap();
        assert!(
            run(&second)
                .unwrap_err()
                .to_string()
                .contains("part 1 is missing")
        );
        assert!(!dir.path().join("joined (2)").exists());
    }
    fn make_zip() -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer
            .start_file("hello.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"parts reconstruct one file").unwrap();
        writer.finish().unwrap().into_inner()
    }
    #[test]
    fn numbered_zip_parts_and_missing_middle() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = make_zip();
        let step = bytes.len().div_ceil(3);
        for (i, chunk) in bytes.chunks(step).enumerate() {
            std::fs::write(dir.path().join(format!("bundle.zip.{:03}", i + 1)), chunk).unwrap();
        }
        run(&dir.path().join("bundle.zip.002")).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("bundle/hello.txt")).unwrap(),
            b"parts reconstruct one file"
        );
        std::fs::remove_file(dir.path().join("bundle.zip.002")).unwrap();
        assert!(
            run(&dir.path().join("bundle.zip.003"))
                .unwrap_err()
                .to_string()
                .contains("part 2 is missing")
        );
    }
    #[test]
    fn traditional_split_zip_uses_disk_relative_offsets() {
        let dir = tempfile::tempdir().unwrap();
        let mut bytes = make_zip();
        let end = bytes.len() - 22;
        let cd = u32::from_le_bytes(bytes[end + 16..end + 20].try_into().unwrap()) as usize;
        bytes[end + 4..end + 6].copy_from_slice(&1u16.to_le_bytes());
        bytes[end + 6..end + 8].copy_from_slice(&1u16.to_le_bytes());
        bytes[end + 16..end + 20].copy_from_slice(&0u32.to_le_bytes());
        std::fs::write(dir.path().join("split.z01"), &bytes[..cd]).unwrap();
        std::fs::write(dir.path().join("split.zip"), &bytes[cd..]).unwrap();
        run(&dir.path().join("split.z01")).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("split/hello.txt")).unwrap(),
            b"parts reconstruct one file"
        );
    }
    #[test]
    fn sevenz_parts_decode_as_one_archive() {
        let mut writer =
            sevenz_rust2::ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
        writer
            .push_archive_entry(
                sevenz_rust2::ArchiveEntry::new_file("seven.txt"),
                Some(&b"split 7z data"[..]),
            )
            .unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let dir = tempfile::tempdir().unwrap();
        let split = bytes.len() / 2;
        std::fs::write(dir.path().join("bundle.7z.001"), &bytes[..split]).unwrap();
        std::fs::write(dir.path().join("bundle.7z.002"), &bytes[split..]).unwrap();
        run(&dir.path().join("bundle.7z.002")).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("bundle/seven.txt")).unwrap(),
            b"split 7z data"
        );
    }
    #[test]
    fn xz_bzip2_and_lz4_extract_tar_and_bare_streams() {
        let dir = tempfile::tempdir().unwrap();
        let mut tar = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(5);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, "hello", &b"hello"[..])
            .unwrap();
        let archive = tar.into_inner().unwrap();
        for (ext, raw) in [
            ("tar.xz", archive.as_slice()),
            ("xz", b"hello".as_slice()),
            ("tar.bz2", archive.as_slice()),
            ("bz2", b"hello".as_slice()),
            ("tar.lz4", archive.as_slice()),
            ("lz4", b"hello".as_slice()),
        ] {
            let bytes = if ext.ends_with("xz") {
                let mut w = lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::default())
                    .unwrap();
                w.write_all(raw).unwrap();
                w.finish().unwrap()
            } else if ext.ends_with("bz2") {
                let mut w = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
                w.write_all(raw).unwrap();
                w.finish().unwrap()
            } else {
                crate::lz4::tests::stored(raw)
            };
            let path = dir.path().join(format!("sample.{ext}"));
            std::fs::write(&path, bytes).unwrap();
            run(&path).unwrap();
            // Each extraction gets a distinct collision-safe output folder.
        }
        assert_eq!(
            std::fs::read(dir.path().join("sample/hello")).unwrap(),
            b"hello"
        );
        assert_eq!(
            std::fs::read(dir.path().join("sample (2)/sample")).unwrap(),
            b"hello"
        );
        assert_eq!(
            std::fs::read(dir.path().join("sample (5)/hello")).unwrap(),
            b"hello"
        );
    }
    #[test]
    fn symbolic_link_chains_cannot_escape_staging() {
        let dir = tempfile::tempdir().unwrap();
        let mut sink = Sink {
            root: File::open(dir.path()).unwrap(),
            total: 0,
            count: 0,
            links: Vec::new(),
            hardlinks: Vec::new(),
            cancel: &|| false,
        };
        sink.link(Path::new("a"), Path::new(".")).unwrap();
        sink.link(Path::new("escape"), Path::new("a/../outside"))
            .unwrap();
        sink.link(Path::new("home"), Path::new("/home")).unwrap();
        sink.link(Path::new("on"), Path::new("home/more")).unwrap();
        let out = sink.finish().unwrap();
        assert_eq!(out, ["escape", "home", "on"].map(PathBuf::from));
        for link in out {
            assert!(std::fs::symlink_metadata(dir.path().join(link)).is_err());
        }
        // The one that stays inside is made.
        assert!(dir.path().join("a").exists());
    }
    #[test]
    fn many_small_frames_are_read_wherever_the_buffer_ends() {
        // Each length of frame starts the next at another place in the buffer.
        let mut squeezed = Vec::new();
        let mut plain = Vec::new();
        for at in 0..4000usize {
            let part = vec![at as u8; 1 + at % 7];
            squeezed.extend(ruzstd::encoding::compress_to_vec(
                &part[..],
                ruzstd::encoding::CompressionLevel::Fastest,
            ));
            plain.extend(part);
        }
        let mut read = Vec::new();
        let mut frames = Zstd::new(std::io::Cursor::new(squeezed)).unwrap();
        frames.read_to_end(&mut read).unwrap();
        assert!(read == plain);
    }
    #[test]
    fn names_with_colons_and_backslashes_are_extracted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.tar");
        let mut tar = tar::Builder::new(File::create(&path).unwrap());
        for name in ["Meeting 10:30.txt", "a\\b"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(2);
            header.set_mode(0o644);
            tar.append_data(&mut header, name, &b"hi"[..]).unwrap();
        }
        tar.finish().unwrap();
        run(&path).unwrap();
        for name in ["Meeting 10:30.txt", "a\\b"] {
            let made = dir.path().join("notes").join(name);
            assert_eq!(std::fs::read(made).unwrap(), b"hi");
        }
    }
    #[test]
    fn reference_rar4_and_compressed_rar5_extract_verified_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.rar");
        std::fs::write(
            &old,
            include_bytes!("../../../tests/fixtures/archives/test_read_format_rar.rar"),
        )
        .unwrap();
        run(&old).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("old/test.txt")).unwrap(),
            b"test text document\r\n"
        );
        let newer = dir.path().join("new.rar");
        std::fs::write(
            &newer,
            include_bytes!("../../../tests/fixtures/archives/test_read_format_rar5_compressed.rar"),
        )
        .unwrap();
        run(&newer).unwrap();
        let data = std::fs::read(dir.path().join("new/test.bin")).unwrap();
        assert_eq!(data.len(), 1200);
        for (i, word) in data.as_chunks::<4>().0.iter().enumerate() {
            let k = i as i32 + 1;
            assert_eq!(u32::from_le_bytes(*word), (k * k - 3 * k + 1).max(0) as u32);
        }
    }
    #[test]
    fn missing_final_rar_and_symlink_parts_never_publish() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("joined.part1.rar");
        std::fs::write(
            &path,
            include_bytes!("../../../tests/fixtures/archives/joined.part1.rar"),
        )
        .unwrap();
        assert!(
            run(&path)
                .unwrap_err()
                .to_string()
                .contains("final RAR part is missing")
        );
        assert!(!dir.path().join("joined").exists());
        let zip = make_zip();
        std::fs::write(dir.path().join("parts.zip.001"), &zip[..zip.len() / 2]).unwrap();
        std::fs::write(dir.path().join("unrelated"), &zip[zip.len() / 2..]).unwrap();
        std::os::unix::fs::symlink("unrelated", dir.path().join("parts.zip.002")).unwrap();
        assert!(run(&dir.path().join("parts.zip.001")).is_err());
        assert!(!dir.path().join("parts").exists());
    }
}

//! Archive creation only. Sources are read through pinned directories without
//! following links; the finished output is published atomically without replacement.
use rustix::fs::{self, Mode, OFlags};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    TarZst,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::TarZst => ".tar.zst",
        }
    }
}
fn error(s: &str) -> io::Error {
    io::Error::other(s)
}
fn leaf(s: &OsStr) -> io::Result<()> {
    if crate::names::single_name(s) {
        Ok(())
    } else {
        Err(error("Choose a single archive name"))
    }
}
fn check(cancel: &dyn Fn() -> bool) -> io::Result<()> {
    if cancel() {
        Err(error("Compression cancelled"))
    } else {
        Ok(())
    }
}
// Concatenated standard Zstd frames keep memory bounded and propagate output I/O
// errors normally. Each frame uses the pure-Rust encoder's implemented Fastest mode.
struct ZstdWriter<W: Write> {
    out: W,
    buffer: Vec<u8>,
}
impl<W: Write> ZstdWriter<W> {
    fn frame(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            let encoded = std::panic::catch_unwind(|| {
                ruzstd::encoding::compress_to_vec(
                    self.buffer.as_slice(),
                    ruzstd::encoding::CompressionLevel::Fastest,
                )
            })
            .map_err(|_| error("Zstandard encoder failed"))?;
            self.out.write_all(&encoded)?;
            self.buffer.clear();
        }
        Ok(())
    }
    fn finish(mut self) -> io::Result<W> {
        self.frame()?;
        self.out.flush()?;
        Ok(self.out)
    }
}
impl<W: Write> Write for ZstdWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = bytes.len().min((1 << 20) - self.buffer.len());
        self.buffer.extend_from_slice(&bytes[..n]);
        if self.buffer.len() == 1 << 20 {
            self.frame()?;
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
enum Writer {
    Zip(Box<zip::ZipWriter<File>>),
    Tar(Box<tar::Builder<ZstdWriter<File>>>),
}
struct Checked<'a> {
    file: &'a mut File,
    cancel: &'a dyn Fn() -> bool,
}
impl Read for Checked<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        check(self.cancel)?;
        let n = b.len().min(64 << 10);
        let n = self.file.read(&mut b[..n])?;
        crate::progress::copied(n as u64);
        Ok(n)
    }
}
impl Writer {
    fn append(
        &mut self,
        name: &Path,
        meta: &std::fs::Metadata,
        file: Option<&mut File>,
        link: Option<&Path>,
        cancel: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        match self {
            Self::Zip(zip) => {
                let name = name.to_str().ok_or_else(|| {
                    error("ZIP requires UTF-8 filenames; use tar.zst for this selection")
                })?;
                let modified = time::OffsetDateTime::from_unix_timestamp(meta.mtime())
                    .ok()
                    .and_then(|date| {
                        let at = time::PrimitiveDateTime::new(date.date(), date.time());
                        zip::DateTime::try_from(at).ok()
                    })
                    .unwrap_or_default();
                let opts = zip::write::SimpleFileOptions::default()
                    .last_modified_time(modified)
                    .compression_method(zip::CompressionMethod::Deflated)
                    .compression_level(Some(3))
                    .unix_permissions(meta.mode() & 0o777)
                    .large_file(meta.len() >= u32::MAX as u64);
                if let Some(link) = link {
                    zip.add_symlink(
                        name,
                        link.to_str()
                            .ok_or_else(|| error("ZIP requires UTF-8 link targets"))?,
                        opts,
                    )?;
                } else if meta.is_dir() {
                    zip.add_directory(format!("{name}/"), opts)?;
                } else {
                    zip.start_file(name, opts)?;
                    io::copy(
                        &mut Checked {
                            file: file.unwrap(),
                            cancel,
                        },
                        zip,
                    )?;
                }
            }
            Self::Tar(tar) => {
                let mut header = tar::Header::new_gnu();
                header.set_metadata(meta);
                // Do not preserve setuid/setgid or device entries.
                header.set_mode(meta.mode() & 0o777);
                if let Some(link) = link {
                    header.set_size(0);
                    header.set_entry_type(tar::EntryType::Symlink);
                    tar.append_link(&mut header, name, link)?;
                } else if meta.is_dir() {
                    header.set_size(0);
                    header.set_entry_type(tar::EntryType::Directory);
                    tar.append_data(&mut header, name, io::empty())?;
                } else {
                    tar.append_data(
                        &mut header,
                        name,
                        Checked {
                            file: file.unwrap(),
                            cancel,
                        },
                    )?;
                }
            }
        }
        Ok(())
    }
    fn finish(self) -> io::Result<File> {
        match self {
            Self::Zip(zip) => Ok(zip.finish()?),
            Self::Tar(tar) => tar.into_inner()?.finish(),
        }
    }
}
fn visit(
    writer: &mut Writer,
    parent: &File,
    name: &Path,
    expected: Option<u64>,
    depth: usize,
    count: &mut usize,
    cancel: &dyn Fn() -> bool,
) -> io::Result<()> {
    check(cancel)?;
    if depth > 64 || *count >= 100_000 {
        return Err(error("Archive exceeds the 100,000-entry or 64-level limit"));
    }
    *count += 1;
    let leaf_name = name
        .file_name()
        .ok_or_else(|| error("Archive entry has no filename"))?;
    leaf(leaf_name)?;
    let path = crate::linux::fd_path(parent).join(leaf_name);
    let meta = std::fs::symlink_metadata(&path)?;
    if expected.is_some_and(|ino| !crate::catalog::listed_inode_matches(&path, ino, meta.ino())) {
        return Err(error("A selected item changed before compression"));
    }
    if meta.file_type().is_symlink() {
        let target = std::fs::read_link(&path)?;
        writer.append(name, &meta, None, Some(&target), cancel)?;
    } else {
        if !meta.is_dir() && !meta.is_file() {
            return Err(error(
                "Sockets, devices and named pipes cannot be compressed",
            ));
        }
        let flags = OFlags::RDONLY
            | OFlags::NOFOLLOW
            | OFlags::CLOEXEC
            | OFlags::NONBLOCK
            | if meta.is_dir() {
                OFlags::DIRECTORY
            } else {
                OFlags::empty()
            };
        let mut file = File::from(fs::openat(parent, leaf_name, flags, Mode::empty())?);
        let opened = file.metadata()?;
        if (meta.dev(), meta.ino()) != (opened.dev(), opened.ino()) {
            return Err(error("Source changed while opening"));
        }
        writer.append(name, &meta, Some(&mut file), None, cancel)?;
        if meta.is_dir() {
            let mut children = Vec::new();
            for entry in std::fs::read_dir(crate::linux::fd_path(&file))? {
                check(cancel)?;
                if children.len() + *count >= 100_000 {
                    return Err(error("Archive entry limit reached"));
                }
                children.push(entry?.file_name());
            }
            children.sort();
            for child in children {
                visit(
                    writer,
                    &file,
                    &name.join(&child),
                    None,
                    depth + 1,
                    count,
                    cancel,
                )?;
            }
        }
        let after = file.metadata()?;
        if (
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec(),
        ) != (
            after.len(),
            after.mtime(),
            after.mtime_nsec(),
            after.ctime(),
            after.ctime_nsec(),
        ) {
            return Err(error(
                "Source changed during compression; retry when it is idle",
            ));
        }
    }
    Ok(())
}
pub fn create(
    parent: &Path,
    items: &[(OsString, u64)],
    name: &OsStr,
    format: Format,
    cancel: impl Fn() -> bool,
) -> io::Result<()> {
    leaf(name)?;
    crate::operations::chosen(items.len())?;
    check(&cancel)?;
    let parent = File::from(fs::open(
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    // Removed if anything goes wrong before it's published.
    let mut stage = crate::operations::Staged::new(&parent)?;
    let file = stage.file.try_clone()?;
    let mut writer = match format {
        Format::Zip => Writer::Zip(Box::new(zip::ZipWriter::new(file))),
        Format::TarZst => Writer::Tar(Box::new(tar::Builder::new(ZstdWriter {
            out: file,
            buffer: Vec::with_capacity(1 << 20),
        }))),
    };
    // The archive shows in its folder as it fills, by bytes read from the items.
    let mut seen = 0;
    let total = items
        .iter()
        .map(|(source, _)| crate::operations::tree_bytes(&parent, source, &mut seen))
        .sum();
    if let Ok(dir) = std::fs::read_link(crate::linux::fd_path(&parent)) {
        crate::progress::plan(vec![crate::progress::Item {
            dir,
            name: name.to_os_string(),
            directory: false,
            total,
            done: 0,
            finished: false,
            zip: Some(crate::progress::Zip::Closing),
        }]);
        crate::progress::enter(0);
    }
    let mut count = 0;
    let mut unique = std::collections::HashSet::new();
    for (source, inode) in items {
        leaf(source)?;
        if !unique.insert(source) {
            return Err(error("Selection contains duplicate names"));
        }
        visit(
            &mut writer,
            &parent,
            Path::new(source),
            Some(*inode),
            0,
            &mut count,
            &cancel,
        )?;
    }
    let file = writer.finish()?;
    file.sync_all()?;
    check(&cancel)?;
    drop(file);
    stage.publish(name)?;
    crate::undo::created(&parent, name);
    parent
        .sync_all()
        .map_err(|e| error(&format!("Archive created; directory sync failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    fn items(path: &Path, names: &[&str]) -> Vec<(OsString, u64)> {
        names
            .iter()
            .map(|n| {
                (
                    (*n).into(),
                    std::fs::symlink_metadata(path.join(n)).unwrap().ino(),
                )
            })
            .collect()
    }
    fn decode_zstd(bytes: &[u8]) -> Vec<u8> {
        let mut cursor = io::Cursor::new(bytes);
        let mut out = Vec::new();
        while cursor.position() < bytes.len() as u64 {
            let mut decoder = ruzstd::decoding::StreamingDecoder::new(&mut cursor).unwrap();
            decoder.read_to_end(&mut out).unwrap();
        }
        out
    }
    #[test]
    fn compress_then_extract_report_progress_on_what_they_make() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("bundle")).unwrap();
        std::fs::write(root.path().join("bundle/data.bin"), vec![3; 300_000]).unwrap();
        let shared = crate::progress::Shared::default();
        crate::progress::run(&shared, || {
            create(
                root.path(),
                &items(root.path(), &["bundle"]),
                OsStr::new("bundle.zip"),
                Format::Zip,
                || false,
            )
            .unwrap()
        });
        {
            let made = &shared.lock().unwrap().items[0];
            assert_eq!(made.name, "bundle.zip");
            assert_eq!((made.total, made.done), (300_000, 300_000));
        }
        // "bundle" exists, so the extracted folder arrives as "bundle (2)".
        let archive = root.path().join("bundle.zip");
        let inode = std::fs::metadata(&archive).unwrap().ino();
        crate::progress::run(&shared, || {
            crate::extract::extract(&archive, inode, || false).unwrap();
        });
        let made = &shared.lock().unwrap().items[0];
        assert_eq!(made.name, "bundle (2)");
        assert!(made.directory && made.total > 0 && made.done == made.total);
        assert!(root.path().join("bundle (2)/bundle/data.bin").exists());
    }
    #[test]
    fn both_formats_roundtrip_nested_selection_empty_dirs_and_links() {
        for format in [Format::Zip, Format::TarZst] {
            let root = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(root.path().join("folder/empty")).unwrap();
            let data = vec![b'a'; (2 << 20) + 31];
            std::fs::write(root.path().join("folder/data.txt"), &data).unwrap();
            std::fs::write(root.path().join("notes.txt"), b"notes").unwrap();
            std::os::unix::fs::symlink("/missing/outside", root.path().join("folder/link"))
                .unwrap();
            create(
                root.path(),
                &items(root.path(), &["folder", "notes.txt"]),
                OsStr::new("result"),
                format,
                || false,
            )
            .unwrap();
            let bytes = std::fs::read(root.path().join("result")).unwrap();
            assert!(
                bytes.len() < data.len() / 10,
                "must actually compress repeated data"
            );
            if format == Format::Zip {
                let mut zip = zip::ZipArchive::new(io::Cursor::new(bytes)).unwrap();
                let mut restored = Vec::new();
                zip.by_name("folder/data.txt")
                    .unwrap()
                    .read_to_end(&mut restored)
                    .unwrap();
                assert_eq!(restored, data);
                assert!(zip.by_name("folder/empty/").unwrap().is_dir());
                assert!(zip.by_name("folder/link").unwrap().is_symlink());
                assert_eq!(zip.len(), 5);
            } else {
                let raw = decode_zstd(&bytes);
                let mut tar = tar::Archive::new(raw.as_slice());
                let mut names = Vec::new();
                for entry in tar.entries().unwrap() {
                    let mut entry = entry.unwrap();
                    let path = entry.path().unwrap().to_path_buf();
                    if path == Path::new("folder/data.txt") {
                        let mut restored = Vec::new();
                        entry.read_to_end(&mut restored).unwrap();
                        assert_eq!(restored, data);
                    }
                    if path == Path::new("folder/link") {
                        assert_eq!(
                            entry.link_name().unwrap().unwrap(),
                            Path::new("/missing/outside")
                        );
                    }
                    names.push(path);
                }
                assert_eq!(names.len(), 5);
                assert!(names.contains(&PathBuf::from("folder/empty")));
            }
            assert_eq!(
                std::fs::read(root.path().join("folder/data.txt")).unwrap(),
                data
            );
        }
    }
    #[test]
    fn failures_cancel_and_collisions_never_publish_or_replace() {
        for format in [Format::Zip, Format::TarZst] {
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("data"), vec![7; 2 << 20]).unwrap();
            let selected = items(root.path(), &["data"]);
            let polls = std::cell::Cell::new(0);
            assert!(
                create(
                    root.path(),
                    &selected,
                    OsStr::new("cancelled"),
                    format,
                    || {
                        polls.set(polls.get() + 1);
                        polls.get() > 8
                    }
                )
                .is_err()
            );
            assert!(!root.path().join("cancelled").exists());
            std::fs::write(root.path().join("existing"), b"keep").unwrap();
            assert!(
                create(
                    root.path(),
                    &selected,
                    OsStr::new("existing"),
                    format,
                    || false
                )
                .is_err()
            );
            assert_eq!(
                std::fs::read(root.path().join("existing")).unwrap(),
                b"keep"
            );
            assert!(
                create(
                    root.path(),
                    &[("data".into(), 0)],
                    OsStr::new("stale"),
                    format,
                    || false
                )
                .is_err()
            );
            assert!(
                create(
                    root.path(),
                    &selected,
                    OsStr::new("../escape"),
                    format,
                    || false
                )
                .is_err()
            );
            assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);
        }
    }
}

//! freedesktop Trash, with same-mount, no-replace publication.
use crate::settle;
use rustix::{
    fs::{self as sys, AtFlags, Mode, OFlags, StatxFlags},
    process::getuid,
};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Component, Path, PathBuf},
    time::SystemTime,
};
const DIR: OFlags = OFlags::DIRECTORY
    .union(OFlags::RDONLY)
    .union(OFlags::CLOEXEC)
    .union(OFlags::NOFOLLOW);
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn leaf(n: &OsStr) -> io::Result<()> {
    if crate::names::single_name(n) {
        Ok(())
    } else {
        Err(invalid("Invalid item name"))
    }
}
pub fn home() -> io::Result<PathBuf> {
    let data = crate::dirs::data_dir()
        .filter(|data| data.is_absolute())
        .ok_or_else(|| invalid("Home data directory unavailable"))?;
    Ok(data.join("Trash"))
}
/// The Trash `path` is in, by how the folders of one are called: the user's
/// own at `home`, or a drive's.
pub fn root_of(path: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let user = rustix::process::getuid().as_raw().to_string();
    let is_root = |root: &Path| {
        let Some(bin) = root.parent().filter(|_| root.ends_with("files")) else {
            return false;
        };
        home == Some(bin)
            || bin.ends_with(format!(".Trash-{user}"))
            || bin.ends_with(Path::new(".Trash").join(&user))
    };
    path.ancestors().find(|at| is_root(at)).map(Path::to_owned)
}
fn mount(dir: &File) -> io::Result<u64> {
    let st = sys::statx(dir, "", AtFlags::EMPTY_PATH, StatxFlags::MNT_ID)?;
    if st.stx_mask & StatxFlags::MNT_ID.bits() == 0 {
        return Err(invalid("Cannot identify mount"));
    }
    Ok(st.stx_mnt_id)
}
fn path_of(dir: &File) -> io::Result<PathBuf> {
    fs::read_link(crate::linux::fd_path(dir))
}
/// Whether the drive keeps no permissions of its own, as those from cameras and
/// Windows: every folder on it looks the same, however it was made.
fn modeless(dir: &File) -> io::Result<bool> {
    const FAT: u64 = 0x4d44;
    const EXFAT: u64 = 0x2011_bab0;
    const NTFS3: u64 = 0x7366_746e;
    const FUSE: u64 = 0x6573_5546;
    Ok(match sys::fstatfs(dir)?.f_type as u64 {
        FAT | EXFAT | NTFS3 => true,
        // ntfs-3g among others: it is if they can't be changed.
        FUSE => {
            let _ = sys::fchmod(dir, Mode::from_raw_mode(0o700));
            dir.metadata()?.mode() & 0o077 != 0
        }
        _ => false,
    })
}
fn private(parent: &File, n: &OsStr, create: bool) -> io::Result<File> {
    if create {
        match sys::mkdirat(parent, n, Mode::from_raw_mode(0o700)) {
            Ok(()) => settle::folder(parent)?,
            Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let d = File::from(sys::openat(parent, n, DIR, Mode::empty())?);
    let m = d.metadata()?;
    let ours = m.uid() == getuid().as_raw();
    if !ours || m.mode() & 0o077 != 0 && !modeless(&d)? {
        return Err(invalid(
            "Trash directory must be private and owned by this user",
        ));
    }
    Ok(d)
}
/// `dir` and the folder of the Trash at `home`, both reached through the
/// computer's root, if it's only there that one can be renamed to the other.
fn in_one_piece(dir: &File, home: &Path) -> io::Result<Option<(File, File)>> {
    let data = home
        .parent()
        .ok_or_else(|| invalid("Invalid home Trash path"))?;
    let (Some(whole_dir), Some(whole_data)) = (
        crate::outside::whole(&path_of(dir)?),
        crate::outside::whole(data),
    ) else {
        return Ok(None);
    };
    let Ok(at) = File::open(data) else {
        return Ok(None);
    };
    if mount(dir)? == mount(&at)? || dir.metadata()?.dev() != at.metadata()?.dev() {
        return Ok(None);
    }
    let (Ok(there), Ok(data)) = (File::open(whole_dir), File::open(whole_data)) else {
        return Ok(None);
    };
    let id = |file: &File| file.metadata().map(|m| (m.dev(), m.ino()));
    let one = mount(&there)? == mount(&data)? && id(&there)? == id(dir)? && id(&data)? == id(&at)?;
    Ok(one.then_some((there, data)))
}
struct Bin {
    root: PathBuf,
    top: Option<PathBuf>,
    files: File,
    info: File,
}
impl Bin {
    fn open(parent: &File, name: &OsStr, top: Option<PathBuf>, create: bool) -> io::Result<Self> {
        let root = private(parent, name, create)?;
        let files = private(&root, "files".as_ref(), create)?;
        let info = private(&root, "info".as_ref(), create)?;
        if mount(&files)? != mount(&root)? || mount(&info)? != mount(&root)? {
            return Err(invalid("Unexpected mount inside Trash"));
        }
        Ok(Self {
            root: path_of(&root)?,
            top,
            files,
            info,
        })
    }
    fn for_dir(source: &File, home: &Path, create: bool) -> io::Result<Self> {
        let data = home
            .parent()
            .ok_or_else(|| invalid("Invalid home Trash path"))?;
        if create {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(data)?
        }
        let home_dir = File::open(data)?;
        let id = mount(source)?;
        if id == mount(&home_dir)? {
            return Self::open(&home_dir, "Trash".as_ref(), None, create);
        }
        let mut top = source.try_clone()?;
        loop {
            let parent = File::from(sys::openat(&top, "..", DIR, Mode::empty())?);
            if mount(&parent)? != id || top.metadata()?.ino() == parent.metadata()?.ino() {
                break;
            }
            top = parent
        }
        Self::at_top(&top, create)
    }
    fn at_top(top: &File, create: bool) -> io::Result<Self> {
        let id = mount(top)?;
        let path = path_of(top)?;
        let uid = getuid().as_raw();
        if let Ok(fd) = sys::openat(top, ".Trash", DIR, Mode::empty()) {
            let shared = File::from(fd);
            if shared.metadata()?.mode() & 0o1000 != 0
                && mount(&shared)? == id
                && let Ok(bin) = Self::open(
                    &shared,
                    uid.to_string().as_ref(),
                    Some(path.clone()),
                    create,
                )
            {
                return Ok(bin);
            }
        }
        Self::open(top, format!(".Trash-{uid}").as_ref(), Some(path), create)
    }
}
fn encoded(p: &Path) -> String {
    let mut out = String::new();
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char)
        } else {
            use std::fmt::Write;
            write!(out, "%{b:02X}").unwrap()
        }
    }
    out
}
fn decode(s: &[u8]) -> io::Result<PathBuf> {
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%' {
            let pair = s
                .get(i + 1..i + 3)
                .ok_or_else(|| invalid("Bad Trash path escape"))?;
            let hex = std::str::from_utf8(pair)
                .ok()
                .and_then(|x| u8::from_str_radix(x, 16).ok())
                .ok_or_else(|| invalid("Bad Trash path escape"))?;
            out.push(hex);
            i += 3
        } else {
            out.push(s[i]);
            i += 1
        }
    }
    if out.contains(&0) {
        return Err(invalid("NUL in Trash path"));
    }
    Ok(PathBuf::from(OsString::from_vec(out)))
}
fn date() -> io::Result<String> {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs()
        .try_into()
        .map_err(io::Error::other)?;
    crate::linux::local_date(now)
}
fn receipt(n: &OsStr) -> OsString {
    let mut s = n.to_owned();
    s.push(".trashinfo");
    s
}
fn pin(dir: &File, n: &OsStr, inode: u64) -> io::Result<File> {
    let f = File::from(sys::openat(
        dir,
        n,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let at = std::fs::read_link(crate::linux::fd_path(dir))
        .map(|dir| dir.join(n))
        .unwrap_or_default();
    if !crate::catalog::listed_inode_matches(&at, inode, f.metadata()?.ino()) {
        return Err(invalid("Selected item has changed"));
    }
    Ok(f)
}
fn same(dir: &File, n: &OsStr, f: &File) -> io::Result<()> {
    let m = f.metadata()?;
    let st = sys::statat(dir, n, AtFlags::SYMLINK_NOFOLLOW)?;
    if (st.st_dev, st.st_ino) != (m.dev(), m.ino()) {
        return Err(invalid("Item was replaced"));
    }
    Ok(())
}
pub fn put(parent: &Path, name: &OsStr, inode: u64, home: &Path) -> io::Result<PathBuf> {
    leaf(name)?;
    let mut dir = File::open(parent)?;
    let mut source = pin(&dir, name, inode)?;
    let bin = match in_one_piece(&dir, home)? {
        Some((there, data)) => {
            dir = there;
            source = pin(&dir, name, inode)?;
            let mut bin = Bin::open(&data, "Trash".as_ref(), None, true)?;
            bin.root = crate::outside::shown(&bin.root).into_owned();
            bin
        }
        None => Bin::for_dir(&dir, home, true)?,
    };
    let mut original = path_of(&dir)?.join(name);
    if bin.top.is_none() {
        original = crate::outside::shown(&original).into_owned();
    }
    if original.starts_with(&bin.root)
        || bin.root.starts_with(&original)
        || mount(&source)? != mount(&bin.files)?
    {
        return Err(invalid("Cannot move this item into Trash"));
    }
    let stored = match &bin.top {
        Some(top) => original.strip_prefix(top).map_err(io::Error::other)?,
        None => &original,
    };
    let record = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        encoded(stored),
        date()?
    );
    for number in 0..4096 {
        let mut dst = OsString::from_vec(name.as_bytes()[..name.len().min(228)].to_vec());
        if number > 0 {
            dst.push(format!(".{number}"))
        }
        let info = receipt(&dst);
        match sys::statat(&bin.files, &dst, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => continue,
            Err(rustix::io::Errno::NOENT) => {}
            Err(e) => return Err(e.into()),
        }
        let fd = match sys::openat(
            &bin.info,
            &info,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::EXIST) => continue,
            Err(e) => return Err(e.into()),
        };
        let mut file = File::from(fd);
        let mut go = || {
            file.write_all(record.as_bytes())?;
            settle::file(&file, record.len() as u64)?;
            settle::folder(&bin.info)?;
            settle::before_naming(&bin.info)?;
            same(&bin.info, &info, &file)?;
            same(&dir, name, &source)?;
            crate::linux::rename_noreplace(&dir, name, &bin.files, dst.as_os_str())?;
            Ok(())
        };
        if let Err(error) = go() {
            // A failed hard-link move may still have put the file in
            // Trash. Keep its receipt so it can be restored.
            if same(&bin.files, &dst, &source).is_err() && same(&bin.info, &info, &file).is_ok() {
                let _ = sys::unlinkat(&bin.info, &info, AtFlags::empty());
            }
            return Err(error);
        }
        crate::undo::record(crate::undo::Step::Restore {
            original: parent.join(name),
            files: bin.root.join("files"),
            name: dst,
            inode,
            home: home.to_owned(),
        });
        settle::folder(&bin.files)
            .and_then(|_| settle::folder(&dir))
            .map_err(|e| io::Error::other(format!("Moved to Trash; directory sync failed: {e}")))?;
        return Ok(bin.root.join("files"));
    }
    Err(io::Error::other("Trash name collision limit reached"))
}
pub fn restore(parent: &Path, name: &OsStr, inode: u64, home: &Path) -> io::Result<()> {
    leaf(name)?;
    let mut dir = File::open(parent)?;
    let bin = Bin::for_dir(&dir, home, false)?;
    let a = dir.metadata()?;
    let b = bin.files.metadata()?;
    if (a.dev(), a.ino()) != (b.dev(), b.ino()) {
        return Err(invalid("Restore requires an item in this user’s Trash"));
    }
    let source = pin(&dir, name, inode)?;
    let info = receipt(name);
    let pinned = File::from(sys::openat(
        &bin.info,
        &info,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if !pinned.metadata()?.is_file() {
        return Err(invalid("Invalid Trash metadata"));
    }
    let mut text = vec![];
    File::open(crate::linux::fd_path(&pinned))?
        .take(65537)
        .read_to_end(&mut text)?;
    let mut lines = text.split(|&b| b == b'\n');
    if text.len() > 65536 || lines.next() != Some(b"[Trash Info]".as_slice()) {
        return Err(invalid("Invalid Trash record"));
    }
    let mut paths = lines.filter_map(|l| l.strip_prefix(b"Path="));
    let path = decode(
        paths
            .next()
            .ok_or_else(|| invalid("Missing original path"))?,
    )?;
    if paths.next().is_some()
        || path.components().any(|c| matches!(c, Component::ParentDir))
        || path.is_absolute() != bin.top.is_none()
    {
        return Err(invalid("Invalid original location"));
    }
    let path = bin.top.as_deref().unwrap_or(Path::new("/")).join(path);
    let target = path
        .file_name()
        .ok_or_else(|| invalid("Missing original filename"))?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing original parent"))?;
    let mut dest = match sys::openat2(
        sys::CWD,
        &*crate::outside::reach(parent),
        DIR,
        Mode::empty(),
        sys::ResolveFlags::NO_SYMLINKS,
    ) {
        Ok(dest) => File::from(dest),
        // Not "not found", which would be of the item.
        Err(rustix::io::Errno::NOENT) => {
            return Err(invalid("The folder it was in isn’t there any more"));
        }
        Err(error) => return Err(error.into()),
    };
    if bin.top.is_none()
        && let Some((there, data)) = in_one_piece(&dest, home)?
    {
        dest = there;
        dir = File::from(sys::openat(&data, "Trash/files", DIR, Mode::empty())?);
    }
    if mount(&dest)? != mount(&dir)? || path.starts_with(&bin.root) {
        return Err(invalid("Original directory is unavailable"));
    }
    same(&dir, name, &source)?;
    same(&bin.info, &info, &pinned)?;
    crate::linux::rename_noreplace(&dir, name, &dest, target)?;
    let metadata = sys::fstat(&source)?;
    crate::undo::record(crate::undo::Step::Trash {
        path: path.clone(),
        identity: crate::undo::Identity::of(&metadata),
        home: home.to_owned(),
    });
    (|| -> io::Result<()> {
        settle::folder(&dest)?;
        settle::folder(&dir)?;
        same(&bin.info, &info, &pinned)?;
        sys::unlinkat(&bin.info, &info, AtFlags::empty())?;
        settle::folder(&bin.info)
    })()
    .map_err(|e| io::Error::other(format!("Restored item; finalization failed: {e}")))
}
pub fn files_for(path: &Path, home: Option<&Path>) -> io::Result<PathBuf> {
    let home = home.ok_or_else(|| invalid("Home data directory unavailable"))?;
    let dir = File::open(path)?;
    // Browsing must never try to create a volume Trash on a read-only mount.
    // Reuse an existing valid bin there, otherwise open the user's home Trash.
    if let Ok(bin) = Bin::for_dir(&dir, home, false) {
        return Ok(bin.root.join("files"));
    }
    let data = home
        .parent()
        .ok_or_else(|| invalid("Invalid home Trash path"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(data)?;
    Ok(Bin::open(&File::open(data)?, "Trash".as_ref(), None, true)?
        .root
        .join("files"))
}

pub fn deletion_key(files: &Path, name: &OsStr) -> Option<String> {
    let path = files.parent()?.join("info").join(receipt(name));
    let file = File::from(
        sys::open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .ok()?,
    );
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(8192).read_to_string(&mut text).ok()?;
    text.lines().find_map(|line| {
        line.strip_prefix("DeletionDate=")
            .filter(|date| {
                date.len() == 19
                    && date.bytes().enumerate().all(|(i, b)| match i {
                        4 | 7 => b == b'-',
                        10 => b == b'T',
                        13 | 16 => b == b':',
                        _ => b.is_ascii_digit(),
                    })
            })
            .map(str::to_owned)
    })
}

#[derive(Clone, Debug)]
pub struct EmptyPlan {
    pub files: PathBuf,
    pub entries: Vec<(OsString, u64)>,
    identity: (u64, u64),
}
fn names(dir: &File) -> io::Result<Vec<OsString>> {
    let mut result = Vec::new();
    for entry in sys::Dir::read_from(dir)? {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name == "." || name == ".." {
            continue;
        }
        result.push(name.to_owned());
    }
    Ok(result)
}
pub fn plan_empty(files: &Path, home: &Path) -> io::Result<EmptyPlan> {
    let dir = File::from(sys::open(files, DIR, Mode::empty())?);
    let bin = Bin::for_dir(&dir, home, false)?;
    let m = dir.metadata()?;
    let b = bin.files.metadata()?;
    if (m.dev(), m.ino()) != (b.dev(), b.ino()) {
        return Err(invalid("Not this user’s Trash"));
    }
    let entries = names(&dir)?
        .into_iter()
        .map(|name| {
            let inode = sys::statat(&dir, &name, AtFlags::SYMLINK_NOFOLLOW)?.st_ino;
            Ok((name, inode))
        })
        .collect::<io::Result<_>>()?;
    Ok(EmptyPlan {
        files: files.into(),
        entries,
        identity: (m.dev(), m.ino()),
    })
}
pub fn empty(plan: &EmptyPlan, home: &Path, cancelled: impl Fn() -> bool) -> io::Result<()> {
    let dir = File::from(sys::open(&plan.files, DIR, Mode::empty())?);
    let bin = Bin::for_dir(&dir, home, false)?;
    let m = dir.metadata()?;
    let b = bin.files.metadata()?;
    if (m.dev(), m.ino()) != plan.identity || (b.dev(), b.ino()) != plan.identity {
        return Err(invalid("Trash location changed"));
    }
    let mount_id = mount(&dir)?;
    for (done, (name, inode)) in plan.entries.iter().enumerate() {
        let result = (|| {
            remove_tree(&dir, name, *inode, mount_id, &cancelled)?;
            settle::folder(&dir)?;
            match sys::unlinkat(&bin.info, receipt(name), AtFlags::empty()) {
                Ok(()) | Err(rustix::io::Errno::NOENT) => (),
                Err(e) => return Err(e.into()),
            }
            settle::folder(&bin.info)
        })();
        result.map_err(|e: io::Error| {
            io::Error::other(format!(
                "Removed {done} of {} Trash items; {}: {e}. Some contents may already be removed.",
                plan.entries.len(),
                crate::names::label(name)
            ))
        })?;
    }
    Ok(())
}
/// A folder being emptied, on the way down a Trash item: its name in the
/// folder above, held open, and the names in it still to remove.
struct Level {
    name: OsString,
    pinned: File,
    dir: File,
    children: std::vec::IntoIter<OsString>,
}

/// Removes `name` from `parent` if it's a file, or opens it as a folder to
/// empty.
fn enter(parent: &File, name: &OsStr, inode: u64, mount_id: u64) -> io::Result<Option<Level>> {
    let pinned = pin(parent, name, inode)?;
    if mount(&pinned)? != mount_id {
        return Err(invalid("Refusing to cross a mount inside Trash"));
    }
    if !pinned.metadata()?.is_dir() {
        same(parent, name, &pinned)?;
        sys::unlinkat(parent, name, AtFlags::empty())?;
        return Ok(None);
    }
    let dir = File::from(sys::openat(parent, name, DIR, Mode::empty())?);
    if dir.metadata()?.ino() != inode {
        return Err(invalid("Trash item changed"));
    }
    let children = names(&dir)?.into_iter();
    Ok(Some(Level {
        name: name.to_owned(),
        pinned,
        dir,
        children,
    }))
}

/// Removes a Trash item and everything in it, however many files it holds
/// and however deep they go, as Nautilus does: a build folder's hundreds of
/// thousands of files once stopped it with an error. It walks down with a
/// list of the open folders rather than recursion, so depth costs no stack.
fn remove_tree(
    top: &File,
    name: &OsStr,
    inode: u64,
    mount_id: u64,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let mut stack: Vec<Level> = Vec::new();
    stack.extend(enter(top, name, inode, mount_id)?);
    while let Some(i) = stack.len().checked_sub(1) {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let next = stack[i].children.next();
        let parent = if i == 0 { top } else { &stack[i - 1].dir };
        let level = &stack[i];
        same(parent, &level.name, &level.pinned)?;
        match next {
            Some(child) => {
                let ino = sys::statat(&level.dir, &child, AtFlags::SYMLINK_NOFOLLOW)?.st_ino;
                let deeper = enter(&level.dir, &child, ino, mount_id)?;
                stack.extend(deeper);
            }
            None => {
                sys::unlinkat(parent, &level.name, AtFlags::REMOVEDIR)?;
                stack.pop();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trash_is_known_by_where_it_is() {
        let user = rustix::process::getuid().as_raw();
        let home = Path::new("/h/Trash");
        let of = |path: &str| root_of(Path::new(path), Some(home));
        assert_eq!(of("/h/Trash/files/a/b"), Some("/h/Trash/files".into()));
        let drive = format!("/mnt/.Trash-{user}/files");
        assert_eq!(of(&drive), Some(drive.into()));
        let shared = format!("/mnt/.Trash/{user}/files");
        assert_eq!(of(&format!("{shared}/a")), Some(shared.into()));
        for other in ["/h/Trash", "/h/files", "/mnt/.Trash-1x/files"] {
            assert_eq!(of(other), None, "{other}");
        }
    }
    use std::os::unix::fs::{PermissionsExt, symlink};
    use tempfile::tempdir;
    fn inode(path: &Path) -> u64 {
        fs::symlink_metadata(path).unwrap().ino()
    }
    #[test]
    fn restore_after_restart_preserves_new_occupant_and_raw_name() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let n = OsStr::from_bytes(b"report%\n\xff");
        let p = d.path().join(n);
        fs::write(&p, b"first").unwrap();
        let ino = inode(&p);
        let files = put(d.path(), n, ino, &home).unwrap();
        assert!(!p.exists());
        let info = home.join("info").join(receipt(n));
        let record = fs::read_to_string(&info).unwrap();
        assert!(record.contains("report%25%0A%FF\n"));
        assert!(record.contains("\nDeletionDate="));
        fs::write(&p, b"second").unwrap();
        assert_eq!(
            restore(&files, n, ino, &home).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&p).unwrap(), b"second");
        assert_eq!(fs::read(files.join(n)).unwrap(), b"first");
        assert!(info.exists());
        fs::rename(&p, d.path().join("kept")).unwrap();
        restore(&files, n, ino, &home).unwrap();
        assert_eq!(inode(&p), ino);
        assert!(!info.exists());
    }
    #[test]
    fn occupied_trash_and_orphan_receipt_survive() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let p = d.path().join("a");
        fs::write(&p, b"one").unwrap();
        let files = put(d.path(), "a".as_ref(), inode(&p), &home).unwrap();
        fs::write(home.join("info/a.1.trashinfo"), b"reserved").unwrap();
        fs::write(&p, b"two").unwrap();
        put(d.path(), "a".as_ref(), inode(&p), &home).unwrap();
        assert_eq!(fs::read(files.join("a")).unwrap(), b"one");
        assert_eq!(fs::read(files.join("a.2")).unwrap(), b"two");
        assert_eq!(
            fs::read(home.join("info/a.1.trashinfo")).unwrap(),
            b"reserved"
        );
    }
    #[test]
    fn reject_changed_source_and_untrusted_store() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let p = d.path().join("a");
        fs::write(&p, b"old").unwrap();
        let old = inode(&p);
        fs::rename(&p, d.path().join("kept")).unwrap();
        fs::write(&p, b"new").unwrap();
        assert!(put(d.path(), "a".as_ref(), old, &home).is_err());
        fs::create_dir(home.parent().unwrap()).unwrap();
        symlink(d.path(), &home).unwrap();
        assert!(put(d.path(), "a".as_ref(), inode(&p), &home).is_err());
        fs::remove_file(&home).unwrap();
        fs::create_dir(&home).unwrap();
        fs::set_permissions(&home, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(put(d.path(), "a".as_ref(), inode(&p), &home).is_err());
        assert_eq!(fs::read(p).unwrap(), b"new");
    }
    #[test]
    fn symlink_and_nonempty_directory_roundtrip() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let dir = d.path().join("tree");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("inside"), b"contents").unwrap();
        symlink(&dir, d.path().join("link")).unwrap();
        for n in ["link", "tree"] {
            let p = d.path().join(n);
            let ino = inode(&p);
            let files = put(d.path(), n.as_ref(), ino, &home).unwrap();
            assert!(fs::symlink_metadata(&p).is_err());
            restore(&files, n.as_ref(), ino, &home).unwrap()
        }
        assert_eq!(fs::read_link(d.path().join("link")).unwrap(), dir);
        assert_eq!(fs::read(dir.join("inside")).unwrap(), b"contents");
    }
    #[test]
    fn malformed_or_redirected_destination_leaves_payload() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let parent = d.path().join("folder");
        fs::create_dir(&parent).unwrap();
        let p = parent.join("a");
        fs::write(&p, b"kept").unwrap();
        let ino = inode(&p);
        let files = put(&parent, "a".as_ref(), ino, &home).unwrap();
        fs::remove_dir(&parent).unwrap();
        symlink(d.path(), &parent).unwrap();
        assert!(restore(&files, "a".as_ref(), ino, &home).is_err());
        fs::write(
            home.join("info/a.trashinfo"),
            b"[Trash Info]\nPath=/tmp/../x\n",
        )
        .unwrap();
        assert!(restore(&files, "a".as_ref(), ino, &home).is_err());
        assert_eq!(fs::read(files.join("a")).unwrap(), b"kept");
    }
    #[test]
    fn volume_trash_validates_shared_sticky_directory_and_fallback() {
        let temp = tempdir().unwrap();
        let top = File::open(temp.path()).unwrap();
        let uid = getuid().as_raw();
        let shared = temp.path().join(".Trash");
        let victim = temp.path().join("outside");
        fs::create_dir(&victim).unwrap();
        symlink(&victim, &shared).unwrap();
        let fallback = Bin::at_top(&top, true).unwrap();
        assert_eq!(fallback.root, temp.path().join(format!(".Trash-{uid}")));
        assert_eq!(fs::read_dir(&victim).unwrap().count(), 0);
        fs::remove_file(&shared).unwrap();
        fs::create_dir(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();
        let bin = Bin::at_top(&top, true).unwrap();
        assert_eq!(bin.root, shared.join(uid.to_string()));
        assert_eq!(bin.files.metadata().unwrap().mode() & 0o777, 0o700);
    }
}

#[cfg(test)]
mod empty_tests {
    use super::*;
    #[test]
    fn browsing_filesystem_root_falls_back_to_home() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let files = files_for(Path::new("/"), Some(&home)).unwrap();
        assert_eq!(files, home.join("files"));
        assert!(files.is_dir());
        assert!(home.join("info").is_dir());
    }
    #[test]
    fn empty_removes_a_build_folder_however_big_and_deep() {
        // A build folder: more files than the old limit of 100,000, and
        // folders nested deeper than its 64.
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("Trash");
        let build = d.path().join(".gnome-builder");
        let wide = build.join("objects");
        fs::create_dir_all(&wide).unwrap();
        for i in 0..100_050 {
            fs::File::create(wide.join(i.to_string())).unwrap();
        }
        let mut deep = build.clone();
        for _ in 0..300 {
            deep.push("d");
        }
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("last"), b"x").unwrap();
        let ino = fs::metadata(&build).unwrap().ino();
        let files = put(d.path(), OsStr::new(".gnome-builder"), ino, &home).unwrap();
        let plan = plan_empty(&files, &home).unwrap();
        empty(&plan, &home, || false).unwrap();
        assert!(!files.join(".gnome-builder").exists());
        assert!(!home.join("info/.gnome-builder.trashinfo").exists());
    }
    #[test]
    fn empty_is_scoped_cancellable_and_does_not_follow_links() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("Trash");
        let outside = d.path().join("keep");
        fs::write(&outside, b"keep").unwrap();
        fs::create_dir(d.path().join("folder")).unwrap();
        fs::write(d.path().join("folder/nested"), b"discard").unwrap();
        std::os::unix::fs::symlink(&outside, d.path().join("folder/link")).unwrap();
        let ino = fs::metadata(d.path().join("folder")).unwrap().ino();
        let files = put(d.path(), OsStr::new("folder"), ino, &home).unwrap();
        let plan = plan_empty(&files, &home).unwrap();
        fs::write(files.join("new"), b"keep new").unwrap();
        assert!(empty(&plan, &home, || true).is_err());
        assert!(files.join("folder/nested").is_file());
        empty(&plan, &home, || false).unwrap();
        assert!(!files.join("folder").exists());
        assert_eq!(fs::read(outside).unwrap(), b"keep");
        assert!(files.join("new").is_file());
        assert!(!home.join("info/folder.trashinfo").exists());
        assert!(plan_empty(d.path(), &home).is_err());
    }
    #[test]
    fn changed_snapshot_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("Trash");
        fs::write(d.path().join("item"), b"original").unwrap();
        let ino = fs::metadata(d.path().join("item")).unwrap().ino();
        let files = put(d.path(), OsStr::new("item"), ino, &home).unwrap();
        let plan = plan_empty(&files, &home).unwrap();
        fs::rename(files.join("item"), files.join("saved")).unwrap();
        fs::write(files.join("item"), b"replacement").unwrap();
        assert!(empty(&plan, &home, || false).is_err());
        assert_eq!(fs::read(files.join("item")).unwrap(), b"replacement");
    }
}

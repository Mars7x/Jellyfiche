//! File operations that never overwrite in place. Copies appear only when
//! complete; replaced items go to Trash; a move between drives removes only
//! originals that are unchanged since they were copied.
use crate::progress::Doing;
use rustix::fs::{self, AtFlags, CWD, Mode, OFlags};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::Path,
};
fn leaf(name: &OsStr) -> io::Result<()> {
    if crate::names::single_name(name) {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidInput.into())
    }
}
/// The most items chosen for one job.
pub const MOST_CHOSEN: usize = 1 << 14;
/// Whether a job can take this many items, and why not.
pub fn chosen(items: usize) -> io::Result<()> {
    match items {
        0 => Err(io::Error::other("Nothing’s chosen")),
        1..=MOST_CHOSEN => Ok(()),
        _ => Err(io::Error::other(
            "That’s more than 16,384 items. Take them in parts, or the folder they’re in.",
        )),
    }
}
fn directory(path: &Path) -> io::Result<File> {
    Ok(File::from(fs::open(
        path,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}
fn synced(parent: &File) -> io::Result<()> {
    crate::settle::folder(parent)
        .map_err(|e| io::Error::other(format!("Item published; directory sync failed: {e}")))
}
pub fn mkdir(parent: &Path, name: &OsStr) -> io::Result<()> {
    leaf(name)?;
    let dir = directory(parent)?;
    fs::mkdirat(&dir, name, Mode::from_raw_mode(0o700))?;
    crate::undo::created(&dir, name);
    synced(&dir)
}
/// Create an empty regular file without replacing an existing file or following a link.
pub fn empty_file(parent: &Path, name: &OsStr) -> io::Result<()> {
    leaf(name)?;
    let dir = directory(parent)?;
    let file = File::from(fs::openat(
        &dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    )?);
    crate::undo::created(&dir, name);
    file.sync_all()?;
    synced(&dir)
}
/// No-replace rename within an opened directory. Linux has no atomic
/// rename-if-source-inode-matches operation; the check narrows the race.
pub fn rename(parent: &Path, old: &OsStr, inode: u64, new: &OsStr) -> io::Result<()> {
    leaf(old)?;
    leaf(new)?;
    let dir = directory(parent)?;
    let source = fs::statat(&dir, old, AtFlags::SYMLINK_NOFOLLOW)?;
    if !crate::catalog::listed_inode_matches(&parent.join(old), inode, source.st_ino) {
        return Err(io::Error::other("Source changed before rename"));
    }
    crate::linux::rename_noreplace(&dir, old, &dir, new)?;
    crate::undo::moved(&dir, old, &dir, new);
    synced(&dir)
}
/// What happens when the destination already holds an item with the name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conflict {
    /// Stop with an error and replace nothing: no clash was expected.
    #[default]
    Fail,
    Skip,
    /// Give the incoming item a free numbered name.
    KeepBoth,
    /// Move the existing item to Trash first, so Undo can bring it back.
    Replace,
}
const MAX_ENTRIES: usize = 500_000;
#[cfg(test)]
thread_local! {
    /// Tests send replaced items to a temporary Trash, never the user's.
    static TEST_TRASH: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
    /// Tests take the between-drives path on a single filesystem.
    static TEST_CROSS_DEVICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
fn trash_home() -> io::Result<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(home) = TEST_TRASH.with(|t| t.borrow().clone()) {
        return Ok(home);
    }
    crate::trash::home()
}
/// Whether `a` and `b` are on one filesystem, so a move can rename.
fn same_device(a: &File, b: &File) -> io::Result<bool> {
    #[cfg(test)]
    if TEST_CROSS_DEVICE.with(|c| c.get()) {
        return Ok(false);
    }
    Ok(fs::fstat(a)?.st_dev == fs::fstat(b)?.st_dev)
}
const MAX_DEPTH: usize = 128;
fn other(message: String) -> io::Error {
    io::Error::other(message)
}
fn ident(st: &fs::Stat) -> (u64, u64) {
    (st.st_dev, st.st_ino)
}
fn is_dir(st: &fs::Stat) -> bool {
    fs::FileType::from_raw_mode(st.st_mode) == fs::FileType::Directory
}
fn open_dir(parent: &File, name: &OsStr) -> io::Result<File> {
    Ok(File::from(fs::openat(
        parent,
        name,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?))
}
fn children(dir: &File) -> io::Result<Vec<std::ffi::OsString>> {
    use std::os::unix::ffi::OsStrExt;
    let mut names = Vec::new();
    for entry in fs::Dir::read_from(dir)? {
        let name = entry?.file_name().to_bytes().to_vec();
        if name != b"." && name != b".." {
            names.push(OsStr::from_bytes(&name).to_os_string());
        }
    }
    Ok(names)
}
/// True when `dir` is `item` or lies inside it, so copying `item` into
/// `dir` would never finish.
fn inside(dir: &File, item: (u64, u64)) -> io::Result<bool> {
    let mut current = dir.try_clone()?;
    for _ in 0..4096 {
        let st = fs::fstat(&current)?;
        if ident(&st) == item {
            return Ok(true);
        }
        let parent = File::from(fs::openat(
            &current,
            "..",
            OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        if ident(&fs::fstat(&parent)?) == ident(&st) {
            return Ok(false);
        }
        current = parent;
    }
    Err(io::Error::other("Folder nesting is too deep"))
}
/// A free name beside `name`: "Photo (copy).jpg" when duplicating in place,
/// otherwise "Photo (2).jpg". Folders number their whole name.
pub(crate) fn free_name(
    dest: &File,
    name: &OsStr,
    folder: bool,
    duplicate: bool,
) -> io::Result<std::ffi::OsString> {
    let (stem, ext) = if folder {
        (name, None)
    } else {
        (
            crate::file_types::stem(name),
            crate::file_types::extension(name),
        )
    };
    for number in 1..10000 {
        let mut candidate = stem.to_os_string();
        candidate.push(match (duplicate, number) {
            (true, 1) => " (copy)".to_owned(),
            (true, n) => format!(" (copy {n})"),
            (false, n) => format!(" ({})", n + 1),
        });
        if let Some(ext) = ext {
            candidate.push(".");
            candidate.push(ext);
        }
        match fs::statat(dest, &candidate, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => continue,
            Err(rustix::io::Errno::NOENT) => return Ok(candidate),
            Err(e) => return Err(e.into()),
        }
    }
    Err(io::Error::other("No available filename"))
}
/// A hidden name in `dest` that nothing else uses, for building an item
/// before it appears under its real name.
fn staging_name(dest: &File) -> io::Result<std::ffi::OsString> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    // Noted, so if Jellyfiche stops partway the next start clears it away.
    if let Ok(path) = std::fs::read_link(crate::linux::fd_path(dest)) {
        crate::leftovers::note(&path);
    }
    for _ in 0..1000 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(".jellyfiche-{}-{n}.part", crate::leftovers::id());
        match fs::statat(dest, name.as_str(), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => continue,
            Err(rustix::io::Errno::NOENT) => return Ok(name.into()),
            Err(e) => return Err(e.into()),
        }
    }
    Err(io::Error::other("No available staging name"))
}
/// A new file being written in a folder before it appears under its name:
/// unnamed (`O_TMPFILE`) where the filesystem allows, so nothing is ever
/// seen half written, and otherwise under a hidden staging name.
///
/// Workaround: ntfs-3g (Windows drives) and FUSE filesystems generally
/// refuse `O_TMPFILE` (`EOPNOTSUPP`). The hidden name is noted as a
/// leftover, so one left by a crash is cleared on the next start.
pub(crate) struct Staged {
    pub file: File,
    dir: File,
    /// The hidden name it's under until it's published, if it has one.
    name: Option<std::ffi::OsString>,
}

impl Staged {
    pub(crate) fn new(dir: &File) -> io::Result<Self> {
        let (fd, name) = match fs::openat(
            dir,
            ".",
            OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(fd) => (fd, None),
            Err(rustix::io::Errno::OPNOTSUPP | rustix::io::Errno::ISDIR) => {
                let name = staging_name(dir)?;
                let fd = fs::openat(
                    dir,
                    name.as_os_str(),
                    OFlags::RDWR
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    Mode::from_raw_mode(0o600),
                )?;
                (fd, Some(name))
            }
            Err(error) => return Err(error.into()),
        };
        Ok(Staged {
            file: File::from(fd),
            dir: dir.try_clone()?,
            name,
        })
    }

    /// Gives it `name` in its folder, never over something there
    /// (`EEXIST`). Unpublished, it's removed when dropped.
    pub(crate) fn publish(&mut self, name: &OsStr) -> rustix::io::Result<()> {
        match &self.name {
            None => fs::linkat(
                CWD,
                crate::linux::fd_path(&self.file),
                &self.dir,
                name,
                AtFlags::SYMLINK_FOLLOW,
            ),
            Some(staged) => {
                crate::linux::rename_noreplace(&self.dir, staged.as_os_str(), &self.dir, name)?;
                self.name = None;
                Ok(())
            }
        }
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(name) = &self.name {
            let _ = fs::unlinkat(&self.dir, name.as_os_str(), AtFlags::empty());
        }
    }
}
/// A source item that was copied, identified so a move between drives
/// removes only what was copied, unchanged.
struct Copied {
    parents: Vec<std::ffi::OsString>,
    name: std::ffi::OsString,
    inode: u64,
    content: Option<(u64, i64, u64)>,
}
/// Why a transfer stopped.
struct Halt {
    error: io::Error,
    /// Nothing is left to ask: it was answered, or can't be tried again.
    settled: bool,
}
impl Halt {
    fn settled(error: io::Error) -> Self {
        Self {
            error,
            settled: true,
        }
    }
}
impl<E: Into<io::Error>> From<E> for Halt {
    fn from(error: E) -> Self {
        Self {
            error: error.into(),
            settled: false,
        }
    }
}
/// Whether `error` is of the whole job, not of one item: every other would
/// fail the same way.
fn ends_the_job(error: &io::Error) -> bool {
    use rustix::io::Errno;
    error.kind() == io::ErrorKind::Interrupted
        || crate::settle::failed()
        || Errno::from_io_error(error).is_some_and(|e| {
            matches!(
                e,
                Errno::NOSPC
                    | Errno::DQUOT
                    | Errno::ROFS
                    | Errno::NODEV
                    | Errno::NXIO
                    | Errno::NOTCONN
                    | Errno::HOSTDOWN
            )
        })
}
/// Why an item can't be copied, for the person: the same words for the same
/// cause, whichever item it is.
fn reason(error: &io::Error) -> String {
    use rustix::io::Errno;
    match Errno::from_io_error(error) {
        Some(Errno::ACCESS | Errno::PERM) => "You don't have permission".into(),
        Some(Errno::NOENT) => "It isn't there any more".into(),
        Some(Errno::IO) => "The drive couldn't read or write it".into(),
        Some(Errno::FBIG) => "It's too large for this drive".into(),
        Some(Errno::EXIST) => "Another item here has its name on this drive".into(),
        Some(Errno::NAMETOOLONG | Errno::INVAL) => "Its name can't be used here".into(),
        _ => error.to_string(),
    }
}
struct Copier<'a, C: Fn() -> bool> {
    cancelled: &'a C,
    entries: usize,
    copied: Vec<Copied>,
    /// The folder the item is in, and what it becomes, for what's left out.
    from: std::path::PathBuf,
    becomes: std::path::PathBuf,
    moving: bool,
    /// What was left out, each by its folders and name under `from`.
    left: Vec<(Vec<std::ffi::OsString>, crate::progress::Skipped)>,
    /// A failure further in was already asked about.
    settled: bool,
    /// From a phone or share (GVfs), which numbers its files afresh.
    renumbered: bool,
}
impl<C: Fn() -> bool> Copier<'_, C> {
    /// [`Copier::entry`] for something in a folder being copied: if it fails,
    /// it can be left out, and the rest of the folder still goes.
    fn child(
        &mut self,
        src: &File,
        name: &OsStr,
        dest: &File,
        parents: &mut Vec<std::ffi::OsString>,
    ) -> io::Result<()> {
        use crate::progress::{Answer, Skipped};
        let (depth, copied, left) = (parents.len(), self.copied.len(), self.left.len());
        // On a drive that sees no difference between "a" and "A", its name may
        // be taken by another item, copied already: that one isn't its to remove.
        let free = fs::statat(dest, name, AtFlags::SYMLINK_NOFOLLOW).is_err();
        loop {
            let Err(error) = self.entry(src, name, dest, name, parents) else {
                return Ok(());
            };
            if self.settled || ends_the_job(&error) {
                self.settled = true;
                return Err(error);
            }
            // What it had made so far goes, so it can start afresh.
            parents.truncate(depth);
            self.copied.truncate(copied);
            self.left.truncate(left);
            let mut place = parents.clone();
            place.push(name.to_os_string());
            let source = self.from.join(place.iter().collect::<std::path::PathBuf>());
            let reason = reason(&error);
            let answer = crate::progress::ask(source.clone(), &reason, self.moving, self.cancelled);
            if free
                && matches!(answer, Some(Answer::Skip { .. } | Answer::Retry))
                && fs::statat(dest, name, AtFlags::SYMLINK_NOFOLLOW).is_ok()
            {
                discard_staged(dest, name)?;
            }
            match answer {
                Some(Answer::Retry) => (),
                Some(Answer::Skip { .. }) => {
                    // The bar passes over it.
                    crate::progress::copied(tree_bytes(src, name, &mut 0));
                    let into = self
                        .becomes
                        .join(parents.iter().skip(1).collect::<std::path::PathBuf>());
                    self.left.push((
                        place,
                        Skipped {
                            source,
                            into,
                            doing: Doing::of(self.moving),
                            reason,
                        },
                    ));
                    return Ok(());
                }
                Some(Answer::Stop) => {
                    self.settled = true;
                    return Err(io::ErrorKind::Interrupted.into());
                }
                None => {
                    self.settled = true;
                    return Err(error);
                }
            }
        }
    }
    /// Copies `name` from `src` to `target` in `dest`. Links are copied as
    /// links and never followed; devices, sockets and pipes are refused.
    fn entry(
        &mut self,
        src: &File,
        name: &OsStr,
        dest: &File,
        target: &OsStr,
        parents: &mut Vec<std::ffi::OsString>,
    ) -> io::Result<()> {
        if (self.cancelled)() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.entries += 1;
        if self.entries > MAX_ENTRIES || parents.len() > MAX_DEPTH {
            return Err(io::Error::other("Too many items to copy"));
        }
        let st = fs::statat(src, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let mut record = Copied {
            parents: parents.clone(),
            name: name.to_os_string(),
            inode: st.st_ino,
            content: None,
        };
        match fs::FileType::from_raw_mode(st.st_mode) {
            fs::FileType::RegularFile => {
                self.file(src, name, &st, dest, target)?;
                record.content = Some((st.st_size as u64, st.st_mtime, st.st_mtime_nsec));
                self.copied.push(record);
            }
            fs::FileType::Symlink => {
                let link = fs::readlinkat(src, name, Vec::new())?;
                fs::symlinkat(link.as_c_str(), dest, target)?;
                record.content = Some((st.st_size as u64, st.st_mtime, st.st_mtime_nsec));
                self.copied.push(record);
            }
            fs::FileType::Directory => {
                let from = open_dir(src, name)?;
                if !self.renumbered && fs::fstat(&from)?.st_ino != st.st_ino {
                    return Err(io::Error::other("Folder changed during copy"));
                }
                fs::mkdirat(dest, target, Mode::from_raw_mode(0o700))?;
                let to = open_dir(dest, target)?;
                self.copied.push(record);
                parents.push(name.to_os_string());
                for child in children(&from)? {
                    self.child(&from, &child, &to, parents)?;
                }
                parents.pop();
                // Some filesystems (FAT on USB sticks) keep no times; best effort.
                if let Ok(modified) = from.metadata().and_then(|m| m.modified()) {
                    let _ = to.set_times(std::fs::FileTimes::new().set_modified(modified));
                }
                if self.moving {
                    let mode = (st.st_mode & 0o777) | 0o700;
                    keep_permissions(&from, &to, mode);
                }
                crate::settle::folder(&to)?;
            }
            _ => {
                return Err(io::Error::other("A special file, which can't be copied"));
            }
        }
        Ok(())
    }
    fn file(
        &mut self,
        src: &File,
        name: &OsStr,
        st: &fs::Stat,
        dest: &File,
        target: &OsStr,
    ) -> io::Result<()> {
        let mut source = File::from(fs::openat(
            src,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?);
        let before = source.metadata()?;
        if !self.renumbered && before.ino() != st.st_ino {
            return Err(io::Error::other("Copy source changed"));
        }
        let mut out = File::from(fs::openat(
            dest,
            target,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )?);
        let mut buf = vec![0; 1 << 20];
        let mut count = 0;
        loop {
            if (self.cancelled)() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let n = source.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            if count > before.len() {
                return Err(io::Error::other("Source grew during copy"));
            }
            out.write_all(&buf[..n])?;
            crate::progress::copied(n as u64);
        }
        let after = source.metadata()?;
        if count != before.len()
            || (before.ctime(), before.ctime_nsec()) != (after.ctime(), after.ctime_nsec())
        {
            return Err(io::Error::other("Source changed during copy"));
        }
        // A copy is its owner's only, and keeps their execute bit. What's moved
        // stays as it was, as it does within a drive. FAT ignores modes.
        match self.moving {
            true => keep_permissions(&source, &out, before.mode() & 0o777),
            false => {
                let mode = (before.mode() & 0o700) | 0o600;
                let _ = out.set_permissions(std::fs::Permissions::from_mode(mode));
            }
        }
        let _ = out.set_times(std::fs::FileTimes::new().set_modified(before.modified()?));
        crate::settle::file(&out, count)
    }
}
/// Gives `to` the permissions `mode` that `from` has, for the same group. Where
/// it can't have that group, or `from` has a list of who may open it, which
/// isn't copied, the group gets none: it might be others than before.
fn keep_permissions(from: &File, to: &File, mode: u32) {
    let group = |file: &File| file.metadata().map(|about| about.gid());
    let same = match (group(from), group(to)) {
        (Ok(from), Ok(there)) if from == there => true,
        (Ok(from), Ok(_)) => fs::fchown(to, None, Some(rustix::fs::Gid::from_raw(from))).is_ok(),
        _ => false,
    };
    let listed = fs::fgetxattr(from, "system.posix_acl_access", &mut [0u8; 0][..]).is_ok();
    let mode = match same && !listed {
        true => mode,
        false => mode & 0o707,
    };
    let _ = to.set_permissions(std::fs::Permissions::from_mode(mode));
}
/// Removes a staging tree this process built. It is under a hidden name only
/// Jellyfiche uses, so everything in it is ours.
fn discard(dest: &File, staged: &OsStr) {
    let _ = discard_staged(dest, staged);
}
/// Removes staging tree `staged` in `dest`, Jellyfiche's own under its hidden
/// name: what a cancelled copy built, or one a stopped run left.
pub(crate) fn discard_staged(dest: &File, staged: &OsStr) -> io::Result<()> {
    fn remove(dir: &File, name: &OsStr, depth: usize) -> io::Result<()> {
        let st = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if is_dir(&st) && depth < MAX_DEPTH + 2 {
            let inner = open_dir(dir, name)?;
            for child in children(&inner)? {
                remove(&inner, &child, depth + 1)?;
            }
            fs::unlinkat(dir, name, AtFlags::REMOVEDIR)?;
        } else {
            fs::unlinkat(dir, name, AtFlags::empty())?;
        }
        Ok(())
    }
    remove(dest, staged, 0)
}
/// After a copy between drives, removes the original items, deepest first,
/// but only those still exactly as copied. Folders are removed only once
/// empty, so anything added meanwhile keeps its folder.
fn remove_copied(src: &File, copied: &[Copied]) -> io::Result<()> {
    let renumbered = crate::watch::gvfs(&std::fs::read_link(crate::linux::fd_path(src))?);
    for item in copied.iter().rev() {
        let mut dir = src.try_clone()?;
        for parent in &item.parents {
            dir = open_dir(&dir, parent)?;
        }
        let st = fs::statat(&dir, &item.name, AtFlags::SYMLINK_NOFOLLOW)?;
        let unchanged = (renumbered || st.st_ino == item.inode)
            && item
                .content
                .is_none_or(|c| c == (st.st_size as u64, st.st_mtime, st.st_mtime_nsec));
        if !unchanged {
            return Err(other(format!(
                "{} changed while it was being moved",
                crate::names::label(&item.name)
            )));
        }
        let flags = if item.content.is_none() {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        };
        fs::unlinkat(&dir, &item.name, flags)?;
    }
    crate::settle::folder(src)
}
/// Copies or moves `name` from `src` into `dest` as `target`. A copy is
/// built under a hidden name and appears only once complete; cancelling or
/// failing leaves nothing behind. A move within one filesystem renames; a
/// move between drives copies, then removes the original.
#[allow(clippy::too_many_arguments)]
fn transfer(
    src: &File,
    name: &OsStr,
    inode: Option<u64>,
    dest: &File,
    target: &OsStr,
    moving: bool,
    conflict: Conflict,
    cancelled: &impl Fn() -> bool,
) -> Result<(), Halt> {
    leaf(name)?;
    leaf(target)?;
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let st = fs::statat(src, name, AtFlags::SYMLINK_NOFOLLOW)?;
    let from = std::fs::read_link(crate::linux::fd_path(src))?;
    let listed = |i| crate::catalog::listed_inode_matches(&from.join(name), i, st.st_ino);
    if inode.is_some_and(|i| !listed(i)) {
        return Err(io::Error::other("Source changed").into());
    }
    let folder = is_dir(&st);
    if folder && inside(dest, ident(&st))? {
        return Err(io::Error::other("A folder can't be put inside itself").into());
    }
    let mut target = target.to_os_string();
    let mut replace = None;
    match fs::statat(dest, &target, AtFlags::SYMLINK_NOFOLLOW) {
        Err(rustix::io::Errno::NOENT) => (),
        Err(e) => return Err(e.into()),
        // The item itself: a move is already done, a copy is a duplicate.
        Ok(existing) if ident(&existing) == ident(&st) => {
            if moving {
                return Ok(());
            }
            target = free_name(dest, &target, folder, true)?;
        }
        Ok(existing) => match conflict {
            Conflict::Fail => {
                return Err(Halt::settled(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} already exists", crate::names::label(&target)),
                )));
            }
            Conflict::Skip => return Ok(()),
            Conflict::KeepBoth => target = free_name(dest, &target, folder, false)?,
            Conflict::Replace => {
                if is_dir(&existing) && inside(src, ident(&existing))? {
                    return Err(io::Error::other(
                        "An item can't replace the folder that contains it",
                    )
                    .into());
                }
                replace = Some(existing.st_ino);
            }
        },
    }
    let trash_existing = |existing: u64| -> io::Result<()> {
        let dest_path = std::fs::read_link(crate::linux::fd_path(dest))?;
        crate::trash::put(&dest_path, &target, existing, &trash_home()?).map(|_| ())
    };
    // What was replaced comes back if nothing took its place after all.
    let recorded = crate::undo::recorded();
    if moving && same_device(src, dest)? {
        // Across drives the copy goes first; replacing waits until it is done.
        if let Some(existing) = replace.take() {
            trash_existing(existing)?;
        }
        {
            match crate::linux::rename_noreplace(src, name, dest, target.as_os_str()) {
                Ok(()) => {
                    crate::undo::moved(src, name, dest, &target);
                    synced(dest).map_err(Halt::settled)?;
                    return synced(src).map_err(Halt::settled);
                }
                Err(rustix::io::Errno::XDEV) => (),
                Err(e) => {
                    crate::undo::take_back(recorded)?;
                    return Err(e.into());
                }
            }
        }
    }
    let staged = staging_name(dest)?;
    let mut copier = Copier {
        cancelled,
        entries: 0,
        copied: Vec::new(),
        renumbered: crate::watch::gvfs(&from),
        from,
        becomes: std::fs::read_link(crate::linux::fd_path(dest))?.join(&target),
        moving,
        left: Vec::new(),
        settled: false,
    };
    let built = copier
        .entry(src, name, dest, &staged, &mut Vec::new())
        .and_then(|()| crate::settle::before_naming(dest))
        .and_then(|()| match replace {
            Some(existing) => trash_existing(existing),
            None => Ok(()),
        })
        .and_then(|()| {
            Ok(crate::linux::rename_noreplace(
                dest,
                staged.as_os_str(),
                dest,
                target.as_os_str(),
            )?)
        });
    if let Err(e) = built {
        discard(dest, &staged);
        crate::undo::take_back(recorded)?;
        return Err(Halt {
            error: e,
            settled: copier.settled,
        });
    }
    if !moving {
        crate::undo::created(dest, &target);
    }
    let Copier { copied, left, .. } = copier;
    // A folder that something was left out of stays, holding it.
    let gone: Vec<_> = copied
        .into_iter()
        .filter(|item| {
            let folder: Vec<_> = item.parents.iter().chain([&item.name]).collect();
            item.content.is_some()
                || !left.iter().any(|(place, _)| {
                    folder.iter().zip(place).filter(|(a, b)| **a == *b).count() == folder.len()
                })
        })
        .collect();
    crate::progress::skipped(left.into_iter().map(|(_, skipped)| skipped));
    synced(dest).map_err(Halt::settled)?;
    if moving {
        // Not before the copy's sure to be there.
        crate::settle::settle().map_err(Halt::settled)?;
        remove_copied(src, &gone)
            .map_err(|e| Halt::settled(other(format!("Copied, but the original was kept: {e}"))))?;
        crate::undo::carried(src, name, dest, &target);
    }
    Ok(())
}
/// Moves `name` back from `src` to where it was before a move between drives:
/// into `dest` as `target`, with a number if something there has that name.
pub(crate) fn carry_back(src: &File, name: &OsStr, dest: &File, target: &OsStr) -> io::Result<()> {
    let conflict = Conflict::KeepBoth;
    transfer(src, name, None, dest, target, true, conflict, &|| false).map_err(|halt| halt.error)
}
/// Bytes in the regular files at or under `name`, links not followed, for
/// progress. Unreadable parts count as nothing; counting stops at `MAX_ENTRIES`.
pub(crate) fn tree_bytes(dir: &File, name: &OsStr, seen: &mut usize) -> u64 {
    *seen += 1;
    if *seen > MAX_ENTRIES {
        return 0;
    }
    let Ok(st) = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
        return 0;
    };
    match fs::FileType::from_raw_mode(st.st_mode) {
        fs::FileType::RegularFile => st.st_size as u64,
        fs::FileType::Directory => open_dir(dir, name)
            .and_then(|inner| {
                Ok(children(&inner)?
                    .iter()
                    .map(|child| tree_bytes(&inner, child, seen))
                    .sum())
            })
            .unwrap_or(0),
        _ => 0,
    }
}
/// Announces the items a transfer brings into `dest`, with what each has to
/// copy: nothing for a move within one drive, which only renames. Each is
/// named as it will arrive; one that won't arrive (skipped) has no name.
fn plan(
    dest: &File,
    moving: bool,
    conflict: Conflict,
    sources: &[Option<(File, std::ffi::OsString)>],
) {
    let Ok(dir) = std::fs::read_link(crate::linux::fd_path(dest)) else {
        return;
    };
    let mut seen = 0;
    let items = sources
        .iter()
        .map(|source| {
            let (directory, total, name) = match source {
                Some((src, name)) => {
                    let st = fs::statat(src, name.as_os_str(), AtFlags::SYMLINK_NOFOLLOW).ok();
                    let renames = moving && same_device(src, dest).unwrap_or(false);
                    let folder = st.as_ref().is_some_and(is_dir);
                    let arrives =
                        match fs::statat(dest, name.as_os_str(), AtFlags::SYMLINK_NOFOLLOW) {
                            Err(_) => Some(name.clone()),
                            Ok(existing) if st.as_ref().map(ident) == Some(ident(&existing)) => {
                                (!moving)
                                    .then(|| free_name(dest, name, folder, true).ok())
                                    .flatten()
                            }
                            Ok(_) => match conflict {
                                Conflict::Replace => Some(name.clone()),
                                Conflict::KeepBoth => free_name(dest, name, folder, false).ok(),
                                Conflict::Fail | Conflict::Skip => None,
                            },
                        };
                    (
                        st.as_ref().is_some_and(is_dir),
                        if renames {
                            0
                        } else {
                            tree_bytes(src, name, &mut seen)
                        },
                        arrives.unwrap_or_default(),
                    )
                }
                None => (false, 0, std::ffi::OsString::new()),
            };
            crate::progress::Item {
                dir: dir.clone(),
                name,
                directory,
                total,
                done: 0,
                finished: false,
                zip: None,
            }
        })
        .collect();
    crate::progress::plan(items);
}
/// The opened parent folder and name of an absolute source path.
fn source(path: &Path) -> io::Result<(File, std::ffi::OsString)> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let parent = directory(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    Ok((parent, name.to_os_string()))
}
/// Runs the transfer of item `index` of `count`, `path`, into the folder
/// `into`, counting its bytes, and marks it done. If it fails and there are
/// others, it can be left out.
fn tracked(
    (index, count): (usize, usize),
    path: &Path,
    into: &Path,
    moving: bool,
    cancelled: &impl Fn() -> bool,
    f: impl Fn() -> Result<(), Halt>,
) -> io::Result<()> {
    use crate::progress::{Answer, Skipped, ask, finish, item, left_out, skipped};
    loop {
        let Err(halt) = item(index, &f) else {
            finish(index);
            return Ok(());
        };
        if halt.settled || count < 2 || ends_the_job(&halt.error) {
            return Err(halt.error);
        }
        let reason = reason(&halt.error);
        match ask(path.to_owned(), &reason, moving, cancelled) {
            Some(Answer::Retry) => (),
            Some(Answer::Skip { .. }) => {
                left_out(index);
                skipped([Skipped {
                    source: path.to_owned(),
                    into: into.to_owned(),
                    doing: Doing::of(moving),
                    reason,
                }]);
                return Ok(());
            }
            Some(Answer::Stop) => return Err(io::ErrorKind::Interrupted.into()),
            None => return Err(halt.error),
        }
    }
}
/// How a batch ended early: `done` of `total` were `verb`, and `path` failed.
/// Cancelled, it says only that.
fn unfinished(done: usize, total: usize, verb: &str, path: &OsStr, error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::Interrupted {
        return error;
    }
    let name = crate::names::label(path);
    other(format!("{done} of {total} {verb} — {name} — {error}"))
}
/// Tries what a copy or move left out once more, each into the folder it was
/// going to. Nothing there is replaced: one whose name has been taken since
/// gets a number.
pub fn retry(items: &[crate::progress::Skipped], cancelled: impl Fn() -> bool) -> io::Result<()> {
    let planned = items
        .iter()
        .map(|item| {
            let name = item.source.file_name().unwrap_or_default().to_os_string();
            let total = source(&item.source)
                .map(|(dir, name)| tree_bytes(&dir, &name, &mut 0))
                .unwrap_or(0);
            crate::progress::Item {
                dir: item.into.clone(),
                name,
                directory: item.source.is_dir(),
                total,
                done: 0,
                finished: false,
                zip: None,
            }
        })
        .collect();
    crate::progress::plan(planned);
    for (done, item) in items.iter().enumerate() {
        let place = (done, items.len());
        tracked(
            place,
            &item.source,
            &item.into,
            item.doing == Doing::Moving,
            &cancelled,
            || {
                let (from, name) = source(&item.source)?;
                let dest = directory(&item.into)?;
                let (moving, conflict) = (item.doing == Doing::Moving, Conflict::KeepBoth);
                transfer(
                    &from, &name, None, &dest, &name, moving, conflict, &cancelled,
                )
            },
        )
        .map_err(|e| unfinished(done, items.len(), "completed", item.source.as_os_str(), e))?;
    }
    Ok(())
}
/// Names among `sources` that already exist in `dest` as a different item:
/// the clashes to ask about before copying or moving.
pub fn conflicts(sources: &[std::path::PathBuf], dest: &Path) -> Vec<std::ffi::OsString> {
    let Ok(dest) = directory(dest) else {
        return Vec::new();
    };
    sources
        .iter()
        .filter_map(|source| {
            let name = source.file_name()?;
            let existing = fs::statat(&dest, name, AtFlags::SYMLINK_NOFOLLOW).ok()?;
            let st = fs::statat(CWD, source.as_path(), AtFlags::SYMLINK_NOFOLLOW).ok();
            (st.as_ref().map(ident) != Some(ident(&existing))).then(|| name.to_os_string())
        })
        .collect()
}
#[cfg(test)]
pub fn copy(
    src: &Path,
    parent: &Path,
    name: &OsStr,
    expected_inode: Option<u64>,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    leaf(name)?;
    let dir = directory(parent)?;
    let from = directory(src.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let source = src.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    transfer(
        &from,
        source,
        expected_inode,
        &dir,
        name,
        false,
        Conflict::Fail,
        &cancelled,
    )
    .map_err(|halt| halt.error)
}
pub fn drop_files(
    moving: bool,
    parent: &Path,
    target: &OsStr,
    target_inode: u64,
    sources: &[(std::ffi::OsString, u64)],
    conflict: Conflict,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    leaf(target)?;
    let base = directory(parent)?;
    let dest = open_dir(&base, target)?;
    if !crate::catalog::listed_inode_matches(
        &parent.join(target),
        target_inode,
        dest.metadata()?.ino(),
    ) {
        return Err(io::Error::other("Drop destination changed"));
    }
    let planned: Vec<_> = sources
        .iter()
        .map(|(name, _)| base.try_clone().ok().map(|b| (b, name.clone())))
        .collect();
    plan(&dest, moving, conflict, &planned);
    for (done, (name, inode)) in sources.iter().enumerate() {
        let (from, into) = (parent.join(name), parent.join(target));
        let place = (done, sources.len());
        tracked(place, &from, &into, moving, &cancelled, || {
            transfer(
                &base,
                name,
                Some(*inode),
                &dest,
                name,
                moving,
                conflict,
                &cancelled,
            )
        })
        .map_err(|e| unfinished(done, sources.len(), "completed", name, e))?;
    }
    Ok(())
}
/// Desktop drops are copies only. Never remove sources.
/// The opened destination remains pinned throughout a possibly partial batch.
pub fn import_files(
    paths: &[std::path::PathBuf],
    target: &Path,
    expected_inode: Option<u64>,
    conflict: Conflict,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    chosen(paths.len())?;
    let dest = File::from(fs::open(
        target,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if expected_inode.is_some_and(|ino| {
        dest.metadata()
            .map(|m| !crate::catalog::listed_inode_matches(target, ino, m.ino()))
            .unwrap_or(true)
    }) {
        return Err(io::Error::other("Drop destination changed"));
    }
    let planned: Vec<_> = paths.iter().map(|p| source(p).ok()).collect();
    plan(&dest, false, conflict, &planned);
    for (done, path) in paths.iter().enumerate() {
        let place = (done, paths.len());
        let result = tracked(place, path, target, false, &cancelled, || {
            if !path.is_absolute() {
                return Err(io::Error::other("Drop requires a local absolute path").into());
            }
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::other("Drop source has no filename"))?;
            let parent = directory(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            transfer(
                &parent, name, None, &dest, name, false, conflict, &cancelled,
            )
        });
        result.map_err(|e| unfinished(done, paths.len(), "copied", path.as_os_str(), e))?;
    }
    Ok(())
}
pub fn paste_files(
    items: &[(std::path::PathBuf, Option<u64>)],
    target: &Path,
    cut: bool,
    conflict: Conflict,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    chosen(items.len())?;
    let dest = directory(target)?;
    paste_into(items, target, &dest, cut, conflict, cancelled)
}

fn paste_into(
    items: &[(std::path::PathBuf, Option<u64>)],
    target: &Path,
    dest: &File,
    cut: bool,
    conflict: Conflict,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    let planned: Vec<_> = items.iter().map(|(p, _)| source(p).ok()).collect();
    plan(dest, cut, conflict, &planned);
    for (done, (path, expected)) in items.iter().enumerate() {
        let place = (done, items.len());
        let result = tracked(place, path, target, cut, &cancelled, || {
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::other("Source has no filename"))?;
            let parent = directory(
                path.parent()
                    .ok_or_else(|| io::Error::other("Source has no parent"))?,
            )?;
            transfer(
                &parent, name, *expected, dest, name, cut, conflict, &cancelled,
            )
        });
        result.map_err(|e| unfinished(done, items.len(), "completed", path.as_os_str(), e))?;
    }
    Ok(())
}
/// Publish clipboard bytes from an unnamed inode. Collisions select another
/// generated name; cancellation never leaves a visible partial file.
pub fn paste_data(
    parent: &Path,
    bytes: &[u8],
    stem: &str,
    extension: &str,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    if bytes.len() > 64 << 20
        || !matches!(stem, "Pasted text" | "Pasted image")
        || !matches!(
            extension,
            "txt" | "html" | "png" | "jpg" | "webp" | "gif" | "svg" | "bmp" | "tiff"
        )
    {
        return Err(io::Error::other("Unsupported clipboard payload"));
    }
    let dir = directory(parent)?;
    let mut stage = Staged::new(&dir)?;
    for chunk in bytes.chunks(256 << 10) {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        stage.file.write_all(chunk)?;
    }
    stage.file.sync_all()?;
    for i in 0..10000 {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let name = if i == 0 {
            format!("{stem}.{extension}")
        } else {
            // As `free_name` numbers a clash: the second is (2).
            format!("{stem} ({}).{extension}", i + 1)
        };
        match stage.publish(name.as_ref()) {
            Ok(()) => {
                crate::undo::created(&dir, name.as_ref());
                return synced(&dir);
            }
            Err(rustix::io::Errno::EXIST) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(io::Error::other("No available clipboard filename"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    use tempfile::tempdir;
    #[test]
    fn empty_file_is_private_and_never_replaces_existing_entries() {
        let d = tempfile::tempdir().unwrap();
        empty_file(d.path(), "note.txt".as_ref()).unwrap();
        assert_eq!(std::fs::read(d.path().join("note.txt")).unwrap(), b"");
        assert_eq!(
            std::fs::metadata(d.path().join("note.txt")).unwrap().mode() & 0o777,
            0o600
        );
        std::fs::write(d.path().join("note.txt"), b"keep").unwrap();
        assert!(empty_file(d.path(), "note.txt".as_ref()).is_err());
        assert!(empty_file(d.path(), "../outside".as_ref()).is_err());
        assert_eq!(std::fs::read(d.path().join("note.txt")).unwrap(), b"keep");
    }
    #[test]
    fn desktop_copy_preserves_sources_and_collisions_and_reports_partial_completion() {
        let root = tempdir().unwrap();
        let dest = root.path().join("dest");
        std::fs::create_dir(&dest).unwrap();
        let one = root.path().join("one");
        let two = root.path().join("two");
        std::fs::write(&one, b"one").unwrap();
        std::fs::write(&two, b"two").unwrap();
        std::fs::write(dest.join("two"), b"existing").unwrap();
        let err = import_files(
            &[one.clone(), two.clone()],
            &dest,
            None,
            Conflict::Fail,
            || false,
        )
        .unwrap_err();
        assert!(err.to_string().starts_with("1 of 2 copied"));
        assert_eq!(std::fs::read(dest.join("one")).unwrap(), b"one");
        assert_eq!(std::fs::read(dest.join("two")).unwrap(), b"existing");
        assert!(one.exists() && two.exists());
        let other = root.path().join("other");
        std::fs::create_dir(&other).unwrap();
        assert!(import_files(&[one], &other, None, Conflict::Fail, || true).is_err());
        assert_eq!(std::fs::read_dir(other).unwrap().count(), 0);
    }
    #[test]
    fn copy_preserves_destination_and_source() {
        let d = tempdir().unwrap();
        let a = d.path().join("a");
        fs::write(&a, b"new").unwrap();
        fs::write(d.path().join("b"), b"old").unwrap();
        assert_eq!(
            copy(&a, d.path(), "b".as_ref(), None, || false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(d.path().join("b")).unwrap(), b"old");
        assert_eq!(fs::read(a).unwrap(), b"new");
    }
    #[test]
    fn folder_drop_moves_once_and_preserves_occupied_target() {
        let d = tempdir().unwrap();
        let dest = d.path().join("dest");
        let source = d.path().join("folder");
        fs::create_dir(&dest).unwrap();
        fs::create_dir(&source).unwrap();
        fs::write(source.join("data"), b"original").unwrap();
        let id = source.metadata().unwrap().ino();
        let target = dest.metadata().unwrap().ino();
        let items = [("folder".into(), id)];
        fs::create_dir(dest.join("folder")).unwrap();
        assert!(
            drop_files(
                true,
                d.path(),
                "dest".as_ref(),
                target,
                &items,
                Conflict::Fail,
                || false
            )
            .is_err()
        );
        assert!(source.join("data").exists());
        fs::remove_dir(dest.join("folder")).unwrap();
        assert!(
            drop_files(
                true,
                d.path(),
                "dest".as_ref(),
                target + 1,
                &items,
                Conflict::Fail,
                || { false }
            )
            .is_err()
        );
        drop_files(
            true,
            d.path(),
            "dest".as_ref(),
            target,
            &items,
            Conflict::Fail,
            || false,
        )
        .unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(dest.join("folder/data")).unwrap(), b"original");
    }
    #[test]
    fn staging_commits_or_disappears() {
        let d = tempdir().unwrap();
        let a = d.path().join("a");
        let bytes = vec![0x52; 800_000];
        fs::write(&a, &bytes).unwrap();
        let calls = std::cell::Cell::new(0);
        assert!(
            copy(&a, d.path(), "cancel".as_ref(), None, || {
                calls.set(calls.get() + 1);
                calls.get() > 2
            })
            .is_err()
        );
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
        copy(&a, d.path(), "out".as_ref(), None, || false).unwrap();
        assert_eq!(fs::read(d.path().join("out")).unwrap(), bytes);
    }
    #[test]
    fn refuse_aliases_and_path_components() {
        let d = tempdir().unwrap();
        let a = d.path().join("a");
        fs::write(&a, b"original").unwrap();
        fs::hard_link(&a, d.path().join("alias")).unwrap();
        symlink(&a, d.path().join("link")).unwrap();
        for name in ["link", "../x", "/tmp/a", "foo/bar", ".", ".."] {
            assert!(copy(&a, d.path(), name.as_ref(), None, || false).is_err())
        }
        // Onto itself or a hard link of itself, a copy is a duplicate.
        copy(&a, d.path(), "alias".as_ref(), None, || false).unwrap();
        assert_eq!(
            fs::read(d.path().join("alias (copy)")).unwrap(),
            b"original"
        );
        // A link is copied as a link to the same target, never followed.
        copy(
            &d.path().join("link"),
            d.path(),
            "copied-link".as_ref(),
            None,
            || false,
        )
        .unwrap();
        assert_eq!(fs::read_link(d.path().join("copied-link")).unwrap(), a);
        assert_eq!(fs::read(a).unwrap(), b"original");
    }
    #[test]
    fn rename_rejects_replacement_and_collision() {
        let d = tempdir().unwrap();
        let a = d.path().join("a");
        fs::write(&a, b"original").unwrap();
        let ino = a.metadata().unwrap().ino();
        fs::write(d.path().join("taken"), b"keep").unwrap();
        assert!(rename(d.path(), "a".as_ref(), ino, "taken".as_ref()).is_err());
        assert_eq!(fs::read(d.path().join("taken")).unwrap(), b"keep");
        fs::rename(&a, d.path().join("moved")).unwrap();
        fs::write(&a, b"new").unwrap();
        assert!(rename(d.path(), "a".as_ref(), ino, "out".as_ref()).is_err());
        rename(d.path(), "moved".as_ref(), ino, "out".as_ref()).unwrap();
        assert_eq!(fs::read(a).unwrap(), b"new");
        assert_eq!(fs::read(d.path().join("out")).unwrap(), b"original");
    }
    #[test]
    fn mkdir_excludes_existing() {
        let d = tempdir().unwrap();
        mkdir(d.path(), "new".as_ref()).unwrap();
        assert!(mkdir(d.path(), "new".as_ref()).is_err());
        assert!(mkdir(d.path(), "../other".as_ref()).is_err())
    }
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;
    #[test]
    fn copied_file_can_be_pasted_beside_itself_without_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("backup.tar.gz");
        std::fs::write(&p, b"data").unwrap();
        paste_files(
            &[(p.clone(), None)],
            d.path(),
            false,
            Conflict::Fail,
            || false,
        )
        .unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"data");
        assert_eq!(
            std::fs::read(d.path().join("backup (copy).tar.gz")).unwrap(),
            b"data"
        );
    }
    #[test]
    fn collision_cancellation_and_bytes_are_preserved() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("Pasted text.txt"), b"keep").unwrap();
        paste_data(d.path(), b"hello\r\n", "Pasted text", "txt", || false).unwrap();
        assert_eq!(
            std::fs::read(d.path().join("Pasted text.txt")).unwrap(),
            b"keep"
        );
        assert_eq!(
            // Numbered as every other clash is: the second is (2).
            std::fs::read(d.path().join("Pasted text (2).txt")).unwrap(),
            b"hello\r\n"
        );
        assert!(paste_data(d.path(), b"cancel", "Pasted image", "png", || true).is_err());
        assert!(!d.path().join("Pasted image.png").exists());
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    use tempfile::tempdir;
    fn tree(root: &Path) {
        fs::create_dir_all(root.join("album/nested")).unwrap();
        fs::write(root.join("album/one.jpg"), b"one").unwrap();
        fs::write(root.join("album/nested/two.txt"), b"two").unwrap();
        symlink("one.jpg", root.join("album/alias")).unwrap();
    }
    fn hidden(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".jellyfiche-"))
            .collect()
    }
    fn with_trash<T>(home: &Path, f: impl FnOnce() -> T) -> T {
        TEST_TRASH.with(|t| *t.borrow_mut() = Some(home.to_owned()));
        let result = f();
        TEST_TRASH.with(|t| *t.borrow_mut() = None);
        result
    }
    #[test]
    fn folders_copy_with_contents_and_links_stay_links() {
        let d = tempdir().unwrap();
        tree(d.path());
        let dest = d.path().join("dest");
        fs::create_dir(&dest).unwrap();
        paste_files(
            &[(d.path().join("album"), None)],
            &dest,
            false,
            Conflict::Fail,
            || false,
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("album/one.jpg")).unwrap(), b"one");
        assert_eq!(fs::read(dest.join("album/nested/two.txt")).unwrap(), b"two");
        assert_eq!(
            fs::read_link(dest.join("album/alias")).unwrap(),
            Path::new("one.jpg")
        );
        assert!(
            d.path().join("album/one.jpg").exists(),
            "a copy keeps the original"
        );
        assert!(hidden(&dest).is_empty());
        // Pasting beside itself duplicates the whole folder.
        paste_files(
            &[(d.path().join("album"), None)],
            d.path(),
            false,
            Conflict::Fail,
            || false,
        )
        .unwrap();
        assert_eq!(
            fs::read(d.path().join("album (copy)/nested/two.txt")).unwrap(),
            b"two"
        );
    }
    #[test]
    fn cancelled_folder_copy_leaves_nothing() {
        let d = tempdir().unwrap();
        tree(d.path());
        let dest = d.path().join("dest");
        fs::create_dir(&dest).unwrap();
        let calls = std::cell::Cell::new(0);
        let cancelled = || {
            calls.set(calls.get() + 1);
            calls.get() > 4
        };
        assert!(
            paste_files(
                &[(d.path().join("album"), None)],
                &dest,
                false,
                Conflict::Fail,
                cancelled
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }
    #[test]
    fn folder_cannot_go_inside_itself() {
        let d = tempdir().unwrap();
        tree(d.path());
        let inner = d.path().join("album/nested");
        for cut in [false, true] {
            let err = paste_files(
                &[(d.path().join("album"), None)],
                &inner,
                cut,
                Conflict::Fail,
                || false,
            )
            .unwrap_err();
            assert!(err.to_string().contains("inside itself"), "{err}");
        }
        assert!(hidden(&inner).is_empty());
    }
    #[test]
    fn each_conflict_choice_keeps_or_trashes_the_existing_item() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        let dest = d.path().join("dest");
        fs::create_dir(&dest).unwrap();
        fs::write(d.path().join("note.txt"), b"new").unwrap();
        fs::write(dest.join("note.txt"), b"old").unwrap();
        let item = [(d.path().join("note.txt"), None)];
        assert_eq!(
            conflicts(&[d.path().join("note.txt")], &dest),
            vec![std::ffi::OsString::from("note.txt")]
        );
        assert!(paste_files(&item, &dest, false, Conflict::Fail, || false).is_err());
        paste_files(&item, &dest, false, Conflict::Skip, || false).unwrap();
        assert_eq!(fs::read(dest.join("note.txt")).unwrap(), b"old");
        paste_files(&item, &dest, false, Conflict::KeepBoth, || false).unwrap();
        assert_eq!(fs::read(dest.join("note (2).txt")).unwrap(), b"new");
        let (result, steps) = crate::undo::capture(|| {
            with_trash(&home, || {
                paste_files(&item, &dest, false, Conflict::Replace, || false)
            })
        });
        result.unwrap();
        assert_eq!(fs::read(dest.join("note.txt")).unwrap(), b"new");
        assert_eq!(fs::read(home.join("files/note.txt")).unwrap(), b"old");
        // Undo removes the replacement and brings the old item back.
        let history = crate::undo::History::default();
        crate::undo::remember(&history, steps);
        with_trash(&home, || crate::undo::run(&history)).unwrap();
        assert_eq!(fs::read(dest.join("note.txt")).unwrap(), b"old");
    }
    #[test]
    fn folder_replaced_by_folder_and_never_by_its_own_content() {
        let d = tempdir().unwrap();
        let home = d.path().join("data/Trash");
        tree(d.path());
        let dest = d.path().join("dest");
        fs::create_dir_all(dest.join("album")).unwrap();
        fs::write(dest.join("album/old.txt"), b"old").unwrap();
        with_trash(&home, || {
            paste_files(
                &[(d.path().join("album"), None)],
                &dest,
                false,
                Conflict::Replace,
                || false,
            )
        })
        .unwrap();
        assert!(dest.join("album/one.jpg").exists() && !dest.join("album/old.txt").exists());
        assert_eq!(fs::read(home.join("files/album/old.txt")).unwrap(), b"old");
        // Moving album/nested up beside a folder named "nested" would trash
        // its own parent if that parent were the clash; refuse instead.
        fs::create_dir_all(d.path().join("nested/nested")).unwrap();
        let err = with_trash(&home, || {
            paste_files(
                &[(d.path().join("nested/nested"), None)],
                d.path(),
                true,
                Conflict::Replace,
                || false,
            )
        })
        .unwrap_err();
        assert!(err.to_string().contains("contains it"), "{err}");
    }
    #[test]
    fn moving_between_drives_copies_then_removes_only_unchanged_originals() {
        let d = tempdir().unwrap();
        tree(d.path());
        let dest = d.path().join("usb");
        fs::create_dir(&dest).unwrap();
        TEST_CROSS_DEVICE.with(|c| c.set(true));
        let moved = paste_files(
            &[(d.path().join("album"), None)],
            &dest,
            true,
            Conflict::Fail,
            || false,
        );
        TEST_CROSS_DEVICE.with(|c| c.set(false));
        moved.unwrap();
        assert!(!d.path().join("album").exists());
        assert_eq!(fs::read(dest.join("album/nested/two.txt")).unwrap(), b"two");
        assert_eq!(
            fs::read_link(dest.join("album/alias")).unwrap(),
            Path::new("one.jpg")
        );
        // A file changed after it was copied keeps its original.
        tree(d.path());
        let staged = d.path().join("album");
        let src = directory(d.path()).unwrap();
        let to = directory(&dest).unwrap();
        let mut copier = Copier {
            cancelled: &|| false,
            entries: 0,
            copied: Vec::new(),
            from: d.path().into(),
            becomes: dest.join("album-2"),
            moving: true,
            left: Vec::new(),
            settled: false,
            renumbered: false,
        };
        copier
            .entry(
                &src,
                "album".as_ref(),
                &to,
                "album-2".as_ref(),
                &mut Vec::new(),
            )
            .unwrap();
        fs::write(staged.join("one.jpg"), b"edited after copying").unwrap();
        let err = remove_copied(&src, &copier.copied).unwrap_err();
        assert!(err.to_string().contains("changed"), "{err}");
        assert_eq!(
            fs::read(staged.join("one.jpg")).unwrap(),
            b"edited after copying"
        );
    }
    #[test]
    fn planned_names_match_where_items_arrive() {
        let d = tempdir().unwrap();
        let (src, dest) = (d.path().join("src"), d.path().join("dest"));
        fs::create_dir_all(&src).unwrap();
        fs::create_dir(&dest).unwrap();
        fs::write(src.join("a.txt"), b"new").unwrap();
        fs::write(dest.join("a.txt"), b"old").unwrap();
        let items = [src.join("a.txt")];
        for (conflict, name) in [
            (Conflict::KeepBoth, "a (2).txt"),
            (Conflict::Replace, "a.txt"),
            (Conflict::Skip, ""),
        ] {
            let shared = crate::progress::Shared::default();
            crate::progress::run(&shared, || {
                let planned = vec![source(&items[0]).ok()];
                plan(&directory(&dest).unwrap(), false, conflict, &planned)
            });
            assert_eq!(shared.lock().unwrap().items[0].name, name, "{conflict:?}");
        }
    }
    #[test]
    fn transfers_report_items_and_bytes() {
        let d = tempdir().unwrap();
        let (src, dest) = (d.path().join("src"), d.path().join("dest"));
        fs::create_dir_all(src.join("folder")).unwrap();
        fs::create_dir(&dest).unwrap();
        fs::write(src.join("big.bin"), vec![7; 3 << 20]).unwrap();
        fs::write(src.join("folder/a"), vec![1; 1000]).unwrap();
        let items = [(src.join("big.bin"), None), (src.join("folder"), None)];
        let shared = crate::progress::Shared::default();
        crate::progress::run(&shared, || {
            paste_files(&items, &dest, false, Conflict::Fail, || false).unwrap()
        });
        let state = shared.lock().unwrap();
        let summary: Vec<_> = state
            .items
            .iter()
            .map(|i| (i.name.clone(), i.directory, i.total, i.done, i.finished))
            .collect();
        assert_eq!(
            summary,
            [
                ("big.bin".into(), false, 3 << 20, 3 << 20, true),
                ("folder".into(), true, 1000, 1000, true),
            ]
        );
        assert!(state.items.iter().all(|i| i.dir == dest));
        assert_eq!(state.fraction(), Some(1.));
    }

    /// `f` with someone to answer each problem in turn, and what was asked
    /// and left out.
    fn answering(
        answers: &[crate::progress::Answer],
        between: impl Fn(usize) + Sync,
        f: impl FnOnce() -> io::Result<()>,
    ) -> (io::Result<()>, Vec<String>, Vec<crate::progress::Skipped>) {
        let shared = crate::progress::Shared::default();
        shared.lock().unwrap().asks = true;
        let over = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            let asked = scope.spawn(|| {
                let mut asked = Vec::new();
                while !over.load(std::sync::atomic::Ordering::Acquire) {
                    let question = shared.lock().unwrap().question.clone();
                    if let Some(question) = question {
                        let n = asked.len();
                        asked.push(question.path.file_name().unwrap().to_str().unwrap().into());
                        between(n);
                        shared.lock().unwrap().answer(answers[n]);
                        // Until it's taken: the next may be the same again.
                        let taken = || shared.lock().unwrap().answer.is_none();
                        while !taken() && !over.load(std::sync::atomic::Ordering::Acquire) {
                            std::thread::yield_now();
                        }
                    }
                    std::thread::yield_now();
                }
                asked
            });
            let result = crate::progress::run(&shared, f);
            over.store(true, std::sync::atomic::Ordering::Release);
            let asked = asked.join().unwrap();
            let skipped = shared.lock().unwrap().skipped.clone();
            (result, asked, skipped)
        })
    }
    /// A folder with two sockets in it, which can't be copied, and a file.
    fn troubled(root: &Path) -> std::path::PathBuf {
        let folder = root.join("from/photos");
        fs::create_dir_all(folder.join("inner")).unwrap();
        fs::write(folder.join("keep.txt"), b"keep").unwrap();
        fs::write(folder.join("inner/also.txt"), b"also").unwrap();
        for name in ["a.sock", "inner/b.sock"] {
            drop(std::os::unix::net::UnixListener::bind(folder.join(name)).unwrap());
        }
        fs::create_dir(root.join("to")).unwrap();
        folder
    }
    #[test]
    fn a_folder_is_copied_without_what_was_skipped() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let folder = troubled(t.path());
        let to = t.path().join("to");
        let items = [(folder.clone(), None)];
        let paste = || paste_files(&items, &to, false, Conflict::Fail, || false);
        // The tick: the second is the same trouble, so it isn't asked about.
        let (result, asked, skipped) = answering(&[Answer::Skip { alike: true }], |_| {}, paste);
        result.unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(skipped.len(), 2);
        assert!(to.join("photos/keep.txt").exists() && to.join("photos/inner/also.txt").exists());
        assert!(!to.join("photos/a.sock").exists());
        let inner = skipped
            .iter()
            .find(|s| s.source.ends_with("inner/b.sock"))
            .unwrap();
        assert_eq!(inner.into, to.join("photos/inner"));
        assert!(hidden(&to).is_empty());
        // Fixed since, they go where they were going.
        for item in &skipped {
            fs::remove_file(&item.source).unwrap();
            fs::write(&item.source, b"fixed").unwrap();
        }
        retry(&skipped, || false).unwrap();
        assert_eq!(fs::read(to.join("photos/inner/b.sock")).unwrap(), b"fixed");
        assert_eq!(fs::read(to.join("photos/a.sock")).unwrap(), b"fixed");
    }
    #[test]
    fn stopping_or_no_one_to_ask_leaves_nothing() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let items = [(troubled(t.path()), None)];
        let to = t.path().join("to");
        let paste = || paste_files(&items, &to, false, Conflict::Fail, || false);
        let (result, asked, _) = answering(&[Answer::Stop], |_| {}, paste);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(asked.len(), 1);
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        assert!(paste().is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
    }
    #[test]
    fn trying_again_copies_what_was_put_right() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let folder = troubled(t.path());
        fs::remove_file(folder.join("inner/b.sock")).unwrap();
        let (items, to) = ([(folder.clone(), None)], t.path().join("to"));
        let mend = |_| {
            fs::remove_file(folder.join("a.sock")).unwrap();
            fs::write(folder.join("a.sock"), b"mended").unwrap();
        };
        let (result, asked, skipped) = answering(&[Answer::Retry], mend, || {
            paste_files(&items, &to, false, Conflict::Fail, || false)
        });
        result.unwrap();
        assert_eq!((asked.len(), skipped.len()), (1, 0));
        assert_eq!(fs::read(to.join("photos/a.sock")).unwrap(), b"mended");
    }
    #[test]
    fn a_move_between_drives_keeps_what_was_skipped() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let folder = troubled(t.path());
        let (items, to) = ([(folder.clone(), None)], t.path().join("to"));
        TEST_CROSS_DEVICE.with(|c| c.set(true));
        let (result, _, skipped) = answering(
            &[Answer::Skip { alike: true }],
            |_| {},
            || paste_files(&items, &to, true, Conflict::Fail, || false),
        );
        TEST_CROSS_DEVICE.with(|c| c.set(false));
        result.unwrap();
        assert_eq!(skipped.len(), 2);
        // What went is gone, and what was left out is where it was.
        assert!(!folder.join("keep.txt").exists() && !folder.join("inner/also.txt").exists());
        assert!(folder.join("a.sock").exists() && folder.join("inner/b.sock").exists());
        assert_eq!(fs::read(to.join("photos/inner/also.txt")).unwrap(), b"also");
    }
    /// A drive that sees "README" as "Readme" has the first when the second
    /// comes, which then isn't the copy's to remove.
    #[test]
    fn what_a_name_clashes_with_is_kept() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let (from, to) = (t.path().join("from"), t.path().join("to"));
        for dir in [&from, &to] {
            fs::create_dir(dir).unwrap();
        }
        fs::write(from.join("README"), b"second").unwrap();
        fs::write(to.join("README"), b"first, as Readme").unwrap();
        for answers in [
            &[Answer::Skip { alike: false }][..],
            &[Answer::Retry, Answer::Skip { alike: false }],
        ] {
            let (src, dest) = (directory(&from).unwrap(), directory(&to).unwrap());
            let mut copier = Copier {
                cancelled: &|| false,
                entries: 0,
                copied: Vec::new(),
                from: from.clone(),
                becomes: to.clone(),
                moving: true,
                left: Vec::new(),
                settled: false,
                renumbered: false,
            };
            let (result, asked, _) = answering(
                answers,
                |_| {},
                || copier.child(&src, "README".as_ref(), &dest, &mut Vec::new()),
            );
            result.unwrap();
            assert_eq!(asked.len(), answers.len());
            assert_eq!(fs::read(to.join("README")).unwrap(), b"first, as Readme");
            assert_eq!((copier.copied.len(), copier.left.len()), (0, 1));
        }
    }
    #[test]
    fn a_move_between_drives_is_undone_and_done_again() {
        let t = tempdir().unwrap();
        let (from, to) = (t.path().join("from"), t.path().join("to"));
        for dir in [&from, &to] {
            fs::create_dir(dir).unwrap();
        }
        fs::create_dir(from.join("album")).unwrap();
        let file = from.join("album/one.jpg");
        fs::write(&file, b"one").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        // From before 1970, as some cameras and archives have it.
        let old = std::time::UNIX_EPOCH - std::time::Duration::from_secs(90_000);
        let times = fs::FileTimes::new().set_modified(old);
        fs::File::open(from.join("album"))
            .unwrap()
            .set_times(times)
            .unwrap();
        TEST_CROSS_DEVICE.with(|c| c.set(true));
        let history = crate::undo::History::default();
        let (moved, steps) = crate::undo::capture(|| {
            let items = [(from.join("album"), None)];
            paste_files(&items, &to, true, Conflict::Fail, || false)
        });
        crate::undo::remember(&history, steps);
        let there = (
            !from.join("album").exists(),
            to.join("album/one.jpg").exists(),
        );
        let mode = fs::metadata(to.join("album/one.jpg")).unwrap().mode() & 0o777;
        let time = fs::metadata(to.join("album")).unwrap().modified().unwrap();
        let undone = crate::undo::run(&history);
        let back = (fs::read(&file).ok(), !to.join("album").exists());
        let redone = crate::undo::redo(&history);
        let again = (
            !from.join("album").exists(),
            to.join("album/one.jpg").exists(),
        );
        TEST_CROSS_DEVICE.with(|c| c.set(false));
        moved.unwrap();
        undone.unwrap();
        redone.unwrap();
        assert_eq!((there, again), ((true, true), (true, true)));
        assert_eq!((mode, time), (0o644, old));
        assert_eq!(back, (Some(b"one".to_vec()), true));
    }
    /// The item there comes back if what was to replace it can't be moved.
    #[test]
    fn what_was_to_be_replaced_comes_back_if_nothing_takes_its_place() {
        let t = tempdir().unwrap();
        let (from, to) = (t.path().join("from"), t.path().join("to"));
        for dir in [&from, &to] {
            fs::create_dir(dir).unwrap();
            fs::write(
                dir.join("a.txt"),
                dir.file_name().unwrap().as_encoded_bytes(),
            )
            .unwrap();
        }
        let may = |mode| fs::set_permissions(&from, fs::Permissions::from_mode(mode)).unwrap();
        may(0o500);
        let (result, steps) = with_trash(&t.path().join("data/Trash"), || {
            crate::undo::capture(|| {
                let items = [(from.join("a.txt"), None)];
                paste_files(&items, &to, true, Conflict::Replace, || false)
            })
        });
        may(0o700);
        assert!(result.is_err());
        assert_eq!(fs::read(to.join("a.txt")).unwrap(), b"to");
        assert_eq!(fs::read(from.join("a.txt")).unwrap(), b"from");
        assert!(steps.is_empty());
    }
    #[test]
    fn one_of_several_items_can_be_skipped() {
        use crate::progress::Answer;
        let t = tempdir().unwrap();
        let folder = troubled(t.path());
        let to = t.path().join("to");
        let items = [
            (folder.join("a.sock"), None),
            (folder.join("keep.txt"), None),
        ];
        let (result, asked, skipped) = answering(
            &[Answer::Skip { alike: false }],
            |_| {},
            || paste_files(&items, &to, false, Conflict::Fail, || false),
        );
        result.unwrap();
        assert_eq!((asked.len(), skipped.len()), (1, 1));
        assert!(to.join("keep.txt").exists() && !to.join("a.sock").exists());
        // On its own there's nothing to go on with: it fails, unasked.
        let (result, asked, _) = answering(
            &[],
            |_| {},
            || paste_files(&items[..1], &to, false, Conflict::Fail, || false),
        );
        assert!(result.is_err() && asked.is_empty());
    }
}

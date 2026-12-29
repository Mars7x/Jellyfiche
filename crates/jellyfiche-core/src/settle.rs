//! Making sure of what's been written: that it's on the disk, not only on its
//! way there. Waiting for each of a thousand small files takes a hundred times
//! as long as writing them, so a job waits for them together: now and then, so
//! its progress is honest, before anything's removed that they're a copy of,
//! and at its end.
use rustix::fs::syncfs;
use std::{
    cell::RefCell,
    fs::File,
    io,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
};

/// As much as may be on its way before it's waited for.
const MOST: u64 = 64 << 20;
/// As many files and folders as are waited for one by one. That takes in
/// nothing else; waiting for all of a drive takes in what others write to it,
/// so it's for when there are more.
const FEW: usize = 32;

/// What's been written since it was last waited for.
#[derive(Default)]
struct Owed {
    bytes: u64,
    /// What was written to, by its device and inode, up to one more than `FEW`.
    each: Vec<((u64, u64), File)>,
    /// Something open on each drive that was written to, by its device.
    drives: Vec<(u64, File)>,
    /// Something written didn't get there. Which, there's no telling any more,
    /// so nothing after this may count on it.
    failed: bool,
}
thread_local! { static OWED: RefCell<Option<Owed>> = const { RefCell::new(None) }; }

/// Runs a job, and waits for all it wrote. That it couldn't be is an error of
/// the job's.
pub fn job<T>(f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    OWED.set(Some(Owed::default()));
    // Should it panic, what this thread does next isn't taken for its work.
    let _over = Over;
    let result = f();
    let settled = settle();
    let result = result?;
    settled.map(|()| result)
}
struct Over;
impl Drop for Over {
    fn drop(&mut self) {
        OWED.set(None);
    }
}
/// A file has all its `bytes`.
pub(crate) fn file(file: &File, bytes: u64) -> io::Result<()> {
    if OWED.with_borrow(Option::is_some) {
        send_off(file)?;
    }
    owe(file, bytes)
}
/// Has the drive take a file's contents, without waiting for it to put its
/// books in order, which is what takes long. An error is still this file's.
#[allow(unsafe_code)]
fn send_off(file: &File) -> io::Result<()> {
    let how = libc::SYNC_FILE_RANGE_WAIT_BEFORE
        | libc::SYNC_FILE_RANGE_WRITE
        | libc::SYNC_FILE_RANGE_WAIT_AFTER;
    // A plain call on a descriptor that's open for as long as it takes.
    if unsafe { libc::sync_file_range(file.as_raw_fd(), 0, 0, how) } == 0 {
        return Ok(());
    }
    match io::Error::last_os_error() {
        // Not everything can; it's waited for as a whole then.
        error
            if matches!(
                error.raw_os_error(),
                Some(libc::EINVAL | libc::ESPIPE | libc::ENOSYS)
            ) =>
        {
            file.sync_all()
        }
        error => Err(error),
    }
}
/// Something in a folder has come, gone or changed its name.
pub(crate) fn folder(folder: &File) -> io::Result<()> {
    owe(folder, 0)
}
/// Waits for all that's been written.
pub(crate) fn settle() -> io::Result<()> {
    let owed = OWED.with_borrow_mut(|owed| owed.as_mut().map(std::mem::take));
    let Owed {
        each,
        drives,
        failed,
        ..
    } = owed.unwrap_or_default();
    let settled = match each.len() > FEW {
        _ if failed => Err(io::Error::other(
            "The drive couldn’t keep all that was written to it",
        )),
        true => drives.iter().try_for_each(|(_, on)| Ok(syncfs(on)?)),
        false => each.iter().try_for_each(|(_, what)| what.sync_all()),
    };
    if settled.is_err() {
        OWED.with_borrow_mut(|owed| {
            if let Some(owed) = owed {
                owed.failed = true;
            }
        });
    }
    settled
}
/// Whether something this job wrote didn't get to the drive.
pub(crate) fn failed() -> bool {
    OWED.with_borrow(|owed| owed.as_ref().is_some_and(|owed| owed.failed))
}
/// What's been written is about to get its name in `folder`, or a record what
/// it's a record of. After a power cut, neither may be there without the
/// other: most drives keep that order by themselves, as each file's contents
/// are sent off ([`file`]); on those that don't, it's waited for.
pub(crate) fn before_naming(folder: &File) -> io::Result<()> {
    match kind(folder) {
        Some(Kind::Ordered) | None => Ok(()),
        Some(Kind::Unordered) => settle(),
    }
}
fn owe(what: &File, bytes: u64) -> io::Result<()> {
    if OWED.with_borrow(Option::is_none) || kind(what).is_none() {
        return what.sync_all();
    }
    let metadata = what.metadata()?;
    let (device, id) = (metadata.dev(), (metadata.dev(), metadata.ino()));
    let full = OWED.with_borrow_mut(|owed| {
        let owed = owed.get_or_insert_default();
        if !owed.drives.iter().any(|(drive, _)| *drive == device) {
            owed.drives.push((device, what.try_clone()?));
        }
        if owed.each.len() <= FEW && !owed.each.iter().any(|(known, _)| *known == id) {
            owed.each.push((id, what.try_clone()?));
        }
        owed.bytes += bytes;
        io::Result::Ok(owed.bytes >= MOST)
    })?;
    match full {
        true => settle(),
        false => Ok(()),
    }
}
/// A drive all of which can be waited for at once.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A name is never kept without the contents sent off before it.
    Ordered,
    Unordered,
}
/// What kind it's on. On others, a share above all, waiting for each file is
/// how one learns it couldn't be written.
fn kind(what: &File) -> Option<Kind> {
    const EXT4: i64 = 0xef53;
    const BTRFS: i64 = 0x9123_683e;
    const XFS: i64 = 0x5846_5342;
    const F2FS: i64 = 0xf2f5_2010;
    const FAT: i64 = 0x4d44;
    const EXFAT: i64 = 0x2011_bab0;
    const TMPFS: i64 = 0x0102_1994;
    match rustix::fs::fstatfs(what).ok()?.f_type {
        EXT4 | BTRFS | XFS | TMPFS => Some(Kind::Ordered),
        F2FS | FAT | EXFAT => Some(Kind::Unordered),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_waits_for_what_it_wrote_once() {
        let folder = tempfile::tempdir().unwrap();
        let owed = || {
            OWED.with_borrow(|owed| {
                owed.as_ref()
                    .map(|o| (o.bytes, o.each.len(), o.drives.len()))
            })
        };
        let result = job(|| {
            for at in 0..3 {
                let made = File::create(folder.path().join(at.to_string()))?;
                file(&made, 10)?;
            }
            self::folder(&File::open(folder.path())?)?;
            let is_local = kind(&File::open(folder.path())?).is_some();
            assert_eq!(owed(), Some(if is_local { (30, 4, 1) } else { (0, 0, 0) }));
            // Enough of it is waited for on the way.
            file(&File::open(folder.path().join("0"))?, MOST)?;
            assert_eq!(owed(), Some((0, 0, 0)));
            // A folder's waited for once, however many come into it, and no
            // more are kept open than are waited for one by one.
            for at in 0..FEW * 2 {
                file(&File::create(folder.path().join(format!("many {at}")))?, 1)?;
                self::folder(&File::open(folder.path())?)?;
            }
            if is_local {
                assert_eq!(owed(), Some((FEW as u64 * 2, FEW + 1, 1)));
            }
            Ok(7)
        });
        assert_eq!(result.unwrap(), 7);
        assert_eq!(owed(), None);
        // What didn't get there is never forgotten, whatever comes after.
        let failed = job(|| {
            OWED.with_borrow_mut(|owed| {
                // It can't be waited for.
                let null = File::open("/dev/null").unwrap();
                owed.as_mut().unwrap().each.push(((0, 0), null));
            });
            assert!(settle().is_err() && super::failed());
            file(&File::create(folder.path().join("later"))?, 1)?;
            assert!(settle().is_err());
            Ok(())
        });
        assert!(failed.is_err() && !super::failed());
        let failed = job(|| Err::<(), _>(io::Error::other("no")));
        assert_eq!(failed.unwrap_err().to_string(), "no");
    }
}

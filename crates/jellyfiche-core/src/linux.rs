//! Linux helpers shared by filesystem services and desktop integrations.
use std::{
    io,
    os::fd::{AsFd, AsRawFd},
    path::PathBuf,
};

/// Names an already opened descriptor, so reopening it cannot re-resolve the
/// original path. Linux-specific: requires procfs.
pub fn fd_path(fd: impl AsFd) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", fd.as_fd().as_raw_fd()))
}
/// Has pages, photos and frames go back to the system as they're let go of.
/// Call it before starting a thread. On its own, the GNU allocator keeps as
/// much as the largest thing it's freed, once for each thread: eight openings
/// of one PDF left 150 MB behind.
#[allow(unsafe_code)]
pub fn keep_little_memory() {
    const LARGE: libc::c_int = 4 << 20;
    // They take no pointers; without them, it's only as it was.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE);
        libc::mallopt(libc::M_TRIM_THRESHOLD, LARGE);
    }
}
/// Gives back what smaller things have left behind. It takes a few
/// milliseconds: keep it off the UI thread.
#[allow(unsafe_code)]
pub fn give_memory_back() {
    // It takes no pointer and changes nothing that's in use.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}
#[allow(unsafe_code)]
pub fn local_date(now: libc::time_t) -> io::Result<String> {
    let mut t = std::mem::MaybeUninit::<libc::tm>::uninit();
    // localtime_r writes the supplied tm on success; neither pointer is retained.
    let t = unsafe {
        if libc::localtime_r(&now, t.as_mut_ptr()).is_null() {
            return Err(io::Error::last_os_error());
        }
        t.assume_init()
    };
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        t.tm_year + 1900,
        t.tm_mon + 1,
        t.tm_mday,
        t.tm_hour,
        t.tm_min,
        t.tm_sec
    ))
}

/// The name of user `id`, if the system has one for them.
#[allow(unsafe_code)]
pub fn user_name(id: u32) -> Option<String> {
    let mut entry = std::mem::MaybeUninit::<libc::passwd>::uninit();
    named(|room, found| {
        let mut to = std::ptr::null_mut();
        // It writes the entry, and its words into `room`, both of which
        // outlive what's read here.
        unsafe {
            let error = libc::getpwuid_r(
                id,
                entry.as_mut_ptr(),
                room.as_mut_ptr(),
                room.len(),
                &mut to,
            );
            if error == 0 && !to.is_null() {
                *found = Some(
                    std::ffi::CStr::from_ptr((*to).pw_name)
                        .to_string_lossy()
                        .into(),
                );
            }
            error
        }
    })
}
/// The name of group `id`, if the system has one for it.
#[allow(unsafe_code)]
pub fn group_name(id: u32) -> Option<String> {
    let mut entry = std::mem::MaybeUninit::<libc::group>::uninit();
    named(|room, found| {
        let mut to = std::ptr::null_mut();
        // As in `user_name`.
        unsafe {
            let error = libc::getgrgid_r(
                id,
                entry.as_mut_ptr(),
                room.as_mut_ptr(),
                room.len(),
                &mut to,
            );
            if error == 0 && !to.is_null() {
                *found = Some(
                    std::ffi::CStr::from_ptr((*to).gr_name)
                        .to_string_lossy()
                        .into(),
                );
            }
            error
        }
    })
}
/// Asks with more room for as long as there's too little.
fn named(
    mut ask: impl FnMut(&mut [libc::c_char], &mut Option<String>) -> libc::c_int,
) -> Option<String> {
    let (mut room, mut found) = (vec![0; 1 << 10], None);
    while ask(&mut room, &mut found) == libc::ERANGE && room.len() < 1 << 20 {
        room = vec![0; room.len() * 4];
    }
    found
}

/// Renames `old` in `old_dir` to `new` in `new_dir`, never over something
/// already there (`EEXIST` if there is).
///
/// On filesystems without RENAME_NOREPLACE a hard link can still claim
/// the name atomically. Refuse the operation where neither is possible
/// (including directories on such drives). A plain rename could overwrite
/// something that arrived after checking the name.
pub fn rename_noreplace<P: rustix::path::Arg + Copy, Q: rustix::path::Arg + Copy>(
    old_dir: impl AsFd,
    old: P,
    new_dir: impl AsFd,
    new: Q,
) -> rustix::io::Result<()> {
    use rustix::fs::{RenameFlags, renameat_with};
    use rustix::io::Errno;
    match renameat_with(&old_dir, old, &new_dir, new, RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            move_by_link(old_dir, old, new_dir, new)
        }
        result => result,
    }
}

fn move_by_link(
    old_dir: impl AsFd,
    old: impl rustix::path::Arg + Copy,
    new_dir: impl AsFd,
    new: impl rustix::path::Arg + Copy,
) -> rustix::io::Result<()> {
    use rustix::fs::{AtFlags, fsync, linkat, statat};
    let source = statat(&old_dir, old, AtFlags::SYMLINK_NOFOLLOW)?;
    linkat(&old_dir, old, &new_dir, new, AtFlags::empty())?;
    // A hard link and unlink aren't one transaction. Make the new name
    // durable before removing the old one. On failure leave both alone.
    fsync(&new_dir)?;
    finish_link(old_dir, old, new_dir, new, (source.st_dev, source.st_ino))
}

fn finish_link(
    old_dir: impl AsFd,
    old: impl rustix::path::Arg + Copy,
    new_dir: impl AsFd,
    new: impl rustix::path::Arg,
    expected: (u64, u64),
) -> rustix::io::Result<()> {
    use rustix::fs::{AtFlags, statat, unlinkat};
    // Another app may have changed either name during the sync. Linux
    // can't make the last check and unlink atomic, so keep them adjacent.
    let linked = statat(new_dir, new, AtFlags::SYMLINK_NOFOLLOW)?;
    let original = statat(&old_dir, old, AtFlags::SYMLINK_NOFOLLOW)?;
    if (linked.st_dev, linked.st_ino) != expected || (original.st_dev, original.st_ino) != expected
    {
        return Err(rustix::io::Errno::STALE);
    }
    unlinkat(old_dir, old, AtFlags::empty())
}

#[cfg(test)]
mod tests {
    use super::move_by_link;
    use std::fs;

    #[test]
    fn fallback_keeps_both_files_if_either_name_changed() {
        use std::os::unix::fs::MetadataExt;
        for replaced in ["old", "new"] {
            let folder = tempfile::tempdir().unwrap();
            let dir = fs::File::open(folder.path()).unwrap();
            let old = folder.path().join("old");
            let new = folder.path().join("new");
            fs::write(&old, "original").unwrap();
            fs::hard_link(&old, &new).unwrap();
            let source = old.metadata().unwrap();
            let changed = folder.path().join(replaced);
            fs::remove_file(&changed).unwrap();
            fs::write(&changed, "replacement").unwrap();
            assert_eq!(
                super::finish_link(&dir, "old", &dir, "new", (source.dev(), source.ino())),
                Err(rustix::io::Errno::STALE)
            );
            assert_eq!(fs::read(&changed).unwrap(), b"replacement");
            assert_eq!(
                fs::read(if changed == old { new } else { old }).unwrap(),
                b"original"
            );
        }
    }

    #[test]
    fn fallback_never_replaces_an_arriving_file() {
        let folder = tempfile::tempdir().unwrap();
        let dir = fs::File::open(folder.path()).unwrap();
        let old = folder.path().join("old");
        let new = folder.path().join("new");
        fs::write(&old, "original").unwrap();
        fs::write(&new, "arrived").unwrap();
        assert_eq!(
            move_by_link(&dir, "old", &dir, "new"),
            Err(rustix::io::Errno::EXIST)
        );
        assert_eq!(fs::read(&old).unwrap(), b"original");
        assert_eq!(fs::read(&new).unwrap(), b"arrived");
        fs::remove_file(&new).unwrap();
        move_by_link(&dir, "old", &dir, "new").unwrap();
        assert!(!old.exists());
        assert_eq!(fs::read(&new).unwrap(), b"original");
    }

    #[test]
    fn fallback_moves_links_themselves_and_leaves_directories_alone() {
        let folder = tempfile::tempdir().unwrap();
        let dir = fs::File::open(folder.path()).unwrap();
        std::os::unix::fs::symlink("absent", folder.path().join("link")).unwrap();
        move_by_link(&dir, "link", &dir, "new").unwrap();
        assert_eq!(
            fs::read_link(folder.path().join("new")).unwrap(),
            std::path::Path::new("absent")
        );
        fs::create_dir(folder.path().join("directory")).unwrap();
        assert!(move_by_link(&dir, "directory", &dir, "other").is_err());
        assert!(folder.path().join("directory").is_dir());
        assert!(!folder.path().join("other").exists());
    }
}

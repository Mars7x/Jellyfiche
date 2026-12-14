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

/// Renames `old` in `old_dir` to `new` in `new_dir`, never over something
/// already there (`EEXIST` if there is).
///
/// Workaround: ntfs-3g, which mounts Windows drives through FUSE, and some
/// network filesystems reject `renameat2`'s `RENAME_NOREPLACE` with `EINVAL`
/// (copies to a Windows drive failed with "Invalid argument"). There, as
/// GIO does everywhere, the name is checked first and then renamed: another
/// program could take the name between the two, a window only those
/// filesystems have. It can go when ntfs-3g supports the flag (or the drive
/// is mounted with the kernel's ntfs3, which does).
pub fn rename_noreplace<P: rustix::path::Arg + Copy, Q: rustix::path::Arg + Copy>(
    old_dir: impl AsFd,
    old: P,
    new_dir: impl AsFd,
    new: Q,
) -> rustix::io::Result<()> {
    use rustix::fs::{AtFlags, RenameFlags, renameat, renameat_with, statat};
    use rustix::io::Errno;
    match renameat_with(&old_dir, old, &new_dir, new, RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            match statat(&new_dir, new, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(_) => Err(Errno::EXIST),
                Err(Errno::NOENT) => renameat(&old_dir, old, &new_dir, new),
                Err(error) => Err(error),
            }
        }
        result => result,
    }
}

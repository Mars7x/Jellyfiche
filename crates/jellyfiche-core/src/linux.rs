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

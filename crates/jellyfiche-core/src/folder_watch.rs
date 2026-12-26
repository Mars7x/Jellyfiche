//! Hears of changes in folders from the kernel, or finds them by looking
//! where it can't say: a small part of what the notify crate does.
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
    fd::OwnedFd,
    fs::inotify,
    io::Errno,
};
use std::{
    collections::HashMap,
    ffi::OsStr,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    mem::MaybeUninit,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::Duration,
};

/// Folders being watched, until it's dropped.
pub struct Watch(Arc<OwnedFd>);
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = rustix::io::write(&*self.0, &1u64.to_ne_bytes());
    }
}
impl Watch {
    /// Calls `heard` on another thread with each change: the folder, and what
    /// in it changed where that's known. Reading files isn't one, nor is
    /// what's in the folders inside. Folders that aren't there are left out.
    pub(crate) fn begin(
        folders: impl IntoIterator<Item = PathBuf>,
        mut heard: impl FnMut(&Path, Option<&OsStr>) + Send + 'static,
    ) -> io::Result<Self> {
        use inotify::WatchFlags as On;
        let kernel = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
        let of = On::CREATE | On::DELETE | On::MODIFY | On::ATTRIB | On::MOVE;
        let of = of | On::DELETE_SELF | On::MOVE_SELF;
        let watched: HashMap<i32, PathBuf> = folders
            .into_iter()
            .filter_map(|folder| Some((inotify::add_watch(&kernel, &folder, of).ok()?, folder)))
            .collect();
        if watched.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let (watch, stop) = Self::stopped_by()?;
        thread::Builder::new()
            .name("folder watch".into())
            .spawn(move || {
                let mut room = [MaybeUninit::uninit(); 4096];
                while !is_over(&stop, Some(&kernel), None) {
                    let mut events = inotify::Reader::new(&kernel, &mut room);
                    loop {
                        match events.next() {
                            Ok(event) if event.events().contains(inotify::ReadFlags::IGNORED) => {}
                            Ok(event) => match watched.get(&event.wd()) {
                                Some(folder) => {
                                    let name = event.file_name();
                                    let name = name.map(|name| OsStr::from_bytes(name.to_bytes()));
                                    heard(folder, name);
                                }
                                // More than it could keep: any may have changed.
                                None => watched.values().for_each(|folder| heard(folder, None)),
                            },
                            Err(Errno::INTR) => {}
                            Err(Errno::WOULDBLOCK) => break,
                            Err(_) => return,
                        }
                    }
                }
            })?;
        Ok(watch)
    }
    /// As [`Watch::begin`], by looking at the folder every so often.
    pub(crate) fn looking(
        folder: PathBuf,
        every: Duration,
        mut heard: impl FnMut() + Send + 'static,
    ) -> io::Result<Self> {
        let (watch, stop) = Self::stopped_by()?;
        thread::Builder::new()
            .name("folder watch".into())
            .spawn(move || {
                let mut was = look(&folder);
                // What came while it looked, on a slow share, is there already.
                heard();
                while !is_over(&stop, None, Some(every)) {
                    let is = look(&folder);
                    if is != was {
                        was = is;
                        heard();
                    }
                }
            })?;
        Ok(watch)
    }
    fn stopped_by() -> io::Result<(Self, Arc<OwnedFd>)> {
        let stop = Arc::new(eventfd(0, EventfdFlags::CLOEXEC)?);
        Ok((Watch(stop.clone()), stop))
    }
}
/// Waits for something to read, for as long as `most`. Whether it's to stop.
fn is_over(stop: &OwnedFd, kernel: Option<&OwnedFd>, most: Option<Duration>) -> bool {
    let most = most.and_then(|most| Timespec::try_from(most).ok());
    let mut on = vec![PollFd::new(stop, PollFlags::IN)];
    on.extend(kernel.map(|kernel| PollFd::new(kernel, PollFlags::IN)));
    match poll(&mut on, most.as_ref()) {
        Ok(_) => !on[0].revents().is_empty(),
        Err(Errno::INTR) => false,
        Err(_) => true,
    }
}
/// What a folder's files are like now, as a number that changes when they do.
fn look(folder: &Path) -> Option<u64> {
    let mut all = 0u64;
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let mut one = DefaultHasher::new();
        entry.file_name().hash(&mut one);
        if let Ok(about) = entry.metadata() {
            (about.len(), about.mtime(), about.mtime_nsec(), about.mode()).hash(&mut one);
        }
        // Whatever order they're listed in.
        all = all.wrapping_add(one.finish());
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::OsString, fs, sync::mpsc};

    #[test]
    fn a_folder_says_what_changed_in_it_and_no_more() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().to_owned();
        fs::write(folder.join("there"), "a").unwrap();
        fs::create_dir(folder.join("inside")).unwrap();
        let (tells, told) = mpsc::channel::<(PathBuf, Option<OsString>)>();
        let missing = folder.join("missing");
        let watch = Watch::begin([folder.clone(), missing], move |folder, name| {
            let _ = tells.send((folder.to_owned(), name.map(OsStr::to_owned)));
        })
        .unwrap();
        // Neither reading one nor what's further in counts.
        fs::read(folder.join("there")).unwrap();
        fs::write(folder.join("inside/deep"), "b").unwrap();
        fs::write(folder.join("new"), "").unwrap();
        let wait = Duration::from_secs(5);
        let new = Some(OsString::from("new"));
        assert_eq!(told.recv_timeout(wait).unwrap(), (folder.clone(), new));
        fs::rename(folder.join("new"), folder.join("newer")).unwrap();
        let names: Vec<_> = (0..2)
            .map(|_| told.recv_timeout(wait).unwrap().1.unwrap())
            .collect();
        assert_eq!(names, ["new", "newer"]);
        // Dropped, its thread ends, and says nothing more.
        drop(watch);
        assert_eq!(
            told.recv_timeout(wait),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
    #[test]
    fn a_folder_on_a_network_is_looked_at() {
        let root = tempfile::tempdir().unwrap();
        let (tells, told) = mpsc::channel();
        let every = Duration::from_millis(20);
        let _watch = Watch::looking(root.path().into(), every, move || {
            let _ = tells.send(());
        })
        .unwrap();
        // Once for what came while it first looked, then only for changes.
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        let quiet = told.recv_timeout(Duration::from_millis(80));
        assert_eq!(quiet, Err(mpsc::RecvTimeoutError::Timeout));
        fs::write(root.path().join("new"), "a").unwrap();
        told.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}

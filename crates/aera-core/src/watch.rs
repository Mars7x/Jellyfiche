//! One nonrecursive watch. Attach before the first reconciliation and coalesce
//! bursts through a one-slot channel. A changed path always gets a new watch.
//! The view is live, with nothing to refresh by hand: a folder on a network
//! filesystem, where inotify hears only this machine's own changes, is
//! polled instead.
use async_channel::{Receiver, Sender};
use notify::{Event, EventKind, PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};
pub struct Watches {
    dirty: Arc<AtomicBool>,
    tx: Sender<(u64, PathBuf)>,
    pending: Receiver<(u64, PathBuf)>,
}
impl Watches {
    pub fn new() -> (Self, Receiver<()>, Arc<AtomicU64>) {
        let (tx, pending) = async_channel::bounded::<(u64, PathBuf)>(1);
        let (changed, events) = async_channel::bounded(1);
        let epoch = Arc::new(AtomicU64::new(0));
        let dirty = Arc::new(AtomicBool::new(false));
        let dirty_watch = dirty.clone();
        let queue = pending.clone();
        let current = epoch.clone();
        thread::spawn(move || {
            let mut active: Option<Box<dyn Watcher + Send>> = None;
            while let Ok((id, path)) = queue.recv_blocking() {
                drop(active.take());
                let events_for_attach = changed.clone();
                let changed = changed.clone();
                let dirty = dirty_watch.clone();
                let generation = current.clone();
                let handler = move |result: notify::Result<Event>| {
                    if result.is_ok_and(|ev| matches!(ev.kind, EventKind::Access(_))) {
                        return;
                    }
                    if generation.load(Ordering::Acquire) == id {
                        dirty.store(true, Ordering::Release);
                        let _ = changed.try_send(());
                    }
                };
                let watcher: Option<Box<dyn Watcher + Send>> = if remote(&path) {
                    PollWatcher::new(
                        handler,
                        notify::Config::default().with_poll_interval(POLL_INTERVAL),
                    )
                    .ok()
                    .map(|w| Box::new(w) as _)
                } else {
                    notify::recommended_watcher(handler)
                        .ok()
                        .map(|w: RecommendedWatcher| Box::new(w) as _)
                };
                if let Some(mut watcher) = watcher
                    && watcher.watch(&path, RecursiveMode::NonRecursive).is_ok()
                {
                    active = Some(watcher);
                    current.store(id, Ordering::Release);
                    // Close the initial enumeration/watch registration race.
                    let _ = events_for_attach.try_send(());
                }
            }
        });
        (Self { tx, pending, dirty }, events, epoch)
    }
    pub fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
    pub fn set(&self, id: u64, path: PathBuf) {
        let _ = self.pending.try_recv();
        let _ = self.tx.try_send((id, path));
    }
}

/// How often a folder on a network filesystem is checked for changes.
const POLL_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether `path` is on a filesystem whose changes inotify misses: a GVfs
/// mount (SFTP, SMB, WebDAV and the like, through FUSE), or a network
/// filesystem mounted by the kernel.
fn remote(path: &Path) -> bool {
    gvfs(path)
        || rustix::fs::statfs(path).is_ok_and(|fs| {
            const NFS: i64 = 0x6969;
            const SMB: i64 = 0x517b;
            const CIFS: i64 = 0xff53_4d42;
            const SMB2: i64 = 0xfe53_4d42;
            const NINE_P: i64 = 0x0102_1997;
            const CEPH: i64 = 0x00c3_6400;
            const AFS: i64 = 0x5346_414f;
            matches!(fs.f_type, NFS | SMB | CIFS | SMB2 | NINE_P | CEPH | AFS)
        })
}

/// Whether `path` is inside GVfs's FUSE mount, `/run/user/<uid>/gvfs`: a
/// phone, a camera or a network share. Read from the path alone, so asking
/// never waits on the device.
pub fn gvfs(path: &Path) -> bool {
    let mut parts = path.components().skip(1);
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(a), Some(b), Some(_), Some(c))
            if a.as_os_str() == "run" && b.as_os_str() == "user" && c.as_os_str() == "gvfs"
    )
}

#[cfg(test)]
mod tests {
    use super::{gvfs, remote};
    use std::path::Path;
    #[test]
    fn network_folders_are_polled_and_local_ones_watched() {
        assert!(gvfs(Path::new(
            "/run/user/1000/gvfs/sftp:host=example.com/home"
        )));
        assert!(gvfs(Path::new(
            "/run/user/1000/gvfs/smb-share:server=nas,share=media"
        )));
        assert!(!gvfs(Path::new("/run/user/1000/doc")));
        assert!(!gvfs(Path::new("/home/someone/gvfs")));
        // A local folder keeps inotify.
        let local = tempfile::tempdir().unwrap();
        assert!(!remote(local.path()));
    }
}

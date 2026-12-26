//! Explicit filename search. The traversal pins each directory while reading it.
use rustix::fs::{AtFlags, FileType, Mode, OFlags, RawDir, ResolveFlags, openat2};
use std::{
    ffi::OsStr,
    io,
    mem::MaybeUninit,
    os::{fd::OwnedFd, unix::ffi::OsStrExt},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
const LIMIT: usize = 1000;
/// How many were found, as it's said.
/// What typed `text` looks for: nothing of the spaces around it, one of which
/// is there each time the next word's about to be typed.
pub fn wanted(text: &str) -> String {
    text.trim().to_lowercase()
}
pub fn matches(count: usize) -> String {
    let word = if count == 1 { "match" } else { "matches" };
    format!("{count} {word}")
}
#[derive(Clone)]
pub struct Hit {
    pub path: PathBuf,
    pub inode: u64,
    pub directory: bool,
    pub link: bool,
}
pub enum Update {
    Hits(Vec<Hit>),
    Finished(String),
}
struct Request {
    root: PathBuf,
    query: String,
    hidden: bool,
    epoch: u64,
    tx: async_channel::Sender<Update>,
}
struct Walk<'a> {
    request: &'a Request,
    epoch: &'a AtomicU64,
    relative: PathBuf,
    hits: Vec<Hit>,
    count: usize,
    skipped: usize,
    limited: bool,
    published: std::time::Instant,
    buffers: &'a mut Vec<Vec<MaybeUninit<u8>>>,
}

impl Walk<'_> {
    fn publish(&mut self) -> bool {
        if self.epoch.load(Ordering::Relaxed) != self.request.epoch {
            return false;
        }
        self.published = std::time::Instant::now();
        self.request
            .tx
            .send_blocking(Update::Hits(std::mem::take(&mut self.hits)))
            .is_ok()
    }

    // The depth ceiling bounds both the call stack and simultaneously pinned directories.
    fn directory(&mut self, fd: OwnedFd, depth: usize) -> bool {
        let mut buffer = self
            .buffers
            .pop()
            .unwrap_or_else(|| vec![MaybeUninit::uninit(); 16384]);
        let result = self.directory_buffered(fd, depth, &mut buffer);
        self.buffers.push(buffer);
        result
    }
    fn directory_buffered(
        &mut self,
        fd: OwnedFd,
        depth: usize,
        buffer: &mut Vec<MaybeUninit<u8>>,
    ) -> bool {
        let mut large = buffer.len() >= 65544;
        let mut iter = RawDir::new(&fd, buffer);
        let mut needs_large = false;
        loop {
            if self.epoch.load(Ordering::Relaxed) != self.request.epoch {
                return false;
            }
            if needs_large {
                buffer.resize(65544, MaybeUninit::uninit());
                iter = RawDir::new(&fd, buffer);
                needs_large = false;
            }
            let entry = match iter.next() {
                None => return true,
                Some(Ok(entry)) => entry,
                Some(Err(rustix::io::Errno::INTR)) => continue,
                Some(Err(rustix::io::Errno::INVAL)) if !large => {
                    large = true;
                    needs_large = true;
                    continue;
                }
                Some(Err(_)) => {
                    self.skipped += 1;
                    return true;
                }
            };
            let raw = entry.file_name();
            let bytes = raw.to_bytes();
            if bytes == b"." || bytes == b".." || (!self.request.hidden && bytes.starts_with(b"."))
            {
                continue;
            }
            let name = OsStr::from_bytes(bytes);
            if crate::leftovers::is_under_way(name) {
                continue;
            }
            let kind = match entry.file_type() {
                FileType::Unknown => {
                    match rustix::fs::statat(&fd, raw, AtFlags::SYMLINK_NOFOLLOW) {
                        Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                        Err(_) => {
                            self.skipped += 1;
                            continue;
                        }
                    }
                }
                kind => kind,
            };
            if crate::names::matches_query(name, &self.request.query) {
                if self.count == LIMIT {
                    self.limited = true;
                    return false;
                }
                self.hits.push(Hit {
                    path: self.relative.join(name),
                    inode: entry.ino(),
                    directory: kind == FileType::Directory,
                    link: kind == FileType::Symlink,
                });
                self.count += 1;
            }
            if !self.hits.is_empty()
                && (self.count == 1
                    || self.hits.len() >= 32
                    || self.published.elapsed().as_millis() >= 40)
                && !self.publish()
            {
                return false;
            }
            if kind != FileType::Directory {
                continue;
            }
            if depth >= 48 {
                self.skipped += 1;
                continue;
            }
            // A same-mount directory tree cannot cycle without crossing a symlink
            // or a mount point. The kernel rejects both during the relative open.
            let flags = OFlags::DIRECTORY | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let child = match openat2(&fd, raw, flags, Mode::empty(), ResolveFlags::NO_XDEV) {
                Ok(child) => child,
                Err(rustix::io::Errno::XDEV) => continue,
                Err(_) => {
                    self.skipped += 1;
                    continue;
                }
            };
            self.relative.push(name);
            let keep_going = self.directory(child, depth + 1);
            self.relative.pop();
            if !keep_going {
                return false;
            }
        }
    }
}
fn walk(r: &Request, epoch: &AtomicU64, buffers: &mut Vec<Vec<MaybeUninit<u8>>>) -> io::Result<()> {
    if epoch.load(Ordering::Relaxed) != r.epoch {
        return Ok(());
    }
    let root = rustix::fs::open(
        &r.root,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let mut scan = Walk {
        request: r,
        epoch,
        relative: PathBuf::new(),
        hits: Vec::new(),
        count: 0,
        skipped: 0,
        limited: false,
        published: std::time::Instant::now(),
        buffers,
    };
    if !scan.directory(root, 1) && !scan.limited {
        return Ok(());
    }
    if !scan.hits.is_empty() && !scan.publish() {
        return Ok(());
    }
    let Walk {
        count,
        skipped,
        limited,
        ..
    } = scan;
    let mut status = if limited {
        format!("First {LIMIT} matches — refine your search")
    } else {
        matches(count)
    };
    if skipped > 0 {
        status.push_str(&format!(" — {skipped} entries skipped"));
    }
    let _ = r.tx.send_blocking(Update::Finished(status));
    Ok(())
}
#[derive(Default)]
pub struct Search {
    active: Option<async_channel::Sender<Update>>,
    epoch: Arc<AtomicU64>,
    queue: Option<(
        async_channel::Sender<Request>,
        async_channel::Receiver<Request>,
    )>,
}
impl Search {
    pub fn cancel(&mut self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
        if let Some(active) = self.active.take() {
            active.close();
        }
    }
    pub fn start(
        &mut self,
        root: PathBuf,
        query: String,
        hidden: bool,
    ) -> io::Result<async_channel::Receiver<Update>> {
        if query.trim().is_empty() {
            return Err(io::Error::other("Enter a filename to search"));
        }
        self.cancel();
        if self.queue.is_none() {
            let (tx, rx) = async_channel::bounded::<Request>(1);
            let worker = rx.clone();
            let epoch = self.epoch.clone();
            std::thread::Builder::new()
                .name("jellyfiche-search".into())
                .spawn(move || {
                    let mut buffers = Vec::new();
                    while let Ok(r) = worker.recv_blocking() {
                        if let Err(e) = walk(&r, &epoch, &mut buffers) {
                            let _ = r.tx.send_blocking(Update::Finished(e.to_string()));
                        }
                        // The owner retains a sender to interrupt blocked publication.
                        // Explicit completion closes it so receivers can drain and finish.
                        r.tx.close();
                    }
                })?;
            self.queue = Some((tx, rx));
        }
        let (queue, pending) = self.queue.as_ref().unwrap();
        let _ = pending.try_recv();
        let (tx, rx) = async_channel::bounded(4);
        self.active = Some(tx.clone());
        queue
            .try_send(Request {
                root,
                query: wanted(&query),
                hidden,
                epoch: self.epoch.load(Ordering::Relaxed),
                tx,
            })
            .map_err(|_| io::Error::other("Search worker unavailable"))?;
        Ok(rx)
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;
    #[test]
    fn recursive_limit_and_raw_names() {
        let root = tempfile::tempdir().unwrap();
        let raw = OsStr::from_bytes(b"raw-\xff");
        fs::write(root.path().join(raw), []).unwrap();
        for i in 0..1002 {
            fs::write(root.path().join(format!("item-{i}")), []).unwrap();
        }
        let mut worker = Search::default();
        let raw_hits = worker
            .start(root.path().into(), "raw-".into(), false)
            .unwrap();
        assert!(
            matches!(raw_hits.recv_blocking(),Ok(Update::Hits(v)) if v.len()==1 && v[0].path.as_os_str()==raw)
        );
        let rx = worker
            .start(root.path().into(), "item".into(), false)
            .unwrap();
        let mut names = std::collections::HashSet::new();
        loop {
            match rx.recv_blocking().unwrap() {
                Update::Hits(v) => names.extend(v.into_iter().map(|hit| hit.path)),
                Update::Finished(s) => {
                    assert!(s.contains("refine"));
                    break;
                }
            }
        }
        assert_eq!(names.len(), LIMIT);
    }
    #[test]
    fn nested_duplicates_hidden_and_links() {
        let root = tempfile::tempdir().unwrap();
        for d in ["one", "two/sub", ".private"] {
            let folder = root.path().join(d);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("Report.txt"), []).unwrap();
        }
        symlink(root.path(), root.path().join("one/loop")).unwrap();
        let mut worker = Search::default();
        assert!(
            worker
                .start(root.path().into(), String::new(), true)
                .is_err()
        );
        for hidden in [false, true] {
            let rx = worker
                .start(root.path().into(), "REPORT".into(), hidden)
                .unwrap();
            let mut paths = Vec::new();
            while let Ok(update) = rx.recv_blocking() {
                match update {
                    Update::Hits(hits) => paths.extend(hits.into_iter().map(|h| h.path)),
                    Update::Finished(msg) => {
                        assert_eq!(msg, matches(if hidden { 3 } else { 2 }))
                    }
                }
            }
            paths.sort();
            let mut expected = vec![
                PathBuf::from("one/Report.txt"),
                PathBuf::from("two/sub/Report.txt"),
            ];
            if hidden {
                expected.insert(0, PathBuf::from(".private/Report.txt"));
            }
            assert_eq!(paths, expected);
        }
    }
    #[test]
    fn retained_obsolete_receiver_cannot_block_the_next_query() {
        let root = tempfile::tempdir().unwrap();
        for i in 0..300 {
            fs::write(root.path().join(format!("file-{i}")), []).unwrap();
        }
        let mut worker = Search::default();
        let old = worker
            .start(root.path().into(), "file".into(), false)
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while old.len() < 4 {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let new = worker
            .start(root.path().into(), "absent".into(), false)
            .unwrap();
        assert!(old.is_closed()); // Keep old alive, including its buffered results.
        loop {
            match new.try_recv() {
                Ok(Update::Finished(status)) => {
                    assert_eq!(status, "0 matches");
                    break;
                }
                Err(async_channel::TryRecvError::Empty) => {
                    assert!(std::time::Instant::now() < deadline);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                _ => panic!("new search did not finish correctly"),
            }
        }
        assert!(old.len() <= 4);
    }
    #[test]
    fn cancelling_backpressured_search_allows_new_query() {
        let root = tempfile::tempdir().unwrap();
        for i in 0..1200 {
            fs::write(root.path().join(format!("file-{i}")), []).unwrap();
        }
        let mut worker = Search::default();
        let rx = worker
            .start(root.path().into(), "file".into(), false)
            .unwrap();
        assert!(matches!(rx.recv_blocking(), Ok(Update::Hits(_))));
        worker.cancel();
        drop(rx);
        let rx = worker
            .start(root.path().into(), "absent".into(), false)
            .unwrap();
        assert!(matches!(rx.recv_blocking(),Ok(Update::Finished(s)) if s=="0 matches"));
    }
}

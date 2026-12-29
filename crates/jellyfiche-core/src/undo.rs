//! Inverse operations, undone and redone. Never overwrite occupants or permanently delete payloads.
use rustix::fs::{self, AtFlags, Mode, OFlags, ResolveFlags};
use std::{
    cell::RefCell,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
/// A number can be reused as soon as a file goes away. Check the same
/// details as a copy does, without pinning every file in a large batch.
/// A folder's contents change as the other steps in the batch are undone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    device: u64,
    inode: u64,
    kind: fs::FileType,
    content: Option<(u64, i64, u64)>,
}

impl Identity {
    pub(crate) fn of(st: &fs::Stat) -> Self {
        let kind = fs::FileType::from_raw_mode(st.st_mode);
        Self {
            device: st.st_dev,
            inode: st.st_ino,
            kind,
            content: (kind != fs::FileType::Directory)
                .then_some((st.st_size as u64, st.st_mtime, st.st_mtime_nsec)),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Step {
    Move {
        current: PathBuf,
        original: PathBuf,
        identity: Identity,
    },
    /// Copied to another drive, and removed where it was.
    Carry {
        current: PathBuf,
        original: PathBuf,
        identity: Identity,
    },
    Restore {
        original: PathBuf,
        files: PathBuf,
        name: std::ffi::OsString,
        inode: u64,
        home: PathBuf,
    },
    Trash {
        path: PathBuf,
        identity: Identity,
        home: PathBuf,
    },
}
/// Batches to undo, newest last, and the batches undo reversed, to redo.
/// Kept for as long as Jellyfiche runs: undo reaches what was done since it
/// opened, as in other file managers. Kept across restarts, Ctrl+Z on a
/// fresh start undid something from an earlier session, in a folder not in
/// view; each step still checks the item is the one it moved.
#[derive(Debug, Default)]
pub struct Log {
    pub undo: Vec<Vec<Step>>,
    pub redo: Vec<Vec<Step>>,
}
pub type History = Arc<Mutex<Log>>;
/// How many batches each way are kept.
const DEPTH: usize = 32;
fn push(stack: &mut Vec<Vec<Step>>, steps: Vec<Step>) {
    if steps.is_empty() {
        return;
    }
    if stack.len() == DEPTH {
        stack.remove(0);
    }
    stack.push(steps);
}
thread_local! { static RECORDING: RefCell<Option<Vec<Step>>> = const { RefCell::new(None) }; }
thread_local! { static TRASH_PROGRESS: RefCell<Option<async_channel::Sender<(PathBuf, u64)>>> = const { RefCell::new(None) }; }
pub fn capture_progress(
    f: impl FnOnce() -> io::Result<()>,
    sender: async_channel::Sender<(PathBuf, u64)>,
) -> (io::Result<()>, Vec<Step>) {
    TRASH_PROGRESS.with(|p| *p.borrow_mut() = Some(sender));
    let result = capture(f);
    TRASH_PROGRESS.with(|p| p.borrow_mut().take());
    result
}
pub fn capture(f: impl FnOnce() -> io::Result<()>) -> (io::Result<()>, Vec<Step>) {
    RECORDING.with(|r| *r.borrow_mut() = Some(Vec::new()));
    let result = f();
    let steps = RECORDING.with(|r| r.borrow_mut().take().unwrap_or_default());
    (result, steps)
}
pub fn record(step: Step) {
    if let Step::Restore {
        original, inode, ..
    } = &step
    {
        TRASH_PROGRESS.with(|p| {
            if let Some(sender) = &*p.borrow() {
                let _ = sender.try_send((original.clone(), *inode));
            }
        });
    }
    RECORDING.with(|r| {
        if let Some(steps) = r.borrow_mut().as_mut() {
            steps.push(step);
        }
    });
}
fn active() -> bool {
    RECORDING.with(|r| r.borrow().is_some())
}
fn path(dir: &File) -> io::Result<PathBuf> {
    std::fs::read_link(crate::linux::fd_path(dir))
}
pub fn created(dir: &File, name: &std::ffi::OsStr) {
    if !active() {
        return;
    }
    if let (Ok(root), Ok(st), Ok(home)) = (
        path(dir),
        fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW),
        crate::trash::home(),
    ) {
        record(Step::Trash {
            path: root.join(name),
            identity: Identity::of(&st),
            home,
        });
    }
}
/// How many steps have been recorded.
pub(crate) fn recorded() -> usize {
    RECORDING.with(|r| r.borrow().as_ref().map_or(0, Vec::len))
}
/// Puts back what went to the trash after the first `kept` steps, for an
/// item that then didn't come, and forgets it did.
pub(crate) fn take_back(kept: usize) -> io::Result<()> {
    let later = RECORDING.with(|r| match r.borrow_mut().as_mut() {
        Some(steps) if steps.len() > kept => steps.split_off(kept),
        _ => Vec::new(),
    });
    for step in later.iter().rev() {
        apply(step)?;
    }
    RECORDING.with(|r| {
        if let Some(steps) = r.borrow_mut().as_mut() {
            steps.truncate(kept);
        }
    });
    Ok(())
}
pub fn carried(from: &File, old: &std::ffi::OsStr, to: &File, new: &std::ffi::OsStr) {
    if !active() {
        return;
    }
    if let (Ok(from), Ok(to), Ok(st)) = (
        path(from),
        path(to),
        fs::statat(to, new, AtFlags::SYMLINK_NOFOLLOW),
    ) {
        record(Step::Carry {
            current: to.join(new),
            original: from.join(old),
            identity: Identity::of(&st),
        });
    }
}
pub fn moved(from: &File, old: &std::ffi::OsStr, to: &File, new: &std::ffi::OsStr) {
    if !active() {
        return;
    }
    if let (Ok(from), Ok(to), Ok(st)) = (
        path(from),
        path(to),
        fs::statat(to, new, AtFlags::SYMLINK_NOFOLLOW),
    ) {
        record(Step::Move {
            current: to.join(new),
            original: from.join(old),
            identity: Identity::of(&st),
        });
    }
}
/// Keeps a batch the user just did. Doing something new forgets what
/// could have been redone, as everywhere else.
pub fn remember(history: &History, steps: Vec<Step>) {
    if steps.is_empty() {
        return;
    }
    let mut log = history.lock().unwrap_or_else(|e| e.into_inner());
    push(&mut log.undo, steps);
    log.redo.clear();
}
pub fn can_undo(history: &History) -> bool {
    !history
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .undo
        .is_empty()
}
pub fn can_redo(history: &History) -> bool {
    !history
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .redo
        .is_empty()
}
fn checked(path: &Path, identity: Identity) -> io::Result<File> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let dir = File::from(fs::openat2(
        fs::CWD,
        parent,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?);
    let st = fs::statat(
        &dir,
        path.file_name().ok_or(io::ErrorKind::InvalidInput)?,
        AtFlags::SYMLINK_NOFOLLOW,
    )?;
    if Identity::of(&st) != identity {
        return Err(io::Error::other(Gone));
    }
    Ok(dir)
}
/// The folder an item goes back to. Without it the item is still where it is,
/// which is said, not taken for there being nothing to undo.
fn folder(path: &Path) -> io::Result<File> {
    let opened = fs::openat2(
        fs::CWD,
        path,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    );
    match opened {
        Err(rustix::io::Errno::NOENT) => Err(io::Error::other(format!(
            "The folder {} isn’t there any more",
            crate::names::label(path.file_name().unwrap_or(path.as_os_str()))
        ))),
        opened => Ok(File::from(opened?)),
    }
}
fn apply(step: &Step) -> io::Result<()> {
    match step {
        Step::Move {
            current,
            original,
            identity,
        } => {
            let from = checked(current, *identity)?;
            let to = folder(original.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            crate::linux::rename_noreplace(
                &from,
                current.file_name().unwrap(),
                &to,
                original.file_name().ok_or(io::ErrorKind::InvalidInput)?,
            )?;
            // Trash and restore record their own inverses; a rename back is
            // undone by renaming forth.
            record(Step::Move {
                current: original.clone(),
                original: current.clone(),
                identity: *identity,
            });
            crate::settle::folder(&to)?;
            crate::settle::folder(&from)
        }
        Step::Carry {
            current,
            original,
            identity,
        } => {
            let from = checked(current, *identity)?;
            let to = folder(original.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            // It records the way back itself.
            crate::operations::carry_back(
                &from,
                current.file_name().ok_or(io::ErrorKind::InvalidInput)?,
                &to,
                original.file_name().ok_or(io::ErrorKind::InvalidInput)?,
            )
        }
        Step::Restore {
            files,
            name,
            inode,
            home,
            ..
        } => {
            // Something else has its name there now, as the item is no more.
            let at = files.join(name);
            let there = std::os::unix::fs::MetadataExt::ino(&std::fs::symlink_metadata(&at)?);
            if !crate::catalog::listed_inode_matches(&at, *inode, there) {
                return Err(io::Error::other(Gone));
            }
            crate::trash::restore(files, name, *inode, home)
        }
        Step::Trash {
            path,
            identity,
            home,
        } => {
            let _pin = checked(path, *identity)?;
            crate::trash::put(
                path.parent().unwrap(),
                path.file_name().unwrap(),
                identity.inode,
                home,
            )
            .map(|_| ())
        }
    }
}
/// What a step acted on is no longer there: removed, or another item in its
/// place. There's nothing for the step to undo.
#[derive(Debug)]
struct Gone;
impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The item has changed since")
    }
}
impl std::error::Error for Gone {}
fn gone(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.get_ref().is_some_and(|e| e.is::<Gone>())
}

/// Nothing was undone or redone: every step's item had gone. Nothing is
/// reported for it, as nothing happened.
#[derive(Debug)]
pub struct NothingDone;
impl std::fmt::Display for NothingDone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Nothing to undo")
    }
}
impl std::error::Error for NothingDone {}
pub fn nothing_done(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|e| e.is::<NothingDone>())
}

/// Undoes the newest batch; what it reverses becomes redoable.
pub fn run(history: &History) -> io::Result<()> {
    replay(history, false)
}
/// Redoes the batch undone last; it becomes undoable again.
pub fn redo(history: &History) -> io::Result<()> {
    replay(history, true)
}
fn replay(history: &History, forward: bool) -> io::Result<()> {
    // Inverse actions must not enter the normal history as new user actions:
    // what each step records is its own inverse, kept for the other way.
    let outer = RECORDING.with(|r| r.borrow_mut().replace(Vec::new()));
    let mut steps = {
        let mut log = history.lock().unwrap_or_else(|e| e.into_inner());
        let from = if forward {
            &mut log.redo
        } else {
            &mut log.undo
        };
        from.pop().unwrap_or_default()
    };
    let mut result = Ok(());
    let mut done = 0;
    while let Some(step) = steps.last() {
        match apply(step) {
            Ok(()) => done += 1,
            // Its item gone, as from an earlier session: nothing to undo
            // for it, so it's dropped rather than stopping every undo after.
            Err(error) if gone(&error) => {}
            Err(error) => {
                result = Err(error);
                break;
            }
        }
        steps.pop();
    }
    if result.is_ok() && done == 0 {
        result = Err(io::Error::other(NothingDone));
    }
    let inverses = RECORDING.with(|r| std::mem::replace(&mut *r.borrow_mut(), outer));
    let mut log = history.lock().unwrap_or_else(|e| e.into_inner());
    let Log { undo, redo, .. } = &mut *log;
    let (from, to) = if forward { (redo, undo) } else { (undo, redo) };
    // Retain only unfinished steps after a partial failure; those done can
    // be reversed again.
    push(from, steps);
    push(to, inverses.unwrap_or_default());
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    #[test]
    fn trash_receipt_is_delivered_before_operation_returns() {
        let (tx, rx) = async_channel::bounded(1);
        let (result, steps) = capture_progress(
            || {
                record(Step::Restore {
                    original: "/source/item".into(),
                    files: "/trash/files".into(),
                    name: "item".into(),
                    inode: 42,
                    home: "/trash".into(),
                });
                assert_eq!(rx.try_recv().unwrap(), (PathBuf::from("/source/item"), 42));
                Ok(())
            },
            tx,
        );
        result.unwrap();
        assert_eq!(steps.len(), 1);
    }
    #[test]
    fn cross_directory_move_and_partial_copy_are_recorded() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("dest");
        std::fs::create_dir(&dest).unwrap();
        let file = d.path().join("item");
        std::fs::write(&file, b"data").unwrap();
        let ino = std::fs::metadata(&file).unwrap().ino();
        let target = std::fs::metadata(&dest).unwrap().ino();
        let (result, steps) = capture(|| {
            crate::operations::drop_files(
                true,
                d.path(),
                "dest".as_ref(),
                target,
                &[("item".into(), ino)],
                crate::operations::Conflict::Fail,
                || false,
            )
        });
        result.unwrap();
        assert_eq!(steps.len(), 1);
        let history = History::default();
        remember(&history, steps);
        run(&history).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"data");
        let (result, steps) = capture(|| {
            crate::operations::import_files(
                &[file, d.path().join("missing")],
                &dest,
                None,
                crate::operations::Conflict::Fail,
                || false,
            )
        });
        assert!(result.is_err());
        assert_eq!(steps.len(), 1, "retain successful prefix of failed batch");
    }
    #[test]
    fn an_undo_whose_items_are_gone_does_nothing_and_says_nothing() {
        let d = tempfile::tempdir().unwrap();
        let history = History::default();
        // Renamed a to b, then b removed, as after a session ended.
        let a = d.path().join("a");
        std::fs::write(&a, b"x").unwrap();
        let ino = std::fs::metadata(&a).unwrap().ino();
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "a".as_ref(), ino, "b".as_ref()));
        result.unwrap();
        remember(&history, steps);
        std::fs::remove_file(d.path().join("b")).unwrap();
        let error = run(&history).unwrap_err();
        assert!(nothing_done(&error), "{error}");
        // Dropped, not left to stop every undo after it.
        assert!(!can_undo(&history));
        assert!(!can_redo(&history));
        // Another item where b was is someone else's: left alone, the same.
        let c = d.path().join("c");
        std::fs::write(&c, b"y").unwrap();
        let ino = std::fs::metadata(&c).unwrap().ino();
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "c".as_ref(), ino, "e".as_ref()));
        result.unwrap();
        remember(&history, steps);
        std::fs::remove_file(d.path().join("e")).unwrap();
        std::fs::write(d.path().join("e"), b"someone else's").unwrap();
        assert!(nothing_done(&run(&history).unwrap_err()));
        assert_eq!(
            std::fs::read(d.path().join("e")).unwrap(),
            b"someone else's"
        );
        assert!(!c.exists());
    }
    #[test]
    fn rename_and_move_undo_never_overwrite_and_partial_history_is_retained() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        std::fs::write(&a, b"original").unwrap();
        let ino = std::fs::metadata(&a).unwrap().ino();
        let history = History::default();
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "a".as_ref(), ino, "b".as_ref()));
        result.unwrap();
        remember(&history, steps);
        std::fs::write(&a, b"new occupant").unwrap();
        assert!(run(&history).is_err());
        assert_eq!(std::fs::read(&a).unwrap(), b"new occupant");
        assert_eq!(history.lock().unwrap().undo.len(), 1);
        std::fs::remove_file(&a).unwrap();
        run(&history).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"original");
        assert!(history.lock().unwrap().undo.is_empty());
    }
    #[test]
    fn trash_collision_undo_restores_exact_receipt() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("Trash");
        let a = d.path().join("a");
        std::fs::write(&a, b"first").unwrap();
        crate::trash::put(
            d.path(),
            "a".as_ref(),
            std::fs::metadata(&a).unwrap().ino(),
            &home,
        )
        .unwrap();
        std::fs::write(&a, b"second").unwrap();
        let ino = std::fs::metadata(&a).unwrap().ino();
        let (result, steps) =
            capture(|| crate::trash::put(d.path(), "a".as_ref(), ino, &home).map(|_| ()));
        result.unwrap();
        let history = History::default();
        remember(&history, steps);
        run(&history).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"second");
        assert_eq!(std::fs::read(home.join("files/a")).unwrap(), b"first");
    }
    #[test]
    fn undone_batches_redo_and_undo_again() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("Trash");
        let a = d.path().join("a");
        std::fs::write(&a, b"data").unwrap();
        let ino = std::fs::metadata(&a).unwrap().ino();
        let history = History::default();
        // A rename, then a Trash, as two batches.
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "a".as_ref(), ino, "b".as_ref()));
        result.unwrap();
        remember(&history, steps);
        let b = d.path().join("b");
        let (result, steps) =
            capture(|| crate::trash::put(d.path(), "b".as_ref(), ino, &home).map(|_| ()));
        result.unwrap();
        remember(&history, steps);
        assert!(!can_redo(&history));
        run(&history).unwrap();
        run(&history).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"data");
        assert!(!can_undo(&history) && can_redo(&history));
        // Redone in the order first done: renamed, then trashed.
        redo(&history).unwrap();
        assert!(b.exists() && !a.exists());
        redo(&history).unwrap();
        assert!(!b.exists() && home.join("files/b").exists());
        assert!(!can_redo(&history));
        // And undone once more.
        run(&history).unwrap();
        run(&history).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"data");
    }
    #[test]
    fn something_new_forgets_what_could_be_redone() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        std::fs::write(&a, b"data").unwrap();
        let ino = std::fs::metadata(&a).unwrap().ino();
        let history = History::default();
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "a".as_ref(), ino, "b".as_ref()));
        result.unwrap();
        remember(&history, steps);
        run(&history).unwrap();
        assert!(can_redo(&history));
        let (result, steps) =
            capture(|| crate::operations::rename(d.path(), "a".as_ref(), ino, "c".as_ref()));
        result.unwrap();
        remember(&history, steps);
        assert!(!can_redo(&history));
    }
}

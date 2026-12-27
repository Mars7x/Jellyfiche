//! What a copy or an extraction left half built when Jellyfiche stopped partway:
//! killed, crashed, or the session ended. Items are built under hidden
//! names (`.jellyfiche-<pid>-<n>.part`, `.jellyfiche-extract-<pid>-…`) and get their
//! real names only when complete, so a stopped job leaves only those. Each
//! folder Jellyfiche builds in is noted, with which run of Jellyfiche it was; the next
//! start removes what a run that has since ended left in them. Nothing of a
//! run still going is touched, nor anything not named as Jellyfiche names its own.
//!
//! A run going on holds a lock on a file of its own beside the record, which
//! the kernel lets go of however it ends. Pids alone wouldn't tell: each run
//! as a Flatpak counts its own from 1, and can't see another's.
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

static RECORD: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Set the staging journal before starting file operations. Until configured,
/// the process does not persist staging records.
pub fn set_record_path(path: PathBuf) -> Result<(), PathBuf> {
    RECORD.set(path)
}

fn record_path() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(path) = TEST_RECORD.with(|record| record.borrow().clone()) {
        return Some(path);
    }
    RECORD.get().cloned()
}

#[cfg(test)]
thread_local! {
    pub static TEST_RECORD: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// What tells this run from every other going on: its number among the
/// Flatpaks running, or its pid.
pub fn id() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| crate::outside::instance().unwrap_or_else(std::process::id))
}

/// A run of Jellyfiche: its [`id`], and when it started (in clock ticks since boot),
/// so a pid used again by another process isn't taken for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Run {
    pub pid: u32,
    pub start: u64,
}

impl Run {
    pub fn this() -> Option<Run> {
        Some(Run {
            pid: id(),
            start: start_time(std::process::id())?,
        })
    }
    /// Whether this run, noted in `record`, is still going.
    fn alive(&self, record: &Path) -> bool {
        let at = self.lock(record);
        let Ok(file) = File::open(&at) else {
            // From before runs held locks.
            return start_time(self.pid) == Some(self.start);
        };
        if !lock(&file) {
            return true;
        }
        let _ = fs::remove_file(at);
        false
    }
    /// The file this run holds while it's going.
    fn lock(&self, record: &Path) -> PathBuf {
        record.with_file_name(format!("running-{}", self.pid))
    }
    /// Holds this run's file until the process ends. Once per record.
    fn hold(&self, record: &Path) -> io::Result<()> {
        static HELD: Mutex<Option<HashMap<PathBuf, File>>> = Mutex::new(None);
        use std::os::unix::fs::MetadataExt;
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        let held = held.get_or_insert_with(HashMap::new);
        let at = self.lock(record);
        if held.contains_key(&at) {
            return Ok(());
        }
        if let Some(dir) = at.parent() {
            fs::create_dir_all(dir)?;
        }
        for _ in 0..100 {
            let file = File::create(&at)?;
            // Another run that looked before it was locked took it for one
            // that had ended, and removed it.
            let kept = lock(&file)
                && fs::metadata(&at)
                    .is_ok_and(|now| file.metadata().is_ok_and(|own| own.ino() == now.ino()));
            if kept {
                held.insert(at, file);
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Err(io::ErrorKind::WouldBlock.into())
    }
}

/// Locks `file`, unless another run has.
fn lock(file: &File) -> bool {
    use rustix::fs::{FlockOperation, flock};
    !matches!(
        flock(file, FlockOperation::NonBlockingLockExclusive),
        Err(rustix::io::Errno::WOULDBLOCK)
    )
}

/// A process's start time, field 22 of `/proc/<pid>/stat`.
fn start_time(pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name, in brackets, may hold spaces; the fields after it don't.
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(19)?.parse().ok()
}

/// Held while the record's written.
static WRITING: Mutex<()> = Mutex::new(());

/// Notes that this run builds items in folder `dir`. Each folder is noted
/// once a run.
pub fn note(dir: &Path) {
    static NOTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let Some(record) = record_path() else { return };
    let Some(run) = Run::this() else { return };
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if !noted
        .get_or_insert_with(HashSet::new)
        .insert(dir.to_owned())
    {
        return;
    }
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    // Held first: noted without, it would read as a run that's ended.
    let _ = run.hold(&record);
    let _ = append(&record, &line(run, dir));
}

fn line(run: Run, dir: &Path) -> String {
    let hex: String = dir
        .as_os_str()
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{} {} {hex}\n", run.pid, run.start)
}

fn parse(line: &str) -> Option<(Run, PathBuf)> {
    let mut fields = line.split(' ');
    let pid = fields.next()?.parse().ok()?;
    let start = fields.next()?.parse().ok()?;
    let hex = fields.next()?;
    if hex.len() % 2 != 0 || fields.next().is_some() {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let path = PathBuf::from(std::ffi::OsString::from_vec(bytes));
    path.is_absolute().then_some((Run { pid, start }, path))
}

pub(crate) fn append(record: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = record.parent() {
        fs::create_dir_all(parent)?;
    }
    use std::os::unix::fs::OpenOptionsExt;
    // Folder paths are the user's own: readable by them alone.
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(record)?;
    file.write_all(text.as_bytes())
}

/// Whether `name` is something run `run` built and hadn't finished.
pub fn is_left_by(name: &std::ffi::OsStr, run: Run) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    // Aera is what Jellyfiche was called: a copy it left is cleared up too.
    ["jellyfiche", "aera"].iter().any(|app| {
        let copy = format!(".{app}-{}-", run.pid);
        let extract = format!(".{app}-extract-{}-", run.pid);
        name.strip_prefix(&copy).is_some_and(|rest| {
            rest.strip_suffix(".part")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        }) || name
            .strip_prefix(&extract)
            .is_some_and(|rest| !rest.is_empty())
    })
}

/// Whether `name` is something this run is building now, which isn't among a
/// folder's items until it's done. What an ended run left is.
pub(crate) fn is_under_way(name: &std::ffi::OsStr) -> bool {
    // Every name in a folder is asked about, and few start like this.
    name.as_bytes().starts_with(b".jellyfiche-")
        && is_left_by(
            name,
            Run {
                pid: id(),
                start: 0,
            },
        )
}

/// Removes what runs that have ended left in the folders they noted, and
/// forgets them; runs still going are kept. What was removed, as paths.
pub fn clear() -> Vec<PathBuf> {
    let Some(record) = record_path() else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(&record) else {
        return Vec::new();
    };
    let mut done = HashSet::new();
    let mut removed = Vec::new();
    let mut unreached = Vec::new();
    for entry in text.lines() {
        let Some((run, dir)) = parse(entry) else {
            done.insert(entry);
            continue;
        };
        if run.alive(&record) {
            continue;
        }
        match clear_folder(&dir, run, &mut removed) {
            true => {
                done.insert(entry);
            }
            // On a drive that isn't there now, perhaps: next time.
            false => unreached.push(entry),
        }
    }
    // Though not for ever.
    const UNREACHED: usize = 64;
    done.extend(unreached.iter().rev().skip(UNREACHED));
    // As it is by now, with what's been noted since.
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(now) = fs::read_to_string(&record) else {
        return removed;
    };
    let kept = now.lines().filter(|line| !done.contains(line));
    let kept: String = kept.flat_map(|line| [line, "\n"]).collect();
    // Rewritten whole, so a record cut short doesn't grow without end.
    let staged = record.with_extension("new");
    let written = {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&staged)
            .and_then(|mut f| f.write_all(kept.as_bytes()))
    };
    if written.is_ok() {
        let _ = fs::rename(&staged, &record);
    }
    removed
}

/// Removes what run `run` left in folder `dir`, adding it to `removed`. Whether
/// none of it's left.
fn clear_folder(dir: &Path, run: Run, removed: &mut Vec<PathBuf>) -> bool {
    let (Ok(folder), Ok(names)) = (File::open(dir), fs::read_dir(dir)) else {
        return false;
    };
    let mut all = true;
    for name in names.flatten().map(|e| e.file_name()) {
        if is_left_by(&name, run) {
            match crate::operations::discard_staged(&folder, &name) {
                Ok(()) => removed.push(dir.join(&name)),
                Err(_) => all = false,
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_jellyfiche_s_own_unfinished_names_count() {
        let run = Run {
            pid: 4242,
            start: 7,
        };
        for name in [
            ".jellyfiche-4242-0.part",
            ".jellyfiche-4242-17.part",
            ".jellyfiche-extract-4242-x1Yz",
            ".aera-4242-0.part",
            ".aera-extract-4242-x1Yz",
        ] {
            assert!(is_left_by(name.as_ref(), run), "{name}");
        }
        for name in [
            ".jellyfiche-4243-0.part",
            ".jellyfiche-4242-.part",
            ".jellyfiche-4242-1.partial",
            ".jellyfiche-4242-a.part",
            "jellyfiche-4242-0.part",
            ".jellyfiche-renaming-0",
            ".aera-4243-0.part",
            ".aera-notes",
            ".jellyfiche-extract-4242-",
            "photo.jpg",
        ] {
            assert!(!is_left_by(name.as_ref(), run), "{name}");
        }
    }

    #[test]
    fn a_record_line_reads_back_whatever_the_path() {
        let run = Run { pid: 9, start: 123 };
        let dir = Path::new("/tmp/odd name\nwith a newline/\u{e9}");
        assert_eq!(
            parse(line(run, dir).trim_end()),
            Some((run, dir.to_owned()))
        );
        assert_eq!(parse("9 123 2f74"), Some((run, PathBuf::from("/t"))));
        assert_eq!(parse("9 123 7"), None);
        assert_eq!(parse("9 123 74"), None, "relative");
        assert_eq!(parse("x 123 2f"), None);
    }

    #[test]
    fn a_run_whose_pid_cannot_be_seen_is_known_by_its_lock() {
        let state = tempfile::tempdir().unwrap();
        let record = state.path().join("jellyfiche/staging");
        // As another Flatpak's: a number that's no pid here.
        let run = Run {
            pid: u32::MAX - 7,
            start: 1,
        };
        assert!(!run.alive(&record), "it never was");
        run.hold(&record).unwrap();
        assert!(run.alive(&record));
        assert!(run.lock(&record).exists());
        // One that ended leaves its file, with nothing holding it.
        let ended = Run {
            pid: u32::MAX - 8,
            start: 1,
        };
        fs::write(ended.lock(&record), "").unwrap();
        assert!(!ended.alive(&record));
        assert!(!ended.lock(&record).exists(), "and that goes too");
        assert!(run.alive(&record));
    }

    #[test]
    fn a_stopped_run_s_leftovers_go_and_a_running_one_s_stay() {
        let state = tempfile::tempdir().unwrap();
        let record = state.path().join("staging");
        TEST_RECORD.with(|r| *r.borrow_mut() = Some(record.clone()));
        let dest = tempfile::tempdir().unwrap();
        let here = Run::this().unwrap();
        // A run long gone: a pid that isn't this one, started at a time no
        // process has.
        let gone = Run {
            pid: here.pid + 1,
            start: u64::MAX,
        };
        fs::create_dir_all(
            dest.path()
                .join(format!(".jellyfiche-{}-0.part/inner", gone.pid)),
        )
        .unwrap();
        fs::write(
            dest.path()
                .join(format!(".jellyfiche-{}-0.part/inner/a", gone.pid)),
            b"a",
        )
        .unwrap();
        fs::write(
            dest.path().join(format!(".jellyfiche-{}-1.part", gone.pid)),
            b"half",
        )
        .unwrap();
        fs::create_dir(
            dest.path()
                .join(format!(".jellyfiche-extract-{}-abc", gone.pid)),
        )
        .unwrap();
        // This run's, still going, and the user's own files.
        fs::write(
            dest.path().join(format!(".jellyfiche-{}-0.part", here.pid)),
            b"mine",
        )
        .unwrap();
        fs::write(dest.path().join("photo.jpg"), b"keep").unwrap();
        fs::write(dest.path().join(".jellyfiche-notes"), b"keep").unwrap();
        append(&record, &line(gone, dest.path())).unwrap();
        append(&record, &line(here, dest.path())).unwrap();

        // And what's on a drive that isn't there now.
        let away = line(gone, &state.path().join("away"));
        append(&record, &away).unwrap();

        let removed = clear();
        assert_eq!(removed.len(), 3, "{removed:?}");
        let mut left: Vec<_> = fs::read_dir(dest.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = vec![
            format!(".jellyfiche-{}-0.part", here.pid),
            ".jellyfiche-notes".to_string(),
            "photo.jpg".to_string(),
        ];
        expected.sort();
        assert_eq!(left, expected);
        // The ended run is forgotten, but for where it couldn't be looked;
        // this one is kept, readable by the user alone.
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&record).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let text = fs::read_to_string(&record).unwrap();
        assert_eq!(text, line(here, dest.path()) + &away);
        TEST_RECORD.with(|r| *r.borrow_mut() = None);
    }
}

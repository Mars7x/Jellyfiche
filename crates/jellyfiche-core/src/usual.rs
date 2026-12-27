//! The folder an app usually picks from, or saves in: one it has come back to.
//! Kept as a few of each app's last folders in a file of its own, for only
//! as long as the desktop keeps a file history.
use crate::names::{from_hex, to_hex};
use std::{
    ffi::OsString,
    fs, io,
    io::Write,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

/// How many of an app's last folders are kept, and of how many apps. A
/// browser's are those of every website.
const FOLDERS: usize = 20;
const APPS: usize = 100;
const MAX_BYTES: u64 = 1 << 22;
/// How many of them say where it usually goes.
const LATELY: usize = 5;

/// An app's folders, newest first.
struct Kept {
    app: String,
    folders: Vec<PathBuf>,
}

pub fn file() -> Option<PathBuf> {
    Some(crate::dirs::state_dir()?.join("jellyfiche").join("picker"))
}

/// Who asks: opening and saving are remembered apart. None for an app the
/// desktop can't name.
fn key(app: &str, saving: bool) -> Option<String> {
    if app.is_empty() || app.len() > 255 {
        return None;
    }
    let what = if saving { "save" } else { "open" };
    Some(format!("{what}:{}", to_hex(app.as_bytes())))
}

fn read(file: &Path) -> Vec<Kept> {
    if fs::metadata(file).map_or(true, |meta| meta.len() > MAX_BYTES) {
        return Vec::new();
    }
    let text = fs::read_to_string(file).unwrap_or_default();
    let line = |line: &str| {
        let mut words = line.split(' ');
        let app = words.next()?.to_owned();
        let folders = words
            .filter_map(|hex| Some(PathBuf::from(OsString::from_vec(from_hex(hex)?))))
            .filter(|path| path.is_absolute())
            .take(FOLDERS)
            .collect();
        Some(Kept { app, folders })
    };
    text.lines().filter_map(line).take(APPS).collect()
}

/// The folder `app` has used at least twice of late: the one it used most,
/// or of those the newest.
pub fn usual(file: &Path, app: &str, saving: bool) -> Option<PathBuf> {
    let key = key(app, saving)?;
    let kept = read(file).into_iter().find(|kept| kept.app == key)?;
    let lately = &kept.folders[..kept.folders.len().min(LATELY)];
    let times = |folder: &PathBuf| lately.iter().filter(|f| *f == folder).count();
    // `max_by_key` gives the last of equals, and the newest is first.
    let most = lately.iter().rev().max_by_key(|folder| times(folder))?;
    (times(most) >= 2 && most.is_dir()).then(|| most.clone())
}

/// Whether `app` has used `folder` more than once. A browser suggests the
/// folder a website last used, or one of its own for a new website, and
/// doesn't say which: this tells them apart.
pub fn come_back_to(file: &Path, app: &str, saving: bool, folder: &Path) -> bool {
    let key = key(app, saving);
    let kept = read(file)
        .into_iter()
        .find(|kept| Some(&kept.app) == key.as_ref());
    kept.is_some_and(|kept| kept.folders.iter().filter(|f| *f == folder).count() > 1)
}

/// Notes that `app` has just used `folder`.
pub fn note(file: &Path, app: &str, saving: bool, folder: &Path) -> io::Result<()> {
    let Some(key) = key(app, saving) else {
        return Ok(());
    };
    let mut kept = read(file);
    let mut this = match kept.iter().position(|kept| kept.app == key) {
        Some(at) => kept.remove(at),
        None => Kept {
            app: key,
            folders: Vec::new(),
        },
    };
    this.folders.insert(0, folder.to_owned());
    this.folders.truncate(FOLDERS);
    kept.insert(0, this);
    kept.truncate(APPS);
    let parent = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    // Whole or not at all, and for its owner only, as tempfile makes it.
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    for Kept { app, folders } in &kept {
        write!(temporary, "{app}")?;
        for folder in folders {
            write!(temporary, " {}", to_hex(folder.as_os_str().as_bytes()))?;
        }
        writeln!(temporary)?;
    }
    temporary.persist(file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_usual_once_its_come_back_to() {
        let dir = tempfile::tempdir().unwrap();
        let (file, a, b) = (
            dir.path().join("state/picker"),
            dir.path().join("a b"),
            dir.path().join("b"),
        );
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let usual = |app, saving| usual(&file, app, saving);
        assert_eq!(usual("web", false), None);
        note(&file, "web", false, &a).unwrap();
        assert_eq!(usual("web", false), None, "once isn't a habit");
        note(&file, "web", false, &b).unwrap();
        note(&file, "web", false, &a).unwrap();
        assert_eq!(usual("web", false).as_ref(), Some(&a));
        // Each app for itself, and saving apart from opening.
        assert_eq!(usual("mail", false), None);
        assert_eq!(usual("web", true), None);
        // A new habit takes over.
        note(&file, "web", false, &b).unwrap();
        assert_eq!(
            usual("web", false).as_ref(),
            Some(&b),
            "the newer of equals"
        );
        fs::remove_dir(&b).unwrap();
        assert_eq!(usual("web", false), None, "gone");
    }

    #[test]
    fn one_websites_folder_is_known_among_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("picker");
        let at = |n: usize| dir.path().join(n.to_string());
        for n in [0, 1, 2, 0, 3, 4, 5, 6, 7] {
            note(&file, "web", false, &at(n)).unwrap();
        }
        assert!(come_back_to(&file, "web", false, &at(0)));
        assert!(!come_back_to(&file, "web", false, &at(1)), "only once");
        assert!(!come_back_to(&file, "web", true, &at(0)), "saving is apart");
        assert!(!come_back_to(&file, "", false, &at(0)));
        assert_eq!(usual(&file, "web", false), None, "not of late");
    }

    #[test]
    fn an_app_without_a_name_and_a_broken_file_are_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("picker");
        note(&file, "", false, dir.path()).unwrap();
        assert!(!file.exists());
        fs::write(&file, b"open:zz 2f 2f\n\n\xff").unwrap();
        assert_eq!(usual(&file, "web", false), None);
        for at in 0..APPS + 5 {
            note(&file, &format!("app {at}"), false, dir.path()).unwrap();
        }
        assert_eq!(read(&file).len(), APPS);
    }
}

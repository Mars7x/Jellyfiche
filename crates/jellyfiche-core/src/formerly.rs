//! Jellyfiche used to be called Aera. What Aera kept under its own name is
//! carried over the first time Jellyfiche starts: the settings, the previews
//! made so far, and the record of copies it hadn't finished.
use crate::leftovers;
use std::{fs, io, path::Path};

/// The name its folders had, and the one they have.
const OLD: &str = "aera";
const NEW: &str = "jellyfiche";
/// Its name in the desktop's list of recent files.
pub(crate) const OLD_APP: &str = "Aera";

/// Carries over what Aera left in the user's `config`, `cache` and `state`
/// folders. Nothing Jellyfiche has already is replaced, and what can't be
/// carried is left where it is.
pub fn carry_over(config: Option<&Path>, cache: Option<&Path>, state: Option<&Path>) {
    if let Some(config) = config {
        let _ = settings(config);
    }
    if let Some(cache) = cache {
        let (old, new) = (cache.join(OLD), cache.join(NEW));
        if !new.exists() {
            let _ = fs::rename(old, new);
        }
    }
    if let Some(state) = state {
        let _ = record(state);
    }
}

/// Copies the settings, so an Aera still installed keeps its own.
fn settings(config: &Path) -> io::Result<()> {
    let new = config.join(NEW).join("settings");
    let old = config.join(OLD).join("settings");
    if new.exists() || !old.exists() {
        return Ok(());
    }
    fs::create_dir_all(config.join(NEW))?;
    // Whole or not at all: under its name only once it's all there.
    let staged = config.join(NEW).join("settings.carried");
    fs::copy(old, &staged)?;
    fs::rename(staged, new)
}

/// Adds the folders Aera noted to Jellyfiche's own record, whose clearing up
/// knows the names Aera gave what it was building.
fn record(state: &Path) -> io::Result<()> {
    let old = state.join(OLD).join("staging");
    let text = match fs::read_to_string(&old) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        text => text?,
    };
    leftovers::append(&state.join(NEW).join("staging"), &text)?;
    fs::remove_file(old)?;
    // Only if there's nothing else in it.
    let _ = fs::remove_dir(state.join(OLD));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn what_aera_kept_is_carried_over_once() {
        let root = tempfile::tempdir().unwrap();
        let [config, cache, state] = ["config", "cache", "state"].map(|n| root.path().join(n));
        let carry = || carry_over(Some(&config), Some(&cache), Some(&state));
        // Nothing to carry makes nothing.
        carry();
        assert!(!config.exists() && !cache.exists() && !state.exists());

        write(&config.join("aera/settings"), "old");
        write(&cache.join("aera/thumbnails/v2/a.png"), "picture");
        write(&state.join("aera/staging"), "1 2 2f\n");
        write(&state.join("jellyfiche/staging"), "3 4 2f\n");
        carry();
        let read = |path: std::path::PathBuf| fs::read_to_string(path).unwrap();
        assert_eq!(read(config.join("jellyfiche/settings")), "old");
        assert_eq!(read(config.join("aera/settings")), "old", "Aera's stay");
        assert_eq!(
            read(cache.join("jellyfiche/thumbnails/v2/a.png")),
            "picture"
        );
        assert!(!cache.join("aera").exists());
        assert_eq!(
            read(state.join("jellyfiche/staging")),
            "3 4 2f\n1 2 2f\n",
            "both records"
        );
        assert!(!state.join("aera").exists());

        // Settings changed since are never replaced by Aera's.
        write(&config.join("jellyfiche/settings"), "new");
        carry();
        assert_eq!(read(config.join("jellyfiche/settings")), "new");
    }
}

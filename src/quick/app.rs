//! The app a file opens in: its name, as the desktop has it.
use jellyfiche_core::outside;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The name of the default app for the file at `path`. None when there's none, or tests
/// are running, which ask nothing of the desktop.
pub(super) fn default_for(path: &Path) -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let info = said(
        crate::network::gio("gio")
            .args(["info", "-a", "standard::content-type", "--"])
            .arg(outside::shown(path).as_ref()),
    )?;
    let kind = info
        .lines()
        .find_map(|line| line.trim().strip_prefix("standard::content-type: "))?;
    let handlers = said(crate::network::gio("gio").args(["mime", kind]))?;
    let id = handler(&handlers)?;
    let dirs = data_dirs();
    let entry = dirs.iter().find_map(|dir| {
        std::fs::read_to_string(outside::reach(&dir.join("applications").join(id))).ok()
    })?;
    named(&entry)
}
fn said(command: &mut Command) -> Option<String> {
    let out = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
/// The default's id, from what `gio mime` says first: "Default application
/// for “video/mp4”: org.gnome.Showtime.desktop".
fn handler(said: &str) -> Option<&str> {
    let first = said.lines().next()?;
    let id = first.rsplit(' ').next()?.trim();
    // A name alone, never a path to somewhere else.
    (id.ends_with(".desktop") && !id.contains('/')).then_some(id)
}
/// A desktop entry's name.
fn named(entry: &str) -> Option<String> {
    entry
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "Name")
        .map(|(_, name)| name.trim().to_owned())
}
fn data_dirs() -> Vec<PathBuf> {
    let shared = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let mut dirs: Vec<_> = jellyfiche_core::dirs::data_dir().into_iter().collect();
    dirs.extend(
        shared
            .split(':')
            .filter(|dir| dir.starts_with('/'))
            .map(PathBuf::from),
    );
    if let Some(home) = jellyfiche_core::dirs::data_dir() {
        dirs.push(home.join("flatpak/exports/share"));
    }
    for dir in [
        "/var/lib/flatpak/exports/share",
        "/var/lib/snapd/desktop",
        "/usr/local/share",
        "/usr/share",
    ] {
        dirs.push(dir.into());
    }
    dirs
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_one_gio_names_first() {
        let said = "Default application for “video/mp4”: org.gnome.Showtime.desktop\n\
                    Registered applications:\n\tvlc.desktop\n";
        assert_eq!(handler(said), Some("org.gnome.Showtime.desktop"));
        assert_eq!(handler("No default applications for “video/mp4”\n"), None);
        assert_eq!(handler("Default: ../../evil.desktop\n"), None);
    }
    #[test]
    fn an_entry_is_named_by_itself_and_not_by_its_actions() {
        let entry = "# made\n[Desktop Entry]\nName[fr]=Vidéos\nName=Videos\nIcon=videos\n\
                     [Desktop Action new]\nName=New window\nIcon=other\n";
        assert_eq!(named(entry).as_deref(), Some("Videos"));
        assert_eq!(named("[Desktop Entry]\nIcon=x\n"), None);
    }
}

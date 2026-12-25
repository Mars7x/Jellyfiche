//! The app a file opens in: its name and icon, as the desktop has them.
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct App {
    pub(super) name: String,
    /// An SVG or PNG picture.
    pub(super) icon: Option<PathBuf>,
}

/// The default app for the file at `path`. None when there's none, or tests
/// are running, which ask nothing of the desktop.
pub(super) fn default_for(path: &Path) -> Option<App> {
    if cfg!(test) {
        return None;
    }
    let info = said(
        Command::new("gio")
            .args(["info", "-a", "standard::content-type", "--"])
            .arg(path),
    )?;
    let kind = info
        .lines()
        .find_map(|line| line.trim().strip_prefix("standard::content-type: "))?;
    let handlers = said(Command::new("gio").args(["mime", kind]))?;
    let id = handler(&handlers)?;
    let dirs = data_dirs();
    let entry = dirs
        .iter()
        .find_map(|dir| std::fs::read_to_string(dir.join("applications").join(id)).ok())?;
    let (name, icon) = named(&entry)?;
    Some(App {
        name,
        icon: icon.and_then(|icon| find_icon(&dirs, &icon)),
    })
}
fn said(command: &mut Command) -> Option<String> {
    let out = command
        .env("LC_ALL", "C.UTF-8")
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
/// A desktop entry's name and icon.
fn named(entry: &str) -> Option<(String, Option<String>)> {
    let own = entry
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    let (mut name, mut icon) = (None, None);
    for line in own {
        match line.split_once('=') {
            Some((key, value)) if key.trim() == "Name" => name = Some(value.trim().to_owned()),
            Some((key, value)) if key.trim() == "Icon" => icon = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    Some((name?, icon))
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
        "/usr/local/share",
        "/usr/share",
    ] {
        dirs.push(dir.into());
    }
    dirs
}
/// An app icon by its name, drawn or large enough to be sharp.
fn find_icon(dirs: &[PathBuf], icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        return Some(icon.into()).filter(|path: &PathBuf| path.is_file());
    }
    if icon.contains('/') {
        return None;
    }
    let sizes = [
        "scalable", "128x128", "256x256", "512x512", "64x64", "48x48",
    ];
    let places = dirs.iter().flat_map(|dir| {
        sizes.iter().flat_map(move |size| {
            ["svg", "png"].map(|kind| {
                dir.join("icons/hicolor")
                    .join(size)
                    .join("apps")
                    .join(format!("{icon}.{kind}"))
            })
        })
    });
    let plain = dirs
        .iter()
        .flat_map(|dir| ["svg", "png"].map(|kind| dir.join(format!("pixmaps/{icon}.{kind}"))));
    places.chain(plain).find(|path| path.is_file())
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
        assert_eq!(named(entry), Some(("Videos".into(), Some("videos".into()))));
        assert_eq!(named("[Desktop Entry]\nIcon=x\n"), None);
    }
    #[test]
    fn an_icon_is_found_by_name_and_never_outside_the_themes() {
        let dir = tempfile::tempdir().unwrap();
        let apps = dir.path().join("icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(apps.join("videos.svg"), "<svg/>").unwrap();
        let dirs = [dir.path().to_owned()];
        assert_eq!(find_icon(&dirs, "videos"), Some(apps.join("videos.svg")));
        assert_eq!(find_icon(&dirs, "../apps/videos"), None);
    }
}

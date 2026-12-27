//! Local XDG locations and GTK bookmarks, discovered off the render thread.
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
#[derive(Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub bookmark: bool,
    pub icon: &'static str,
    pub path: PathBuf,
    /// Which of `STANDARD` this is, for the folders Settings can hide.
    pub standard: Option<usize>,
}
/// The standard folders shown under Folders, the XDG user folders and
/// Projects: their default name and icon.
pub use jellyfiche_core::preferences::STANDARD;
/// GTK's bookmarks file, which GNOME Files also uses for its sidebar.
pub fn bookmarks_file() -> Option<PathBuf> {
    jellyfiche_core::dirs::config_dir().map(|c| c.join("gtk-3.0").join("bookmarks"))
}
fn bookmark_path(line: &str) -> Option<PathBuf> {
    let uri = line.split_once(' ').map_or(line, |(uri, _)| uri);
    let path = url::Url::parse(uri).ok()?.to_file_path().ok()?;
    Some(jellyfiche_core::outside::reach(&path).into_owned())
}
/// Rewrites the bookmarks file with `edit` applied to its lines. The new
/// file replaces the old in one rename, so it is never left half written.
fn edit_bookmarks(file: &Path, edit: impl FnOnce(&mut Vec<String>)) -> std::io::Result<()> {
    use std::io::Write;
    let mut lines: Vec<String> = match std::fs::read_to_string(file) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    edit(&mut lines);
    // A link to bookmarks kept elsewhere stays one.
    let linked = std::fs::canonicalize(file);
    let file = linked.as_deref().unwrap_or(file);
    let dir = file
        .parent()
        .ok_or_else(|| std::io::Error::other("No config folder"))?;
    std::fs::create_dir_all(dir)?;
    let staged = dir.join(format!(
        ".bookmarks.jellyfiche-{}",
        jellyfiche_core::leftovers::id()
    ));
    let mut out = File::create(&staged)?;
    for line in &lines {
        writeln!(out, "{line}")?;
    }
    out.sync_all()?;
    std::fs::rename(&staged, file)
}
/// Adds `path` to the bookmarks in `file`, unless it is already there.
pub fn pin(file: &Path, path: &Path) -> std::io::Result<()> {
    let uri = url::Url::from_file_path(jellyfiche_core::outside::shown(path))
        .map_err(|()| std::io::Error::other("Only local folders can be pinned"))?;
    edit_bookmarks(file, |lines| {
        if !lines
            .iter()
            .any(|l| bookmark_path(l).as_deref() == Some(path))
        {
            lines.push(uri.to_string());
        }
    })
}
/// Removes every bookmark for `path` from `file`.
pub fn unpin(file: &Path, path: &Path) -> std::io::Result<()> {
    edit_bookmarks(file, |lines| {
        lines.retain(|l| bookmark_path(l).as_deref() != Some(path))
    })
}
/// Places under `home`, then bookmarks from `bookmarks` (the file Jellyfiche
/// writes) and from GTK's usual files.
pub fn discover(home: &Path, bookmarks: Option<&Path>) -> Vec<Place> {
    let mut places = Vec::new();
    let mut add = |path: PathBuf,
                   name: String,
                   bookmark: bool,
                   icon: &'static str,
                   standard: Option<usize>| {
        if path != home && path.is_dir() && !places.iter().any(|p: &Place| p.path == path) {
            places.push(Place {
                path,
                name,
                bookmark,
                icon,
                standard,
            })
        }
    };
    let configured = [
        jellyfiche_core::dirs::desktop_dir(),
        jellyfiche_core::dirs::document_dir(),
        jellyfiche_core::dirs::download_dir(),
        jellyfiche_core::dirs::picture_dir(),
        jellyfiche_core::dirs::audio_dir(),
        jellyfiche_core::dirs::video_dir(),
        jellyfiche_core::dirs::public_dir(),
        jellyfiche_core::dirs::template_dir(),
        None,
    ];
    for (i, ((default, icon), configured)) in STANDARD.into_iter().zip(configured).enumerate() {
        let path = configured.unwrap_or_else(|| home.join(default));
        let name = path
            .file_name()
            .map(crate::names::label)
            .unwrap_or_else(|| default.into());
        add(path, name, false, icon, Some(i));
    }
    if let Some(config) = jellyfiche_core::dirs::config_dir() {
        let files = bookmarks
            .map(Path::to_path_buf)
            .into_iter()
            .chain(["gtk-3.0", "gtk-4.0"].map(|version| config.join(version).join("bookmarks")));
        for file in files {
            let Ok(file) = File::open(file) else {
                continue;
            };
            let mut data = String::new();
            if file.take(65537).read_to_string(&mut data).is_err() || data.len() > 65536 {
                continue;
            }
            for line in data.lines().take(96) {
                let title = line.split_once(' ').map_or("", |(_, title)| title);
                if let Some(path) = bookmark_path(line) {
                    let name = if title.is_empty() {
                        path.file_name()
                            .map(crate::names::label)
                            .unwrap_or_default()
                    } else {
                        crate::names::label(title.as_ref())
                    };
                    add(path, name, true, "bookmark", None);
                }
            }
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinning_writes_gtk_bookmarks_once_and_unpinning_removes_them() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("gtk-3.0/bookmarks");
        let folder = d.path().join("My Projects");
        std::fs::create_dir(&folder).unwrap();
        pin(&file, &folder).unwrap();
        pin(&file, &folder).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.contains("My%20Projects"), "{text}");
        assert!(
            discover(d.path(), Some(&file))
                .iter()
                .any(|p| p.bookmark && p.path == folder && p.name == "My Projects")
        );
        std::fs::write(&file, format!("{}file:///elsewhere Other\n", text)).unwrap();
        unpin(&file, &folder).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "file:///elsewhere Other\n"
        );
    }
}

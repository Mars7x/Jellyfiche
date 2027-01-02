//! Durable state for the mobile browser. iOS changes the container path, so paths
//! are relative to a grant. A location number isn't recycled when removed.
use anyhow::{Result, ensure};
use jellyfiche_core::names;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Place {
    pub root: u64,
    pub relative: PathBuf,
}
impl Place {
    pub fn child(&self, name: &OsStr) -> Result<Self> {
        ensure!(
            names::single_name(name) && !name.as_encoded_bytes().contains(&0),
            "Enter one file name"
        );
        Ok(Self {
            root: self.root,
            relative: self.relative.join(name),
        })
    }
    pub fn parent(&self) -> Option<Self> {
        Some(Self {
            root: self.root,
            relative: self.relative.parent()?.to_owned(),
        })
    }
    pub fn at(&self, base: &Path) -> Result<PathBuf> {
        ensure!(
            self.relative
                .components()
                .all(|p| matches!(p, Component::Normal(_))),
            "Invalid saved location"
        );
        Ok(base.join(&self.relative))
    }
    pub fn name(&self) -> String {
        self.relative
            .file_name()
            .map(names::label)
            .unwrap_or_default()
    }
    pub fn within(&self, parent: &Self) -> bool {
        self.root == parent.root && self.relative.starts_with(&parent.relative)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Grant {
    pub id: u64,
    pub name: String,
    pub bookmark: Vec<u8>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    next: u64,
    pub grants: Vec<Grant>,
    pub favorites: Vec<Place>,
    pub recent: Vec<Place>,
    pub list: bool,
    pub hidden: bool,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub reversed: bool,
    #[serde(default)]
    #[serde(with = "order")]
    pub sort: jellyfiche_core::sorting::Sort,
}
/// Suggestions prompt for a folder. Only an accepted bookmark is a location.
pub const SUGGESTED: [&str; 2] = ["Downloads", "Documents"];

pub fn location_icon(name: &str) -> &'static str {
    match name.to_ascii_lowercase().as_str() {
        "icloud drive" => "cloud",
        "minecraft" => "cube",
        "kde connect" => "link",
        "photos" => "image",
        "public" => "system-users",
        _ => jellyfiche_core::file_types::STANDARD_FOLDERS.iter()
            .find(|(title, _)| name.eq_ignore_ascii_case(title))
            .map_or("folder", |(_, icon)| *icon),
    }
}

pub fn check_selection(expected: &str, name: &str) -> Result<()> {
    ensure!(name.eq_ignore_ascii_case(expected),
        "You chose {name}. Select {expected} or use Add Locations for another folder.");
    Ok(())
}

impl Library {
    pub fn suggestions(&self) -> impl Iterator<Item = &'static str> + '_ {
        SUGGESTED.into_iter().filter(|name| {
            !self.grants.iter().any(|g| g.name.eq_ignore_ascii_case(name))
        })
    }

    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let temp = path.with_extension("writing");
        fs::write(&temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, path)?;
        Ok(())
    }
    /// Open a single selection directly. Keep Browse visible for a batch.
    pub fn add_locations(&mut self, folders: Vec<(String, Vec<u8>)>) -> Option<Place> {
        let single = folders.len() == 1;
        let mut open = None;
        for (name, bookmark) in folders {
            let location = self.add(name, bookmark);
            if single {
                open = Some(location);
            }
        }
        open
    }

    pub fn add(&mut self, name: String, bookmark: Vec<u8>) -> Place {
        if let Some(g) = self.grants.iter().find(|g| g.bookmark == bookmark) {
            return Place {
                root: g.id,
                ..Default::default()
            };
        }
        self.next += 1;
        self.grants.push(Grant {
            id: self.next,
            name,
            bookmark,
        });
        Place {
            root: self.next,
            ..Default::default()
        }
    }
    pub fn title(&self, p: &Place) -> String {
        if !p.relative.as_os_str().is_empty() {
            return p.name();
        }
        self.grants
            .iter()
            .find(|g| g.id == p.root)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| "Jellyfiche".into())
    }
    pub fn opened(&mut self, p: Place) {
        if self.private {
            return;
        }
        self.recent.retain(|v| v != &p);
        self.recent.insert(0, p);
        self.recent.truncate(80);
    }
    pub fn relocate(&mut self, old: &Place, new: Option<&Place>) {
        for paths in [&mut self.favorites, &mut self.recent] {
            paths.retain_mut(|item| {
                if !item.within(old) {
                    return true;
                }
                let Some(to) = new else { return false };
                let suffix = item.relative.strip_prefix(&old.relative).unwrap();
                let mut next = to.clone();
                if !suffix.as_os_str().is_empty() {
                    next.relative.push(suffix)
                }
                *item = next;
                true
            })
        }
    }
    pub fn forget(&mut self, id: u64) {
        if id == 0 {
            return;
        }
        self.grants.retain(|g| g.id != id);
        self.relocate(
            &Place {
                root: id,
                ..Default::default()
            },
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_suggestion_becomes_a_location_only_after_the_matching_choice() {
        let mut library = Library::default();
        assert_eq!(library.suggestions().collect::<Vec<_>>(), SUGGESTED);
        assert!(check_selection("Downloads", "Photos").is_err());
        assert!(check_selection("Downloads", "downloads").is_ok());
        let destination = library.add("downloads".into(), vec![1]);
        assert_eq!(library.suggestions().collect::<Vec<_>>(), ["Documents"]);
        library.forget(destination.root);
        assert_eq!(library.suggestions().collect::<Vec<_>>(), SUGGESTED);
        for (name, icon) in [("downloads", "download"), ("Documents", "file-text"),
            ("Minecraft", "cube"), ("KDE Connect", "link"), ("Other", "folder")] {
            assert_eq!(location_icon(name), icon);
        }
    }

    #[test]
    fn recent_moves_and_removals_stay_with_the_grant() {
        let mut l = Library::default();
        let a = l.add("Photos".into(), vec![1]);
        let b = l.add("Photos".into(), vec![2]);
        let old = a.child("Folder".as_ref()).unwrap();
        let file = old.child("sample".as_ref()).unwrap();
        l.opened(file.clone());
        l.opened(file);
        l.favorites.push(old.clone());
        let new = b.child("New".as_ref()).unwrap();
        l.relocate(&old, Some(&new));
        l.forget(a.root);
        assert_eq!(l.recent, [new.child("sample".as_ref()).unwrap()]);
        assert_eq!(l.favorites, [new]);
        l.forget(b.root);
        assert!(l.recent.is_empty() && l.favorites.is_empty());
        assert_ne!(l.add("Photos".into(), vec![2]).root, b.root);
    }
    #[test]
    fn multiple_locations_survive_relaunch_and_stay_in_browse() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Browser.json");
        let mut library = Library::default();
        let downloads = ("Downloads".to_string(), vec![1]);
        assert_eq!(
            library.add_locations(vec![downloads.clone(), ("Minecraft".into(), vec![2])]),
            None
        );
        library.save(&file).unwrap();
        let mut again = Library::load(&file).unwrap();
        assert_eq!(again.add_locations(vec![]), None);
        let open = again.add_locations(vec![downloads]).unwrap();
        assert_eq!(again.title(&open), "Downloads");
        assert_eq!(again.grants.len(), 2);
        assert_eq!(again.grants[1].name, "Minecraft");
    }

    #[test]
    fn reopening_keeps_order_and_relative_locations_without_recycling_ids() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Browser.json");
        let mut library = Library::load(&file).unwrap();
        let root = library.add("Project".into(), vec![1, 2, 3]);
        assert_eq!(root, library.add("Project".into(), vec![1, 2, 3]));
        let folder = root.child("Drafts".as_ref()).unwrap();
        library.favorites.push(folder.clone());
        for n in 0..100 {
            library.opened(folder.child(format!("Page {n}").as_ref()).unwrap());
        }
        let top = folder.child("Page 50".as_ref()).unwrap();
        library.opened(top.clone());
        library.save(&file).unwrap();
        let mut again = Library::load(&file).unwrap();
        assert_eq!(again.grants[0].bookmark, vec![1, 2, 3]);
        assert_eq!(again.favorites, [folder]);
        assert_eq!(again.recent.len(), 80);
        assert_eq!(again.recent[0], top);
        assert_eq!(again.recent.iter().filter(|p| **p == top).count(), 1);
        again.forget(root.root);
        again.save(&file).unwrap();
        let mut last = Library::load(&file).unwrap();
        assert!(last.grants.is_empty() && last.favorites.is_empty() && last.recent.is_empty());
        assert_ne!(last.add("Project".into(), vec![1, 2, 3]).root, root.root);
    }

    #[test]
    fn older_libraries_keep_their_locations_and_new_preferences_round_trip() {
        let mut l:Library=serde_json::from_str(r#"{"next":2,"grants":[{"id":1,"name":"Work","bookmark":[2]}],"favorites":[],"recent":[],"hidden":false,"list":true}"#).unwrap();
        assert_eq!(l.sort, jellyfiche_core::sorting::Sort::Name);
        assert!(!l.private && !l.reversed);
        l.private = true;
        l.reversed = true;
        l.sort = jellyfiche_core::sorting::Sort::Size;
        l.opened(Place::default().child("Photo.jpg".as_ref()).unwrap());
        let restored: Library = serde_json::from_slice(&serde_json::to_vec(&l).unwrap()).unwrap();
        assert_eq!(restored.grants[0].name, "Work");
        assert!(restored.private && restored.reversed && restored.recent.is_empty());
        assert_eq!(restored.sort, l.sort);
    }

    #[test]
    fn root_cannot_navigate_above_a_grant() {
        let root = Place::default();
        assert!(root.parent().is_none());
        for name in ["", "..", "/private", "one/two", "./file"] {
            assert!(root.child(name.as_ref()).is_err())
        }
        assert!(
            Place {
                relative: "../sibling".into(),
                ..root
            }
            .at(Path::new("home"))
            .is_err()
        );
    }
}

mod order {
    use jellyfiche_core::sorting::Sort;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(sort: &Sort, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match sort {
            Sort::Date => "date",
            Sort::Size => "size",
            Sort::Type => "type",
            _ => "name",
        })
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Sort, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "date" => Sort::Date,
            "size" => Sort::Size,
            "type" => Sort::Type,
            _ => Sort::Name,
        })
    }
}

//! What the picker lists: Recent, a folder, or a search, narrowed to what
//! the app takes. It's read on a background thread, and every item goes by
//! its whole path, so files from anywhere sit in one grid.
use super::{request::Filter, types::Types};
use crate::{
    catalog::{self, Entry},
    preferences::SortOrder,
    recent, search, sorting,
};
use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

/// The most a search shows.
pub const MOST_HITS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Recent,
    Folder(PathBuf),
}
impl Place {
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Place::Recent => None,
            Place::Folder(path) => Some(path),
        }
    }
}

/// What to look for, and where.
#[derive(Clone)]
pub struct Look {
    pub place: Place,
    pub query: String,
    pub hidden: bool,
    pub order: SortOrder,
    /// Folders only.
    pub folders: bool,
    pub filter: Option<Filter>,
    pub home: PathBuf,
    pub histories: Vec<PathBuf>,
    pub downloads: Option<PathBuf>,
    /// Folders whose files Recent leaves out, as Settings has them.
    pub kept_out: Vec<PathBuf>,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// `path` as an item, by its whole path.
fn entry(path: PathBuf, inode: u64, directory: bool, link: bool) -> Entry {
    Entry {
        version: None,
        name: path.into_os_string(),
        inode,
        directory,
        link,
    }
}
fn folder_entry(path: PathBuf) -> Option<Entry> {
    use std::os::unix::fs::MetadataExt;
    let meta = path.metadata().ok().filter(|meta| meta.is_dir())?;
    Some(entry(path, meta.ino(), true, false))
}

impl Look {
    fn takes(&self, types: &Types, entry: &Entry) -> bool {
        if self.folders || entry.directory {
            return entry.directory;
        }
        self.filter
            .as_ref()
            .is_none_or(|filter| types.takes(filter, Path::new(&entry.name)))
    }
    /// Recent files, newest first; choosing folders, the folders they're in.
    pub fn recent(&self, types: &Types) -> io::Result<Vec<Entry>> {
        if self.histories.is_empty() && self.downloads.is_none() {
            return Ok(Vec::new());
        }
        let mut items = recent::gather(&self.histories, self.downloads.as_deref(), now())?;
        items.retain(|item| !self.kept_out.iter().any(|out| item.path.starts_with(out)));
        if self.folders {
            let mut seen = HashSet::new();
            let parents = items.iter().filter_map(|item| {
                let folder = if item.directory {
                    &item.path
                } else {
                    item.path.parent()?
                };
                seen.insert(folder.to_owned()).then(|| folder.to_owned())
            });
            return Ok(parents.filter_map(folder_entry).collect());
        }
        let entries = items
            .into_iter()
            .map(|item| entry(item.path, item.inode, item.directory, item.link));
        Ok(entries.filter(|entry| self.takes(types, entry)).collect())
    }
    /// Finds it, giving `publish` everything found so far each time there's
    /// more. Stops once `publish` says no or `cancelled` says so.
    pub fn find(
        &self,
        types: &Types,
        cancelled: impl Fn() -> bool,
        mut publish: impl FnMut(Vec<Entry>) -> bool,
    ) -> io::Result<()> {
        let query = self.query.trim();
        if query.is_empty() {
            let found = match &self.place {
                Place::Recent => self.recent(types)?,
                Place::Folder(path) => {
                    let mut entries = catalog::list(path, self.hidden, &cancelled, |_| true)?;
                    let SortOrder { key, reversed, .. } = self.order;
                    sorting::apply(&mut entries, path, key, reversed, &cancelled)?;
                    for entry in &mut entries {
                        entry.name = path.join(&entry.name).into_os_string();
                    }
                    entries.retain(|entry| !cancelled() && self.takes(types, entry));
                    entries
                }
            };
            publish(found);
            return Ok(());
        }
        // From Recent, what's recent first, then the rest of the home folder.
        let lower = query.to_lowercase();
        let mut found = Vec::new();
        if self.place == Place::Recent {
            found = self.recent(types).unwrap_or_default();
            found.retain(|entry| {
                let name = Path::new(&entry.name).file_name();
                name.is_some_and(|name| crate::names::matches_query(name, &lower))
            });
            if !publish(found.clone()) {
                return Ok(());
            }
        }
        let mut seen: HashSet<_> = found.iter().map(|entry| entry.name.clone()).collect();
        let root = self.place.folder().unwrap_or(&self.home).to_owned();
        let mut worker = search::Search::default();
        let updates = worker.start(root.clone(), query.to_owned(), self.hidden)?;
        while let Ok(search::Update::Hits(hits)) = updates.recv_blocking() {
            if cancelled() {
                break;
            }
            for hit in hits {
                let entry = entry(root.join(hit.path), hit.inode, hit.directory, hit.link);
                if !seen.contains(&entry.name) && self.takes(types, &entry) {
                    seen.insert(entry.name.clone());
                    found.push(entry);
                }
            }
            found.truncate(MOST_HITS);
            if !publish(found.clone()) || found.len() == MOST_HITS {
                break;
            }
        }
        worker.cancel();
        // Nothing at all is found too.
        publish(found);
        Ok(())
    }
}

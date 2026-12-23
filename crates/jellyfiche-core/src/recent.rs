//! Recent activity records independent of the source used to collect them.
use std::{collections::HashSet, path::PathBuf};

pub mod dates;
pub mod desktop;

/// One file someone opened, at its latest use.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub inode: u64,
    pub directory: bool,
    pub link: bool,
    /// Which version of the file it is, for a picture kept of it.
    pub version: Option<crate::catalog::Version>,
    /// When it was last used, in seconds since 1970.
    pub when: i64,
    /// That last use was its arrival in Downloads, not an opening.
    pub downloaded: bool,
    /// It was taken as a screenshot or screencast, and nothing has opened it
    /// since.
    pub captured: bool,
}
/// How many items Recent shows.
pub const LIMIT: usize = 100;

/// Keep the latest use of each path, newest first, with stable ties.
pub fn newest(mut items: Vec<Item>) -> Vec<Item> {
    items.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| a.path.cmp(&b.path)));
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.path.clone()));
    items.truncate(LIMIT);
    items
}

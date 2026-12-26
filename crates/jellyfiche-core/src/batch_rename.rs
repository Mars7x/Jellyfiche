//! Renaming several items at once: find and replace in their names, or new
//! names from a pattern of text, numbers, original names and dates.
use std::{
    collections::HashSet,
    ffi::OsString,
    io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::Path,
};
/// An item to rename, in the order the folder shows it.
#[derive(Clone, Debug)]
pub struct Item {
    pub name: OsString,
    pub inode: u64,
    pub directory: bool,
    /// Last modified, in seconds since 1970.
    pub modified: i64,
}
/// What a number, the original name and a date stand for in a pattern.
pub const NUMBER: &str = "[number]";
pub const NAME: &str = "[name]";
pub const DATE: &str = "[date]";
/// The order numbers follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// As the folder shows them.
    Shown,
    Name,
    Modified,
}
#[derive(Clone, Debug)]
pub enum Rule {
    /// Every `find` in a name (before its extension) becomes `with`.
    Replace { find: String, with: String },
    /// Names from a pattern; the extension is kept.
    Pattern { pattern: String, order: Order },
}
/// A name split at its extension: "photo.jpg" is ("photo", ".jpg"); a
/// folder or a dot file keeps its whole name.
fn split(item: &Item) -> (&[u8], &[u8]) {
    let bytes = item.name.as_bytes();
    if item.directory {
        return (bytes, b"");
    }
    match bytes.iter().rposition(|&b| b == b'.') {
        Some(0) | None => (bytes, b""),
        Some(dot) => bytes.split_at(dot),
    }
}
fn replace(text: &[u8], find: &[u8], with: &[u8]) -> Vec<u8> {
    if find.is_empty() {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(find) {
            out.extend_from_slice(with);
            i += find.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}
fn local_day(t: i64) -> String {
    crate::linux::local_date(t)
        .ok()
        .and_then(|d| d.split_once('T').map(|(day, _)| day.to_owned()))
        .unwrap_or_default()
}
/// Each item's new name, in the order given.
pub fn plan(items: &[Item], rule: &Rule) -> Vec<OsString> {
    match rule {
        Rule::Replace { find, with } => items
            .iter()
            .map(|item| {
                let (stem, ext) = split(item);
                let mut name = replace(stem, find.as_bytes(), with.as_bytes());
                name.extend_from_slice(ext);
                OsString::from_vec(name)
            })
            .collect(),
        Rule::Pattern { pattern, order } => {
            let mut numbered: Vec<usize> = (0..items.len()).collect();
            match order {
                Order::Shown => {}
                Order::Name => numbered.sort_by(|&a, &b| {
                    // The folder's own name order, so the numbers follow it.
                    crate::catalog::natural(items[a].name.as_bytes(), items[b].name.as_bytes())
                }),
                Order::Modified => numbered.sort_by_key(|&i| items[i].modified),
            }
            // Numbers share a width, so the new names sort as numbered.
            let width = items.len().to_string().len();
            let mut names = vec![OsString::new(); items.len()];
            for (n, &i) in numbered.iter().enumerate() {
                let item = &items[i];
                let (stem, ext) = split(item);
                let mut name = Vec::new();
                let mut rest = pattern.as_bytes();
                while !rest.is_empty() {
                    if let Some(after) = rest.strip_prefix(NUMBER.as_bytes()) {
                        name.extend_from_slice(format!("{:0width$}", n + 1).as_bytes());
                        rest = after;
                    } else if let Some(after) = rest.strip_prefix(NAME.as_bytes()) {
                        name.extend_from_slice(stem);
                        rest = after;
                    } else if let Some(after) = rest.strip_prefix(DATE.as_bytes()) {
                        name.extend_from_slice(local_day(item.modified).as_bytes());
                        rest = after;
                    } else {
                        name.push(rest[0]);
                        rest = &rest[1..];
                    }
                }
                name.extend_from_slice(ext);
                names[i] = OsString::from_vec(name);
            }
            names
        }
    }
}
/// Why the new names can't be used, if they can't: an empty or reserved
/// name, two items given one name, or a name another item in the folder
/// already has. `others` are the folder's names outside the batch.
pub fn problem(items: &[Item], names: &[OsString], others: &HashSet<OsString>) -> Option<String> {
    let mut seen = HashSet::new();
    for (item, name) in items.iter().zip(names) {
        let bytes = name.as_bytes();
        if bytes.is_empty() || bytes == b"." || bytes == b".." {
            return Some(format!(
                "“{}” would have no name.",
                crate::names::label(&item.name)
            ));
        }
        if bytes.contains(&b'/') || bytes.contains(&0) {
            return Some("Names can't contain a slash.".into());
        }
        if !seen.insert(name.clone()) {
            return Some(format!(
                "Two items would both be named “{}”.",
                crate::names::label(name)
            ));
        }
        if others.contains(name) {
            return Some(format!(
                "“{}” already exists in this folder.",
                crate::names::label(name)
            ));
        }
    }
    None
}
/// Renames each item in `parent` to its new name, never overwriting:
/// items whose new name another still holds wait for it, and names that
/// swap go through a temporary name. Each rename is undoable.
pub fn apply(
    parent: &Path,
    items: &[Item],
    names: &[OsString],
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    // (current name, inode, final name) of those still to go.
    let mut pending: Vec<(OsString, u64, OsString)> = items
        .iter()
        .zip(names)
        .filter(|(item, name)| &item.name != *name)
        .map(|(item, name)| (item.name.clone(), item.inode, name.clone()))
        .collect();
    let mut spare = 0;
    // What stepped aside, and what it was called: the first of those pending,
    // until it has its new name.
    let mut aside: Option<(OsString, OsString)> = None;
    // Those renamed since, whose places it may need back.
    let mut since: Vec<(OsString, u64, OsString)> = Vec::new();
    while !pending.is_empty() {
        // Not with one out of its place: a swap is finished first.
        if aside.is_none() && cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
        }
        // One whose new name no other pending item holds can go now.
        let free = (0..pending.len()).find(|&i| {
            !pending
                .iter()
                .enumerate()
                .any(|(j, (current, ..))| j != i && current == &pending[i].2)
        });
        match free {
            Some(i) => {
                let (current, inode, name) = pending.remove(i);
                let is_aside = aside.as_ref().is_some_and(|(at, _)| *at == current);
                if let Err(error) = crate::operations::rename(parent, &current, inode, &name) {
                    // None's left under a name nobody gave it.
                    for (was, inode, name) in since.iter().rev() {
                        let _ = crate::operations::rename(parent, name, *inode, was);
                    }
                    if let Some((at, was)) = &aside {
                        let inode = match is_aside {
                            true => inode,
                            false => pending
                                .iter()
                                .find(|(current, ..)| current == at)
                                .map_or(0, |(_, inode, _)| *inode),
                        };
                        let _ = crate::operations::rename(parent, at, inode, was);
                    }
                    return Err(error);
                }
                if is_aside {
                    aside = None;
                    since.clear();
                } else if aside.is_some() {
                    since.push((current, inode, name));
                }
            }
            None => {
                // Every one waits on another: a swap. One steps aside.
                let (current, inode, _) = &mut pending[0];
                let place = loop {
                    spare += 1;
                    let candidate = OsString::from(format!(".jellyfiche-renaming-{spare}"));
                    if !parent.join(&candidate).exists() {
                        break candidate;
                    }
                };
                crate::operations::rename(parent, current, *inode, &place)?;
                aside = Some((place.clone(), std::mem::replace(current, place)));
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn items(names: &[&str]) -> Vec<Item> {
        names
            .iter()
            .enumerate()
            .map(|(i, n)| Item {
                name: n.into(),
                inode: i as u64,
                directory: !n.contains('.'),
                modified: 1_700_000_000 - i as i64 * 86_400,
            })
            .collect()
    }
    fn strings(names: Vec<OsString>) -> Vec<String> {
        names
            .into_iter()
            .map(|n| n.into_string().unwrap())
            .collect()
    }
    #[test]
    fn replace_changes_names_and_keeps_extensions() {
        let rule = Rule::Replace {
            find: "IMG_".into(),
            with: "Lisbon ".into(),
        };
        let list = items(&["IMG_2041.jpg", "IMG_2042.IMG_", "tram.mp4", "IMG_folder"]);
        assert_eq!(
            strings(plan(&list, &rule)),
            [
                "Lisbon 2041.jpg",
                "Lisbon 2042.IMG_",
                "tram.mp4",
                "Lisbon folder"
            ]
        );
        // Nothing to find leaves every name as it is.
        let rule = Rule::Replace {
            find: String::new(),
            with: "x".into(),
        };
        assert_eq!(strings(plan(&list, &rule))[0], "IMG_2041.jpg");
    }
    #[test]
    fn patterns_number_in_the_chosen_order() {
        let list = items(&[
            "b.jpg", "a10.jpg", "a2.jpg", "c.jpg", "d.jpg", "e.jpg", "f.jpg", "g.jpg", "h.jpg",
            "i.jpg",
        ]);
        let named = |order| {
            strings(plan(
                &list,
                &Rule::Pattern {
                    pattern: format!("Trip {NUMBER} ({NAME})"),
                    order,
                },
            ))
        };
        // Ten items: numbers padded to two digits, extensions kept.
        assert_eq!(named(Order::Shown)[0], "Trip 01 (b).jpg");
        assert_eq!(named(Order::Shown)[9], "Trip 10 (i).jpg");
        // By name, as people read numbers: a2 before a10.
        let by_name = named(Order::Name);
        assert_eq!(by_name[2], "Trip 01 (a2).jpg");
        assert_eq!(by_name[1], "Trip 02 (a10).jpg");
        assert_eq!(by_name[0], "Trip 03 (b).jpg");
        // By date: the oldest (listed last) first.
        assert_eq!(named(Order::Modified)[9], "Trip 01 (i).jpg");
        // A date is the day it was modified.
        let dated = plan(
            &list[..1],
            &Rule::Pattern {
                pattern: DATE.into(),
                order: Order::Shown,
            },
        );
        assert_eq!(dated[0].len(), "2023-11-14.jpg".len());
    }
    #[test]
    fn by_name_numbers_in_the_folders_own_order() {
        // The folder puts "B" before "b" (case aside, then by byte); so does
        // the numbering, whatever order they were chosen in.
        let list = items(&["b.txt", "B.txt", "file10.txt", "file9.txt"]);
        let names = strings(plan(
            &list,
            &Rule::Pattern {
                pattern: format!("{NUMBER} {NAME}"),
                order: Order::Name,
            },
        ));
        assert_eq!(names, ["2 b.txt", "1 B.txt", "4 file10.txt", "3 file9.txt"]);
    }
    #[test]
    fn clashes_and_bad_names_are_refused() {
        let list = items(&["a.txt", "b.txt"]);
        let others: HashSet<OsString> = ["taken.txt".into()].into();
        let check = |names: &[&str]| {
            problem(
                &list,
                &names.iter().map(OsString::from).collect::<Vec<_>>(),
                &others,
            )
        };
        assert!(check(&["x.txt", "y.txt"]).is_none());
        // Swapping names within the batch is fine.
        assert!(check(&["b.txt", "a.txt"]).is_none());
        assert!(check(&["same.txt", "same.txt"]).unwrap().contains("both"));
        assert!(
            check(&["taken.txt", "y.txt"])
                .unwrap()
                .contains("already exists")
        );
        assert!(check(&["", "y.txt"]).unwrap().contains("no name"));
        assert!(check(&["a/b.txt", "y.txt"]).unwrap().contains("slash"));
    }
    #[test]
    fn renames_apply_safely_even_when_names_swap() {
        use std::os::unix::fs::MetadataExt;
        let d = tempfile::tempdir().unwrap();
        for (name, body) in [("a.txt", "A"), ("b.txt", "B"), ("c.txt", "C")] {
            std::fs::write(d.path().join(name), body).unwrap();
        }
        let inode = |n: &str| std::fs::metadata(d.path().join(n)).unwrap().ino();
        let list: Vec<Item> = ["a.txt", "b.txt", "c.txt"]
            .iter()
            .map(|n| Item {
                name: n.into(),
                inode: inode(n),
                directory: false,
                modified: 0,
            })
            .collect();
        // a and b swap; c moves onto a's old name only once a has left it.
        let names: Vec<OsString> = ["b.txt", "c.txt", "a.txt"].map(OsString::from).into();
        let (result, steps) = crate::undo::capture(|| apply(d.path(), &list, &names, || false));
        result.unwrap();
        let read = |n: &str| std::fs::read_to_string(d.path().join(n)).unwrap();
        assert_eq!(
            (read("a.txt"), read("b.txt"), read("c.txt")),
            ("C".into(), "A".into(), "B".into())
        );
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            3,
            "no names left aside"
        );
        // One that's been replaced can't be renamed: those already renamed go
        // back, and none is left under a name nobody gave it.
        let mut stale = list.clone();
        for item in &mut stale {
            item.inode = inode(item.name.to_str().unwrap());
        }
        stale[1].inode += 1;
        assert!(apply(d.path(), &stale, &names, || false).is_err());
        assert_eq!(
            (read("a.txt"), read("b.txt"), read("c.txt")),
            ("C".into(), "A".into(), "B".into())
        );
        // Undone as one batch, every name returns.
        let history = crate::undo::History::default();
        crate::undo::remember(&history, steps);
        crate::undo::run(&history).unwrap();
        assert_eq!(
            (read("a.txt"), read("b.txt"), read("c.txt")),
            ("A".into(), "B".into(), "C".into())
        );
    }
}

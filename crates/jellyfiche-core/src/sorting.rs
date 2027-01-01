//! Optional metadata sorts run on the bounded directory worker, never in render.
use crate::catalog::Entry;
use std::{io, os::unix::ffi::OsStrExt, path::Path};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Name,
    Date,
    Size,
    Type,
    Deleted,
    Downloaded,
}
impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Alphabetical",
            Self::Date => "Date modified",
            Self::Size => "Size",
            Self::Type => "File type",
            Self::Deleted => "Recently deleted",
            Self::Downloaded => "Recently downloaded",
        }
    }
}
pub fn apply(
    entries: &mut Vec<Entry>,
    path: &Path,
    sort: Sort,
    reversed: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<()> {
    #[cfg(target_os = "ios")]
    if sort == Sort::Deleted {
        return Err(io::ErrorKind::Unsupported.into());
    }
    #[cfg(not(target_os = "ios"))]
    if sort == Sort::Deleted {
        let mut keys = std::collections::HashMap::new();
        for entry in entries.iter() {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            keys.insert(
                entry.name.clone(),
                crate::trash::deletion_key(path, &entry.name),
            );
        }
        entries.sort_by(|a, b| {
            (if reversed {
                keys[&a.name].cmp(&keys[&b.name])
            } else {
                keys[&b.name].cmp(&keys[&a.name])
            })
            .then_with(|| a.name.cmp(&b.name))
        });
        return Ok(());
    }
    if sort == Sort::Name {
        if reversed {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            // Enumeration already established natural order. Reverse within
            // the existing folder/hidden groups instead of sorting and copying
            // the entire model through three temporary vectors.
            let group = |e: &Entry| (e.directory, e.name.as_bytes().starts_with(b"."));
            let mut start = 0;
            while start < entries.len() {
                if cancelled() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let key = group(&entries[start]);
                let mut end = start + 1;
                while end < entries.len() && group(&entries[end]) == key {
                    end += 1;
                }
                entries[start..end].reverse();
                start = end;
            }
        }
        return Ok(());
    }
    let mut keys = Vec::with_capacity(entries.len());
    for e in entries.iter() {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let metadata = if matches!(sort, Sort::Date | Sort::Downloaded | Sort::Size) {
            std::fs::symlink_metadata(path.join(&e.name)).ok()
        } else {
            None
        };
        let date = metadata.as_ref().and_then(|m| {
            if sort == Sort::Downloaded {
                m.created().or_else(|_| m.modified()).ok()
            } else {
                m.modified().ok()
            }
        });
        let size = metadata.as_ref().filter(|m| !m.is_dir()).map(|m| m.len());
        let kind = if sort == Sort::Type {
            crate::file_types::extension(&e.name)
                .map(|x| x.as_bytes().to_ascii_lowercase())
                .unwrap_or_default()
        } else {
            vec![]
        };
        keys.push((date, size, kind));
    }
    let mut order: Vec<_> = (0..entries.len()).collect();
    order.sort_unstable_by(|&a, &b| {
        let (a_entry, b_entry) = (&entries[a], &entries[b]);
        b_entry
            .directory
            .cmp(&a_entry.directory)
            .then_with(|| {
                a_entry
                    .name
                    .as_bytes()
                    .starts_with(b".")
                    .cmp(&b_entry.name.as_bytes().starts_with(b"."))
            })
            .then_with(|| {
                // Missing metadata stays last in either direction.
                let missing = match sort {
                    Sort::Date | Sort::Downloaded => keys[a].0.is_none().cmp(&keys[b].0.is_none()),
                    Sort::Size => keys[a].1.is_none().cmp(&keys[b].1.is_none()),
                    _ => std::cmp::Ordering::Equal,
                };
                missing.then_with(|| {
                    let order = match sort {
                        Sort::Date | Sort::Downloaded => keys[b].0.cmp(&keys[a].0),
                        Sort::Size => keys[b].1.cmp(&keys[a].1),
                        Sort::Type => keys[a].2.cmp(&keys[b].2),
                        Sort::Name | Sort::Deleted => std::cmp::Ordering::Equal,
                    }
                    .then_with(|| a.cmp(&b));
                    if reversed { order.reverse() } else { order }
                })
            })
    });
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut old: Vec<_> = std::mem::take(entries).into_iter().map(Some).collect();
    entries.extend(order.into_iter().map(|i| old[i].take().unwrap()));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(not(target_os = "ios"))]
    fn trash_uses_deletion_receipts_and_can_reverse() {
        let d = tempfile::tempdir().unwrap();
        let files = d.path().join("files");
        let info = d.path().join("info");
        std::fs::create_dir(&files).unwrap();
        std::fs::create_dir(&info).unwrap();
        std::fs::create_dir(files.join("folder")).unwrap();
        for name in ["new", "unknown"] {
            std::fs::write(files.join(name), b"x").unwrap();
        }
        for (name, date) in [
            ("folder", "2026-11-14T10:00:00"),
            ("new", "2026-11-14T11:00:00"),
        ] {
            std::fs::write(
                info.join(format!("{name}.trashinfo")),
                format!("[Trash Info]\nPath=/example/{name}\nDeletionDate={date}\n"),
            )
            .unwrap();
        }
        for reverse in [false, true] {
            let mut entries = crate::catalog::list(&files, true, || false, |_| true).unwrap();
            apply(&mut entries, &files, Sort::Deleted, reverse, || false).unwrap();
            assert_eq!(
                entries
                    .iter()
                    .map(|e| e.name.to_str().unwrap())
                    .collect::<Vec<_>>(),
                if reverse {
                    ["unknown", "folder", "new"]
                } else {
                    ["new", "folder", "unknown"]
                }
            );
        }
        std::os::unix::fs::symlink(info.join("new.trashinfo"), info.join("unknown.trashinfo"))
            .unwrap();
        assert!(crate::trash::deletion_key(&files, "unknown".as_ref()).is_none());
    }
    #[test]
    fn reverse_keeps_folder_and_hidden_groups() {
        let d = tempfile::tempdir().unwrap();
        for n in ["adir", "bdir", ".hidden-dir"] {
            std::fs::create_dir(d.path().join(n)).unwrap();
        }
        for (n, size) in [("a.txt", 1), ("b.png", 2), (".hidden", 3)] {
            std::fs::write(d.path().join(n), vec![0; size]).unwrap();
        }
        for key in [Sort::Name, Sort::Size, Sort::Date, Sort::Type] {
            for reverse in [false, true] {
                let mut entries = crate::catalog::list(d.path(), true, || false, |_| true).unwrap();
                apply(&mut entries, d.path(), key, reverse, || false).unwrap();
                assert!(entries[..3].iter().all(|e| e.directory));
                assert_eq!(entries[2].name, ".hidden-dir");
                assert_eq!(entries[5].name, ".hidden");
                if key == Sort::Name && reverse {
                    assert_eq!(entries[0].name, "bdir");
                    assert_eq!(entries[3].name, "b.png");
                }
                if key == Sort::Size && reverse {
                    assert_eq!(entries[3].name, "a.txt");
                }
            }
        }
    }
    #[test]
    fn metadata_sorts_keep_folders_first_hidden_last() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("dir")).unwrap();
        for (n, bytes) in [("a.txt", 1), ("b.png", 20), (".secret", 50)] {
            std::fs::write(d.path().join(n), vec![0; bytes]).unwrap();
        }
        let mut entries = crate::catalog::list(d.path(), true, || false, |_| true).unwrap();
        apply(&mut entries, d.path(), Sort::Size, false, || false).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|e| e.name.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["dir", "b.png", "a.txt", ".secret"]
        );
        assert!(apply(&mut entries, d.path(), Sort::Date, false, || true).is_err());
    }
}

//! Chooses the folder miniatures used by Jellyfiche's current tile design.
use crate::catalog::{Entry, Version, list_cached};
use std::{fs, io, path::Path};

/// The six items a folder's preview shows, in the order the folder is
/// sorted by. Items with a picture of their own (photos, videos, programs
/// with icons) are chosen first, then other files, and subfolders only fill
/// what is left, so a folder with pictures shows them rather than its
/// folders; within each, the folder's first items win. Items that can't be
/// read, and anything that isn't a file or folder, are passed over.
pub fn first_sorted(
    path: &Path,
    hidden: bool,
    sort: crate::sorting::Sort,
    reversed: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<Vec<Entry>> {
    if sort == crate::sorting::Sort::Name {
        let entries = crate::catalog::list_unsorted(path, hidden, &cancelled)?;
        return from_unsorted_names(path, &entries, reversed, cancelled);
    }
    let mut entries = list_cached(
        path,
        hidden,
        &cancelled,
        |_| true,
        &Default::default(),
        false,
    )?;
    crate::sorting::apply(&mut entries, path, sort, reversed, &cancelled)?;
    from_listing(path, &entries, cancelled)
}

/// Use the same sorted listing for the folder view and its miniatures.
pub fn from_listing(
    path: &Path,
    entries: &[Entry],
    cancelled: impl Fn() -> bool,
) -> io::Result<Vec<Entry>> {
    // Stop as soon as six readable items have qualified. Three ordered
    // passes avoid allocating and sorting one candidate per directory entry.
    let mut chosen = Vec::with_capacity(6);
    'tiers: for priority in 0..3 {
        for (i, entry) in entries.iter().enumerate() {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if tier(entry) != priority {
                continue;
            }
            let Some(entry) = readable(path, entry) else {
                continue;
            };
            chosen.push((i, entry));
            if chosen.len() == 6 {
                break 'tiers;
            }
        }
    }
    // Shown in the folder's own order.
    chosen.sort_unstable_by_key(|(index, _)| *index);
    Ok(chosen.into_iter().map(|(_, entry)| entry).collect())
}
fn tier(entry: &Entry) -> u8 {
    if entry.directory {
        2
    } else if crate::file_types::has_thumbnail(&crate::file_types::type_key(&entry.name)) {
        0
    } else {
        1
    }
}

fn readable(path: &Path, entry: &Entry) -> Option<Entry> {
    let full = path.join(&entry.name);
    let meta = fs::metadata(&full).ok()?;
    if !meta.is_dir() && !meta.is_file() {
        return None;
    }
    rustix::fs::accessat(
        rustix::fs::CWD,
        &full,
        rustix::fs::Access::READ_OK,
        rustix::fs::AtFlags::EACCESS,
    )
    .ok()?;
    let mut entry = entry.clone();
    entry.version = Some(Version::at(&full, &meta));
    entry.directory = meta.is_dir();
    Some(entry)
}

/// Select the first readable miniatures in name order without sorting the
/// whole directory. Partition more candidates only when a preview is missing.
pub fn from_unsorted_names(
    path: &Path,
    entries: &[Entry],
    reversed: bool,
    cancelled: impl Fn() -> bool,
) -> io::Result<Vec<Entry>> {
    let by_name = |a: &Entry, b: &Entry| crate::catalog::compare_names(a, b, reversed);
    let mut candidates = Vec::with_capacity(entries.len());
    for entry in entries {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        candidates.push((tier(entry), entry));
    }
    let rank = |(a, first): &(u8, &Entry), (b, second): &(u8, &Entry)| {
        a.cmp(b).then_with(|| by_name(first, second))
    };
    let mut chosen = Vec::with_capacity(6);
    let mut remaining = candidates.as_mut_slice();
    let mut batch = 12;
    while !remaining.is_empty() && chosen.len() < 6 {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = batch.min(remaining.len());
        if count < remaining.len() {
            remaining.select_nth_unstable_by(count, rank);
        }
        let (front, rest) = remaining.split_at_mut(count);
        front.sort_unstable_by(rank);
        for &(_, entry) in front.iter() {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if let Some(preview) = readable(path, entry) {
                chosen.push((entry, preview));
                if chosen.len() == 6 {
                    break;
                }
            }
        }
        remaining = rest;
        batch *= 2;
    }
    chosen.sort_unstable_by(|(a, _), (b, _)| by_name(a, b));
    Ok(chosen.into_iter().map(|(_, preview)| preview).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::list;
    use std::{os::unix::fs::symlink, time::SystemTime};
    use tempfile::tempdir;

    #[test]
    fn partial_name_sort_matches_full_sort_with_unreadable_candidates() {
        let root = tempdir().unwrap();
        for i in 0..48 {
            let path = root.path().join(format!("Picture {i:02}.jpg"));
            if !(14..34).contains(&i) {
                symlink("missing", path).unwrap();
            } else {
                fs::write(path, b"fixture").unwrap();
            }
        }
        fs::create_dir(root.path().join(".hidden folder")).unwrap();
        for reverse in [false, true] {
            let mut sorted = list(root.path(), true, || false, |_| true).unwrap();
            crate::sorting::apply(
                &mut sorted,
                root.path(),
                crate::sorting::Sort::Name,
                reverse,
                || false,
            )
            .unwrap();
            let expected = from_listing(root.path(), &sorted, || false).unwrap();
            let entries = crate::catalog::list_unsorted(root.path(), true, || false).unwrap();
            assert_eq!(
                from_unsorted_names(root.path(), &entries, reverse, || false).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn previews_prefer_pictures_in_the_folders_order() {
        use crate::sorting::Sort;
        let d = tempdir().unwrap();
        for (i, name) in [
            "notes.txt",
            "old.jpg",
            "new.png",
            "clip.mp4",
            "report.pdf",
            "a.md",
            "b.md",
            "c.md",
        ]
        .into_iter()
        .enumerate()
        {
            // Sizes and times both grow down the list.
            let path = d.path().join(name);
            fs::write(&path, vec![b'x'; i + 1]).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(
                    SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100 * i as u64 + 100),
                )
                .unwrap();
        }
        fs::create_dir(d.path().join("Busy folder")).unwrap();
        fs::write(d.path().join(".hidden"), []).unwrap();
        symlink("/dev/null", d.path().join("device link")).unwrap();
        // In every order: pictures first, then other files, then folders,
        // the folder's first of each, shown in the folder's own order;
        // hidden items left out, and a link to something that isn't a file or
        // folder passed over.
        let picture = |n: &str| [".jpg", ".png", ".mp4"].iter().any(|x| n.ends_with(x));
        for sort in [Sort::Name, Sort::Date, Sort::Size, Sort::Type] {
            for reversed in [false, true] {
                let mut listed = list(d.path(), false, || false, |_| true).unwrap();
                crate::sorting::apply(&mut listed, d.path(), sort, reversed, || false).unwrap();
                let listed: Vec<_> = listed
                    .into_iter()
                    .map(|e| (e.name.into_string().unwrap(), e.directory))
                    .filter(|(n, _)| n != "device link")
                    .collect();
                let rank = |(n, dir): &(String, bool)| {
                    if *dir {
                        2
                    } else if picture(n) {
                        0
                    } else {
                        1
                    }
                };
                let mut picks: Vec<usize> = (0..listed.len()).collect();
                picks.sort_by_key(|&i| (rank(&listed[i]), i));
                picks.truncate(6);
                picks.sort_unstable();
                let expected: Vec<_> = picks.into_iter().map(|i| listed[i].0.clone()).collect();
                let first: Vec<_> = first_sorted(d.path(), false, sort, reversed, || false)
                    .unwrap()
                    .into_iter()
                    .map(|e| {
                        assert!(e.version.is_some(), "versioned, so its picture caches");
                        e.name.into_string().unwrap()
                    })
                    .collect();
                assert_eq!(first, expected, "{sort:?} reversed {reversed}");
            }
        }
        // With pictures and files to show, the subfolder is left out, though
        // it comes first alphabetically; the three pictures are all in.
        let by_name: Vec<_> = first_sorted(d.path(), false, Sort::Name, false, || false)
            .unwrap()
            .into_iter()
            .map(|e| e.name.into_string().unwrap())
            .collect();
        assert!(!by_name.contains(&"Busy folder".to_owned()), "{by_name:?}");
        assert!(
            ["old.jpg", "new.png", "clip.mp4"]
                .iter()
                .all(|p| by_name.contains(&p.to_string()))
        );
        // A folder of folders still shows them.
        let only = tempdir().unwrap();
        for name in ["one", "two"] {
            fs::create_dir(only.path().join(name)).unwrap();
        }
        let folders = first_sorted(only.path(), false, Sort::Name, false, || false).unwrap();
        assert_eq!(folders.len(), 2);
        assert!(first_sorted(d.path(), false, Sort::Name, false, || true).is_err());
    }
}

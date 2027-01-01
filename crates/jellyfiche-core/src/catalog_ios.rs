//! File providers expose coordinated directories, not Linux directory descriptors.
use super::*;
use std::os::unix::fs::DirEntryExt;

pub(super) fn scan(
    path: &Path,
    hidden: bool,
    mut cancelled: impl FnMut() -> bool,
    mut publish: impl FnMut(Vec<Entry>) -> bool,
    warm: &WarmSet,
    progress_limit: usize,
) -> io::Result<(Vec<Entry>, bool)> {
    let mut entries = Vec::new();
    let mut bytes = 0;
    let mut published = 0;
    for entry in fs::read_dir(path)? {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let entry = entry?;
        let name = entry.file_name();
        if !hidden && name.as_bytes().starts_with(b".") {
            continue;
        }
        bytes += name.len();
        if bytes > MAX_NAME_BYTES || entries.len() >= MAX_ENTRIES {
            return Err(io::Error::other("Directory exceeds the listing budget"));
        }
        let kind = match entry.file_type() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            value => value?,
        };
        let version = if warm.names.contains(&name) {
            entry.metadata().ok().map(|m| Version::of(&m))
        } else {
            None
        };
        entries.push(Entry {
            version,
            name,
            inode: entry.ino(),
            directory: kind.is_dir(),
            link: kind.is_symlink(),
        });
        if published < progress_limit
            && entries.len() - published == if published == 0 { FIRST_BATCH } else { BATCH }
        {
            if !publish(entries[published..].to_vec()) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            published = entries.len();
        }
    }
    if published > 0
        && published < progress_limit
        && published < entries.len()
        && !publish(entries[published..].to_vec())
    {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok((entries, published == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_and_links_keep_distinct_kinds() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("photos")).unwrap();
        std::os::unix::fs::symlink("photos", d.path().join("alias")).unwrap();
        for name in [".hidden", "file10", "file2"] {
            fs::write(d.path().join(name), []).unwrap();
        }
        let (mut items, _) =
            scan(d.path(), false, || false, |_| true, &WarmSet::default(), 0).unwrap();
        sort_by_name(&mut items);
        assert_eq!(items.len(), 4);
        assert!(items[0].directory);
        assert!(items[1].link && !items[1].directory);
        assert_eq!(items[2].name, "file2");
        assert_eq!(
            scan(d.path(), true, || true, |_| true, &WarmSet::default(), 0)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
}

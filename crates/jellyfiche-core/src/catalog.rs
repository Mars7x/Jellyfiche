#[cfg(any(test, target_os = "ios"))]
#[path = "catalog_ios.rs"]
mod ios;
#[cfg(target_os = "ios")]
use ios::scan;
use std::{
    cmp::Ordering,
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::Path,
};

pub const MAX_ENTRIES: usize = 200_000;
pub const MAX_NAME_BYTES: usize = 16 << 20;
const FIRST_BATCH: usize = 64;
const BATCH: usize = 256;
const INITIAL_ENTRIES: usize = FIRST_BATCH + BATCH * 4;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub version: Option<Version>,
    pub name: OsString,
    pub inode: u64,
    pub directory: bool,
    pub link: bool,
}
/// A Quick Look step follows display order, skipping directories in either direction.
/// The caller supplies entries from the current search, folder or Recent snapshot.
pub fn next_file(
    mut at: usize,
    by: i32,
    follow_links: bool,
    get: impl Fn(usize) -> Option<Entry>,
) -> Option<(usize, Entry)> {
    if by == 0 {
        return None;
    }
    loop {
        at = at.checked_add_signed(by as isize)?;
        let entry = get(at)?;
        if !entry.directory && (follow_links || !entry.link) {
            return Some((at, entry));
        }
    }
}
impl Entry {
    pub fn identity(&self) -> crate::selection::ItemIdentity<&OsStr> {
        crate::selection::ItemIdentity {
            location: &self.name,
            inode: self.inode,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Version(u64, u64, i64, i64);
impl Version {
    pub fn of(m: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self(m.dev(), m.ino(), m.ctime(), m.ctime_nsec())
    }
    #[cfg(not(target_os = "ios"))]
    /// The version of the file at `path`, whose metadata is `m`. On a
    /// phone, camera or share (GVfs), by its size and modified time: GVfs
    /// numbers files afresh as it likes, so a version from its numbers
    /// changed with nothing changed, and a thumbnail was made again.
    pub fn at(path: &Path, m: &fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        if crate::watch::gvfs(path) {
            Self(0, m.len(), m.mtime(), m.mtime_nsec())
        } else {
            Self::of(m)
        }
    }
    #[cfg(not(target_os = "ios"))]
    pub fn readable(path: &Path) -> Option<Self> {
        let m = fs::symlink_metadata(path).ok()?;
        rustix::fs::accessat(
            rustix::fs::CWD,
            path,
            rustix::fs::Access::READ_OK,
            rustix::fs::AtFlags::EACCESS,
        )
        .ok()?;
        Some(Self::at(path, &m))
    }
}

#[cfg(not(target_os = "ios"))]
/// The inode an item listed in `dir` as `name` is known by. On a phone,
/// camera or share (GVfs), a number from its name: GVfs numbers files
/// afresh as it likes, so its numbers made an item seem replaced (a rescan
/// faded it out and in, a selection dropped it, opening it refused it).
pub fn listed_inode(dir: &Path, name: &OsStr, inode: u64) -> u64 {
    if !crate::watch::gvfs(dir) {
        return inode;
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish().max(1)
}

/// Whether the item at `path`, now numbered `actual`, is the one listed as
/// `listed`: the same number, or on GVfs, whose numbers mean nothing
/// ([`listed_inode`]), the same name.
#[cfg(not(target_os = "ios"))]
pub fn listed_inode_matches(path: &Path, listed: u64, actual: u64) -> bool {
    listed == actual || crate::watch::gvfs(path)
}
pub fn list(
    path: &Path,
    hidden: bool,
    cancelled: impl FnMut() -> bool,
    publish: impl FnMut(Vec<Entry>) -> bool,
) -> io::Result<Vec<Entry>> {
    list_cached(path, hidden, cancelled, publish, &Default::default(), true)
}
#[derive(Default)]
pub struct WarmSet {
    pub names: std::collections::HashSet<OsString>,
    pub folders: std::collections::HashMap<OsString, Vec<Entry>>,
}
pub fn list_cached(
    path: &Path,
    hidden: bool,
    cancelled: impl FnMut() -> bool,
    publish: impl FnMut(Vec<Entry>) -> bool,
    warm: &WarmSet,
    stream: bool,
) -> io::Result<Vec<Entry>> {
    list_sorted(
        path,
        hidden,
        cancelled,
        publish,
        warm,
        if stream { INITIAL_ENTRIES } else { 0 },
    )
}

/// Read the directory without sorting, for callers that only need a few entries.
pub fn list_unsorted(
    path: &Path,
    hidden: bool,
    cancelled: impl FnMut() -> bool,
) -> io::Result<Vec<Entry>> {
    scan(path, hidden, cancelled, |_| true, &WarmSet::default(), 0).map(|(entries, _)| entries)
}

fn list_sorted(
    path: &Path,
    hidden: bool,
    mut cancelled: impl FnMut() -> bool,
    mut publish: impl FnMut(Vec<Entry>) -> bool,
    warm: &WarmSet,
    progress_limit: usize,
) -> io::Result<Vec<Entry>> {
    let (mut entries, small) = scan(
        path,
        hidden,
        &mut cancelled,
        &mut publish,
        warm,
        progress_limit,
    )?;
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    sort_by_name(&mut entries);
    if cancelled()
        || (progress_limit != 0 && small && !entries.is_empty() && !publish(entries.clone()))
    {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(entries)
}

#[cfg(not(target_os = "ios"))]
fn scan(
    path: &Path,
    hidden: bool,
    mut cancelled: impl FnMut() -> bool,
    mut publish: impl FnMut(Vec<Entry>) -> bool,
    warm: &WarmSet,
    progress_limit: usize,
) -> io::Result<(Vec<Entry>, bool)> {
    let mut all = Vec::new();
    let mut bytes = 0;
    let mut published = 0;
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, RawDir, open, statat};
    use std::mem::MaybeUninit;
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    // FAT makes its numbers up as items are looked at: a listing has others.
    let numbered = !rustix::fs::fstatfs(&fd).is_ok_and(|fs| {
        const FAT: u64 = 0x4d44;
        const EXFAT: u64 = 0x2011_bab0;
        [FAT, EXFAT].contains(&(fs.f_type as u64))
    });
    // First read stays small for an interactive prefix; subsequent reads amortize
    // directory syscalls. Retry long records with room for a full u16 record length.
    let mut first = [MaybeUninit::uninit(); 4096];
    let mut rest = Vec::new();
    let mut dir = RawDir::new(&fd, &mut first);
    let mut large_buffer = false;
    let mut needs_large = false;
    loop {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if !large_buffer && (needs_large || (!all.is_empty() && dir.is_buffer_empty())) {
            rest.resize(65544, MaybeUninit::uninit());
            dir = RawDir::new(&fd, &mut rest);
            large_buffer = true;
        }
        let Some(result) = dir.next() else {
            break;
        };
        let e = match result {
            Err(rustix::io::Errno::INTR) => continue,
            Err(rustix::io::Errno::INVAL) if !large_buffer => {
                needs_large = true;
                continue;
            }
            other => other?,
        };
        let name = OsStr::from_bytes(e.file_name().to_bytes());
        if name == "." || name == ".." || (!hidden && name.as_bytes().starts_with(b".")) {
            continue;
        }
        if crate::leftovers::is_under_way(name) {
            continue;
        }
        bytes += name.len();
        if bytes > MAX_NAME_BYTES || all.len() >= MAX_ENTRIES {
            return Err(io::Error::other("Directory exceeds the listing budget"));
        }
        let kind = match e.file_type() {
            FileType::Unknown => match statat(&fd, e.file_name(), AtFlags::SYMLINK_NOFOLLOW) {
                Ok(metadata) => FileType::from_raw_mode(metadata.st_mode),
                Err(rustix::io::Errno::NOENT) => continue,
                Err(error) => return Err(error.into()),
            },
            known => known,
        };
        let inode = match numbered {
            true => e.ino(),
            false => match statat(&fd, e.file_name(), AtFlags::SYMLINK_NOFOLLOW) {
                Ok(metadata) => metadata.st_ino,
                Err(rustix::io::Errno::NOENT) => continue,
                Err(_) => e.ino(),
            },
        };
        let item = Entry {
            version: warm
                .names
                .contains(name)
                .then(|| {
                    let path = path.join(name);
                    if let Some(children) = warm.folders.get(name)
                        && children.iter().any(|child| {
                            Version::readable(&path.join(&child.name)) != child.version
                        })
                    {
                        return None;
                    }
                    Version::readable(&path)
                })
                .flatten(),
            name: name.to_owned(),
            inode: listed_inode(path, name, inode),
            directory: kind == FileType::Directory,
            link: kind == FileType::Symlink,
        };
        all.push(item);
        if published < progress_limit
            && all.len() - published == if published == 0 { FIRST_BATCH } else { BATCH }
        {
            if !publish(all[published..].to_vec()) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            published = all.len();
        }
    }
    let small = published == 0;
    if !small
        && published < progress_limit
        && published < all.len()
        && !publish(all[published..].to_vec())
    {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok((all, small))
}

pub fn sort_by_name(entries: &mut [Entry]) {
    entries.sort_unstable_by(|a, b| compare_names(a, b, false));
}

pub(crate) fn compare_names(a: &Entry, b: &Entry, reversed: bool) -> Ordering {
    b.directory
        .cmp(&a.directory)
        .then_with(|| {
            a.name
                .as_bytes()
                .starts_with(b".")
                .cmp(&b.name.as_bytes().starts_with(b"."))
        })
        .then_with(|| {
            let order = natural(a.name.as_bytes(), b.name.as_bytes());
            if reversed { order.reverse() } else { order }
        })
}

pub fn natural(mut a: &[u8], mut b: &[u8]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let original = (a, b);
    while let (Some(&x), Some(&y)) = (a.first(), b.first()) {
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let na = a.iter().take_while(|c| c.is_ascii_digit()).count();
            let nb = b.iter().take_while(|c| c.is_ascii_digit()).count();
            let da = &a[..na];
            let db = &b[..nb];
            if na == nb {
                let cmp = da.cmp(db);
                if cmp != Ordering::Equal {
                    return cmp;
                }
                a = &a[na..];
                b = &b[nb..];
                continue;
            }
            let va = &da[da.iter().take_while(|&&c| c == b'0').count()..];
            let vb = &db[db.iter().take_while(|&&c| c == b'0').count()..];
            let cmp = va.len().cmp(&vb.len()).then_with(|| va.cmp(vb));
            if cmp != Ordering::Equal {
                return cmp;
            }
            a = &a[na..];
            b = &b[nb..];
        } else {
            let cmp = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
            if cmp != Ordering::Equal {
                return cmp;
            }
            a = &a[1..];
            b = &b[1..];
        }
    }
    a.len()
        .cmp(&b.len())
        .then_with(|| original.0.cmp(original.1))
}

#[cfg(all(test, not(target_os = "ios")))]
mod tests {
    use super::*;
    use crate::names::{label, matches_query};
    use std::os::unix::fs::{DirEntryExt, symlink};
    use tempfile::tempdir;
    #[test]
    fn preview_steps_follow_display_order_and_respect_provider_links() {
        let get = |i: usize| {
            Some(Entry {
                name: (*["z", "folder", "link", "a"].get(i)?).into(),
                inode: i as u64,
                version: None,
                directory: i == 1,
                link: i == 2,
            })
        };
        assert_eq!(next_file(0, 1, true, get).unwrap().0, 2);
        assert_eq!(next_file(0, 1, false, get).unwrap().0, 3);
        assert_eq!(next_file(3, -1, false, get).unwrap().0, 0);
        assert!(next_file(0, -1, false, get).is_none());
        assert!(next_file(3, 1, false, get).is_none());
        assert!(next_file(1, 0, false, get).is_none());
    }
    #[test]
    fn buffered_listing_matches_filesystem_types_and_native_names() {
        let d = tempdir().unwrap();
        fs::create_dir(d.path().join("folder")).unwrap();
        symlink("folder", d.path().join("link")).unwrap();
        for i in 0..300 {
            fs::write(d.path().join(format!("{i:03}{}", "a".repeat(252))), []).unwrap();
        }
        fs::write(d.path().join(OsStr::from_bytes(b".hidden\xff")), []).unwrap();
        let actual = list(d.path(), true, || false, |_| true).unwrap();
        let mut expected: std::collections::HashMap<_, _> = fs::read_dir(d.path())
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                let ty = e.file_type().unwrap();
                (e.file_name(), (e.ino(), ty.is_dir(), ty.is_symlink()))
            })
            .collect();
        for e in actual {
            assert_eq!(
                expected.remove(&e.name),
                Some((e.inode, e.directory, e.link))
            );
        }
        assert!(expected.is_empty());
    }
    #[test]
    fn streaming_is_bounded_and_returns_every_sorted_entry() {
        let dir = tempdir().unwrap();
        for n in 0..1500 {
            fs::write(dir.path().join(format!("item{n}")), []).unwrap();
        }
        let mut batches = Vec::new();
        let result = list(
            dir.path(),
            false,
            || false,
            |v| {
                batches.push(v.len());
                true
            },
        )
        .unwrap();
        assert_eq!(batches, [64, 256, 256, 256, 256]);
        assert_eq!(result.len(), 1500);
        assert_eq!(result.last().unwrap().name, "item1499");
        assert!(matches_query(OsStr::new("File ABC.txt"), "abc"));
        assert!(matches_query(OsStr::from_bytes(b"name\xff"), "\\xff"));
    }
    #[test]
    fn folders_first_and_dot_entries_last_within_each_group() {
        let d = tempdir().unwrap();
        for name in ["z-folder10", "z-folder2", ".a-folder"] {
            fs::create_dir(d.path().join(name)).unwrap();
        }
        for name in ["a-file10", "a-file2", ".a-file"] {
            fs::write(d.path().join(name), []).unwrap();
        }
        let items = list(d.path(), true, || false, |_| true).unwrap();
        let names: Vec<_> = items.iter().map(|e| label(&e.name)).collect();
        assert_eq!(
            names,
            [
                "z-folder2",
                "z-folder10",
                ".a-folder",
                "a-file2",
                "a-file10",
                ".a-file"
            ]
        );
        let visible = list(d.path(), false, || false, |_| true).unwrap();
        assert_eq!(visible.len(), 4);
        assert!(visible.iter().all(|e| !e.name.as_bytes().starts_with(b".")));
    }
    #[test]
    fn what_is_being_built_is_not_listed_until_it_is_done() {
        let d = tempdir().unwrap();
        let pid = std::process::id();
        for name in [
            format!(".jellyfiche-{pid}-0.part"),
            format!(".jellyfiche-extract-{pid}-aB1"),
            format!(".jellyfiche-{}-0.part", pid + 1),
            ".jellyfiche-notes".into(),
        ] {
            fs::write(d.path().join(name), []).unwrap();
        }
        let items = list(d.path(), true, || false, |_| true).unwrap();
        assert_eq!(items.len(), 2);
    }
    #[test]
    fn native_names_and_natural_order() {
        let d = tempdir().unwrap();
        for n in [
            b"file10".as_slice(),
            b"file2",
            b".hidden",
            b"bad\xff",
            b"bad\\xff",
        ] {
            fs::write(d.path().join(OsStr::from_bytes(n)), []).unwrap()
        }
        let items = list(d.path(), false, || false, |_| true).unwrap();
        let names: Vec<_> = items.iter().map(|e| label(&e.name)).collect();
        assert_eq!(names, ["bad\\\\xff", "bad\\xff", "file2", "file10"]);
        assert_eq!(label(OsStr::new("x\ny")), "x\\u{a}y");
    }
}

#[cfg(all(test, not(target_os = "ios")))]
mod listed_inode_tests {
    use super::{listed_inode, listed_inode_matches};
    use std::{ffi::OsStr, path::Path};

    #[test]
    fn on_a_phone_an_item_is_known_by_its_name_not_gvfs_numbers() {
        let phone = Path::new("/run/user/1000/gvfs/afc:host=0000/DCIM/101APPLE");
        let disk = Path::new("/home/me/Pictures");
        let name = OsStr::new("IMG_1071.HEIC");
        // GVfs numbered it 2004, then 3117: the same item either way.
        assert_eq!(
            listed_inode(phone, name, 2004),
            listed_inode(phone, name, 3117)
        );
        assert_ne!(
            listed_inode(phone, name, 2004),
            listed_inode(phone, OsStr::new("IMG_1072.HEIC"), 2004)
        );
        assert!(listed_inode_matches(&phone.join(name), 2004, 3117));
        // On a disk, its number is its identity.
        assert_eq!(listed_inode(disk, name, 2004), 2004);
        assert!(listed_inode_matches(&disk.join(name), 2004, 2004));
        assert!(!listed_inode_matches(&disk.join(name), 2004, 3117));
    }
}

use std::{fs, io, os::unix::fs::MetadataExt, path::Path};
/// What Properties lists, and for the top of a drive, its room, which the
/// Space row draws as a bar.
pub struct Details(pub Vec<(&'static str, String)>, pub Option<Space>);
/// "1.2 GB": decimal units, as GNOME shows sizes.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["kB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1000 {
        return format!("{bytes} {}", if bytes == 1 { "byte" } else { "bytes" });
    }
    let mut value = bytes as f64 / 1000.;
    let mut unit = 0;
    while value >= 999.95 && unit < UNITS.len() - 1 {
        value /= 1000.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
/// The year, month and day of `date`, "2026-12-24".
fn day_of(date: &str) -> Option<(&str, &'static str, &str)> {
    let mut fields = date.splitn(3, '-');
    let (year, month, day) = (fields.next()?, fields.next()?, fields.next()?);
    let month = MONTHS.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some((year, month, day.trim_start_matches('0')))
}
/// A list-view date: "14:05" today, "Yesterday", "Nov 15" this year, and
/// "Nov 15, 2024" before that, all in local time.
pub fn short_date(mtime: i64, now: i64) -> String {
    let parts = |t: i64| crate::linux::local_date(t).ok();
    let (Some(then), Some(today)) = (parts(mtime), parts(now)) else {
        return String::new();
    };
    let (date, time) = then.split_once('T').unwrap_or((&then, ""));
    if Some(date) == today.split_once('T').map(|(d, _)| d) {
        return time.get(..5).unwrap_or_default().into();
    }
    if parts(now - 86_400).is_some_and(|y| y.starts_with(date)) {
        return "Yesterday".into();
    }
    let Some((year, month, day)) = day_of(date) else {
        return date.into();
    };
    let month = &month[..3];
    match today.split('-').next() == Some(year) {
        true => format!("{month} {day}"),
        false => format!("{month} {day}, {year}"),
    }
}
/// A date in full, "December 24, 2026, 23:32", in local time.
fn full_date(mtime: i64) -> io::Result<String> {
    let then = crate::linux::local_date(mtime)?;
    let (date, time) = then.split_once('T').unwrap_or((&then, ""));
    Ok(match (day_of(date), time.get(..5)) {
        (Some((year, month, day)), Some(time)) => format!("{month} {day}, {year}, {time}"),
        _ => then.replace('T', " "),
    })
}
/// "1 item", "6,000 items"
pub fn items(n: usize) -> String {
    let word = crate::names::items_word(n);
    format!("{} {word}", grouped(n as u64))
}
/// "12,345": digits grouped in thousands.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
/// What a folder holds, counted so far or in full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total {
    pub bytes: u64,
    pub items: u64,
}
impl Total {
    pub fn describe(&self) -> String {
        format!("{}, {}", human_size(self.bytes), items(self.items as usize))
    }
}
/// A folder's size as Properties shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Measured {
    Counting(Total),
    Done(Total),
    Failed(String),
}
impl Measured {
    pub fn describe(&self) -> String {
        match self {
            Self::Counting(t) if t.items == 0 => "Counting…".into(),
            Self::Counting(t) => format!("{}…", t.describe()),
            Self::Done(t) if t.items == 0 => "Empty".into(),
            Self::Done(t) => t.describe(),
            Self::Failed(e) => format!("Couldn’t count — {e}"),
        }
    }
    /// The count alone, for the top of a drive, where Used gives the room
    /// it takes: "145,577 items".
    pub fn describe_items(&self) -> String {
        let items = |t: &Total| items(t.items as usize);
        match self {
            Self::Counting(t) if t.items == 0 => "Counting…".into(),
            Self::Counting(t) => format!("{}…", items(t)),
            Self::Done(t) if t.items == 0 => "Empty".into(),
            Self::Done(t) => items(t),
            Self::Failed(e) => format!("Couldn’t count — {e}"),
        }
    }
}
/// Adds up everything inside the folder at `path`: file sizes and the number
/// of items. Links are counted but not followed, and other drives mounted
/// inside are left out. `progress` sees running totals; returning false stops.
pub fn measure(
    path: &Path,
    inode: u64,
    mut progress: impl FnMut(Total) -> bool,
) -> io::Result<Total> {
    use rustix::fs::{self as sys, AtFlags, Mode, OFlags};
    let open = |parent: &fs::File, name: &std::ffi::OsStr| -> io::Result<fs::File> {
        Ok(fs::File::from(sys::openat(
            parent,
            name,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?))
    };
    let root = fs::File::from(sys::open(
        path,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let st = sys::fstat(&root)?;
    if st.st_ino != inode {
        return Err(io::Error::other("This item changed. Reopen Properties."));
    }
    let device = st.st_dev;
    let mut total = Total::default();
    // Each folder on the way to this one, with those in it still to be added:
    // open one inside another, never all of a folder's at once.
    let mut stack: Vec<(fs::File, Vec<std::ffi::OsString>)> = Vec::new();
    let mut next = Some(root);
    let mut last = std::time::Instant::now();
    loop {
        let Some(dir) = next.take() else {
            let Some((dir, folders)) = stack.last_mut() else {
                break;
            };
            match folders.pop().map(|name| open(dir, &name)) {
                Some(Ok(child)) => next = Some(child),
                // Too many are open: what's left out would be missing from it.
                Some(Err(e)) if e.raw_os_error() == Some(24) => return Err(e),
                Some(Err(_)) => {}
                None => drop(stack.pop()),
            }
            continue;
        };
        let mut folders = Vec::new();
        for entry in sys::Dir::read_from(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_bytes();
            if name == b"." || name == b".." {
                continue;
            }
            let name = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(name);
            let Ok(st) = sys::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
                continue;
            };
            total.items += 1;
            match sys::FileType::from_raw_mode(st.st_mode) {
                sys::FileType::Directory if st.st_dev == device => {
                    folders.push(name.to_owned());
                }
                sys::FileType::Directory => {}
                _ => total.bytes += st.st_size as u64,
            }
            if last.elapsed() >= std::time::Duration::from_millis(100) {
                last = std::time::Instant::now();
                if !progress(total) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
            }
        }
        stack.push((dir, folders));
    }
    Ok(total)
}
/// Adds up several items, as `measure` adds up one folder: each item
/// counts, a file by its size and a folder by everything in it. `progress`
/// sees running totals across all of them; returning false stops.
pub fn measure_many(
    items: &[(std::path::PathBuf, u64, bool)],
    mut progress: impl FnMut(Total) -> bool,
) -> io::Result<Total> {
    let mut total = Total::default();
    for (path, inode, directory) in items {
        total.items += 1;
        if *directory {
            let before = total;
            let inside = measure(path, *inode, |t| {
                progress(Total {
                    bytes: before.bytes + t.bytes,
                    items: before.items + t.items,
                })
            })?;
            total.bytes += inside.bytes;
            total.items += inside.items;
        } else {
            let m = fs::symlink_metadata(path)?;
            if m.ino() != *inode {
                return Err(io::Error::other("An item changed. Reopen Properties."));
            }
            if m.is_file() {
                total.bytes += m.len();
            }
        }
        if !progress(total) {
            return Err(io::ErrorKind::Interrupted.into());
        }
    }
    Ok(total)
}
/// What several items are, for Properties: how many folders and files, where
/// they are, and the room left there.
pub fn read_many(location: &Path, folders: usize, files: usize) -> Details {
    let count = |n: usize, one: &str, many: &str| {
        format!("{} {}", grouped(n as u64), if n == 1 { one } else { many })
    };
    let kinds = match (folders, files) {
        (0, n) => count(n, "file", "files"),
        (n, 0) => count(n, "folder", "folders"),
        (d, f) => format!(
            "{} and {}",
            count(d, "folder", "folders"),
            count(f, "file", "files")
        ),
    };
    let mut rows = vec![
        ("Selected", kinds),
        (
            "Location",
            crate::names::label(crate::outside::shown(location).as_os_str()),
        ),
    ];
    if let Ok(space) = space(location) {
        rows.push(("Free", human_size(space.free)));
    }
    Details(rows, None)
}
/// A drive's room, as its filesystem reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub used: u64,
    pub free: u64,
}
impl Space {
    /// "273.0 GB free of 2.0 TB": what's left, against the drive's size;
    /// what's used is the difference, which the bar shows.
    pub fn describe(&self) -> String {
        format!(
            "{} free of {}",
            human_size(self.free),
            human_size(self.total)
        )
    }
}
/// The room on the drive holding `path`. Used is what the filesystem has
/// given out, which on btrfs and the like counts shared and compressed data
/// once, unlike adding up file sizes; free is what this user may still use.
pub fn space(path: &Path) -> io::Result<Space> {
    let st = rustix::fs::statvfs(path)?;
    let unit = st.f_frsize;
    Ok(Space {
        total: st.f_blocks.saturating_mul(unit),
        used: st.f_blocks.saturating_sub(st.f_bfree).saturating_mul(unit),
        free: st.f_bavail.saturating_mul(unit),
    })
}
/// Whether `path` is the top of a drive: the root, or a folder on another
/// drive than its parent.
fn drive_root(path: &Path, m: &fs::Metadata) -> bool {
    match path.parent() {
        None => true,
        Some(parent) => fs::metadata(parent).is_ok_and(|p| p.dev() != m.dev()),
    }
}
pub fn read(path: &Path, inode: u64) -> io::Result<Details> {
    let m = fs::symlink_metadata(path)?;
    if m.ino() != inode {
        return Err(io::Error::other("This item changed. Reopen Properties."));
    }
    let mut rows = vec![
        (
            "Kind",
            if m.is_symlink() {
                "Symbolic link"
            } else if m.is_dir() {
                "Folder"
            } else if m.is_file() {
                "File"
            } else {
                "Special file"
            }
            .into(),
        ),
        (
            "Location",
            crate::names::label(crate::outside::shown(path.parent().unwrap_or(path)).as_os_str()),
        ),
    ];
    if m.is_file() {
        rows.push((
            "Size",
            if m.len() < 1000 {
                human_size(m.len())
            } else {
                format!("{} ({} bytes)", human_size(m.len()), grouped(m.len()))
            },
        ));
    }
    if m.is_symlink() {
        rows.push((
            "Link target",
            crate::names::label(fs::read_link(path)?.as_os_str()),
        ));
    }
    // The drive's room: at the top of a drive, how much of it is used, as
    // its filesystem counts it; for everything, how much is free there.
    let mut drive = None;
    if !m.is_symlink()
        && let Ok(space) = space(path)
    {
        if m.is_dir() && drive_root(path, &m) {
            // One row, drawn as the drive's bar: its size, used and free.
            rows.push(("Space", space.describe()));
            drive = Some(space);
        } else {
            rows.push(("Free", human_size(space.free)));
        }
    }
    rows.push(("Modified", full_date(m.mtime())?));
    let bits = m.mode();
    let rwx: String = (0..9)
        .map(|i| {
            if bits & (1 << (8 - i)) != 0 {
                ['r', 'w', 'x'][i % 3]
            } else {
                '-'
            }
        })
        .collect();
    rows.push(("Permissions", format!("{rwx} ({:04o})", bits & 0o7777)));
    let owner = crate::linux::user_name(m.uid()).unwrap_or_else(|| format!("user {}", m.uid()));
    let group = crate::linux::group_name(m.gid()).unwrap_or_else(|| format!("group {}", m.gid()));
    // Someone's own group has their name.
    rows.push(match owner == group {
        true => ("Owner and group", owner),
        false => ("Owner and group", format!("{owner}, {group}")),
    });
    Ok(Details(rows, drive))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_dates_are_short_and_relative() {
        let now = 1_763_200_000; // 2025-11-15, midday UTC
        let today = short_date(now - 60, now);
        assert_eq!(today.len(), 5, "{today}");
        assert_eq!(short_date(now - 86_400, now), "Yesterday");
        let earlier = short_date(now - 40 * 86_400, now);
        assert!(
            earlier.starts_with("Oct ") || earlier.starts_with("Sep "),
            "{earlier}"
        );
        assert!(short_date(now - 400 * 86_400, now).ends_with(", 2024"));
        let full = full_date(now).unwrap();
        assert!(full.starts_with("November 1"), "{full}");
        assert!(full.contains(", 2025, "), "{full}");
    }
    #[test]
    fn sizes_read_like_gnome() {
        assert_eq!(human_size(0), "0 bytes");
        assert_eq!(human_size(1), "1 byte");
        assert_eq!(human_size(999), "999 bytes");
        assert_eq!(human_size(1000), "1.0 kB");
        assert_eq!(human_size(1_234_567), "1.2 MB");
        assert_eq!(human_size(999_999_999), "1.0 GB");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(999), "999");
    }
    #[test]
    fn several_items_add_up_together() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        fs::create_dir_all(a.join("inner")).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("inner/x"), vec![0; 1000]).unwrap();
        fs::write(b.join("y"), vec![0; 500]).unwrap();
        let loose = d.path().join("loose.bin");
        fs::write(&loose, vec![0; 250]).unwrap();
        let ino = |p: &Path| fs::metadata(p).unwrap().ino();
        let items = [
            (a.clone(), ino(&a), true),
            (b.clone(), ino(&b), true),
            (loose.clone(), ino(&loose), false),
        ];
        let mut seen = Vec::new();
        let total = measure_many(&items, |t| {
            seen.push(t);
            true
        })
        .unwrap();
        // The three chosen, plus inner, x and y inside them.
        assert_eq!(
            total,
            Total {
                bytes: 1750,
                items: 6
            }
        );
        // Running totals only ever grow.
        assert!(
            seen.windows(2)
                .all(|w| w[1].bytes >= w[0].bytes && w[1].items >= w[0].items)
        );
        let details = read_many(d.path(), 2, 1);
        assert_eq!(details.0[0], ("Selected", "2 folders and 1 file".into()));
    }
    #[test]
    fn folder_totals_count_contents_without_following_links() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("album");
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("a"), vec![0; 1500]).unwrap();
        fs::write(root.join("nested/b"), vec![0; 500]).unwrap();
        std::os::unix::fs::symlink("/usr", root.join("link")).unwrap();
        let ino = fs::metadata(&root).unwrap().ino();
        let total = measure(&root, ino, |_| true).unwrap();
        // a, nested, nested/b and the link itself; the link's target is not walked.
        assert_eq!(total.items, 4);
        assert_eq!(
            total.bytes,
            2000 + fs::symlink_metadata(root.join("link")).unwrap().len()
        );
        assert_eq!(
            total.describe(),
            format!("{}, 4 items", human_size(total.bytes))
        );
        assert!(measure(&root, ino + 1, |_| true).is_err());
    }
    #[test]
    fn reports_link_and_refuses_replaced_entry() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("shortcut");
        std::os::unix::fs::symlink("missing", &link).unwrap();
        let ino = fs::symlink_metadata(&link).unwrap().ino();
        let details = read(&link, ino).unwrap();
        assert!(
            details
                .0
                .iter()
                .any(|(key, val)| *key == "Link target" && val == "missing")
        );
        fs::rename(&link, dir.path().join("old")).unwrap();
        fs::write(&link, b"new").unwrap();
        assert!(read(&link, ino).is_err());
    }
    #[test]
    fn properties_show_the_drive_s_room() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("a.txt");
        fs::write(&file, b"hello").unwrap();
        let space = space(d.path()).unwrap();
        assert!(space.total > 0 && space.used <= space.total && space.free <= space.total);
        // An item inside a drive says how much its drive has free; it isn't
        // the drive's top, so it doesn't show the drive's bar.
        let rows = read(&file, fs::metadata(&file).unwrap().ino()).unwrap().0;
        assert!(rows.iter().any(|(name, _)| *name == "Free"));
        assert!(!rows.iter().any(|(name, _)| *name == "Space"));
        // The root is the top of its drive: one Space row, drawn as a bar of
        // how much is used, with used and free at its ends.
        let root = std::path::Path::new("/");
        let details = read(root, fs::metadata(root).unwrap().ino()).unwrap();
        assert!(details.0.iter().any(|(name, _)| *name == "Space"));
        assert!(
            !details.0.iter().any(|(name, _)| *name == "Free"),
            "free is in the bar"
        );
        assert!(details.1.is_some_and(|s| s.total > 0));
        assert_eq!(
            Space {
                total: 2_000_000_000_000,
                used: 1_727_000_000_000,
                free: 273_000_000_000
            }
            .describe(),
            "273.0 GB free of 2.0 TB"
        );
        // There, the contents are counted, not sized: Used gives the room.
        let total = Total {
            bytes: 2_240_000_000_000,
            items: 145_577,
        };
        assert_eq!(Measured::Done(total).describe_items(), "145,577 items");
        assert_eq!(Measured::Counting(total).describe_items(), "145,577 items…");
    }
}

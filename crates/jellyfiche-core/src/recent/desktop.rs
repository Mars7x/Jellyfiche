//! Linux desktop history sources and their XBEL storage.
use super::{Item, newest};
use crate::catalog::Version;
use std::{
    collections::HashSet,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 16 << 20;

/// The desktop's shared history file.
pub fn file() -> Option<PathBuf> {
    crate::dirs::data_dir().map(|d| d.join("recently-used.xbel"))
}

/// The recent local files in `file` that still exist, newest first; with a
/// maximum age, only those used within it.
pub fn load(file: &Path, now: i64, max_age_days: Option<u32>) -> io::Result<Vec<Item>> {
    let list = read(file, oldest_allowed(now, max_age_days))?;
    Ok(public_items(list.items, &list.private_paths))
}

fn oldest_allowed(now: i64, days: Option<u32>) -> Option<i64> {
    days.map(|days| now.saturating_sub(i64::from(days) * 86_400))
}

fn read(file: &Path, oldest: Option<i64>) -> io::Result<HistoryFile> {
    let mut text = String::new();
    match std::fs::File::open(file) {
        Ok(f) => f.take(MAX_BYTES + 1).read_to_string(&mut text)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(HistoryFile::default()),
        Err(e) => return Err(e),
    };
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("The recent files list is too large"));
    }
    Ok(parse(&text, oldest))
}
/// Watches the history files in `lists` and the folder `downloads`, for
/// Recent to read again when they change: each list's folder is watched for
/// that file alone, as other apps replace it whole.
pub fn watch(
    lists: &[PathBuf],
    downloads: Option<&Path>,
) -> Option<(notify::RecommendedWatcher, async_channel::Receiver<()>)> {
    use notify::{EventKind, RecursiveMode, Watcher};
    let (tx, rx) = async_channel::bounded(1);
    let files = lists.to_vec();
    let arrivals = downloads.map(Path::to_path_buf);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        let relevant = event.paths.iter().any(|p| {
            files.contains(p) || arrivals.as_deref().is_some_and(|d| p.parent() == Some(d))
        });
        if relevant {
            let _ = tx.try_send(());
        }
    })
    .ok()?;
    let mut folders: Vec<&Path> = lists.iter().filter_map(|l| l.parent()).collect();
    folders.extend(downloads);
    folders.sort();
    folders.dedup();
    for folder in folders {
        // A folder that isn't there yet simply isn't watched.
        let _ = watcher.watch(folder, RecursiveMode::NonRecursive);
    }
    Some((watcher, rx))
}
/// How far back Downloads counts as recent, at most.
const DOWNLOAD_DAYS: i64 = 30;
/// Every history to read: the desktop's own, and each Flatpak app's, kept
/// in its sandbox (a Flatpak browser records its downloads there). The
/// desktop's comes first; it is the one Jellyfiche writes. Include existing data
/// directories before their first history write so Recent can watch them.
pub fn histories(home: &Path) -> Vec<PathBuf> {
    let mut lists: Vec<PathBuf> = file().into_iter().collect();
    if let Ok(apps) = std::fs::read_dir(home.join(".var/app")) {
        let mut sandboxed: Vec<PathBuf> = apps
            .flatten()
            .map(|app| app.path().join("data"))
            .filter(|data| data.is_dir())
            .map(|data| data.join("recently-used.xbel"))
            .collect();
        sandboxed.sort();
        lists.extend(sandboxed);
    }
    lists
}
/// Files that arrived in `dir` lately: neither hidden nor still
/// downloading, newer than `oldest`, by when they were made there.
fn arrivals(dir: &Path, oldest: i64) -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            let partial = [".part", ".crdownload", ".download", ".partial", ".tmp"]
                .iter()
                .any(|end| text.ends_with(end));
            if text.starts_with('.') || partial {
                return None;
            }
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let made = meta.created().or_else(|_| meta.modified()).ok()?;
            let when = made.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
            (when >= oldest).then(|| Item {
                version: Some(Version::at(&entry.path(), &meta)),
                path: entry.path(),
                inode: meta.ino(),
                directory: false,
                link: false,
                when,
                downloaded: true,
                captured: false,
            })
        })
        .collect()
}
/// Recent files from every history in `lists` and from `downloads`, newest
/// first, each once, at its latest use. Only the first list must be
/// readable; the others are skipped if they can't be.
pub fn gather(
    lists: &[PathBuf],
    downloads: Option<&Path>,
    now: i64,
    max_age_days: Option<u32>,
) -> io::Result<Vec<Item>> {
    let oldest = oldest_allowed(now, max_age_days);
    let mut history = HistoryFile::default();
    for (index, list) in lists.iter().enumerate() {
        match read(list, oldest) {
            Ok(list) => {
                history.items.extend(list.items);
                history.private_paths.extend(list.private_paths);
            }
            Err(error) if index == 0 => return Err(error),
            Err(_) => {}
        }
    }
    if let Some(dir) = downloads {
        let oldest_download = now.saturating_sub(DOWNLOAD_DAYS * 86_400);
        history.items.extend(arrivals(
            dir,
            oldest.map_or(oldest_download, |age| age.max(oldest_download)),
        ));
    }
    Ok(public_items(history.items, &history.private_paths))
}

fn public_items(mut items: Vec<Item>, private_paths: &HashSet<PathBuf>) -> Vec<Item> {
    items.retain(|item| !private_paths.contains(&item.path));
    newest(items)
}

#[derive(Default)]
struct HistoryFile {
    items: Vec<Item>,
    private_paths: HashSet<PathBuf>,
}

fn parse(text: &str, oldest: Option<i64>) -> HistoryFile {
    let mut list = HistoryFile::default();
    for entry in text.split("<bookmark ").skip(1) {
        let Some((tag, _)) = entry.split_once('>') else {
            continue;
        };
        let private = entry.split('<').skip(1).any(|element| {
            element
                .split(|c: char| c == '/' || c == '>' || c.is_ascii_whitespace())
                .next()
                .is_some_and(|name| name.rsplit(':').next() == Some("private"))
        });
        let when = if private {
            // Private entries suppress the path across every history source,
            // even if their own timestamp is absent or outside the age limit.
            None
        } else {
            let newest = ["visited", "modified", "added"]
                .into_iter()
                .filter_map(|a| raw_attribute(tag, a).and_then(timestamp))
                .max();
            let Some(when) = newest.filter(|&when| oldest.is_none_or(|cutoff| when >= cutoff))
            else {
                continue;
            };
            Some(when)
        };
        let Some(path) = attribute(tag, "href")
            .and_then(|h| url::Url::parse(&h).ok())
            .filter(|u| u.scheme() == "file")
            .and_then(|u| u.to_file_path().ok())
        else {
            continue;
        };
        let Some(when) = when else {
            list.private_paths.insert(path);
            continue;
        };
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let (latest, meaningful) = latest_apps(entry);
        // Recent includes folders extracted by Jellyfiche (or by Aera, as it
        // was called) from an archive.
        let own = |app: &str| app == "Jellyfiche" || app == crate::formerly::OLD_APP;
        if meta.is_dir() && !latest.as_deref().is_some_and(own) {
            continue;
        }
        list.items.push(Item {
            downloaded: latest.as_deref().is_some_and(browser),
            captured: meaningful
                .as_deref()
                .is_some_and(|app| capture_tool(app, &path)),
            version: Some(Version::at(&path, &meta)),
            path,
            inode: meta.ino(),
            directory: meta.is_dir(),
            link: meta.file_type().is_symlink(),
            when,
        });
    }
    list
}

/// Find the last app overall and the last actual opener in one pass. Portals
/// that hand a file to another app do not count as opening a captured file.
fn latest_apps(entry: &str) -> (Option<String>, Option<String>) {
    let body = &entry[..entry.find("</bookmark>").unwrap_or(entry.len())];
    let mut latest = None;
    let mut meaningful = None;
    for app in body.split("<bookmark:application ").skip(1) {
        let Some((tag, _)) = app.split_once('>') else {
            continue;
        };
        let Some(when) = raw_attribute(tag, "modified").and_then(timestamp) else {
            continue;
        };
        let Some(name) = attribute(tag, "name") else {
            continue;
        };
        if !name.starts_with("xdg-desktop-portal")
            && meaningful
                .as_ref()
                .is_none_or(|(previous, _)| when >= *previous)
        {
            meaningful = Some((when, name.clone()));
        }
        if latest
            .as_ref()
            .is_none_or(|(previous, _)| when >= *previous)
        {
            latest = Some((when, name));
        }
    }
    (latest.map(|(_, app)| app), meaningful.map(|(_, app)| app))
}

/// Whether `app` is a screenshot or screencast tool, for `path`. GNOME
/// Shell records screenshots under its own name, which it also uses for
/// files opened from its search: those it took are named, or kept, as
/// screenshots and screencasts.
fn capture_tool(app: &str, path: &Path) -> bool {
    let app = app.to_lowercase();
    if app == "gnome-shell" {
        let named = |p: Option<&std::ffi::OsStr>, words: &[&str]| {
            p.is_some_and(|n| {
                let n = n.to_string_lossy().to_lowercase();
                words.iter().any(|w| n.starts_with(w))
            })
        };
        return named(path.file_name(), &["screenshot", "screencast"])
            || named(
                path.parent().and_then(Path::file_name),
                &["screenshots", "screencasts"],
            );
    }
    [
        "screencast",
        "screenshot",
        "spectacle",
        "flameshot",
        "ksnip",
        "kooha",
        "obsproject",
    ]
    .iter()
    .any(|tool| app.contains(tool))
}
/// Whether an app recording a file is a web browser, which records the
/// files it downloads.
fn browser(app: &str) -> bool {
    let app = app.to_lowercase();
    app == "web"
        || [
            "firefox",
            "chrom",
            "brave",
            "vivaldi",
            "librewolf",
            "epiphany",
            "edge",
            "opera",
            "floorp",
            "zen",
        ]
        .iter()
        .any(|name| app.contains(name))
}
fn raw_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.match_indices(name).find_map(|(start, _)| {
        if start != 0 && tag.as_bytes()[start - 1] != b' ' {
            return None;
        }
        let value = tag[start + name.len()..].strip_prefix("=\"")?;
        value.split_once('"').map(|(value, _)| value)
    })
}

/// An attribute's value in a tag's text, its XML escapes undone.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let value = raw_attribute(tag, name)?;
    if !value.contains('&') {
        return Some(value.to_owned());
    }
    Some(
        value
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}
/// Seconds since 1970 for an ISO 8601 UTC time such as
/// "2026-11-22T09:30:00.123456Z".
fn timestamp(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !text.ends_with('Z') {
        return None;
    }
    let n = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (hh, mm, ss) = (n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    // Days from 1970-01-01 in the proleptic Gregorian calendar.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}
/// An ISO 8601 UTC time, as the history file writes them.
fn iso(t: i64) -> String {
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // Civil date from days since 1970 (the inverse of `timestamp`).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000000Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
}
/// Notes that Jellyfiche opened `opened`, in the shared history `file`, as GTK
/// apps do: a new entry, or a later visit to one already there. The file
/// is replaced whole, so a crash leaves the old list or the new.
pub fn record(file: &Path, opened: &Path, mime: &str, now: i64) -> io::Result<()> {
    use std::io::Write;
    let href = url::Url::from_file_path(opened)
        .map_err(|()| io::Error::other("Only local files are remembered"))?
        .to_string();
    let mut text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xbel version=\"1.0\"\n      \
             xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n      \
             xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n>\n</xbel>\n",
        ),
        Err(e) => return Err(e),
    };
    if text.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("The recent files list is too large"));
    }
    let t = iso(now);
    let tag = format!("<bookmark href=\"{}\"", escape(&href));
    if let Some(start) = text.find(&tag) {
        // Seen before: this is a new visit.
        let end = start
            + text[start..]
                .find('>')
                .ok_or_else(|| io::Error::other("Broken list"))?;
        let mut head = text[start..end].to_owned();
        for attribute in ["modified", "visited"] {
            let key = format!(" {attribute}=\"");
            if let Some(i) = head.find(&key) {
                let from = i + key.len();
                if let Some(len) = head[from..].find('"') {
                    head.replace_range(from..from + len, &t);
                }
            } else {
                head.push_str(&format!("{key}{t}\""));
            }
        }
        text.replace_range(start..end, &head);
        mark_jellyfiche(&mut text, start, &t);
    } else {
        let close = text
            .rfind("</xbel>")
            .ok_or_else(|| io::Error::other("Unrecognised recent files list"))?;
        let entry = format!(
            "  {tag} added=\"{t}\" modified=\"{t}\" visited=\"{t}\">\n    <info>\n      \
             <metadata owner=\"http://freedesktop.org\">\n        \
             <mime:mime-type type=\"{mime}\"/>\n        <bookmark:applications>\n          \
             <bookmark:application name=\"Jellyfiche\" exec=\"&apos;jellyfiche %u&apos;\" \
             modified=\"{t}\" count=\"1\"/>\n        </bookmark:applications>\n      \
             </metadata>\n    </info>\n  </bookmark>\n",
            mime = escape(mime)
        );
        text.insert_str(close, &entry);
    }
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(file).map_err(|e| e.error)?;
    Ok(())
}
/// Names Jellyfiche as the latest app to use the history entry at `start`, as
/// apps do on each visit, so the file's last use reads as Jellyfiche's opening it
/// (not, say, the screenshot tool that made it): Jellyfiche's own line is updated,
/// or added when another app put the file in the list.
fn mark_jellyfiche(text: &mut String, start: usize, t: &str) {
    let Some(len) = text[start..].find("</bookmark>") else {
        return;
    };
    let entry = start..start + len;
    let mine = "<bookmark:application name=\"Jellyfiche\"";
    if let Some(i) = text[entry.clone()].find(mine) {
        let from = entry.start + i;
        let Some(tag_len) = text[from..entry.end].find('>') else {
            return;
        };
        let mut tag = text[from..from + tag_len].to_owned();
        let count = attribute(&format!(" {tag}"), "count")
            .and_then(|c| c.parse::<u64>().ok())
            .unwrap_or(0)
            + 1;
        for (key, value) in [("modified", t.to_owned()), ("count", count.to_string())] {
            let key = format!(" {key}=\"");
            if let Some(k) = tag.find(&key) {
                let at = k + key.len();
                if let Some(n) = tag[at..].find('"') {
                    tag.replace_range(at..at + n, &value);
                }
            }
        }
        text.replace_range(from..from + tag_len, &tag);
    } else if let Some(i) = text[entry.clone()].find("</bookmark:applications>") {
        let line = format!(
            "  <bookmark:application name=\"Jellyfiche\" exec=\"&apos;jellyfiche %u&apos;\" \
             modified=\"{t}\" count=\"1\"/>\n        "
        );
        text.insert_str(entry.start + i, &line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str, oldest: Option<i64>) -> Vec<Item> {
        let list = parse(text, oldest);
        public_items(list.items, &list.private_paths)
    }

    fn activity(item: &Item) -> &str {
        if item.captured {
            "Captured"
        } else if item.downloaded {
            "Downloaded"
        } else {
            "Opened"
        }
    }

    #[test]
    fn times_read_as_utc_seconds() {
        assert_eq!(timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            timestamp("2026-11-22T09:30:00.123456Z"),
            Some(1_795_339_800)
        );
        assert_eq!(timestamp("2024-02-29T12:00:00Z"), Some(1_709_208_000));
        assert_eq!(timestamp("2026-13-01T00:00:00Z"), None);
        assert_eq!(timestamp("yesterday"), None);
    }

    #[test]
    fn age_limits_and_private_entries_apply_across_sources() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = dir.path().join("Downloads");
        std::fs::create_dir(&downloads).unwrap();
        let private = downloads.join("private.txt");
        let old = dir.path().join("old.txt");
        let visible = dir.path().join("visible.txt");
        for path in [&private, &old, &visible] {
            std::fs::write(path, "").unwrap();
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let entry = |path: &Path, time: i64, metadata: &str| {
            let uri = url::Url::from_file_path(path).unwrap();
            let time = iso(time);
            format!("<bookmark href=\"{uri}\" modified=\"{time}\">{metadata}</bookmark>")
        };
        let desktop = dir.path().join("desktop.xbel");
        let sandbox = dir.path().join("sandbox.xbel");
        let old_time = now - 5 * 86_400;
        std::fs::write(
            &desktop,
            format!(
                "<xbel>{}{}</xbel>",
                entry(&private, now, ""),
                entry(&old, old_time, "")
            ),
        )
        .unwrap();
        std::fs::write(
            &sandbox,
            format!(
                "<xbel>{}{}</xbel>",
                entry(
                    &private,
                    old_time,
                    "<info><metadata><bookmark:private/></metadata></info>"
                ),
                entry(&visible, now, "")
            ),
        )
        .unwrap();
        let items = gather(&[desktop, sandbox], Some(&downloads), now, Some(1)).unwrap();
        assert_eq!(
            items.into_iter().map(|item| item.path).collect::<Vec<_>>(),
            [visible]
        );
    }
    #[test]
    fn recent_files_are_the_existing_local_ones_newest_first() {
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join("old & new.txt");
        let new = d.path().join("photo.jpg");
        std::fs::write(&old, "").unwrap();
        std::fs::write(&new, "").unwrap();
        let uri = |p: &Path| {
            url::Url::from_file_path(p)
                .unwrap()
                .to_string()
                .replace('&', "&amp;")
        };
        let xbel = format!(
            r#"<?xml version="1.0"?>
<xbel version="1.0">
  <bookmark href="{}" added="2026-11-01T10:00:00Z" modified="2026-11-01T10:00:00Z" visited="2026-11-20T08:00:00Z">
    <info/>
  </bookmark>
  <bookmark href="{}" added="2026-11-21T10:00:00Z" modified="2026-11-21T10:00:00Z" visited="2026-11-21T10:00:00Z"/>
  <bookmark href="{}" added="2026-11-22T10:00:00Z" modified="2026-11-22T10:00:00Z" visited="2026-11-22T10:00:00Z"/>
  <bookmark href="sftp://host/file.txt" added="2026-11-22T11:00:00Z" modified="2026-11-22T11:00:00Z" visited="2026-11-22T11:00:00Z"/>
</xbel>"#,
            uri(&old),
            uri(&new),
            uri(&d.path().join("gone.txt")),
        );
        let items = parsed(&xbel, None);
        // The deleted file and the remote one are left out; the visit counts
        // as the latest use.
        assert_eq!(
            items.iter().map(|i| i.path.clone()).collect::<Vec<_>>(),
            [new.clone(), old.clone()]
        );
        assert_eq!(items[1].when, timestamp("2026-11-20T08:00:00Z").unwrap());
        // Kept only as long as GNOME keeps history.
        let items = parsed(&xbel, timestamp("2026-11-21T00:00:00Z"));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, new);
    }
    #[test]
    fn the_only_folders_listed_are_ones_jellyfiche_extracted() {
        let d = tempfile::tempdir().unwrap();
        let list = d.path().join("recently-used.xbel");
        let made = d.path().join("New Folder");
        let extracted = d.path().join("photos");
        std::fs::create_dir(&made).unwrap();
        std::fs::create_dir(&extracted).unwrap();
        let day = timestamp("2026-11-20T08:00:00Z").unwrap();
        // Another app records a folder it made.
        let made_uri = url::Url::from_file_path(&made).unwrap();
        std::fs::write(
            &list,
            format!(
                "<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n<bookmark href=\"{made_uri}\" \
                 added=\"{t}\" modified=\"{t}\" visited=\"{t}\"><info><metadata>\
                 <bookmark:applications><bookmark:application name=\"Files\" \
                 exec=\"nautilus\" modified=\"{t}\" count=\"1\"/></bookmark:applications>\
                 </metadata></info></bookmark>\n</xbel>\n",
                t = iso(day)
            ),
        )
        .unwrap();
        assert!(
            load(&list, day, None).unwrap().is_empty(),
            "a folder made isn't listed"
        );
        // Jellyfiche records the folder an archive became.
        record(&list, &extracted, "inode/directory", day + 60).unwrap();
        let items = load(&list, day, None).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, extracted);
        assert!(items[0].directory);
    }
    #[test]
    fn opened_files_are_added_then_revisited() {
        let d = tempfile::tempdir().unwrap();
        let list = d.path().join("share/recently-used.xbel");
        let photo = d.path().join("Lisbon & Porto.jpg");
        std::fs::write(&photo, b"x").unwrap();
        let day = timestamp("2026-11-20T08:00:00Z").unwrap();
        assert_eq!(iso(day), "2026-11-20T08:00:00.000000Z");
        // No list yet: one is made, with the file in it.
        record(&list, &photo, "image/jpeg", day).unwrap();
        let items = load(&list, day, None).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].path.clone(), items[0].when), (photo.clone(), day));
        // Opened again later: the same entry, a later visit.
        record(&list, &photo, "image/jpeg", day + 3600).unwrap();
        let items = load(&list, day, None).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].when, day + 3600);
        let text = std::fs::read_to_string(&list).unwrap();
        assert_eq!(text.matches("<bookmark ").count(), 1);
        assert!(text.contains("<mime:mime-type type=\"image/jpeg\"/>"));
        // Another app's entries stay as they were.
        let other = d.path().join("notes.txt");
        std::fs::write(&other, b"x").unwrap();
        record(&list, &other, "text/plain", day + 7200).unwrap();
        let names: Vec<_> = load(&list, day, None)
            .unwrap()
            .into_iter()
            .map(|i| i.path)
            .collect();
        assert_eq!(names, [other, photo]);
    }
    #[test]
    fn opening_a_capture_in_jellyfiche_makes_it_opened() {
        let d = tempfile::tempdir().unwrap();
        let shots = d.path().join("Screenshots");
        std::fs::create_dir(&shots).unwrap();
        let shot = shots.join("Screenshot From 2026-11-25 03-13-37.png");
        std::fs::write(&shot, b"x").unwrap();
        let list = d.path().join("recently-used.xbel");
        let uri = url::Url::from_file_path(&shot).unwrap();
        std::fs::write(
            &list,
            format!(
                "<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n  <bookmark href=\"{uri}\" \
                 added=\"2026-11-25T09:00:00Z\" modified=\"2026-11-25T09:00:00Z\" \
                 visited=\"2026-11-25T09:00:00Z\">\n    <info>\n      <metadata>\n        \
                 <bookmark:applications>\n          <bookmark:application name=\"gnome-shell\" \
                 exec=\"&apos;gnome-shell %u&apos;\" modified=\"2026-11-25T09:00:00Z\" \
                 count=\"1\"/>\n        </bookmark:applications>\n      </metadata>\n    \
                 </info>\n  </bookmark>\n</xbel>\n"
            ),
        )
        .unwrap();
        let start = timestamp("2026-11-25T09:00:00Z").unwrap();
        let verb = |list: &Path| {
            let items = load(list, start, None).unwrap();
            activity(&items[0]).to_owned()
        };
        assert!(verb(&list).starts_with("Captured"));
        // Opened from Jellyfiche: Jellyfiche is now the last app to use it.
        record(&list, &shot, "image/png", start + 600).unwrap();
        assert!(verb(&list).starts_with("Opened"), "{}", verb(&list));
        let text = std::fs::read_to_string(&list).unwrap();
        assert_eq!(text.matches("name=\"Jellyfiche\"").count(), 1);
        // Opened again: Jellyfiche's own line is updated, not repeated.
        record(&list, &shot, "image/png", start + 1200).unwrap();
        let text = std::fs::read_to_string(&list).unwrap();
        assert_eq!(text.matches("name=\"Jellyfiche\"").count(), 1);
        assert!(text.contains("count=\"2\""));
        assert!(verb(&list).starts_with("Opened"));
    }
    #[test]
    fn screenshots_and_screencasts_are_captured_until_opened() {
        let d = tempfile::tempdir().unwrap();
        let shots = d.path().join("Screenshots");
        let casts = d.path().join("Screencasts");
        std::fs::create_dir(&shots).unwrap();
        std::fs::create_dir(&casts).unwrap();
        let shot = shots.join("Screenshot From 2026-11-25 03-13-37.png");
        let cast = casts.join("Screencast From 2026-11-25 03-23-39.mp4");
        let paper = d.path().join("paper.pdf");
        for f in [&shot, &cast, &paper] {
            std::fs::write(f, b"x").unwrap();
        }
        let entry = |file: &Path, apps: &str| {
            let uri = url::Url::from_file_path(file).unwrap();
            format!(
                "<xbel version=\"1.0\"><bookmark href=\"{uri}\" added=\"2026-11-25T09:00:00Z\" \
                 modified=\"2026-11-25T09:30:00Z\" visited=\"2026-11-25T09:30:00Z\">\
                 <info><metadata><bookmark:applications>{apps}</bookmark:applications>\
                 </metadata></info></bookmark></xbel>"
            )
        };
        let app = |name: &str, when: &str| {
            format!(
                "<bookmark:application name=\"{name}\" exec=\"&apos;x %u&apos;\" \
                 modified=\"{when}\" count=\"1\"/>"
            )
        };
        let verb = |file: &Path, apps: String| {
            let items = parsed(&entry(file, &apps), None);
            activity(&items[0]).split(' ').next().unwrap().to_string()
        };
        // GNOME Shell's screenshot: captured.
        assert_eq!(
            verb(&shot, app("gnome-shell", "2026-11-25T09:00:00Z")),
            "Captured"
        );
        // Its screencast, then handed to an app through the portal (as when
        // attached to a message): still captured, not opened.
        let shared = app("org.gnome.Shell.Screencast", "2026-11-25T09:00:00Z")
            + &app("xdg-desktop-portal-gnome", "2026-11-25T09:20:00Z");
        assert_eq!(verb(&cast, shared), "Captured");
        // Played in a video player after: opened.
        let played = app("org.gnome.Shell.Screencast", "2026-11-25T09:00:00Z")
            + &app("org.gnome.Nautilus", "2026-11-25T09:20:00Z");
        assert_eq!(verb(&cast, played), "Opened");
        // A document GNOME Shell opened from its search isn't a capture.
        assert_eq!(
            verb(&paper, app("gnome-shell", "2026-11-25T09:00:00Z")),
            "Opened"
        );
    }
    #[test]
    fn a_browser_records_downloads_and_a_later_open_is_an_open() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("ticket.pdf");
        std::fs::write(&file, b"x").unwrap();
        let uri = url::Url::from_file_path(&file).unwrap();
        let list = |apps: &str| {
            format!(
                "<xbel version=\"1.0\"><bookmark href=\"{uri}\" added=\"2026-11-23T09:00:00Z\" \
                 modified=\"2026-11-23T09:30:00Z\" visited=\"2026-11-23T09:30:00Z\">\
                 <info><metadata><bookmark:applications>{apps}</bookmark:applications>\
                 </metadata></info></bookmark></xbel>"
            )
        };
        let app = |name: &str, when: &str| {
            format!(
                "<bookmark:application name=\"{name}\" exec=\"&apos;x %u&apos;\" \
                 modified=\"{when}\" count=\"1\"/>"
            )
        };
        // Recorded by Firefox as it saved it: a download.
        let items = parsed(&list(&app("Firefox", "2026-11-23T09:00:00Z")), None);
        assert!(items[0].downloaded);
        assert!(activity(&items[0]).to_owned().starts_with("Downloaded"));
        // Opened in Loupe after that: an open.
        let both = app("Firefox", "2026-11-23T09:00:00Z") + &app("loupe", "2026-11-23T09:30:00Z");
        let items = parsed(&list(&both), None);
        assert!(!items[0].downloaded);
        assert!(activity(&items[0]).to_owned().starts_with("Opened"));
        // Any other app alone opened it.
        let items = parsed(&list(&app("Document Viewer", "2026-11-23T09:00:00Z")), None);
        assert!(!items[0].downloaded);
        for name in [
            "Firefox",
            "Google Chrome",
            "Chromium",
            "Brave",
            "Web",
            "Vivaldi",
        ] {
            assert!(browser(name), "{name}");
        }
        for name in [
            "loupe",
            "Jellyfiche",
            "Document Viewer",
            "xdg-desktop-portal-gnome",
        ] {
            assert!(!browser(name), "{name}");
        }
    }
    #[test]
    fn downloads_join_every_history_each_file_once() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("Downloads");
        std::fs::create_dir(&downloads).unwrap();
        let fresh = downloads.join("report.pdf");
        let partial = downloads.join("movie.mkv.part");
        let hidden = downloads.join(".cache");
        for f in [&fresh, &partial, &hidden] {
            std::fs::write(f, b"x").unwrap();
        }
        std::fs::create_dir(downloads.join("folder")).unwrap();
        let note = d.path().join("note.txt");
        std::fs::write(&note, b"x").unwrap();
        let entry = |p: &Path, t: &str| {
            format!(
                "<bookmark href=\"{}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n",
                url::Url::from_file_path(p).unwrap()
            )
        };
        let own = d.path().join("own.xbel");
        let app = d.path().join("app.xbel");
        std::fs::write(
            &own,
            format!("<xbel>\n{}</xbel>\n", entry(&note, "2026-11-01T10:00:00Z")),
        )
        .unwrap();
        // A sandboxed browser recorded the download a while ago.
        std::fs::write(
            &app,
            format!("<xbel>\n{}</xbel>\n", entry(&fresh, "2020-01-01T10:00:00Z")),
        )
        .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let items = gather(
            &[own.clone(), app, d.path().join("missing.xbel")],
            Some(&downloads),
            now,
            None,
        )
        .unwrap();
        // The download, just arrived, leads, once, marked as downloaded;
        // nothing half-downloaded, hidden or a folder.
        let paths: Vec<_> = items.iter().map(|i| i.path.clone()).collect();
        assert_eq!(paths, [fresh.clone(), note.clone()]);
        assert!(items[0].downloaded && !items[1].downloaded);
        // Only the desktop's own list must be readable.
        std::fs::write(&own, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        assert!(gather(&[own], None, now, None).is_err());
    }
}

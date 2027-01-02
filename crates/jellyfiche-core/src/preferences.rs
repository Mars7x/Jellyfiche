use crate::sorting::Sort;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::LazyLock,
};
/// Keep the order stable because settings store a bit per entry.
pub const STANDARD: [(&str, &str); 9] = [
    ("Desktop", "monitor"),
    ("Documents", "file-text"),
    ("Downloads", "download"),
    ("Pictures", "image"),
    ("Music", "music"),
    ("Videos", "video"),
    ("Public", "users"),
    ("Templates", "layout-template"),
    ("Projects", "code"),
];
/// Standard folders the sidebar leaves out until turned on in Settings:
/// Desktop, Public and Templates, which few people browse.
pub const HIDDEN_BY_DEFAULT: u16 = 1 << 0 | 1 << 6 | 1 << 7;

const MAX_BYTES: u64 = 4 << 20;
const MAX_DIRECTORIES: usize = 512;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SortOrder {
    pub key: Sort,
    pub reversed: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub show_extensions: bool,
    pub show_hidden: bool,
    /// Thumbnails are on unless hidden, so `Default` keeps them on.
    pub hide_thumbnails: bool,
    pub window_size: Option<(u32, u32)>,
    pub default_sort: SortOrder,
    pub custom_default: bool,
    /// Grid zoom in percent, one of `ZOOM_LEVELS`; 100 is stored as 0, so
    /// there is one default value.
    pub grid_zoom: u16,
    /// Standard sidebar folders switched from their default (shown, or for
    /// `places::HIDDEN_BY_DEFAULT` hidden), one bit per `places::STANDARD`.
    pub places_changed: u16,
    /// Items open on a double click; a single click selects.
    pub double_click: bool,
    /// A tap on a file opens it in its app, not in Quick look.
    pub taps_open: bool,
    /// A click on a file shows it in Quick look, not in its app.
    pub clicks_preview: bool,
    directories: std::collections::BTreeMap<PathBuf, SortOrder>,
    /// Drives and folders whose files Recent leaves out, and whose files
    /// Jellyfiche doesn't add to the shared history.
    recent_hidden: std::collections::BTreeSet<PathBuf>,
}
/// Grid sizes, in percent of the standard tile.
pub const ZOOM_LEVELS: [u16; 5] = [75, 100, 125, 150, 200];
impl Preferences {
    /// Whether standard folder `i` is left out of the sidebar.
    pub fn place_hidden(&self, i: usize) -> bool {
        (HIDDEN_BY_DEFAULT ^ self.places_changed) & (1 << i) != 0
    }
    pub fn zoom(&self) -> f32 {
        if ZOOM_LEVELS.contains(&self.grid_zoom) {
            f32::from(self.grid_zoom) / 100.
        } else {
            1.
        }
    }
    /// Steps the grid zoom by `steps` levels; 0 resets it.
    pub fn step_zoom(&mut self, steps: i32) {
        let stored = if self.grid_zoom == 0 {
            100
        } else {
            self.grid_zoom
        };
        let current = ZOOM_LEVELS.iter().position(|&z| z == stored).unwrap_or(1) as i32;
        let next = if steps == 0 { 1 } else { current + steps };
        let zoom = ZOOM_LEVELS[next.clamp(0, ZOOM_LEVELS.len() as i32 - 1) as usize];
        self.grid_zoom = if zoom == 100 { 0 } else { zoom };
    }
    pub fn for_directory(&self, path: &Path) -> SortOrder {
        self.for_location(path, false)
    }
    pub fn for_location(&self, path: &Path, trash: bool) -> SortOrder {
        self.directories.get(path).copied().unwrap_or_else(|| {
            if self.custom_default {
                self.default_sort
            } else if trash {
                SortOrder {
                    key: Sort::Deleted,
                    reversed: false,
                }
            } else {
                automatic(path)
            }
        })
    }
    /// Sets the default order; `None` is Automatic. Folders with their own
    /// order keep it.
    pub fn set_default(&mut self, order: Option<SortOrder>) {
        self.custom_default = order.is_some();
        self.default_sort = order.unwrap_or_default();
    }
    /// The default order, or `None` for Automatic.
    pub fn default_order(&self) -> Option<SortOrder> {
        self.custom_default.then_some(self.default_sort)
    }
    /// The drives and folders hidden from Recent.
    pub fn recent_hidden(&self) -> impl Iterator<Item = &PathBuf> {
        self.recent_hidden.iter()
    }
    /// Whether `path` is, or lies inside, a place hidden from Recent.
    pub fn hidden_from_recent(&self, path: &Path) -> bool {
        self.recent_hidden.iter().any(|p| path.starts_with(p))
    }
    /// Hides `path` from Recent, or shows it again.
    pub fn set_hidden_from_recent(&mut self, path: PathBuf, hidden: bool) {
        if hidden {
            self.recent_hidden.insert(path);
        } else {
            self.recent_hidden.remove(&path);
        }
    }
    /// How many folders have their own sort order.
    pub fn folder_orders(&self) -> usize {
        self.directories.len()
    }
    pub fn clear_folder_orders(&mut self) {
        self.directories.clear();
    }
    pub fn set_directory(&mut self, path: PathBuf, order: SortOrder) -> io::Result<()> {
        if !path.is_absolute()
            || path.as_os_str().as_bytes().len() > 4096
            || path.as_os_str().as_bytes().contains(&0)
        {
            return Err(io::Error::other("Invalid folder settings path"));
        }
        if self.directories.len() >= MAX_DIRECTORIES && !self.directories.contains_key(&path) {
            return Err(io::Error::other("Saved folder sort limit reached"));
        }
        self.directories.insert(path, order);
        Ok(())
    }
}
/// Downloads opens newest download first; every other folder is alphabetical.
fn automatic(path: &Path) -> SortOrder {
    // Read once, as the desktop's own apps do: every folder in view asks, each
    // time it's drawn.
    static DOWNLOADS: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
        crate::dirs::download_dir().or_else(|| crate::dirs::home_dir().map(|h| h.join("Downloads")))
    });
    automatic_for(path, DOWNLOADS.as_deref())
}
fn automatic_for(path: &Path, downloads: Option<&Path>) -> SortOrder {
    SortOrder {
        key: if Some(path) == downloads {
            Sort::Downloaded
        } else {
            Sort::Name
        },
        reversed: false,
    }
}
pub fn path() -> io::Result<PathBuf> {
    crate::dirs::config_dir()
        .map(|p| p.join("jellyfiche/settings"))
        .ok_or_else(|| io::Error::other("No user configuration directory"))
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Unrecognized Jellyfiche settings",
    )
}
fn key(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => "name",
        Sort::Deleted => "deleted",
        Sort::Downloaded => "downloaded",
        Sort::Date => "date",
        Sort::Size => "size",
        Sort::Type => "type",
    }
}
fn order(text: &str) -> io::Result<SortOrder> {
    let (name, reverse) = text.split_once(',').ok_or_else(invalid)?;
    Ok(SortOrder {
        key: match name {
            "name" => Sort::Name,
            "date" => Sort::Date,
            "size" => Sort::Size,
            "type" => Sort::Type,
            "downloaded" => Sort::Downloaded,
            "deleted" => Sort::Deleted,
            _ => return Err(invalid()),
        },
        reversed: match reverse {
            "true" => true,
            "false" => false,
            _ => return Err(invalid()),
        },
    })
}
/// A path written as hex bytes, as the settings file stores paths.
fn path_from_hex(hex: &str) -> io::Result<PathBuf> {
    if hex.is_empty() || hex.len() > 8192 {
        return Err(invalid());
    }
    let bytes = crate::names::from_hex(hex).ok_or_else(invalid)?;
    if bytes.contains(&0) {
        return Err(invalid());
    }
    Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}
pub fn load(path: &Path) -> io::Result<Preferences> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(e) => return Err(e),
    };
    let mut buf = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let text = std::str::from_utf8(&buf).map_err(|_| invalid())?;
    if matches!(
        text,
        "version=1\nshow_extensions=true\n" | "version=1\nshow_extensions=false\n"
    ) {
        return Ok(Preferences {
            show_extensions: text.contains("=true"),
            ..Default::default()
        });
    }
    let mut lines = text.lines();
    let version = lines.next();
    // Version 14 adds hidden Recent locations. Version 15 removes the
    // folder-colour settings. The other fields still use the v13 layout.
    let hiding = matches!(version, Some("version=14" | "version=15"));
    let legacy_folders = version != Some("version=15");
    let version = if hiding { Some("version=13") } else { version };
    if !matches!(
        version,
        Some(
            "version=2"
                | "version=3"
                | "version=7"
                | "version=8"
                | "version=9"
                | "version=10"
                | "version=11"
                | "version=12"
                | "version=13"
        )
    ) {
        return Err(invalid());
    }
    let show_extensions = match lines.next() {
        Some("show_extensions=true") => true,
        Some("show_extensions=false") => false,
        _ => return Err(invalid()),
    };
    let default_sort = order(
        lines
            .next()
            .and_then(|l| l.strip_prefix("default_sort="))
            .ok_or_else(invalid)?,
    )?;
    let custom_default = if matches!(
        version,
        Some(
            "version=3"
                | "version=7"
                | "version=8"
                | "version=9"
                | "version=10"
                | "version=11"
                | "version=12"
                | "version=13"
        )
    ) {
        match lines.next() {
            Some("custom_default=true") => true,
            Some("custom_default=false") => false,
            _ => return Err(invalid()),
        }
    } else {
        default_sort != SortOrder::default()
    };
    let current = matches!(
        version,
        Some(
            "version=7"
                | "version=8"
                | "version=9"
                | "version=10"
                | "version=11"
                | "version=12"
                | "version=13"
        )
    );
    let show_hidden = if current {
        match lines.next() {
            Some("show_hidden=true") => true,
            Some("show_hidden=false") => false,
            _ => return Err(invalid()),
        }
    } else {
        false
    };
    let window_size = if current {
        let value = lines
            .next()
            .and_then(|l| l.strip_prefix("window_size="))
            .ok_or_else(invalid)?;
        if value == "default" {
            None
        } else {
            let (width, height) = value.split_once(',').ok_or_else(invalid)?;
            let width: u32 = width.parse().map_err(|_| invalid())?;
            let height: u32 = height.parse().map_err(|_| invalid())?;
            // A size no window should open at is no reason to lose the rest.
            let fits = |side| (320..=32768).contains(&side);
            (fits(width) && fits(height)).then_some((width, height))
        }
    } else {
        None
    };
    let hide_thumbnails = if matches!(
        version,
        Some("version=8" | "version=9" | "version=10" | "version=11" | "version=12" | "version=13")
    ) {
        match lines.next() {
            Some("show_thumbnails=true") => false,
            Some("show_thumbnails=false") => true,
            _ => return Err(invalid()),
        }
    } else {
        false
    };
    let grid_zoom = if matches!(
        version,
        Some("version=9" | "version=10" | "version=11" | "version=12" | "version=13")
    ) {
        lines
            .next()
            .and_then(|l| l.strip_prefix("grid_zoom="))
            .and_then(|v| v.parse().ok())
            .filter(|z| ZOOM_LEVELS.contains(z))
            .map(|z| if z == 100 { 0 } else { z })
            .ok_or_else(invalid)?
    } else {
        0
    };
    let (places_changed, double_click) = if matches!(
        version,
        Some("version=10" | "version=11" | "version=12" | "version=13")
    ) {
        let hidden = lines
            .next()
            .and_then(|l| l.strip_prefix("hidden_places="))
            .ok_or_else(invalid)?;
        // Version 10 predates Desktop, Public and Templates, which start hidden.
        let mut mask = if version == Some("version=10") {
            HIDDEN_BY_DEFAULT
        } else {
            0
        };
        for name in hidden.split(',').filter(|n| !n.is_empty()) {
            let i = STANDARD
                .iter()
                .position(|(folder, _)| folder.eq_ignore_ascii_case(name))
                .ok_or_else(invalid)?;
            mask |= 1 << i;
        }
        let double_click = match lines.next() {
            Some("double_click=true") => true,
            Some("double_click=false") => false,
            _ => return Err(invalid()),
        };
        (mask ^ HIDDEN_BY_DEFAULT, double_click)
    } else {
        (0, false)
    };
    if legacy_folders && matches!(version, Some("version=12" | "version=13")) {
        if !matches!(
            lines.next(),
            Some("folder_colour=manila" | "folder_colour=blue" | "folder_colour=grey")
        ) {
            return Err(invalid());
        }
        if version == Some("version=13")
            && !matches!(
                lines.next(),
                Some("accent_folders=true" | "accent_folders=false")
            )
        {
            return Err(invalid());
        }
    }
    let mut result = Preferences {
        places_changed,
        double_click,
        grid_zoom,
        hide_thumbnails,
        window_size,
        show_hidden,
        custom_default,
        show_extensions,
        default_sort,
        ..Default::default()
    };
    for line in lines {
        if hiding && let Some(hex) = line.strip_prefix("recent_hidden=") {
            result.recent_hidden.insert(path_from_hex(hex)?);
            continue;
        }
        // Said only when they aren't as they start.
        match line {
            "tap=open" => {
                result.taps_open = true;
                continue;
            }
            "click=preview" => {
                result.clicks_preview = true;
                continue;
            }
            _ => {}
        }
        let (hex, sort) = line
            .strip_prefix("directory=")
            .and_then(|l| l.split_once('\t'))
            .ok_or_else(invalid)?;
        let path = path_from_hex(hex)?;
        if result.directories.contains_key(&path) {
            return Err(invalid());
        }
        result.set_directory(path, order(sort)?)?;
    }
    Ok(result)
}
pub fn save(path: &Path, preferences: &Preferences) -> io::Result<()> {
    let mut bytes = Vec::new();
    writeln!(
        bytes,
        "version=15\nshow_extensions={}\ndefault_sort={},{}\ncustom_default={}\nshow_hidden={}",
        preferences.show_extensions,
        key(preferences.default_sort.key),
        preferences.default_sort.reversed,
        preferences.custom_default,
        preferences.show_hidden
    )?;
    match preferences.window_size {
        Some((width, height)) => writeln!(bytes, "window_size={width},{height}")?,
        None => writeln!(bytes, "window_size=default")?,
    }
    writeln!(bytes, "show_thumbnails={}", !preferences.hide_thumbnails)?;
    writeln!(
        bytes,
        "grid_zoom={}",
        (preferences.zoom() * 100.).round() as u16
    )?;
    let hidden: Vec<String> = STANDARD
        .iter()
        .enumerate()
        .filter(|(i, _)| preferences.place_hidden(*i))
        .map(|(_, (folder, _))| folder.to_ascii_lowercase())
        .collect();
    writeln!(bytes, "hidden_places={}", hidden.join(","))?;
    writeln!(bytes, "double_click={}", preferences.double_click)?;
    if preferences.taps_open {
        writeln!(bytes, "tap=open")?;
    }
    if preferences.clicks_preview {
        writeln!(bytes, "click=preview")?;
    }
    for (folder, sort) in &preferences.directories {
        let folder = crate::names::to_hex(folder.as_os_str().as_bytes());
        writeln!(
            bytes,
            "directory={folder}\t{},{}",
            key(sort.key),
            sort.reversed
        )?;
    }
    for path in &preferences.recent_hidden {
        let path = crate::names::to_hex(path.as_os_str().as_bytes());
        writeln!(bytes, "recent_hidden={path}")?;
    }
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("Settings size limit reached"));
    }
    // A link to settings kept elsewhere stays one.
    let linked = fs::canonicalize(path);
    let path = linked.as_deref().unwrap_or(path);
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    File::open(parent)?.sync_all()
}
/// Saves what a window changed, from `before` to `after`, and gives what the
/// settings now are: another window may have changed others since this one
/// read them. Settings that can't be read are kept beside, as `.bak`.
pub fn change(path: &Path, before: &Preferences, after: &Preferences) -> io::Result<Preferences> {
    let mut now = match load(path) {
        Ok(now) => now,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            fs::copy(path, path.with_extension("bak"))?;
            before.clone()
        }
        Err(error) => return Err(error),
    };
    macro_rules! take {
        ($($field:ident),*) => {$(
            if before.$field != after.$field {
                now.$field = after.$field.clone();
            }
        )*};
    }
    take!(
        show_extensions,
        show_hidden,
        hide_thumbnails,
        window_size,
        default_sort,
        custom_default,
        grid_zoom,
        double_click,
        taps_open,
        clicks_preview
    );
    let changed = before.places_changed ^ after.places_changed;
    now.places_changed = now.places_changed & !changed | after.places_changed & changed;
    for folder in before.directories.keys().chain(after.directories.keys()) {
        let sorted = after.directories.get(folder);
        if before.directories.get(folder) != sorted {
            match sorted {
                // Two windows' together may be more than are kept; what's
                // saved must be what can be read again.
                Some(order) => {
                    let _ = now.set_directory(folder.clone(), *order);
                }
                None => {
                    now.directories.remove(folder);
                }
            }
        }
    }
    for hidden in before
        .recent_hidden
        .symmetric_difference(&after.recent_hidden)
    {
        match after.recent_hidden.contains(hidden) {
            true => now.recent_hidden.insert(hidden.clone()),
            false => now.recent_hidden.remove(hidden),
        };
    }
    save(path, &now)?;
    Ok(now)
}
/// Keeps the window's size beside the settings already in the file. Nothing is
/// written when it's the size there; settings that can't be read are left as
/// they are.
pub fn save_window_size(path: &Path, size: (u32, u32)) -> io::Result<()> {
    let mut preferences = load(path)?;
    if preferences.window_size == Some(size) {
        return Ok(());
    }
    preferences.window_size = Some(size);
    save(path, &preferences)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_size_is_written_only_when_it_changed() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let mut prefs = Preferences {
            show_hidden: true,
            window_size: Some((900, 700)),
            ..Preferences::default()
        };
        save(&path, &prefs).unwrap();
        // A save puts a new file in the old one's place.
        let file = || fs::metadata(&path).unwrap().ino();
        let before = File::open(&path).unwrap();
        let written = before.metadata().unwrap().ino();
        save_window_size(&path, (900, 700)).unwrap();
        assert_eq!(file(), written);
        save_window_size(&path, (1000, 700)).unwrap();
        assert_ne!(file(), written);
        prefs.window_size = Some((1000, 700));
        assert_eq!(load(&path).unwrap(), prefs, "the other settings stay");
        fs::write(&path, "not settings").unwrap();
        assert!(save_window_size(&path, (900, 700)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not settings");
    }
    #[test]
    fn an_odd_window_size_loses_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let mut prefs = Preferences {
            show_hidden: true,
            window_size: Some((900, 200)),
            ..Preferences::default()
        };
        save(&path, &prefs).unwrap();
        prefs.window_size = None;
        assert_eq!(load(&path).unwrap(), prefs);
    }
    #[test]
    fn linked_settings_stay_linked() {
        let dir = tempfile::tempdir().unwrap();
        let (path, kept) = (dir.path().join("settings"), dir.path().join("kept"));
        fs::write(&kept, "").unwrap();
        std::os::unix::fs::symlink(&kept, &path).unwrap();
        save(&path, &Preferences::default()).unwrap();
        assert!(fs::symlink_metadata(&path).unwrap().is_symlink());
        assert_eq!(load(&kept).unwrap(), Preferences::default());
    }
    #[test]
    fn two_windows_never_save_more_than_can_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let start = Preferences::default();
        for window in ["a", "b"] {
            let mut own = start.clone();
            for at in 0..MAX_DIRECTORIES - 1 {
                let folder = format!("/{window}/{at}").into();
                own.set_directory(folder, SortOrder::default()).unwrap();
            }
            change(&path, &start, &own).unwrap();
        }
        assert_eq!(load(&path).unwrap().folder_orders(), MAX_DIRECTORIES);
    }
    #[test]
    fn two_windows_keep_each_others_settings() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings");
        let start = Preferences::default();
        let mut one = start.clone();
        one.show_hidden = true;
        one.places_changed = 0b1;
        one.set_directory("/a".into(), SortOrder::default())
            .unwrap();
        one.set_hidden_from_recent("/a".into(), true);
        let one = change(&path, &start, &one).unwrap();
        // The other window read them before that.
        let mut two = start.clone();
        two.double_click = true;
        two.places_changed = 0b10;
        two.set_directory("/b".into(), SortOrder::default())
            .unwrap();
        let both = change(&path, &start, &two).unwrap();
        assert!(both.show_hidden && both.double_click);
        assert_eq!((both.places_changed, both.folder_orders()), (0b11, 2));
        assert!(both.hidden_from_recent(Path::new("/a/x")));
        assert_eq!(load(&path).unwrap(), both);
        // What was taken away goes, and nothing else.
        let mut none = one.clone();
        none.clear_folder_orders();
        none.set_hidden_from_recent("/a".into(), false);
        let left = change(&path, &one, &none).unwrap();
        assert!(left.double_click && !left.hidden_from_recent(Path::new("/a/x")));
        assert_eq!(left.folder_orders(), 1);
        // What can't be read is kept.
        fs::write(&path, "version=99\nnew=thing\n").unwrap();
        assert!(change(&path, &start, &two).unwrap().double_click);
        let kept = fs::read_to_string(path.with_extension("bak")).unwrap();
        assert_eq!(kept, "version=99\nnew=thing\n");
    }
    #[test]
    fn legacy_folder_preferences_are_read_and_omitted_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let mut prefs = Preferences {
            double_click: true,
            ..Preferences::default()
        };
        prefs
            .set_directory(
                "/pictures".into(),
                SortOrder {
                    key: Sort::Date,
                    reversed: true,
                },
            )
            .unwrap();
        save(&path, &prefs).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.starts_with("version=15\n"));
        assert!(!saved.contains("folder_colour="));
        assert!(!saved.contains("accent_folders="));
        for (version, removed) in [
            (12, "folder_colour=manila\n"),
            (13, "folder_colour=blue\naccent_folders=false\n"),
            (14, "folder_colour=grey\naccent_folders=true\n"),
        ] {
            let legacy = saved
                .replacen("version=15\n", &format!("version={version}\n"), 1)
                .replacen(
                    "double_click=true\n",
                    &format!("double_click=true\n{removed}"),
                    1,
                );
            fs::write(&path, legacy).unwrap();
            assert_eq!(load(&path).unwrap(), prefs);
        }
    }
    #[test]
    fn automatic_rules_are_exact_and_global_choice_resets_overrides() {
        let home = Path::new("/home/example");
        let downloads = home.join("Downloads");
        let documents = home.join("Documents");
        let pick = |p: &Path| automatic_for(p, Some(&downloads)).key;
        assert_eq!(pick(home), Sort::Name);
        assert_eq!(pick(&documents), Sort::Name);
        assert_eq!(pick(&documents.join("child")), Sort::Name);
        assert_eq!(pick(&downloads), Sort::Downloaded);
        assert_eq!(pick(&downloads.join("child")), Sort::Name);
        assert_eq!(pick(Path::new("/other")), Sort::Name);
        let mut p = Preferences::default();
        p.set_directory(
            documents.clone(),
            SortOrder {
                key: Sort::Size,
                reversed: true,
            },
        )
        .unwrap();
        // A default order applies everywhere except folders with their own.
        p.set_default(Some(SortOrder {
            key: Sort::Type,
            reversed: false,
        }));
        assert_eq!(p.for_location(&documents, false).key, Sort::Size);
        assert_eq!(p.for_location(Path::new("/trash"), true).key, Sort::Type);
        assert_eq!(p.folder_orders(), 1);
        p.clear_folder_orders();
        assert_eq!(p.for_location(&documents, false).key, Sort::Type);
        p.set_default(None);
        assert_eq!(p.default_order(), None);
        assert_eq!(p.for_location(Path::new("/trash"), true).key, Sort::Deleted);
        assert!(p.directories.is_empty() && !p.custom_default);
    }
    #[test]
    fn what_taps_and_clicks_do_persists() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        for (taps_open, clicks_preview) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let prefs = Preferences {
                taps_open,
                clicks_preview,
                ..Preferences::default()
            };
            save(&path, &prefs).unwrap();
            assert_eq!(load(&path).unwrap(), prefs);
        }
    }
    #[test]
    fn sidebar_folders_and_double_click_persist() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings");
        let prefs = Preferences {
            places_changed: 1 << 2 | 1 << 5 | 1 << 0,
            double_click: true,
            ..Default::default()
        };
        save(&path, &prefs).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        // Downloads and Videos turned off; Desktop turned on; Public and
        // Templates hidden as by default.
        assert!(
            text.contains("\nhidden_places=downloads,videos,public,templates\ndouble_click=true\n")
        );
        assert_eq!(load(&path).unwrap(), prefs);
        fs::write(&path, text.replace("downloads", "attic")).unwrap();
        assert!(load(&path).is_err());
    }
    #[test]
    fn grid_zoom_steps_through_levels_and_persists() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("settings");
        let mut prefs = Preferences::default();
        assert_eq!(prefs.zoom(), 1.);
        prefs.step_zoom(1);
        assert_eq!(prefs.zoom(), 1.25);
        prefs.step_zoom(10);
        assert_eq!(prefs.zoom(), 2.);
        prefs.step_zoom(-10);
        assert_eq!(prefs.zoom(), 0.75);
        save(&path, &prefs).unwrap();
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("\ngrid_zoom=75\n")
        );
        assert_eq!(load(&path).unwrap(), prefs);
        prefs.step_zoom(0);
        assert_eq!(prefs, Preferences::default());
        save(&path, &prefs).unwrap();
        assert_eq!(load(&path).unwrap(), Preferences::default());
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("grid_zoom=100", "grid_zoom=110")).unwrap();
        assert!(load(&path).is_err());
    }
    #[test]
    fn thumbnail_visibility_persists_and_older_files_show_thumbnails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let v7 = "version=7\nshow_extensions=false\ndefault_sort=name,false\ncustom_default=false\nshow_hidden=true\nwindow_size=default\n";
        fs::write(&path, v7).unwrap();
        let mut prefs = load(&path).unwrap();
        assert!(!prefs.hide_thumbnails && prefs.show_hidden);
        prefs.hide_thumbnails = true;
        save(&path, &prefs).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.starts_with("version=15\n") && saved.contains("\nshow_thumbnails=false\n"));
        assert_eq!(load(&path).unwrap(), prefs);
        fs::write(
            &path,
            saved.replace("show_thumbnails=false", "show_thumbnails=maybe"),
        )
        .unwrap();
        assert!(load(&path).is_err());
    }
    #[test]
    fn window_size_migration_roundtrip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let old =
            "version=3\nshow_extensions=true\ndefault_sort=name,false\ncustom_default=false\n";
        fs::write(&path, old).unwrap();
        let mut prefs = load(&path).unwrap();
        assert_eq!(prefs.window_size, None);
        assert!(!prefs.show_hidden && prefs.show_extensions);
        prefs.window_size = Some((1333, 777));
        save(&path, &prefs).unwrap();
        assert_eq!(load(&path).unwrap(), prefs);
        let valid = fs::read_to_string(&path).unwrap();
        let mut without = prefs.clone();
        without.window_size = None;
        for (dimensions, readable) in [
            ("0,777", true),
            ("1333,0", true),
            ("999999,777", true),
            ("NaN,777", false),
            ("1333", false),
        ] {
            fs::write(&path, valid.replace("1333,777", dimensions)).unwrap();
            assert_eq!(load(&path).ok(), readable.then(|| without.clone()));
        }
    }
    #[test]
    fn migration_directory_scope_and_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        assert_eq!(load(&path).unwrap(), Preferences::default());
        fs::write(&path, "version=1\nshow_extensions=true\n").unwrap();
        let mut p = load(&path).unwrap();
        assert!(p.show_extensions);
        let special = PathBuf::from(std::ffi::OsString::from_vec(
            b"/photos/invalid\xff".to_vec(),
        ));
        let custom = SortOrder {
            key: Sort::Size,
            reversed: true,
        };
        p.set_directory(special.clone(), custom).unwrap();
        p.default_sort = SortOrder {
            key: Sort::Date,
            reversed: false,
        };
        assert_eq!(p.for_directory(&special), custom);
        // Without a custom default, unsaved folders use the automatic order.
        let automatic = SortOrder {
            key: Sort::Name,
            reversed: false,
        };
        assert_eq!(p.for_directory(Path::new("/photos")), automatic);
        assert_eq!(p.for_directory(&special.join("child")), automatic);
        save(&path, &p).unwrap();
        assert_eq!(load(&path).unwrap(), p);
        p.set_default(Some(p.default_sort));
        assert_eq!(
            p.for_directory(&special),
            custom,
            "a folder keeps its own order"
        );
        p.clear_folder_orders();
        assert_eq!(p.for_directory(&special), p.default_sort);
        fs::write(&path,"version=2\nshow_extensions=true\ndefault_sort=name,false\ndirectory=2f00\tname,false\n").unwrap();
        assert!(load(&path).is_err());
    }
    #[test]
    fn places_hidden_from_recent_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings");
        let mut prefs = Preferences::default();
        prefs.set_hidden_from_recent("/run/media/me/Backup".into(), true);
        prefs.set_hidden_from_recent("/home/me/Private stuff".into(), true);
        save(&path, &prefs).unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.hidden_from_recent(Path::new("/home/me/Private stuff/a.jpg")));
        assert!(loaded.hidden_from_recent(Path::new("/run/media/me/Backup")));
        assert!(!loaded.hidden_from_recent(Path::new("/home/me/Private")));
        let mut shown = loaded.clone();
        shown.set_hidden_from_recent("/run/media/me/Backup".into(), false);
        assert!(!shown.hidden_from_recent(Path::new("/run/media/me/Backup/x")));
        // Files written before there was such a list still load.
        let old = fs::read_to_string(&path)
            .unwrap()
            .replace("version=15", "version=13")
            .replace(
                "double_click=false\n",
                "double_click=false\nfolder_colour=grey\naccent_folders=false\n",
            )
            .lines()
            .filter(|l| !l.starts_with("recent_hidden="))
            .map(|l| format!("{l}\n"))
            .collect::<String>();
        fs::write(&path, old).unwrap();
        assert_eq!(load(&path).unwrap().recent_hidden().count(), 0);
    }
}

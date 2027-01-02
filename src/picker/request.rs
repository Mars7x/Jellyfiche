//! What an app asks of the picker, and what it's told, apart from D-Bus and
//! the window: the desktop portal's options read into an [`Ask`], and the
//! small rules about names that both windows follow.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use zbus::zvariant::{OwnedValue, Value};

/// The portal's options and results, `a{sv}`.
pub type Options = HashMap<String, OwnedValue>;
/// A file type as the portal writes it, `(sa(us))`.
pub type WireFilter = (String, Vec<(u32, String)>);
/// An extra setting as the portal writes it, `(ssa(ss)s)`.
type WireChoice = (String, String, Vec<(String, String)>, String);

/// One pattern of a file type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// `*.png`
    Glob(String),
    /// `image/png`, or `image/*`
    Mime(String),
}

/// A file type the app takes: "Pictures", and what counts as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub name: String,
    pub patterns: Vec<Pattern>,
}

impl Filter {
    fn read((name, patterns): WireFilter) -> Self {
        Filter {
            name,
            patterns: patterns
                .into_iter()
                .filter_map(|(kind, text)| match kind {
                    0 => Some(Pattern::Glob(text)),
                    1 => Some(Pattern::Mime(text)),
                    _ => None,
                })
                .collect(),
        }
    }
    pub fn wire(&self) -> WireFilter {
        let patterns = self.patterns.iter().map(|p| match p {
            Pattern::Glob(text) => (0, text.clone()),
            Pattern::Mime(text) => (1, text.clone()),
        });
        (self.name.clone(), patterns.collect())
    }
    /// The first extension its patterns name plainly: `jpg` for `*.jpg`, or
    /// for `*.[jJ][pP][gG]`, as GTK's apps write one in either case.
    pub fn extension(&self) -> Option<String> {
        self.extensions().next()
    }
    /// Every extension its patterns name plainly, in lower case.
    pub fn extensions(&self) -> impl Iterator<Item = String> + '_ {
        self.patterns.iter().filter_map(|p| match p {
            Pattern::Glob(glob) => plain_extension(glob),
            Pattern::Mime(_) => None,
        })
    }
}

/// `jpg` from `*.jpg` or `*.[jJ][pP][gG]`; none from a glob that isn't one
/// extension.
fn plain_extension(glob: &str) -> Option<String> {
    let mut rest = glob.strip_prefix("*.")?;
    let mut out = String::new();
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '[' => {
                let (set, after) = rest.split_once(']')?;
                let mut either = set.chars().map(|c| c.to_ascii_lowercase());
                let first = either.next()?;
                if !either.all(|c| c == first) {
                    return None;
                }
                out.push(first);
                rest = after;
            }
            '*' | '?' | '/' => return None,
            c => out.push(c.to_ascii_lowercase()),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// A setting of the app's own, shown with the picker's: a switch, or one of
/// several.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// Its options' ids and labels; none for a switch.
    pub options: Vec<(String, String)>,
    /// The option chosen; "true" or "false" for a switch.
    pub value: String,
}

impl Choice {
    fn read((id, label, options, value): WireChoice) -> Self {
        let value = match options.first() {
            Some(first) if !options.iter().any(|(id, _)| *id == value) => first.0.clone(),
            None if value != "true" => "false".into(),
            _ => value,
        };
        Choice {
            id,
            label,
            options,
            value,
        }
    }
}

/// What's picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Files to open, or folders; one or `several`.
    Open { several: bool, folders: bool },
    /// Where to save a file, and its name.
    Save { name: String },
    /// A folder to save these in, under their names.
    SaveInto { names: Vec<OsString> },
}

/// One request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Who asks, as the desktop knows the app; empty if it doesn't.
    pub app: String,
    pub kind: Kind,
    /// The app's window, as `xdg_foreign` names it.
    pub parent: Option<String>,
    pub title: String,
    /// What the button that finishes says.
    pub accept: String,
    pub filters: Vec<Filter>,
    /// The file type chosen among `filters`.
    pub filter: usize,
    pub choices: Vec<Choice>,
    /// The folder the app suggests.
    pub folder: Option<PathBuf>,
}

/// What was picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub paths: Vec<PathBuf>,
    pub filter: Option<Filter>,
    pub choices: Vec<(String, String)>,
}

/// Which of the portal's three calls it came by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Open,
    Save,
    SaveFiles,
}

fn take<T: TryFrom<OwnedValue>>(options: &mut Options, key: &str) -> Option<T> {
    T::try_from(options.remove(key)?).ok()
}
/// A list, whatever its items: read from the value itself, as an owned one
/// converts only to the simplest.
fn list<T>(options: &mut Options, key: &str) -> Vec<T>
where
    T: for<'a> TryFrom<Value<'a>>,
{
    let Some(Value::Array(items)) = options.remove(key).map(Value::from) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| T::try_from(item.try_clone().ok()?).ok())
        .collect()
}
/// A path as the portal sends one: its bytes, ended by a zero.
fn path(mut bytes: Vec<u8>) -> Option<OsString> {
    if let Some(end) = bytes.iter().position(|b| *b == 0) {
        bytes.truncate(end);
    }
    (!bytes.is_empty()).then(|| OsString::from_vec(bytes))
}
/// "Open" from "_Open": the portal marks a button's access key as GTK does.
fn unmarked(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '_' { chars.next() } else { Some(c) });
    }
    out
}

/// A file's name as it's typed: its own, unless that can't be.
pub(super) fn written(name: &OsStr) -> String {
    let plain = name
        .to_str()
        .filter(|name| !name.contains(char::is_control));
    plain.map_or_else(|| crate::names::label(name), str::to_owned)
}

impl Ask {
    /// Reads a request; anything missing or malformed falls back to what
    /// the picker says by itself.
    pub fn read(call: Call, parent: &str, title: &str, mut options: Options) -> Self {
        let on = |options: &mut Options, key| take::<bool>(options, key).unwrap_or(false);
        let mut folder = path(list(&mut options, "current_folder")).map(PathBuf::from);
        let kind = match call {
            Call::Open => Kind::Open {
                several: on(&mut options, "multiple"),
                folders: on(&mut options, "directory"),
            },
            Call::Save => {
                let mut name = take::<String>(&mut options, "current_name").unwrap_or_default();
                // Saved before: beside itself, under its name.
                if let Some(file) = path(list(&mut options, "current_file")).map(PathBuf::from) {
                    if name.is_empty() {
                        name = file.file_name().map(written).unwrap_or_default();
                    }
                    folder = file.parent().map(Path::to_owned).or(folder);
                }
                // A name, never a way into another folder.
                Kind::Save {
                    name: name.replace('/', "-"),
                }
            }
            Call::SaveFiles => Kind::SaveInto {
                names: list::<Vec<u8>>(&mut options, "files")
                    .into_iter()
                    .filter_map(path)
                    .filter_map(|p| Path::new(&p).file_name().map(OsStr::to_owned))
                    .collect(),
            },
        };
        let mut filters: Vec<Filter> = list::<WireFilter>(&mut options, "filters")
            .into_iter()
            .map(Filter::read)
            .collect();
        let current = options
            .remove("current_filter")
            .and_then(|v| WireFilter::try_from(Value::from(v)).ok())
            .map(Filter::read);
        let filter = match current {
            Some(current) => filters
                .iter()
                .position(|f| *f == current)
                .unwrap_or_else(|| {
                    filters.insert(0, current);
                    0
                }),
            None => 0,
        };
        let choices = list::<WireChoice>(&mut options, "choices")
            .into_iter()
            .map(Choice::read)
            .collect();
        let (own_title, own_accept) = match &kind {
            Kind::Open { folders: true, .. } => ("Choose a folder", "Choose"),
            Kind::Open { several: true, .. } => ("Open files", "Open"),
            Kind::Open { .. } => ("Open a file", "Open"),
            Kind::Save { .. } => ("Save As", "Save"),
            Kind::SaveInto { .. } => ("Save files", "Save"),
        };
        // Keep a caller's action but leave the filename in the editable field.
        let title = match &kind {
            Kind::Save { name } if !name.is_empty() => {
                let title = title.trim();
                match title.strip_suffix(name.as_str()) {
                    Some("") => own_title,
                    Some(prefix) => [" - ", " – ", " — "]
                        .into_iter()
                        .find_map(|separator| prefix.strip_suffix(separator))
                        .unwrap_or(title),
                    None => title,
                }
            }
            _ => title,
        };
        let said = |text: String, own: &str| {
            if text.trim().is_empty() {
                own.into()
            } else {
                text
            }
        };
        let accept = take::<String>(&mut options, "accept_label").unwrap_or_default();
        Ask {
            app: String::new(),
            parent: parent
                .strip_prefix("wayland:")
                .filter(|handle| !handle.is_empty())
                .map(str::to_owned),
            title: said(title.to_owned(), own_title),
            accept: said(unmarked(&accept), own_accept),
            filters,
            filter,
            choices,
            folder: folder
                .filter(|f| f.is_absolute())
                .map(|f| jellyfiche_core::outside::reach(&f).into_owned()),
            kind,
        }
    }
    pub fn several(&self) -> bool {
        matches!(self.kind, Kind::Open { several: true, .. })
    }
    /// Whether it's folders that are chosen, not files.
    pub fn folders(&self) -> bool {
        matches!(
            self.kind,
            Kind::Open { folders: true, .. } | Kind::SaveInto { .. }
        )
    }
    pub fn saving(&self) -> bool {
        matches!(self.kind, Kind::Save { .. })
    }
}

impl Answer {
    /// As the portal wants it told.
    pub fn wire(&self) -> Options {
        let uris: Vec<String> = self
            .paths
            .iter()
            .filter_map(|p| url::Url::from_file_path(jellyfiche_core::outside::shown(p)).ok())
            .map(String::from)
            .collect();
        let mut out: HashMap<&str, Value> =
            HashMap::from([("uris", Value::new(uris)), ("writable", Value::new(true))]);
        if !self.choices.is_empty() {
            out.insert("choices", Value::new(self.choices.clone()));
        }
        if let Some(filter) = &self.filter {
            out.insert("current_filter", Value::new(filter.wire()));
        }
        out.into_iter()
            .filter_map(|(key, value)| Some((key.into(), OwnedValue::try_from(value).ok()?)))
            .collect()
    }
}

/// Whether `name` can be a file's: something, no folder in it, not `.` or
/// `..`, and no longer than a name may be.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.contains(['/', '\0'])
        && name != "."
        && name != ".."
}

/// `name` as a file of type `to`: an extension that belongs to one of
/// `filters` is replaced, any other kept with the new one after it.
pub fn retyped(name: &str, filters: &[Filter], to: usize) -> String {
    let Some(target) = filters.get(to) else {
        return name.into();
    };
    let ends_with = |extension: &str| {
        let at = name.len().checked_sub(extension.len() + 1)?;
        (at > 0 && name.is_char_boundary(at)).then_some(())?;
        let (stem, end) = name.split_at(at);
        (end.starts_with('.') && end[1..].eq_ignore_ascii_case(extension)).then_some(stem)
    };
    if target.extensions().any(|e| ends_with(&e).is_some()) {
        return name.into();
    }
    let Some(extension) = target.extension() else {
        return name.into();
    };
    let stem = filters
        .iter()
        .flat_map(Filter::extensions)
        .filter_map(|e| ends_with(&e))
        .min_by_key(|stem| stem.len())
        .unwrap_or(name);
    format!("{stem}.{extension}")
}

/// Where `names` go in `folder` without replacing anything there, or each
/// other: a name that's taken is numbered, "notes (2).txt".
pub fn free_paths(
    folder: &Path,
    names: &[OsString],
    taken: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for name in names {
        let mut path = folder.join(name);
        let mut number = 2;
        while taken(&path) || out.contains(&path) {
            let mut numbered = crate::file_types::stem(name).to_owned();
            numbered.push(format!(" ({number})"));
            if let Some(extension) = crate::file_types::extension(name) {
                numbered.push(".");
                numbered.push(extension);
            }
            path = folder.join(numbered);
            number += 1;
        }
        out.push(path);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(value: Value) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }
    fn wire(name: &str, patterns: &[(u32, &str)]) -> WireFilter {
        let patterns = patterns.iter().map(|(k, p)| (*k, (*p).into())).collect();
        (name.into(), patterns)
    }
    fn filter(name: &str, patterns: &[(u32, &str)]) -> Filter {
        Filter::read(wire(name, patterns))
    }

    #[test]
    fn an_open_request_is_read_whole() {
        let options = Options::from([
            ("accept_label".into(), owned(Value::new("_Add"))),
            ("multiple".into(), owned(Value::new(true))),
            (
                "filters".into(),
                owned(Value::new(vec![
                    wire("Pictures", &[(1, "image/*")]),
                    wire("Text", &[(0, "*.txt")]),
                ])),
            ),
            (
                "current_filter".into(),
                owned(Value::new(wire("Text", &[(0, "*.txt")]))),
            ),
            (
                "current_folder".into(),
                owned(Value::new(b"/home/pat/My files\0".to_vec())),
            ),
            (
                "choices".into(),
                owned(Value::new(vec![
                    (
                        "encoding".to_string(),
                        "Encoding".to_string(),
                        vec![("utf8".to_string(), "Unicode".to_string())],
                        "".to_string(),
                    ),
                    ("ro".into(), "Read only".into(), vec![], "true".into()),
                ])),
            ),
        ]);
        let ask = Ask::read(Call::Open, "wayland:abc", "", options);
        assert_eq!(
            ask.kind,
            Kind::Open {
                several: true,
                folders: false
            }
        );
        assert_eq!(
            (ask.title.as_str(), ask.accept.as_str()),
            ("Open files", "Add")
        );
        assert_eq!(ask.parent.as_deref(), Some("abc"));
        assert_eq!(ask.filters.len(), 2);
        assert_eq!(ask.filter, 1);
        assert_eq!(ask.folder.as_deref(), Some(Path::new("/home/pat/My files")));
        // Nothing chosen to begin with: the first; a switch keeps its state.
        assert_eq!(ask.choices[0].value, "utf8");
        assert_eq!(ask.choices[1].value, "true");
    }

    #[test]
    fn an_empty_or_malformed_request_still_opens() {
        let options = Options::from([
            ("filters".into(), owned(Value::new("not a list"))),
            ("multiple".into(), owned(Value::new(3u32))),
            (
                "current_folder".into(),
                owned(Value::new(b"relative\0".to_vec())),
            ),
        ]);
        let ask = Ask::read(Call::Open, "x11:42", "", options);
        assert_eq!(ask.title, "Open a file");
        assert!(ask.parent.is_none() && ask.filters.is_empty() && ask.folder.is_none());
        assert!(!ask.several());
    }

    #[test]
    fn the_save_title_keeps_the_action_without_repeating_the_name() {
        let name = "omni - YouTube.mp4";
        for (title, expected) in [
            ("", "Save As"),
            (name, "Save As"),
            ("Save As - omni - YouTube.mp4", "Save As"),
            ("Export – omni - YouTube.mp4", "Export"),
            ("Export - Original", "Export - Original"),
            ("Download omni - YouTube.mp4", "Download omni - YouTube.mp4"),
        ] {
            let options = Options::from([("current_name".into(), owned(Value::new(name)))]);
            let ask = Ask::read(Call::Save, "", title, options);
            assert_eq!(ask.title, expected);
            assert_eq!(ask.kind, Kind::Save { name: name.into() });
        }
    }

    #[test]
    fn a_file_saved_before_is_saved_beside_itself() {
        let file = b"/home/pat/Notes/plan.txt\0".to_vec();
        let options = Options::from([
            ("current_file".into(), owned(Value::new(file))),
            (
                "current_folder".into(),
                owned(Value::new(b"/tmp\0".to_vec())),
            ),
        ]);
        let ask = Ask::read(Call::Save, "", "", options);
        assert_eq!(
            ask.kind,
            Kind::Save {
                name: "plan.txt".into()
            }
        );
        assert_eq!(ask.folder.as_deref(), Some(Path::new("/home/pat/Notes")));
        // A suggested name never leads to another folder.
        let options =
            Options::from([("current_name".into(), owned(Value::new("../../etc/passwd")))]);
        let ask = Ask::read(Call::Save, "", "", options);
        assert_eq!(
            ask.kind,
            Kind::Save {
                name: "..-..-etc-passwd".into()
            }
        );
        let files = vec![b"a.txt\0".to_vec(), b"../b.txt\0".to_vec()];
        let options = Options::from([("files".into(), owned(Value::new(files)))]);
        let ask = Ask::read(Call::SaveFiles, "", "", options);
        assert_eq!(
            ask.kind,
            Kind::SaveInto {
                names: vec!["a.txt".into(), "b.txt".into()]
            }
        );
    }

    #[test]
    fn an_answer_is_told_as_the_portal_expects() {
        let answer = Answer {
            paths: vec!["/home/pat/Lake at dawn.jpg".into()],
            filter: Some(filter("Pictures", &[(1, "image/*")])),
            choices: vec![("ro".into(), "true".into())],
        };
        let wire = answer.wire();
        let signature = |key: &str| wire[key].value_signature().to_string();
        assert_eq!(signature("uris"), "as");
        assert_eq!(signature("choices"), "a(ss)");
        assert_eq!(signature("current_filter"), "(sa(us))");
        let uris = Vec::<String>::try_from(wire["uris"].try_clone().unwrap()).unwrap();
        assert_eq!(uris, ["file:///home/pat/Lake%20at%20dawn.jpg"]);
        assert!(!Answer::default().wire().contains_key("current_filter"));
    }

    #[test]
    fn a_new_type_changes_only_a_known_extension() {
        let filters = [
            filter("JPG", &[(0, "*.[jJ][pP][gG]"), (0, "*.jpeg")]),
            filter("PNG", &[(0, "*.png")]),
            filter("All files", &[(0, "*")]),
            filter("Archive", &[(0, "*.tar.gz"), (0, "*.gz")]),
        ];
        assert_eq!(retyped("Lake.jpg", &filters, 1), "Lake.png");
        assert_eq!(retyped("Lake.JPEG", &filters, 0), "Lake.JPEG");
        assert_eq!(retyped("Lake", &filters, 1), "Lake.png");
        assert_eq!(retyped("Lake v1.2", &filters, 1), "Lake v1.2.png");
        assert_eq!(retyped("Lake.jpg", &filters, 2), "Lake.jpg");
        assert_eq!(retyped("Lake.tar.gz", &filters, 1), "Lake.png");
        assert_eq!(retyped(".png", &filters, 0), ".png.jpg");
        assert_eq!(retyped("é", &filters, 1), "é.png");
    }

    #[test]
    fn names_that_are_taken_are_numbered() {
        let taken = |p: &Path| p == Path::new("/d/a.txt") || p == Path::new("/d/a (2).txt");
        let names = ["a.txt".into(), "b".into(), "b".into()];
        assert_eq!(
            free_paths(Path::new("/d"), &names, taken),
            [
                Path::new("/d/a (3).txt"),
                Path::new("/d/b"),
                Path::new("/d/b (2)")
            ]
        );
        for bad in ["", ".", "..", "a/b"] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(valid_name("...") && valid_name("a b.txt"));
    }
}

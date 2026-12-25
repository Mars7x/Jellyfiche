//! Which files an app's file types take in. A type names globs, or MIME
//! types, which the system's shared MIME database tells from a file's name
//! (`globs2`, `subclasses`, `aliases`); only a name it doesn't know has its
//! first bytes looked at, for whether it's text.
use super::request::{Filter, Pattern};
use std::{
    collections::HashMap,
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
};

/// The MIME database, as much of it as names need.
#[derive(Default)]
pub struct Types {
    /// By extension, in lower case and without its dot; the heaviest first.
    extensions: HashMap<String, Vec<(u32, String)>>,
    /// By whole name, in lower case: `makefile`.
    names: HashMap<String, String>,
    /// What each type is a kind of.
    parents: HashMap<String, Vec<String>>,
    aliases: HashMap<String, String>,
}

impl Types {
    /// Reads the system's database, and the user's own over it.
    pub fn system() -> Self {
        let shared = std::env::var_os("XDG_DATA_DIRS")
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let dirs: Vec<PathBuf> = jellyfiche_core::dirs::data_dir()
            .into_iter()
            .chain(std::env::split_paths(&shared))
            .map(|dir| dir.join("mime"))
            .collect();
        let read = |name: &str| {
            let files = dirs
                .iter()
                .map(|dir| std::fs::read_to_string(dir.join(name)));
            files.flatten().collect::<String>()
        };
        Self::parse(&read("globs2"), &read("subclasses"), &read("aliases"))
    }
    fn parse(globs: &str, subclasses: &str, aliases: &str) -> Self {
        let mut types = Types::default();
        for line in globs.lines().filter(|l| !l.starts_with('#')) {
            // weight:type:glob[:flags]
            let mut fields = line.split(':');
            let (Some(weight), Some(mime), Some(glob)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let glob = glob.to_lowercase();
            match glob.strip_prefix("*.") {
                Some(extension) if !extension.contains(['*', '?', '[']) => {
                    let entry = types.extensions.entry(extension.into()).or_default();
                    entry.push((weight.parse().unwrap_or(50), mime.into()));
                }
                None if !glob.contains(['*', '?', '[']) => {
                    types.names.entry(glob).or_insert_with(|| mime.into());
                }
                _ => {}
            }
        }
        for types in types.extensions.values_mut() {
            types.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
        }
        for (child, parent) in subclasses.lines().filter_map(|l| l.split_once(' ')) {
            let parents = types.parents.entry(child.into()).or_default();
            parents.push(parent.into());
        }
        for (alias, real) in aliases.lines().filter_map(|l| l.split_once(' ')) {
            types.aliases.insert(alias.into(), real.into());
        }
        types
    }
    /// What a file called `name` is, as far as its name tells: by its
    /// longest known extension (`tar.gz` before `gz`).
    fn of_name(&self, name: &str) -> Vec<&str> {
        let name = name.to_lowercase();
        if let Some(mime) = self.names.get(&name) {
            return vec![mime];
        }
        let mut rest = name.as_str();
        while let Some((_, extension)) = rest.split_once('.') {
            if let Some(types) = self.extensions.get(extension) {
                return types.iter().map(|(_, mime)| mime.as_str()).collect();
            }
            rest = extension;
        }
        Vec::new()
    }
    /// Whether a file of type `mime` is a `wanted`: the type itself, one of
    /// a family (`image/*`), or one that's a kind of it.
    fn is_a(&self, mime: &str, wanted: &str, depth: usize) -> bool {
        let wanted = self.aliases.get(wanted).map_or(wanted, String::as_str);
        if wanted == "*/*" || wanted == "*" || wanted == "application/octet-stream" {
            return true;
        }
        if mime == wanted
            || wanted
                .strip_suffix('*')
                .is_some_and(|family| family.ends_with('/') && mime.starts_with(family))
            || wanted == "text/plain" && mime.starts_with("text/")
        {
            return true;
        }
        depth < 8
            && self
                .parents
                .get(mime)
                .is_some_and(|up| up.iter().any(|parent| self.is_a(parent, wanted, depth + 1)))
    }
    /// Whether `filter` takes the file at `path`. Read off the UI thread: a
    /// name the database doesn't know has the file's start read.
    pub fn takes(&self, filter: &Filter, path: &Path) -> bool {
        let name = path.file_name().unwrap_or(OsStr::new("")).to_string_lossy();
        let mut mimes = None;
        filter.patterns.iter().any(|pattern| match pattern {
            // In either case: a camera's PHOTO.JPG is a `*.jpg` to anyone.
            Pattern::Glob(glob) => glob_matches(&glob.to_lowercase(), &name.to_lowercase()),
            Pattern::Mime(wanted) => mimes
                .get_or_insert_with(|| match self.of_name(&name) {
                    known if !known.is_empty() => known,
                    _ if is_text(path) => vec!["text/plain"],
                    _ => vec!["application/octet-stream"],
                })
                .iter()
                .any(|mime| self.is_a(mime, wanted, 0)),
        })
    }
}

/// Whether a file starts as text does.
fn is_text(path: &Path) -> bool {
    let mut start = Vec::new();
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    // Never a pipe or a device, which could wait for ever.
    if !meta.is_file() {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    if file.take(1024).read_to_end(&mut start).is_err() || start.contains(&0) {
        return false;
    }
    match std::str::from_utf8(&start) {
        Ok(_) => true,
        // Cut off partway through a letter.
        Err(e) => e.error_len().is_none(),
    }
}

/// Whether `text` fits `glob`: `*`, `?`, and sets such as `[a-c]` and
/// `[!x]`.
fn glob_matches(glob: &str, text: &str) -> bool {
    let (glob, text): (Vec<char>, Vec<char>) = (glob.chars().collect(), text.chars().collect());
    // Where to go on from if the last `*` has to take in one more.
    let mut again = None;
    let (mut g, mut t) = (0, 0);
    while t < text.len() {
        let step = match glob.get(g) {
            Some('*') => {
                again = Some((g + 1, t + 1));
                g += 1;
                continue;
            }
            Some('?') => Some(g + 1),
            Some('[') => match set(&glob[g + 1..], text[t]) {
                Some((fits, length)) => fits.then_some(g + 1 + length),
                None => (text[t] == '[').then_some(g + 1),
            },
            Some(c) => (*c == text[t]).then_some(g + 1),
            None => None,
        };
        match (step, again) {
            (Some(next), _) => (g, t) = (next, t + 1),
            (None, Some((from, at))) => {
                (g, t) = (from, at);
                again = Some((from, at + 1));
            }
            (None, None) => return false,
        }
    }
    glob[g..].iter().all(|c| *c == '*')
}
/// Whether `c` is in the set starting after its `[`, and how long the set
/// is, its `]` counted; none if it never ends.
fn set(glob: &[char], c: char) -> Option<(bool, usize)> {
    let not = matches!(glob.first(), Some('!' | '^'));
    let start = usize::from(not);
    // A `]` first is one of the set.
    let end = start + 1 + glob.get(start + 1..)?.iter().position(|c| *c == ']')?;
    let set = &glob[start..end];
    let mut fits = false;
    let mut i = 0;
    while i < set.len() {
        if i + 2 < set.len() && set[i + 1] == '-' {
            fits |= (set[i]..=set[i + 2]).contains(&c);
            i += 3;
        } else {
            fits |= set[i] == c;
            i += 1;
        }
    }
    Some((fits != not, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types() -> Types {
        Types::parse(
            "# comment\n50:image/png:*.png\n50:image/jpeg:*.jpg\n50:application/gzip:*.gz\n\
             50:application/x-compressed-tar:*.tar.gz\n50:text/x-makefile:makefile\n\
             50:application/json:*.json\n50:image/svg+xml:*.svg\n",
            "application/json text/plain\nimage/svg+xml application/xml\napplication/xml text/plain\n",
            "image/x-png image/png\n",
        )
    }
    fn takes(pattern: Pattern, name: &str) -> bool {
        let filter = Filter {
            name: String::new(),
            patterns: vec![pattern],
        };
        types().takes(&filter, &Path::new("/nowhere").join(name))
    }
    fn mime(wanted: &str, name: &str) -> bool {
        takes(Pattern::Mime(wanted.into()), name)
    }

    #[test]
    fn a_mime_type_takes_its_family_its_kinds_and_its_other_names() {
        assert!(mime("image/*", "a.png") && mime("image/*", "PHOTO.JPG"));
        assert!(mime("image/x-png", "a.png"));
        assert!(!mime("image/png", "a.jpg") && !mime("image/*", "a.json"));
        // A kind of a kind of text.
        assert!(mime("text/plain", "a.json") && mime("text/plain", "a.svg"));
        assert!(mime("text/plain", "Makefile"));
        assert!(mime("application/octet-stream", "unheard.of"));
        assert!(mime("application/x-compressed-tar", "a.tar.gz"));
        assert!(!mime("application/gzip", "a.tar.gz"));
        assert!(mime("application/gzip", "v1.2.gz"));
    }

    #[test]
    fn a_name_nothing_knows_is_text_if_it_starts_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let (text, other) = (dir.path().join("NOTES"), dir.path().join("BLOB"));
        std::fs::write(&text, "Just a few words, café").unwrap();
        std::fs::write(&other, [0x7f, 0, 1, 2]).unwrap();
        let filter = Filter {
            name: String::new(),
            patterns: vec![Pattern::Mime("text/plain".into())],
        };
        assert!(types().takes(&filter, &text));
        assert!(!types().takes(&filter, &other));
    }

    #[test]
    fn globs_match_as_a_shell_matches_them() {
        let glob = |g: &str, name: &str| takes(Pattern::Glob(g.into()), name);
        assert!(glob("*", "anything") && glob("*.jpg", "PHOTO.JPG"));
        assert!(glob("*.[jJ][pP][gG]", "a.jpg") && !glob("*.[jJ][pP][gG]", "a.png"));
        assert!(glob("a*b*c", "axxbxbxc") && !glob("a*b*c", "axxbxb"));
        assert!(glob("image?.png", "image1.png") && !glob("image?.png", "image10.png"));
        assert!(glob("[a-c]x", "bx") && !glob("[!a-c]x", "bx") && glob("[!a-c]x", "dx"));
        assert!(glob("[", "[") && !glob("*.tar", "a.tar.gz"));
        // Many stars don't take for ever.
        assert!(!glob(&"*a".repeat(30), &"a".repeat(29)));
    }
}

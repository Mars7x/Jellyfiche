//! What's in an archive or a folder, as a list: nothing is taken out.
use crate::{archive_input, catalog::natural, extract};
use std::{
    cmp::Reverse,
    collections::HashMap,
    ffi::OsStr,
    fs::File,
    io::{self, BufReader, Read, Seek},
    path::Path,
    time::{Duration, Instant},
};

/// The most that's listed.
pub const MOST: usize = 5000;
/// The most that's looked through for it: one that's squeezed whole has to be
/// unpacked to know what's in it.
const THROUGH: u64 = 1 << 30;
const LASTS: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    /// How many folders in it is.
    pub depth: usize,
    pub directory: bool,
    pub size: Option<u64>,
}
#[derive(Debug, Default, PartialEq)]
pub struct Inside {
    pub rows: Vec<Row>,
    /// There's more than is listed.
    pub more: bool,
}

/// What's in a folder, but not in those in it, nor what's hidden.
pub fn folder(path: &Path) -> io::Result<Inside> {
    let mut rows = vec![];
    let mut more = false;
    for entry in std::fs::read_dir(path)? {
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if rows.len() == MOST {
            more = true;
            break;
        }
        let about = std::fs::metadata(entry.path()).ok();
        let directory = about.as_ref().is_some_and(std::fs::Metadata::is_dir);
        let size = about.filter(|_| !directory).map(|about| about.len());
        rows.push(Row {
            name,
            depth: 0,
            directory,
            size,
        });
    }
    rows.sort_by(|a, b| in_order((a.directory, &a.name), (b.directory, &b.name)));
    Ok(Inside { rows, more })
}
fn in_order(a: (bool, &str), b: (bool, &str)) -> std::cmp::Ordering {
    let folders = Reverse(a.0).cmp(&Reverse(b.0));
    folders.then_with(|| natural(a.1.as_bytes(), b.1.as_bytes()))
}

/// Folders and files as they come, put in their places.
#[derive(Default)]
struct Tree {
    /// Each with those in it, by name; the first is all of it.
    nodes: Vec<Node>,
    more: bool,
}
#[derive(Default)]
struct Node {
    inside: HashMap<String, usize>,
    directory: bool,
    size: Option<u64>,
}
impl Tree {
    /// Whether there's room for more.
    fn put(&mut self, path: &str, directory: bool, size: Option<u64>) -> bool {
        if self.nodes.is_empty() {
            self.nodes.push(Node::default());
        }
        let mut at = 0;
        let parts = path.split('/').filter(|part| !matches!(*part, "" | "."));
        for part in parts.take(64) {
            self.nodes[at].directory = true;
            at = match self.nodes[at].inside.get(part) {
                Some(there) => *there,
                None if self.nodes.len() > MOST => {
                    self.more = true;
                    return false;
                }
                None => {
                    let new = self.nodes.len();
                    self.nodes.push(Node::default());
                    self.nodes[at].inside.insert(part.to_owned(), new);
                    new
                }
            };
        }
        if at != 0 {
            self.nodes[at].directory |= directory;
            self.nodes[at].size = size;
        }
        true
    }
    fn listed(self) -> Inside {
        let mut rows = vec![];
        if !self.nodes.is_empty() {
            self.list(0, 0, &mut rows);
        }
        Inside {
            rows,
            more: self.more,
        }
    }
    fn list(&self, at: usize, depth: usize, rows: &mut Vec<Row>) {
        let inside = self.nodes[at].inside.iter();
        let mut inside: Vec<_> = inside
            .map(|(name, at)| (name, &self.nodes[*at], *at))
            .collect();
        inside.sort_by(|a, b| in_order((a.1.directory, a.0), (b.1.directory, b.0)));
        for (name, node, at) in inside {
            rows.push(Row {
                name: name.clone(),
                depth,
                directory: node.directory,
                size: node.size.filter(|_| !node.directory),
            });
            self.list(at, depth + 1, rows);
        }
    }
}

/// Whether an archive is in more than one file.
pub(crate) fn is_split(path: &Path) -> io::Result<bool> {
    let (folder, name) = place(path)?;
    let plan = archive_input::plan(&folder, name, &|| false)?;
    Ok(plan.parts.len() > 1)
}
fn place(path: &Path) -> io::Result<(File, &OsStr)> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let name = path.file_name().ok_or_else(invalid)?;
    Ok((File::open(path.parent().ok_or_else(invalid)?)?, name))
}
/// What's in an archive that's in more than one file.
pub(crate) fn split(path: &Path) -> io::Result<Inside> {
    let (folder, name) = place(path)?;
    let plan = archive_input::plan(&folder, name, &|| false)?;
    let inode = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(path)?);
    let mut input = archive_input::Input::open(&folder, &plan, name, inode)?;
    if plan.split_zip {
        input.normalize_zip()?;
    }
    let volumes = input.volumes();
    archive(&plan.name, input, || volumes)
}
/// What's in an archive of any kind that can be extracted, by its whole name.
/// `volumes` are its files, for a kind that reads them itself.
pub(crate) fn archive(
    name: &OsStr,
    mut input: impl Read + Seek,
    volumes: impl FnOnce() -> io::Result<Vec<Box<dyn unrar_rs::archive::ReadSeek>>>,
) -> io::Result<Inside> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let (kind, suffix) = extract::format(name).ok_or_else(invalid)?;
    let mut tree = Tree::default();
    match kind {
        "zip" => {
            let mut input = BufReader::new(input);
            extract::zip_budget(&mut input)?;
            let mut zip = zip::ZipArchive::new(input).map_err(io::Error::other)?;
            for at in 0..zip.len() {
                let file = zip.by_index_raw(at).map_err(io::Error::other)?;
                let name = match file.name() {
                    Ok(name) => name,
                    Err(_) => String::from_utf8_lossy(file.name_raw()),
                };
                if !tree.put(&name, file.is_dir(), Some(file.size())) {
                    break;
                }
            }
        }
        "7z" => {
            // Only what lists its files, which is small, is unpacked.
            let none = sevenz_rust2::Password::empty();
            let archive =
                sevenz_rust2::Archive::read_with_memory_limit(&mut input, &none, 32 * 1024)
                    .map_err(io::Error::other)?;
            for file in &archive.files {
                if !tree.put(&file.name, file.is_directory, Some(file.size)) {
                    break;
                }
            }
        }
        "rar" => {
            let archive = unrar_rs::RarArchive::open_volumes(volumes()?);
            let mut archive = archive.map_err(io::Error::other)?;
            for at in 0..archive.len() {
                let member = archive.by_index(at).map_err(io::Error::other)?;
                let info = member.info();
                let name = info.raw_name.replace('\\', "/");
                if !tree.put(&name, info.is_directory, info.unpacked_size) {
                    break;
                }
            }
        }
        "tar" => tarred(&mut input, &mut tree)?,
        kind => match kind.strip_prefix("single-") {
            Some(_) => {
                let bytes = name.as_encoded_bytes();
                let stem = String::from_utf8_lossy(&bytes[..bytes.len() - suffix]).into_owned();
                tree.put(&stem, false, None);
            }
            None => tarred(extract::unpacked(kind, BufReader::new(input))?, &mut tree)?,
        },
    }
    Ok(tree.listed())
}
fn tarred(input: impl Read, tree: &mut Tree) -> io::Result<()> {
    let started = Instant::now();
    let mut through = 0;
    // The next one's name, where it's too long for its own place, and size.
    let (mut long, mut size) = (None, None);
    let mut archive = tar::Archive::new(input.take(THROUGH));
    for entry in archive.entries()?.raw(true) {
        let mut entry = match entry {
            Ok(entry) => entry,
            // What was read of it already is worth having.
            Err(_) if !tree.nodes.is_empty() => {
                tree.more = true;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let kind = entry.header().entry_type();
        through = entry.size().saturating_add(through);
        if kind.is_gnu_longname() || kind.is_pax_local_extensions() {
            // However long it says it is, no more than a name is read.
            let mut said = Vec::new();
            entry.by_ref().take(1 << 20).read_to_end(&mut said)?;
            if kind.is_gnu_longname() {
                said.truncate(said.iter().position(|b| *b == 0).unwrap_or(said.len()));
                long = Some(said);
            } else {
                let mut said = extract::pax(&said).unwrap_or_default();
                long = said.remove(b"path".as_slice()).or(long);
                let given = said.remove(b"size".as_slice());
                size = given.and_then(|size| String::from_utf8(size).ok()?.parse().ok());
            }
        } else if !kind.is_gnu_longlink() && !kind.is_pax_global_extensions() {
            let name = long.take();
            let name = name.unwrap_or_else(|| entry.path_bytes().into_owned());
            let whole: Option<u64> = size.take();
            let name = String::from_utf8_lossy(&name);
            if !tree.put(&name, kind.is_dir(), whole.or(Some(entry.size()))) {
                return Ok(());
            }
            // Longer than its place for that holds: what follows isn't found.
            if whole.is_some_and(|whole| whole != entry.size()) {
                tree.more = true;
                return Ok(());
            }
        }
        if through > THROUGH || started.elapsed() > LASTS {
            tree.more = true;
            return Ok(());
        }
    }
    Ok(())
}

/// What a Debian package says of itself.
#[derive(Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub about: String,
}
pub(crate) fn package(input: impl Read) -> io::Result<Package> {
    let mut file = BufReader::new(input);
    let mut start = [0; 8];
    file.read_exact(&mut start)?;
    let unknown = || io::Error::from(io::ErrorKind::InvalidData);
    if &start != b"!<arch>\n" {
        return Err(unknown());
    }
    // Its parts, one after another, each after a line that says what it is.
    for _ in 0..8 {
        let mut head = [0; 60];
        file.read_exact(&mut head)?;
        let word = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        let name = word(&head[..16]);
        let size: u64 = word(&head[48..58]).parse().map_err(|_| unknown())?;
        let mut part = file.by_ref().take(size.saturating_add(size % 2));
        let Some(rest) = name.trim_end_matches('/').strip_prefix("control.tar") else {
            io::copy(&mut part, &mut io::sink())?;
            continue;
        };
        let input: Box<dyn Read> = match rest.strip_prefix('.') {
            Some(kind) => extract::unpacked(kind, part)?,
            None => Box::new(part),
        };
        for entry in tar::Archive::new(input.take(16 << 20)).entries()? {
            let entry = entry?;
            if entry.path()?.file_name() == Some(OsStr::new("control")) {
                let mut words = String::new();
                entry.take(1 << 20).read_to_string(&mut words)?;
                let of = |key: &str| {
                    let mut lines = words.lines();
                    let line = lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(':'));
                    line.unwrap_or_default().trim().to_owned()
                };
                return Ok(Package {
                    name: of("Package"),
                    version: of("Version"),
                    about: of("Description"),
                });
            }
        }
    }
    Err(unknown())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(path: &Path) -> io::Result<Inside> {
        let open = || File::open(path);
        super::archive(path.file_name().unwrap(), open()?, || {
            Ok(vec![Box::new(open()?)])
        })
    }
    fn said(inside: &Inside) -> Vec<String> {
        let rows = inside.rows.iter();
        rows.map(|row| {
            let end = if row.directory { "/" } else { "" };
            format!("{}{}{end}", "  ".repeat(row.depth), row.name)
        })
        .collect()
    }
    fn tarball() -> Vec<u8> {
        let mut made = tar::Builder::new(vec![]);
        for (name, words) in [
            ("./b/two.txt", "22"),
            ("./b/a/one.txt", "1"),
            ("./c10", ""),
            ("./c9", "9"),
        ] {
            let mut head = tar::Header::new_gnu();
            head.set_size(words.len() as u64);
            head.set_mode(0o644);
            head.set_cksum();
            made.append_data(&mut head, name, words.as_bytes()).unwrap();
        }
        made.into_inner().unwrap()
    }
    #[test]
    fn an_archive_is_listed_folders_first_each_with_what_is_in_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("all.tar.gz");
        let mut gz = flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        gz.write_all(&tarball()).unwrap();
        gz.finish().unwrap();
        let inside = archive(&path).unwrap();
        assert_eq!(
            said(&inside),
            ["b/", "  a/", "    one.txt", "  two.txt", "c9", "c10"]
        );
        assert_eq!((inside.rows[3].size, inside.more), (Some(2), false));

        let path = folder.path().join("all.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        let plain = zip::write::SimpleFileOptions::default();
        zip.start_file("in/a.txt", plain).unwrap();
        zip.write_all(b"abc").unwrap();
        zip.finish().unwrap();
        let inside = archive(&path).unwrap();
        assert_eq!(said(&inside), ["in/", "  a.txt"]);
        assert_eq!(inside.rows[1].size, Some(3));
        // One that isn't what it's called is refused.
        std::fs::write(&path, b"nothing").unwrap();
        assert!(archive(&path).is_err());
    }
    #[test]
    fn a_folder_is_listed_without_what_is_hidden() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["z.txt", ".secret"] {
            std::fs::write(folder.path().join(name), b"12").unwrap();
        }
        std::fs::create_dir(folder.path().join("zz")).unwrap();
        assert_eq!(
            said(&super::folder(folder.path()).unwrap()),
            ["zz/", "z.txt"]
        );
    }
    #[test]
    fn too_many_are_not_all_listed() {
        let mut tree = Tree::default();
        assert!((0..MOST).all(|at| tree.put(&at.to_string(), false, None)));
        assert!(!tree.put("one more", false, None));
        let inside = tree.listed();
        assert_eq!((inside.rows.len(), inside.more), (MOST, true));
    }
    #[test]
    fn a_package_says_what_it_is() {
        let mut made = tar::Builder::new(vec![]);
        let words = "Package: tides\nVersion: 2.4\nDescription: Tide times\n More of it\n";
        let mut head = tar::Header::new_gnu();
        head.set_size(words.len() as u64);
        head.set_cksum();
        made.append_data(&mut head, "./control", words.as_bytes())
            .unwrap();
        let control = made.into_inner().unwrap();
        let mut all = b"!<arch>\n".to_vec();
        for (name, part) in [("debian-binary", &b"2.0\n"[..]), ("control.tar", &control)] {
            writeln!(all, "{name:<16}{:<32}{:<10}`", "", part.len()).unwrap();
            all.extend(part);
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tides.deb");
        std::fs::write(&path, all).unwrap();
        let package = package(File::open(&path).unwrap()).unwrap();
        assert_eq!(
            (&*package.name, &*package.version, &*package.about),
            ("tides", "2.4", "Tide times")
        );
    }
}

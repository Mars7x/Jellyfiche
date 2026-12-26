//! What's in a document, a spreadsheet, a 3D model, a package or an archive,
//! read by a worker that's locked down before it sees any of the file, as the
//! ones for pictures and PDFs are. Made to do harm, or only broken, a file can
//! bring down no more than that worker, which has so much memory and time.
use crate::{
    archive_input, extract,
    inside::{self, Inside, Package, Row},
    media::{self, Stdin, confine},
    sheets::{self, Sheet},
    solid, words,
};
use rustix::fs::{Mode, OFlags, open};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Seek, Write},
    path::Path,
    process::Command,
};

pub(crate) const MODE: &str = "--read-worker-v1";
const MEMORY: u64 = 1 << 30;
const SECONDS: u64 = 12;
/// The most it may answer with.
const MOST: usize = 96 << 20;
/// The most bytes of an archive member's name that are kept.
const NAME: usize = 1024;

/// A file, or what stands for one, read from wherever it's sent.
pub(crate) trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}

#[derive(Debug, PartialEq)]
pub enum Reading {
    Inside(Inside),
    Sheets(Vec<Sheet>),
    /// Its text, and whether there's more.
    Words(String, bool),
    Model(image::RgbaImage),
    Package(Package),
}

/// Whether [`read`] reads files of this name.
pub fn reads(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let key = crate::file_types::type_key(name);
    sheets::reads(&key)
        || words::reads(&key)
        || solid::draws(&key)
        || key == "DEB"
        || extract::supported(name)
}
/// What's in a file, read by a worker. `executable` as for
/// [`crate::media::Decoder::new`]. It waits: keep it off the UI thread.
pub fn read(executable: &Path, path: &Path) -> io::Result<Reading> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    // A split archive is more files than a worker may have open.
    if is_archive(path) && inside::is_split(path)? {
        return inside::split(path).map(Reading::Inside);
    }
    let input = File::from(open(
        path,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if !input.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut command = Command::new(executable);
    command.arg(MODE).arg(name);
    let bytes = media::run_for_bytes(command, input, &[], MOST, SECONDS, &|| false)?;
    from_bytes(&bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
}
fn is_archive(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    let key = crate::file_types::type_key(name);
    let other = sheets::reads(&key) || words::reads(&key) || solid::draws(&key) || key == "DEB";
    !other && extract::supported(name)
}

/// The worker itself, given the file's name.
pub(crate) fn worker(name: Option<OsString>) -> i32 {
    if confine(MEMORY, SECONDS).is_err() {
        return 70;
    }
    let name = name.unwrap_or_default();
    let said = read_from(Path::new(&name), || Box::new(Stdin));
    match said.and_then(|read| io::stdout().write_all(&to_bytes(&read))) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{error}");
            71
        }
    }
}
/// What's in the file called `path` that `input` gives.
pub(crate) fn read_from(path: &Path, input: impl Fn() -> Box<dyn Source>) -> io::Result<Reading> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let key = crate::file_types::type_key(name);
    if sheets::reads(&key) {
        sheets::read(input()).map(Reading::Sheets)
    } else if words::reads(&key) {
        words::read(input()).map(|(words, cut)| Reading::Words(words, cut))
    } else if solid::draws(&key) {
        solid::draw(&key, input()).map(Reading::Model)
    } else if key == "DEB" {
        inside::package(input()).map(Reading::Package)
    } else {
        let name = archive_input::base_name(name);
        inside::archive(&name, input(), || Ok(vec![Box::new(input())])).map(Reading::Inside)
    }
}
/// Read here rather than by a worker, which a test's own program can't be.
#[doc(hidden)]
pub fn read_here(path: &Path) -> io::Result<Reading> {
    File::open(path)?;
    read_from(path, || match File::open(path) {
        Ok(file) => Box::new(file),
        Err(_) => Box::new(io::Cursor::new([])),
    })
}

struct Say(Vec<u8>);
impl Say {
    fn number(&mut self, number: u64) {
        self.0.extend(number.to_le_bytes());
    }
    fn count(&mut self, count: usize) {
        self.0.extend((count as u32).to_le_bytes());
    }
    fn words(&mut self, words: &str) {
        self.count(words.len());
        self.0.extend(words.as_bytes());
    }
}
fn to_bytes(read: &Reading) -> Vec<u8> {
    let mut say = Say(vec![]);
    match read {
        Reading::Inside(inside) => {
            say.0.extend([1, inside.more as u8]);
            for row in &inside.rows {
                let end = row.name.floor_char_boundary(NAME);
                say.words(&row.name[..end]);
                say.count(row.depth);
                say.0
                    .extend([row.directory as u8, row.size.is_some() as u8]);
                say.number(row.size.unwrap_or(0));
            }
        }
        Reading::Sheets(sheets) => {
            say.0.push(2);
            for sheet in sheets {
                say.words(&sheet.name);
                say.0.push(sheet.cut as u8);
                say.count(sheet.rows.len());
                for row in &sheet.rows {
                    say.count(row.len());
                    row.iter().for_each(|cell| say.words(cell));
                }
            }
        }
        Reading::Words(words, cut) => {
            say.0.extend([3, *cut as u8]);
            say.words(words);
        }
        Reading::Model(picture) => {
            say.0.push(4);
            say.count(picture.width() as usize);
            say.count(picture.height() as usize);
            say.0.extend(picture.as_raw());
        }
        Reading::Package(package) => {
            say.0.push(5);
            for words in [&package.name, &package.version, &package.about] {
                say.words(words);
            }
        }
    }
    say.0
}
struct Told<'a>(&'a [u8]);
impl<'a> Told<'a> {
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }
    fn count(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?) as usize)
    }
    fn is(&mut self) -> Option<bool> {
        Some(self.bytes(1)?[0] != 0)
    }
    fn words(&mut self) -> Option<String> {
        let count = self.count()?;
        String::from_utf8(self.bytes(count)?.to_vec()).ok()
    }
}
/// Nothing's believed of what a worker says: no more is made than it sent.
fn from_bytes(bytes: &[u8]) -> Option<Reading> {
    let mut told = Told(bytes);
    let read = match told.bytes(1)?[0] {
        1 => {
            let more = told.is()?;
            let mut rows = vec![];
            while !told.0.is_empty() {
                let (name, depth) = (told.words()?, told.count()?.min(64));
                let (directory, sized) = (told.is()?, told.is()?);
                let size = u64::from_le_bytes(told.bytes(8)?.try_into().ok()?);
                rows.push(Row {
                    name,
                    depth,
                    directory,
                    size: sized.then_some(size),
                });
            }
            Reading::Inside(Inside { rows, more })
        }
        2 => {
            let mut sheets = vec![];
            while !told.0.is_empty() {
                let mut sheet = Sheet {
                    name: told.words()?,
                    cut: told.is()?,
                    ..Default::default()
                };
                for _ in 0..told.count()? {
                    let mut row = vec![];
                    for _ in 0..told.count()? {
                        row.push(told.words()?);
                    }
                    sheet.rows.push(row);
                }
                sheets.push(sheet);
            }
            Reading::Sheets(sheets)
        }
        3 => {
            let cut = told.is()?;
            Reading::Words(told.words()?, cut)
        }
        4 => {
            let (width, height) = (told.count()?, told.count()?);
            let right = (1..=solid::SIDE).contains(&width) && (1..=solid::SIDE).contains(&height);
            let pixels = told.bytes(if right {
                width * height * 4
            } else {
                return None;
            })?;
            let picture = image::RgbaImage::from_raw(width as u32, height as u32, pixels.to_vec());
            Reading::Model(picture?)
        }
        5 => Reading::Package(Package {
            name: told.words()?,
            version: told.words()?,
            about: told.words()?,
        }),
        _ => return None,
    };
    told.0.is_empty().then_some(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_comes_through_as_it_was() {
        let row = |name: &str, size: Option<u64>| Row {
            name: name.into(),
            depth: 2,
            directory: size.is_none(),
            size,
        };
        let inside = Inside {
            rows: vec![row("a", None), row("é", Some(7))],
            more: true,
        };
        let sheet = Sheet {
            name: "One".into(),
            rows: vec![vec!["a".into(), String::new()], vec![], vec!["b".into()]],
            cut: true,
        };
        let package = Package {
            name: "tides".into(),
            version: "2".into(),
            about: String::new(),
        };
        for read in [
            Reading::Inside(inside),
            Reading::Sheets(vec![sheet, Sheet::default()]),
            Reading::Words("Salt\nsea".into(), false),
            Reading::Model(image::RgbaImage::from_pixel(
                3,
                2,
                image::Rgba([1, 2, 3, 4]),
            )),
            Reading::Package(package),
        ] {
            let bytes = to_bytes(&read);
            assert_eq!(from_bytes(&bytes).as_ref(), Some(&read));
            // Cut short, it's never taken for more than there is.
            for end in 0..bytes.len() {
                let _ = from_bytes(&bytes[..end]);
            }
        }
        // More than was sent, and a picture too large.
        assert_eq!(from_bytes(&[3, 0, 255, 255, 255, 255]), None);
        assert_eq!(from_bytes(&[4, 255, 255, 255, 255, 1, 0, 0, 0]), None);
    }
}

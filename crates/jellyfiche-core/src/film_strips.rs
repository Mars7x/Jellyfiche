//! The small pictures along a video's seek bar, kept so they're all there the
//! next time it's opened. Each video's are one file: a sum to tell whether the
//! video has changed since, their size and number, then their pixels, plain.
use crate::thumbnail_cache::Source;
use md5::{Digest, Md5};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

/// The most kept, about a hundred and twenty videos' worth: past it, those
/// seen longest ago go until there's this much less.
const LIMIT: u64 = 64 << 20;
const ROOM: u64 = LIMIT / 4;
const HEAD: usize = 16 + 6;

/// Where a video's are kept, and what the file begins with.
fn place(path: &Path) -> Option<(PathBuf, [u8; 16])> {
    let source = Source::new(path, &fs::metadata(path).ok()?)?;
    let mut sum = Md5::new();
    for part in [&source.uri, &source.mtime, &source.size, &source.version] {
        sum.update(part.as_bytes());
        sum.update([0]);
    }
    let name = Path::new(&source.name).with_extension("strip");
    Some((
        source.dir.with_file_name("strips").join(name),
        sum.finalize().into(),
    ))
}
fn head(sum: [u8; 16], (width, height): (u32, u32), count: usize) -> io::Result<Vec<u8>> {
    let mut head = sum.to_vec();
    for number in [width as usize, height as usize, count] {
        let number = u16::try_from(number).map_err(io::Error::other)?;
        head.extend(number.to_le_bytes());
    }
    Ok(head)
}

/// The `count` pictures kept of a video as it is now, each `size`: blue,
/// green, red and a full alpha.
pub fn load(path: &Path, size: (u32, u32), count: usize) -> Option<Vec<Vec<u8>>> {
    let (place, sum) = place(path)?;
    let each = size.0 as usize * size.1 as usize * 3;
    let mut file = fs::File::open(&place).ok()?;
    let whole = HEAD + each * count;
    if file.metadata().ok()?.len() != whole as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(whole);
    file.read_to_end(&mut bytes).ok()?;
    if bytes.get(..HEAD)? != head(sum, size, count).ok()? {
        return None;
    }
    // Seen now, it's kept over those seen longer ago.
    let _ = file.set_modified(std::time::SystemTime::now());
    let pictures = bytes[HEAD..].chunks_exact(each).map(|picture| {
        let (pixels, _) = picture.as_chunks::<3>();
        pixels
            .iter()
            .flat_map(|[b, g, r]| [*b, *g, *r, 255])
            .collect()
    });
    Some(pictures.collect())
}
/// Keeps a video's pictures, written as [`load`] gives them.
pub fn store(path: &Path, size: (u32, u32), pictures: &[&[u8]]) -> io::Result<()> {
    let Some((place, sum)) = place(path) else {
        return Ok(());
    };
    let folder = place.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    if !fs::symlink_metadata(folder)?.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = head(sum, size, pictures.len())?;
    for picture in pictures {
        if picture.len() != size.0 as usize * size.1 as usize * 4 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (pixels, _) = picture.as_chunks::<4>();
        bytes.extend(pixels.iter().flat_map(|[b, g, r, _]| [*b, *g, *r]));
    }
    make_room(folder, LIMIT.saturating_sub(bytes.len() as u64))?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&bytes)?;
    file.persist(&place)?;
    Ok(())
}
/// Once there's more than `most`, removes those seen longest ago.
fn make_room(folder: &Path, most: u64) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let (path, about) = (
            entry.as_ref().map(|e| e.path()),
            entry.as_ref().map(|e| e.metadata()),
        );
        if let (Ok(path), Ok(Ok(about))) = (path, about)
            && about.is_file()
            && path.extension().is_some_and(|x| x == "strip")
        {
            files.push((about.mtime(), about.mtime_nsec(), about.len(), path));
        }
    }
    let mut total: u64 = files.iter().map(|file| file.2).sum();
    if total <= most {
        return Ok(());
    }
    files.sort_unstable();
    for (.., length, path) in files {
        if total <= most.saturating_sub(ROOM) {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= length;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_seen_longest_ago_make_room() {
        let folder = tempfile::tempdir().unwrap();
        let now = std::time::SystemTime::now();
        for (name, ago) in [
            ("a.strip", 30),
            ("b.strip", 10),
            ("c.strip", 20),
            ("d.png", 90),
        ] {
            let mut file = fs::File::create(folder.path().join(name)).unwrap();
            file.write_all(&[0; 100]).unwrap();
            file.set_modified(now - std::time::Duration::from_secs(ago))
                .unwrap();
        }
        let left = || {
            let names = fs::read_dir(folder.path()).unwrap();
            let mut names: Vec<_> = names.map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        make_room(folder.path(), 300).unwrap();
        assert_eq!(left().len(), 4);
        // Room is made for more than the one: here, all of them.
        make_room(folder.path(), ROOM + 100).unwrap();
        assert_eq!(left().len(), 4);
        make_room(folder.path(), 299).unwrap();
        assert_eq!(left(), ["d.png"]);
    }
    #[test]
    fn a_head_says_what_there_is() {
        let one = head([7; 16], (68, 84), 32).unwrap();
        assert_eq!(one.len(), HEAD);
        assert_ne!(one, head([7; 16], (68, 84), 31).unwrap());
        assert!(head([7; 16], (70_000, 84), 32).is_err());
    }
}

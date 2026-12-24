//! Saving a file that was edited: a trimmed video, or a picture turned.
//!
//! It's written whole before it gets a name, so nothing is ever seen half
//! made. In the original's place, the original goes to the Trash first, and
//! Undo puts it back.
use crate::operations::{Staged, free_name};
use rustix::fs::{self, Mode, OFlags};
use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

/// Saves what `write` makes of the file at `path`, still the one with
/// `inode`: as a copy beside it, or, with `trash`, in its place. Returns
/// its name.
pub fn save(
    path: &Path,
    inode: u64,
    trash: Option<&Path>,
    write: impl FnOnce(&File, &File) -> io::Result<()>,
) -> io::Result<OsString> {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let dir = File::open(parent)?;
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let original = File::from(fs::openat(&dir, name, flags, Mode::empty())?);
    let about = fs::fstat(&original)?;
    if about.st_ino != inode || !original.metadata()?.is_file() {
        return Err(io::Error::other("The file has changed"));
    }
    let mut saved = match trash {
        Some(_) => name.to_os_string(),
        None => free_name(&dir, name, false, true)?,
    };
    crate::progress::plan(vec![crate::progress::Item {
        dir: parent.to_path_buf(),
        name: saved.clone(),
        directory: false,
        total: about.st_size as u64,
        done: 0,
        finished: false,
        zip: None,
    }]);
    let mut stage = Staged::new(&dir)?;
    crate::progress::item(0, || write(&original, &stage.file))?;
    fs::fchmod(&stage.file, Mode::from_raw_mode(about.st_mode & 0o777))?;
    stage.file.sync_all()?;
    if let Some(home) = trash {
        crate::trash::put(parent, name, inode, home)?;
        stage.publish(name)?;
        crate::undo::created(&dir, name);
    } else {
        while let Err(error) = stage.publish(&saved) {
            // Another took it meanwhile.
            if error != rustix::io::Errno::EXIST {
                return Err(error.into());
            }
            saved = free_name(&dir, name, false, true)?;
        }
        crate::undo::created(&dir, &saved);
    }
    dir.sync_all()?;
    crate::progress::finish(0);
    Ok(saved)
}

/// Whether something can be saved beside the file at `path`, or in its place.
pub fn may_save(path: &Path) -> bool {
    let writes = rustix::fs::Access::WRITE_OK | rustix::fs::Access::EXEC_OK;
    path.parent()
        .is_some_and(|folder| fs::access(folder, writes).is_ok())
}

/// The largest picture turned.
const LARGEST: u64 = 256 << 20;

/// Whether [`turn_picture`] can turn a file of this name.
pub fn turns(name: &OsStr) -> bool {
    let key = crate::file_types::type_key(name);
    matches!(key.as_str(), "JPG" | "JPEG" | "PNG")
}
/// Turns a JPEG or a PNG by quarters clockwise, losing nothing of it.
pub fn turn_picture(from: &File, mut to: &File, quarters: u8) -> io::Result<()> {
    let mut bytes = Vec::new();
    from.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        return Err(io::Error::other("The picture is too large"));
    }
    let turned = match bytes.starts_with(PNG) {
        true => turned_png(&bytes, quarters)?,
        false => turned(&bytes, quarters)
            .ok_or_else(|| io::Error::other("The picture can't be turned"))?,
    };
    to.write_all(&turned)
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// A PNG can't say which way up it is where it's sure to be read, so it's
/// written again: that loses nothing, and what else it says is kept.
fn turned_png(png: &[u8], quarters: u8) -> io::Result<Vec<u8>> {
    use image::{DynamicImage, codecs::png};
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(1 << 30);
    let input = io::Cursor::new(png);
    let decoder = png::PngDecoder::with_limits(input, limits).map_err(io::Error::other)?;
    if decoder.is_apng().map_err(io::Error::other)? {
        return Err(io::Error::other("A moving picture can't be turned"));
    }
    let picture = DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    let picture = match quarters % 4 {
        0 => picture,
        1 => picture.rotate90(),
        2 => picture.rotate180(),
        _ => picture.rotate270(),
    };
    let mut plain = Vec::new();
    let encoder = png::PngEncoder::new_with_quality(
        &mut plain,
        png::CompressionType::Default,
        png::FilterType::Adaptive,
    );
    picture
        .write_with_encoder(encoder)
        .map_err(io::Error::other)?;
    // What the first says of its colours and itself goes after the header.
    const HEADER: usize = 8 + 25;
    const KEPT: [&[u8; 4]; 11] = [
        b"gAMA", b"cHRM", b"sRGB", b"iCCP", b"cICP", b"mDCV", b"cLLI", b"tEXt", b"zTXt", b"iTXt",
        b"tIME",
    ];
    let mut made = plain[..HEADER].to_vec();
    let (mut at, mut past_header) = (8, 0);
    while let Some(head) = png.get(at..at + 8) {
        let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(whole) = png.get(at..at.saturating_add(size + 12)) else {
            break;
        };
        if KEPT.iter().any(|kind| kind[..] == head[4..8]) {
            made.extend(whole);
            past_header += 1;
        }
        at += size + 12;
    }
    if past_header == 0 {
        return Ok(plain);
    }
    made.extend(&plain[HEADER..]);
    Ok(made)
}

const EXIF: &[u8] = b"Exif\0\0";
/// The tag that says which way up a picture is.
const UPRIGHT: u16 = 0x0112;

/// A JPEG is turned by what it says of the way up: its picture isn't touched.
fn turned(jpeg: &[u8], quarters: u8) -> Option<Vec<u8>> {
    let mut at = 2;
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    // Where a new one goes: first, but after the header of JFIF.
    let mut place = 2;
    while let Some([0xff, kind, high, low]) = jpeg.get(at..at + 4) {
        let size = usize::from(u16::from_be_bytes([*high, *low]));
        let inside = jpeg.get(at + 4..at + 2 + size.max(2))?;
        match kind {
            0xe0 if at == 2 => place = at + 2 + size,
            0xe1 if inside.starts_with(EXIF) => {
                let tiff = turned_tiff(&inside[EXIF.len()..], quarters)?;
                return with_exif(jpeg, at..at + 2 + size, &tiff);
            }
            // The picture itself begins.
            0xda => break,
            _ => {}
        }
        at += 2 + size;
    }
    // Big-endian, with one entry.
    let mut tiff = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    tiff.extend([turn(1, quarters) as u8, 0, 0, 0, 0, 0, 0]);
    with_exif(jpeg, place..place, &tiff)
}
fn with_exif(jpeg: &[u8], place: std::ops::Range<usize>, tiff: &[u8]) -> Option<Vec<u8>> {
    let size = u16::try_from(2 + EXIF.len() + tiff.len()).ok()?;
    let mut made = Vec::with_capacity(jpeg.len() + tiff.len());
    made.extend(jpeg.get(..place.start)?);
    made.extend([0xff, 0xe1]);
    made.extend(size.to_be_bytes());
    made.extend(EXIF);
    made.extend(tiff);
    made.extend(jpeg.get(place.end..)?);
    Some(made)
}
/// The way up after `quarters` more, clockwise. From 2 on some are mirrored.
fn turn(upright: u16, quarters: u8) -> u16 {
    (0..quarters % 4).fold(upright, |upright, _| match upright {
        2 => 7,
        3 => 8,
        4 => 5,
        5 => 2,
        6 => 3,
        7 => 4,
        8 => 1,
        _ => 6,
    })
}
fn turned_tiff(tiff: &[u8], quarters: u8) -> Option<Vec<u8>> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |at: usize| {
        let two = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(two)
        } else {
            u16::from_be_bytes(two)
        })
    };
    let put = |n: u16| {
        if little {
            n.to_le_bytes()
        } else {
            n.to_be_bytes()
        }
    };
    let long = |n: u32| {
        if little {
            n.to_le_bytes()
        } else {
            n.to_be_bytes()
        }
    };
    let (high, low) = if little { (6, 4) } else { (4, 6) };
    let first = usize::from(short(high)?) << 16 | usize::from(short(low)?);
    let count = usize::from(short(first)?);
    let mut made = tiff.to_vec();
    for i in 0..count {
        let at = first + 2 + 12 * i;
        if short(at)? == UPRIGHT {
            let now = put(turn(short(at + 8)?, quarters));
            made.get_mut(at + 8..at + 10)?.copy_from_slice(&now);
            return Some(made);
        }
    }
    // It has none. Its list is written again after the rest with one more,
    // as everything in it is told by its place from the start.
    let entries = tiff.get(first + 2..first + 2 + 12 * count)?;
    let next = tiff.get(first + 2 + 12 * count..first + 6 + 12 * count)?;
    if made.len() % 2 == 1 {
        made.push(0);
    }
    let list = u32::try_from(made.len()).ok()?;
    made[4..8].copy_from_slice(&long(list));
    made.extend(put(count as u16 + 1));
    // They're in order of their tags.
    let before =
        (0..count).take_while(|i| short(first + 2 + 12 * i).is_some_and(|tag| tag < UPRIGHT));
    let (before, after) = entries.split_at(12 * before.count());
    made.extend(before);
    made.extend(put(UPRIGHT));
    made.extend(put(3));
    made.extend(long(1));
    made.extend(put(turn(1, quarters)));
    made.extend([0, 0]);
    made.extend(after);
    made.extend(next);
    Some(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn jpeg() -> Vec<u8> {
        let mut data = Vec::new();
        let picture = image::RgbImage::from_fn(40, 20, |x, _| image::Rgb([x as u8 * 6, 0, 200]));
        let encoder = image::codecs::jpeg::JpegEncoder::new(&mut data);
        picture.write_with_encoder(encoder).unwrap();
        data
    }
    fn upright(jpeg: &[u8]) -> Option<image::metadata::Orientation> {
        use image::ImageDecoder;
        let input = io::Cursor::new(jpeg);
        let mut decoder = image::codecs::jpeg::JpegDecoder::new(input).unwrap();
        decoder.orientation().ok()
    }

    #[test]
    fn a_jpeg_is_turned_by_what_it_says_of_the_way_up() {
        use image::metadata::Orientation::*;
        let plain = jpeg();
        let once = turned(&plain, 1).unwrap();
        assert_eq!(upright(&once), Some(Rotate90));
        // Said already, it's said anew in the same place.
        let twice = turned(&once, 1).unwrap();
        assert_eq!(
            (twice.len(), upright(&twice)),
            (once.len(), Some(Rotate180))
        );
        assert_eq!(upright(&turned(&twice, 2).unwrap()), Some(NoTransforms));
        // The picture itself is byte for byte what it was.
        assert!(once.ends_with(&plain[plain.len() - 200..]));
    }
    #[test]
    fn what_else_it_says_is_kept() {
        // One entry, the camera's make, with its words after the list.
        for little in [true, false] {
            let two = |n: u16| {
                if little {
                    n.to_le_bytes()
                } else {
                    n.to_be_bytes()
                }
            };
            let four = |n: u32| {
                if little {
                    n.to_le_bytes()
                } else {
                    n.to_be_bytes()
                }
            };
            let mut tiff = if little {
                b"II*\0".to_vec()
            } else {
                b"MM\0*".to_vec()
            };
            tiff.extend(four(8));
            tiff.extend(two(1));
            tiff.extend([two(0x010f), two(2)].concat());
            tiff.extend([four(6), four(26), four(0)].concat());
            tiff.extend(b"Canon\0");
            let made = turned_tiff(&tiff, 3).unwrap();
            assert_eq!(&made[26..32], b"Canon\0");
            let whole = with_exif(&jpeg(), 2..2, &made).unwrap();
            assert_eq!(
                upright(&whole),
                Some(image::metadata::Orientation::Rotate270)
            );
        }
    }
    #[test]
    fn a_png_is_turned_pixel_for_pixel_with_what_it_says() {
        let picture = image::ImageBuffer::from_fn(5, 3, |x, y| {
            image::Rgba([x as u16 * 9000, y as u16 * 20000, 7, 65535 - x as u16])
        });
        let mut png = io::Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let mut png = png.into_inner();
        // A word from its maker: "tEXt", with its checksum not looked at.
        let word = [&[0, 0, 0, 5][..], b"tEXtA\0you", &[0; 4]].concat();
        png.splice(33..33, word.clone());
        let made = turned_png(&png, 1).unwrap();
        assert!(made.windows(word.len()).any(|part| part == word));
        let plain: Vec<u8> = [&made[..33], &made[33 + word.len()..]].concat();
        let back = image::load_from_memory(&plain).unwrap();
        assert_eq!(back.rotate270(), image::DynamicImage::ImageRgba16(picture));
    }
    #[test]
    fn nonsense_is_refused() {
        assert!(turned(b"no picture", 1).is_none());
        assert!(turned_tiff(b"II*\0\xff\xff\xff\xff", 1).is_none());
        assert!(turned(&[0xff, 0xd8, 0xff, 0xe1, 0xff, 0xff], 1).is_none());
    }
    #[test]
    fn a_mirrored_one_comes_round_too() {
        for from in 1..=8 {
            assert_eq!(turn(from, 4), from);
            assert_eq!(turn(turn(from, 1), 3), from);
        }
    }
    #[test]
    fn a_copy_is_beside_it_and_a_replacement_can_be_undone() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("data/Trash");
        let path = folder.path().join("Lake.jpg");
        std::fs::write(&path, b"old").unwrap();
        let inode = std::fs::metadata(&path).unwrap().ino();
        let new = |_: &File, mut to: &File| to.write_all(b"new");
        assert_eq!(save(&path, inode, None, new).unwrap(), "Lake (copy).jpg");
        let copy = folder.path().join("Lake (copy).jpg");
        assert_eq!(std::fs::read(&copy).unwrap(), b"new");
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        // One that's another file by now is left alone.
        assert!(save(&path, inode + 1, Some(&home), new).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");

        let (done, steps) =
            crate::undo::capture(|| save(&path, inode, Some(&home), new).map(|_| ()));
        done.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read(home.join("files/Lake.jpg")).unwrap(), b"old");
        assert!(!steps.is_empty());
        // One that couldn't be made leaves everything as it was.
        let fails = |_: &File, _: &File| Err(io::Error::other("no"));
        let inode = std::fs::metadata(&path).unwrap().ino();
        assert!(save(&path, inode, Some(&home), fails).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 3);
    }
}

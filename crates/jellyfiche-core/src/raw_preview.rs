//! Previews of camera raw files built on TIFF (DNG, CR2, NEF, ARW and the
//! like). Their sensor data takes a raw developer to show, but each carries
//! a JPEG the camera rendered: this finds the one that best fits the size
//! wanted and reads only its bytes, so a large raw costs no more than its
//! preview.
use std::io::{self, Read, Seek, SeekFrom};

/// The most image directories followed, and entries read in each: real
/// files have a handful; the bounds stop a crafted one looping or ballooning.
const MAX_DIRECTORIES: usize = 16;
const MAX_ENTRIES: u16 = 1024;

/// Whether the file starts like a TIFF.
pub fn sniff(head: &[u8]) -> bool {
    head.starts_with(b"II*\0") || head.starts_with(b"MM\0*")
}

/// One embedded JPEG: where it is, and how large it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Preview {
    offset: u64,
    length: u64,
    width: u32,
    height: u32,
}

/// The embedded previews, best first for a thumbnail `edge` pixels on its
/// longest side, with the turn the camera recorded (an EXIF orientation).
pub(crate) fn previews(
    input: &mut (impl Read + Seek),
    edge: u32,
    max_length: u64,
) -> io::Result<(Vec<Preview>, u16)> {
    let size = input.seek(SeekFrom::End(0))?;
    input.seek(SeekFrom::Start(0))?;
    let mut head = [0; 8];
    input.read_exact(&mut head)?;
    if !sniff(&head) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let order = Order(head[0] == b'I');
    let mut queue = vec![order.u32(&head[4..8]) as u64];
    let mut seen = Vec::new();
    let mut found = Vec::new();
    let mut orientation = 1;
    while let Some(at) = queue.pop() {
        if at == 0 || at >= size || seen.contains(&at) || seen.len() >= MAX_DIRECTORIES {
            continue;
        }
        let first = seen.is_empty();
        seen.push(at);
        let dir = directory(input, order, at, size)?;
        if first && let Some(turn) = dir.orientation {
            orientation = turn;
        }
        queue.extend(dir.next);
        queue.extend(dir.sub);
        // Sensor data, however it's compressed, isn't a picture to show.
        if matches!(dir.photometric, Some(32803 | 34892)) {
            continue;
        }
        let jpeg = match (dir.jpeg, dir.strip) {
            (Some(range), _) => Some(range),
            (None, Some(range)) if matches!(dir.compression, Some(6 | 7)) => Some(range),
            _ => None,
        };
        if let Some((offset, length)) = jpeg
            && length > 0
            && length <= max_length
            && offset.checked_add(length).is_some_and(|end| end <= size)
        {
            found.push(Preview {
                offset,
                length,
                width: dir.width,
                height: dir.height,
            });
        }
    }
    if found.is_empty() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    // The smallest that fills the edge decodes quickest; failing that, the
    // largest there is. A preview without its size counts by its bytes.
    let long = |p: &Preview| p.width.max(p.height);
    found.sort_by_key(|p| {
        let big = long(p) >= edge;
        (
            !big,
            if big {
                long(p) as u64
            } else {
                u64::MAX - long(p) as u64
            },
            u64::MAX - p.length,
        )
    });
    Ok((found, orientation))
}

/// The best embedded preview that decodes, turned as the camera recorded.
pub fn decode(input: &mut (impl Read + Seek), edge: u32) -> io::Result<image::DynamicImage> {
    let (found, orientation) = previews(input, edge, crate::media::MAX_INPUT)?;
    let mut last = io::Error::from(io::ErrorKind::Unsupported);
    for preview in found {
        input.seek(SeekFrom::Start(preview.offset))?;
        let mut data = vec![0; preview.length as usize];
        input.read_exact(&mut data)?;
        // Raw files also hold lossless JPEG sensor data that isn't marked
        // as such; it fails to decode, and the next is tried.
        // The JPEG's own orientation, when it has one, already turned it.
        match crate::media::decode_oriented(data) {
            Ok((mut image, turned)) => {
                if !turned
                    && let Some(turn) = image::metadata::Orientation::from_exif(orientation as u8)
                {
                    image.apply_orientation(turn);
                }
                return Ok(image);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[derive(Clone, Copy)]
struct Order(bool);
impl Order {
    fn u16(self, b: &[u8]) -> u16 {
        let b = [b[0], b[1]];
        if self.0 {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    }
    fn u32(self, b: &[u8]) -> u32 {
        let b = [b[0], b[1], b[2], b[3]];
        if self.0 {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    }
}

#[derive(Default)]
struct Directory {
    width: u32,
    height: u32,
    compression: Option<u32>,
    photometric: Option<u32>,
    orientation: Option<u16>,
    /// A single strip's offset and length; several strips aren't one JPEG.
    strip: Option<(u64, u64)>,
    /// JPEGInterchangeFormat and its length.
    jpeg: Option<(u64, u64)>,
    sub: Vec<u64>,
    next: Option<u64>,
}

fn directory(
    input: &mut (impl Read + Seek),
    order: Order,
    at: u64,
    size: u64,
) -> io::Result<Directory> {
    input.seek(SeekFrom::Start(at))?;
    let mut count = [0; 2];
    input.read_exact(&mut count)?;
    let count = order.u16(&count).min(MAX_ENTRIES);
    let mut entries = vec![0; count as usize * 12 + 4];
    input.read_exact(&mut entries)?;
    let mut dir = Directory::default();
    let (mut strip_at, mut strip_len, mut jpeg_at, mut jpeg_len) = (None, None, None, None);
    for entry in entries[..count as usize * 12].as_chunks::<12>().0 {
        let tag = order.u16(&entry[0..2]);
        let kind = order.u16(&entry[2..4]);
        let n = order.u32(&entry[4..8]);
        // A single SHORT or LONG held in the entry itself.
        let value = match kind {
            3 => Some(order.u16(&entry[8..10]) as u32),
            4 | 13 => Some(order.u32(&entry[8..12])),
            _ => None,
        }
        .filter(|_| n == 1);
        match tag {
            256 => dir.width = value.unwrap_or(0),
            257 => dir.height = value.unwrap_or(0),
            259 => dir.compression = value,
            262 => dir.photometric = value,
            274 => dir.orientation = value.map(|v| v as u16),
            273 => strip_at = value,
            279 => strip_len = value,
            513 => jpeg_at = value,
            514 => jpeg_len = value,
            330 => {
                // SubIFDs: one offset inline, or several in a list.
                if n == 1 {
                    dir.sub.extend(value.map(u64::from));
                } else if matches!(kind, 4 | 13) && n as usize <= MAX_DIRECTORIES {
                    let list = order.u32(&entry[8..12]) as u64;
                    let back = input.stream_position()?;
                    if list
                        .checked_add(n as u64 * 4)
                        .is_some_and(|end| end <= size)
                    {
                        input.seek(SeekFrom::Start(list))?;
                        let mut offsets = vec![0; n as usize * 4];
                        input.read_exact(&mut offsets)?;
                        dir.sub.extend(
                            offsets
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .map(|o| order.u32(o) as u64),
                        );
                    }
                    input.seek(SeekFrom::Start(back))?;
                }
            }
            _ => {}
        }
    }
    dir.strip = strip_at.zip(strip_len).map(|(a, l)| (a as u64, l as u64));
    dir.jpeg = jpeg_at.zip(jpeg_len).map(|(a, l)| (a as u64, l as u64));
    let next = order.u32(&entries[count as usize * 12..]) as u64;
    dir.next = (next != 0).then_some(next);
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A little-endian TIFF: IFD0 holds a small JPEG and points to a SubIFD
    /// with a larger one, and to sensor data that must not be picked.
    fn raw(small: &[u8], large: &[u8], orientation: u16) -> Vec<u8> {
        fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, value: u32) {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        let mut out = b"II*\0".to_vec();
        out.extend(8u32.to_le_bytes());
        // IFD0 at 8: 7 entries, then the next offset.
        let ifd0_len = 2 + 7 * 12 + 4;
        let sub_at = 8 + ifd0_len as u32;
        let sub_len = 2 + 5 * 12 + 4;
        let cfa_at = sub_at + sub_len as u32;
        let cfa_len = 2 + 3 * 12 + 4;
        let small_at = cfa_at + cfa_len as u32;
        let large_at = small_at + small.len() as u32;
        out.extend(7u16.to_le_bytes());
        entry(&mut out, 256, 4, 256);
        entry(&mut out, 257, 4, 192);
        entry(&mut out, 259, 3, 7);
        entry(&mut out, 273, 4, small_at);
        entry(&mut out, 274, 3, orientation as u32);
        entry(&mut out, 279, 4, small.len() as u32);
        entry(&mut out, 330, 4, sub_at);
        out.extend(cfa_at.to_le_bytes());
        // The SubIFD: a full-size preview.
        out.extend(5u16.to_le_bytes());
        entry(&mut out, 256, 4, 4032);
        entry(&mut out, 257, 4, 3024);
        entry(&mut out, 259, 3, 7);
        entry(&mut out, 273, 4, large_at);
        entry(&mut out, 279, 4, large.len() as u32);
        out.extend(0u32.to_le_bytes());
        // Sensor data, JPEG-compressed but not a picture.
        out.extend(3u16.to_le_bytes());
        entry(&mut out, 262, 3, 32803);
        entry(&mut out, 273, 4, small_at);
        entry(&mut out, 279, 4, small.len() as u32);
        out.extend(0u32.to_le_bytes());
        out.extend(small);
        out.extend(large);
        out
    }

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 40, 40]))
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
            .unwrap();
        out
    }

    /// A JPEG carrying its own EXIF orientation, as an iPhone's preview does.
    fn turned_jpeg(width: u32, height: u32, orientation: u16) -> Vec<u8> {
        use image::ImageEncoder;
        let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
        exif.extend(274u16.to_le_bytes());
        exif.extend(3u16.to_le_bytes());
        exif.extend(1u32.to_le_bytes());
        exif.extend((orientation as u32).to_le_bytes());
        exif.extend(0u32.to_le_bytes());
        let mut out = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut out);
        encoder.set_exif_metadata(exif).unwrap();
        let pixels = image::RgbImage::from_pixel(width, height, image::Rgb([200, 40, 40]));
        encoder
            .write_image(&pixels, width, height, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    #[test]
    fn the_smallest_preview_that_fills_the_edge_comes_first() {
        let file = raw(b"small", b"large-preview", 6);
        let (found, orientation) = previews(&mut Cursor::new(&file), 200, 1 << 20).unwrap();
        assert_eq!(orientation, 6);
        // Sensor data is left out.
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].width, found[0].length), (256, 5));
        // Wanting more than the small one has, the full-size one leads.
        let (found, _) = previews(&mut Cursor::new(&file), 1024, 1 << 20).unwrap();
        assert_eq!(found[0].width, 4032);
        // One over the length allowed isn't offered.
        let (found, _) = previews(&mut Cursor::new(&file), 1024, 8).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].width, 256);
    }

    #[test]
    fn a_preview_decodes_turned_as_the_camera_was() {
        // Orientation 6: the camera was turned a quarter clockwise, so a
        // wide preview shows tall.
        let file = raw(&jpeg(64, 32), &jpeg(128, 64), 6);
        let image = decode(&mut Cursor::new(&file), 32).unwrap();
        assert_eq!((image.width(), image.height()), (32, 64));
        // A preview that says how it's turned is turned once, not twice.
        let file = raw(&turned_jpeg(64, 32, 6), &jpeg(128, 64), 6);
        let image = decode(&mut Cursor::new(&file), 32).unwrap();
        assert_eq!((image.width(), image.height()), (32, 64));
        // An undecodable first choice gives way to the next.
        let file = raw(b"not a jpeg", &jpeg(128, 64), 1);
        let image = decode(&mut Cursor::new(&file), 32).unwrap();
        assert_eq!((image.width(), image.height()), (128, 64));
    }

    #[test]
    fn plain_and_crafted_files_are_refused() {
        assert!(previews(&mut Cursor::new(b"\x89PNG\r\n\x1a\n...."), 256, 1 << 20).is_err());
        // A directory pointing at itself ends.
        let mut file = b"II*\0\x08\0\0\0".to_vec();
        file.extend(0u16.to_le_bytes());
        file.extend(8u32.to_le_bytes());
        assert!(previews(&mut Cursor::new(&file), 256, 1 << 20).is_err());
    }
}

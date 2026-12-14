//! Pictures stored inside other files: album art in music files and the icon
//! inside an AppImage. Runs in the sandboxed image worker; every read is
//! bounded, and only the picture's bytes come back, for `decode_still`.
use std::io::{self, Read, Seek, SeekFrom};

/// Largest picture taken from a file, and largest metadata walked to find it.
const MAX_PICTURE: u64 = 16 << 20;
const MAX_METADATA: u64 = 32 << 20;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "No embedded picture")
}
fn read_exact_vec(input: &mut impl Read, len: u64, limit: u64) -> io::Result<Vec<u8>> {
    if len > limit {
        return Err(invalid());
    }
    let mut out = Vec::new();
    input.take(len).read_to_end(&mut out)?;
    if out.len() as u64 != len {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(out)
}
fn be32(b: &[u8], at: usize) -> io::Result<u32> {
    Ok(u32::from_be_bytes(
        b.get(at..at + 4).ok_or_else(invalid)?.try_into().unwrap(),
    ))
}

/// What kind of embedded picture `head` (a file's first bytes) promises.
pub fn sniff(head: &[u8]) -> bool {
    head.starts_with(b"ID3")
        || head.starts_with(b"fLaC")
        || head.starts_with(b"OggS")
        || (head.get(4..8) == Some(b"ftyp")
            && matches!(head.get(8..11), Some(b"M4A" | b"M4B" | b"mp4")))
        || appimage(head)
}
fn appimage(head: &[u8]) -> bool {
    head.starts_with(b"\x7fELF") && head.get(8..11) == Some(b"AI\x02")
}

/// The embedded picture's encoded bytes (PNG, JPEG, SVG…).
pub fn picture(input: &mut (impl Read + Seek)) -> io::Result<Vec<u8>> {
    input.seek(SeekFrom::Start(0))?;
    let mut head = [0; 12];
    input.read_exact(&mut head)?;
    input.seek(SeekFrom::Start(0))?;
    if head.starts_with(b"ID3") {
        id3(input)
    } else if head.starts_with(b"fLaC") {
        flac(input)
    } else if head.starts_with(b"OggS") {
        ogg(input)
    } else if appimage(&head) {
        squashfs::icon(input)
    } else {
        mp4(input)
    }
}

/// A FLAC-style picture block (FLAC metadata, or Ogg's
/// METADATA_BLOCK_PICTURE): its type (3 is the front cover) and bytes.
fn flac_picture(block: &[u8]) -> io::Result<(u32, Vec<u8>)> {
    let kind = be32(block, 0)?;
    let mime = be32(block, 4)? as usize;
    let desc_at = 8 + mime;
    let desc = be32(block, desc_at)? as usize;
    let len_at = desc_at + 4 + desc + 16;
    let len = be32(block, len_at)? as usize;
    let data = block
        .get(len_at + 4..len_at + 4 + len)
        .ok_or_else(invalid)?;
    Ok((kind, data.to_vec()))
}
/// The front cover if there is one, else the first picture.
fn best(pictures: Vec<(u32, Vec<u8>)>) -> io::Result<Vec<u8>> {
    let front = pictures.iter().position(|(kind, _)| *kind == 3);
    pictures
        .into_iter()
        .nth(front.unwrap_or(0))
        .map(|(_, data)| data)
        .filter(|data| !data.is_empty())
        .ok_or_else(invalid)
}

fn flac(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut magic = [0; 4];
    input.read_exact(&mut magic)?;
    let mut pictures = Vec::new();
    let mut walked = 0u64;
    loop {
        let mut header = [0; 4];
        input.read_exact(&mut header)?;
        let last = header[0] & 0x80 != 0;
        let len = u32::from_be_bytes([0, header[1], header[2], header[3]]) as u64;
        walked += len;
        if walked > MAX_METADATA {
            break;
        }
        if header[0] & 0x7f == 6 {
            let block = read_exact_vec(input, len, MAX_PICTURE + 4096)?;
            pictures.push(flac_picture(&block)?);
        } else {
            io::copy(&mut input.take(len), &mut io::sink())?;
        }
        if last || pictures.iter().any(|(kind, _)| *kind == 3) {
            break;
        }
    }
    best(pictures)
}

fn id3(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut header = [0; 10];
    input.read_exact(&mut header)?;
    let version = header[3];
    if !(2..=4).contains(&version) {
        return Err(invalid());
    }
    let syncsafe = |b: &[u8]| {
        b.iter()
            .take(4)
            .fold(0u64, |n, &x| (n << 7) | (x as u64 & 0x7f))
    };
    let size = syncsafe(&header[6..10]);
    let mut tag = read_exact_vec(input, size, MAX_METADATA)?;
    // Version 2.2 and 2.3 unsynchronise the whole tag.
    if header[5] & 0x80 != 0 && version < 4 {
        tag = unsync(&tag);
    }
    let mut at = 0;
    // A 2.3 extended header is skipped by its size; 2.4's size includes itself.
    if header[5] & 0x40 != 0 && version >= 3 {
        let ext = if version == 4 {
            syncsafe(tag.get(0..4).ok_or_else(invalid)?) as usize
        } else {
            be32(&tag, 0)? as usize + 4
        };
        at = ext;
    }
    let mut pictures = Vec::new();
    let (id_len, header_len) = if version == 2 { (3, 6) } else { (4, 10) };
    while at + header_len <= tag.len() {
        let id = &tag[at..at + id_len];
        if id[0] == 0 {
            break;
        }
        let len = match version {
            2 => u32::from_be_bytes([0, tag[at + 3], tag[at + 4], tag[at + 5]]) as usize,
            3 => be32(&tag, at + 4)? as usize,
            _ => syncsafe(&tag[at + 4..at + 8]) as usize,
        };
        let body_at = at + header_len;
        let body = tag.get(body_at..body_at + len).ok_or_else(invalid)?;
        let flags = if version == 2 { 0 } else { tag[at + 9] };
        // Compressed or encrypted frames are skipped.
        let skip = match version {
            3 => flags & 0xc0 != 0,
            4 => flags & 0x0c != 0,
            _ => false,
        };
        if !skip && (id == b"APIC" || id == b"PIC") {
            let mut body = body.to_vec();
            if version == 4 && flags & 0x02 != 0 {
                body = unsync(&body);
            }
            if version == 4 && flags & 0x01 != 0 {
                body = body.get(4..).ok_or_else(invalid)?.to_vec();
            }
            if let Some(picture) = apic(&body, version == 2) {
                pictures.push(picture);
            }
        }
        at = body_at + len;
    }
    best(pictures)
}
fn unsync(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut previous = 0;
    for &b in data {
        if !(previous == 0xff && b == 0) {
            out.push(b);
        }
        previous = b;
    }
    out
}
/// An ID3 picture frame: text encoding, MIME type (or 2.2's three-letter
/// format), picture type, description, then the picture.
fn apic(body: &[u8], v22: bool) -> Option<(u32, Vec<u8>)> {
    let encoding = *body.first()?;
    let mut at = 1;
    if v22 {
        at += 3;
    } else {
        at += body.get(at..)?.iter().position(|&b| b == 0)? + 1;
    }
    let kind = *body.get(at)? as u32;
    at += 1;
    // UTF-16 descriptions end with two zero bytes on an even boundary.
    if matches!(encoding, 1 | 2) {
        let rest = body.get(at..)?;
        let end = rest.chunks(2).position(|c| c == [0, 0])?;
        at += end * 2 + 2;
    } else {
        at += body.get(at..)?.iter().position(|&b| b == 0)? + 1;
    }
    Some((kind, body.get(at..)?.to_vec()))
}

/// MP4 audio: moov › udta › meta › ilst › covr › data.
fn mp4(input: &mut (impl Read + Seek)) -> io::Result<Vec<u8>> {
    let end = input.seek(SeekFrom::End(0))?;
    let path: [&[u8; 4]; 5] = [b"moov", b"udta", b"meta", b"ilst", b"covr"];
    let (mut start, mut stop) = (0, end);
    for name in path {
        let (inner, inner_end) = find_box(input, start, stop, name)?;
        // `meta` is a full box: version and flags precede its children.
        start = if name == b"meta" { inner + 4 } else { inner };
        stop = inner_end;
    }
    let (data, data_end) = find_box(input, start, stop, b"data")?;
    // Type indicator and locale precede the picture.
    input.seek(SeekFrom::Start(data + 8))?;
    read_exact_vec(input, data_end.saturating_sub(data + 8), MAX_PICTURE)
}
/// The content range of the first `name` box between `start` and `end`.
fn find_box(
    input: &mut (impl Read + Seek),
    mut start: u64,
    end: u64,
    name: &[u8; 4],
) -> io::Result<(u64, u64)> {
    for _ in 0..4096 {
        if start + 8 > end {
            break;
        }
        input.seek(SeekFrom::Start(start))?;
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let mut size = u32::from_be_bytes(header[..4].try_into().unwrap()) as u64;
        let mut content = start + 8;
        if size == 1 {
            let mut large = [0; 8];
            input.read_exact(&mut large)?;
            size = u64::from_be_bytes(large);
            content += 8;
        } else if size == 0 {
            size = end - start;
        }
        if size < content - start || start + size > end {
            break;
        }
        if &header[4..] == name {
            return Ok((content, start + size));
        }
        start += size;
    }
    Err(invalid())
}

/// Ogg Vorbis and Opus: METADATA_BLOCK_PICTURE in the comment header, the
/// stream's second packet, which may span pages.
fn ogg(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut packets: Vec<Vec<u8>> = vec![Vec::new()];
    let mut walked = 0u64;
    while packets.len() < 3 {
        let mut header = [0; 27];
        input.read_exact(&mut header)?;
        if &header[..4] != b"OggS" {
            return Err(invalid());
        }
        let mut lacing = vec![0; header[26] as usize];
        input.read_exact(&mut lacing)?;
        for &len in &lacing {
            walked += len as u64;
            if walked > MAX_METADATA {
                return Err(invalid());
            }
            let mut chunk = vec![0; len as usize];
            input.read_exact(&mut chunk)?;
            packets.last_mut().unwrap().extend_from_slice(&chunk);
            if len < 255 {
                packets.push(Vec::new());
            }
        }
    }
    let comments = &packets[1];
    let body = comments
        .strip_prefix(b"\x03vorbis")
        .or_else(|| comments.strip_prefix(b"OpusTags"))
        .ok_or_else(invalid)?;
    let le = |at: usize| -> io::Result<usize> {
        Ok(u32::from_le_bytes(
            body.get(at..at + 4)
                .ok_or_else(invalid)?
                .try_into()
                .unwrap(),
        ) as usize)
    };
    let mut at = 4 + le(0)?;
    let count = le(at)?;
    at += 4;
    let mut pictures = Vec::new();
    for _ in 0..count.min(4096) {
        let len = le(at)?;
        let comment = body.get(at + 4..at + 4 + len).ok_or_else(invalid)?;
        at += 4 + len;
        let key = b"METADATA_BLOCK_PICTURE=";
        if comment.len() > key.len() && comment[..key.len()].eq_ignore_ascii_case(key) {
            let block = base64(&comment[key.len()..]).ok_or_else(invalid)?;
            pictures.push(flac_picture(&block)?);
        }
    }
    best(pictures)
}
fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for &c in text {
        if c == b'=' {
            break;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        bits = (bits << 6) | value(c)? as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

/// The icon an AppImage shows: `.DirIcon` at the root of its squashfs
/// image, which follows the ELF runtime.
mod squashfs {
    use super::{MAX_PICTURE, invalid, read_exact_vec};
    use std::io::{self, Read, Seek, SeekFrom};

    const METADATA: usize = 8192;

    fn le16(b: &[u8], at: usize) -> io::Result<u16> {
        Ok(u16::from_le_bytes(
            b.get(at..at + 2).ok_or_else(invalid)?.try_into().unwrap(),
        ))
    }
    fn le32(b: &[u8], at: usize) -> io::Result<u32> {
        Ok(u32::from_le_bytes(
            b.get(at..at + 4).ok_or_else(invalid)?.try_into().unwrap(),
        ))
    }
    fn le64(b: &[u8], at: usize) -> io::Result<u64> {
        Ok(u64::from_le_bytes(
            b.get(at..at + 8).ok_or_else(invalid)?.try_into().unwrap(),
        ))
    }

    /// Where the runtime ELF ends: past its section headers.
    fn image_start(input: &mut (impl Read + Seek)) -> io::Result<u64> {
        let mut elf = [0; 64];
        input.seek(SeekFrom::Start(0))?;
        input.read_exact(&mut elf)?;
        if elf[5] != 1 {
            return Err(invalid());
        }
        Ok(match elf[4] {
            2 => le64(&elf, 0x28)? + le16(&elf, 0x3a)? as u64 * le16(&elf, 0x3c)? as u64,
            1 => le32(&elf, 0x20)? as u64 + le16(&elf, 0x2e)? as u64 * le16(&elf, 0x30)? as u64,
            _ => return Err(invalid()),
        })
    }

    struct Image<'a, R> {
        input: &'a mut R,
        start: u64,
        compression: u16,
        block_size: u32,
        inodes: u64,
        directories: u64,
        fragments: u64,
    }
    impl<R: Read + Seek> Image<'_, R> {
        fn decompress(&self, data: &[u8], limit: usize) -> io::Result<Vec<u8>> {
            let mut out = Vec::new();
            match self.compression {
                1 => {
                    flate2::read::ZlibDecoder::new(data)
                        .take(limit as u64 + 1)
                        .read_to_end(&mut out)?;
                }
                4 => {
                    lzma_rust2::XzReader::new_mem_limit(data, false, 128 << 10)
                        .take(limit as u64 + 1)
                        .read_to_end(&mut out)?;
                }
                5 => out = lz4_flex::block::decompress(data, limit).map_err(io::Error::other)?,
                6 => {
                    let mut cursor = io::Cursor::new(data);
                    ruzstd::decoding::StreamingDecoder::new(&mut cursor)
                        .map_err(io::Error::other)?
                        .take(limit as u64 + 1)
                        .read_to_end(&mut out)?;
                }
                _ => return Err(io::ErrorKind::Unsupported.into()),
            }
            if out.len() > limit {
                return Err(invalid());
            }
            Ok(out)
        }
        /// One metadata block at `at` (from the image start): its contents
        /// and the stored size, for stepping to the next.
        fn metadata(&mut self, at: u64) -> io::Result<(Vec<u8>, u64)> {
            self.input.seek(SeekFrom::Start(self.start + at))?;
            let mut header = [0; 2];
            self.input.read_exact(&mut header)?;
            let header = u16::from_le_bytes(header);
            let len = (header & 0x7fff) as u64;
            let raw = read_exact_vec(self.input, len, METADATA as u64)?;
            let data = if header & 0x8000 != 0 {
                raw
            } else {
                self.decompress(&raw, METADATA)?
            };
            Ok((data, 2 + len))
        }
        /// `len` bytes of metadata from `block` (relative to `table`) at
        /// `offset`, following on into later blocks.
        fn read_meta(
            &mut self,
            table: u64,
            block: u64,
            offset: usize,
            len: usize,
        ) -> io::Result<Vec<u8>> {
            let mut out = Vec::new();
            let mut at = table + block;
            let mut offset = offset;
            while out.len() < len {
                // The table may end before `len`: callers check what they use.
                let (data, stored) = match self.metadata(at) {
                    Ok(block) => block,
                    Err(_) if !out.is_empty() => break,
                    Err(e) => return Err(e),
                };
                out.extend_from_slice(data.get(offset..).ok_or_else(invalid)?);
                offset = 0;
                at += stored;
                if out.len() > 1 << 20 {
                    return Err(invalid());
                }
            }
            out.truncate(len);
            Ok(out)
        }
        fn inode(&mut self, reference: u64) -> io::Result<Vec<u8>> {
            let (block, offset) = (reference >> 16, (reference & 0xffff) as usize);
            let head = self.read_meta(self.inodes, block, offset, 64)?;
            // A file's inode goes on with its block list.
            let (size, list_at, fragment) = match le16(&head, 0)? {
                2 => (le32(&head, 28)? as u64, 32, le32(&head, 20)?),
                9 => (le64(&head, 24)?, 56, le32(&head, 44)?),
                // A symlink goes on with its target.
                3 | 10 => {
                    let len = le32(&head, 20)? as usize;
                    if len > 4096 {
                        return Err(invalid());
                    }
                    return self.read_meta(self.inodes, block, offset, 24 + len);
                }
                _ => return Ok(head),
            };
            if size > MAX_PICTURE {
                return Err(invalid());
            }
            let block_size = self.block_size as u64;
            let blocks = if fragment == u32::MAX {
                size.div_ceil(block_size)
            } else {
                size / block_size
            };
            self.read_meta(self.inodes, block, offset, list_at + 4 * blocks as usize)
        }
        /// The entries of the directory inode `dir`: names and inode references.
        fn list(&mut self, dir: &[u8]) -> io::Result<Vec<(Vec<u8>, u64)>> {
            let (block, offset, size) = match le16(dir, 0)? {
                1 => (le32(dir, 16)?, le16(dir, 26)?, le16(dir, 24)? as u32),
                8 => (le32(dir, 24)?, le16(dir, 34)?, le32(dir, 20)?),
                _ => return Err(invalid()),
            };
            let size = size.saturating_sub(3) as usize;
            if size > 1 << 20 {
                return Err(invalid());
            }
            let data = self.read_meta(self.directories, block as u64, offset as usize, size)?;
            let mut entries = Vec::new();
            let mut at = 0;
            while at + 12 <= data.len() {
                let count = le32(&data, at)? as usize + 1;
                let start = le32(&data, at + 4)? as u64;
                at += 12;
                for _ in 0..count.min(256) {
                    let offset = le16(&data, at)? as u64;
                    let name_len = le16(&data, at + 6)? as usize + 1;
                    let name = data.get(at + 8..at + 8 + name_len).ok_or_else(invalid)?;
                    entries.push((name.to_vec(), (start << 16) | offset));
                    at += 8 + name_len;
                }
            }
            Ok(entries)
        }
        /// A regular file's contents.
        fn file(&mut self, inode: &[u8]) -> io::Result<Vec<u8>> {
            let (blocks_start, fragment, frag_offset, size, list_at) = match le16(inode, 0)? {
                2 => (
                    le32(inode, 16)? as u64,
                    le32(inode, 20)?,
                    le32(inode, 24)?,
                    le32(inode, 28)? as u64,
                    32,
                ),
                9 => (
                    le64(inode, 16)?,
                    le32(inode, 44)?,
                    le32(inode, 48)?,
                    le64(inode, 24)?,
                    56,
                ),
                _ => return Err(invalid()),
            };
            if size > MAX_PICTURE {
                return Err(invalid());
            }
            let block_size = self.block_size as u64;
            let whole = if fragment == u32::MAX {
                size.div_ceil(block_size)
            } else {
                size / block_size
            };
            let mut out = Vec::with_capacity(size as usize);
            let mut at = blocks_start;
            for i in 0..whole as usize {
                let entry = le32(inode, list_at + 4 * i)?;
                let stored = (entry & 0xff_ffff) as u64;
                let want = (size - out.len() as u64).min(block_size) as usize;
                if stored == 0 {
                    out.resize(out.len() + want, 0);
                    continue;
                }
                self.input.seek(SeekFrom::Start(self.start + at))?;
                let raw = read_exact_vec(self.input, stored, block_size)?;
                at += stored;
                if entry & 0x100_0000 != 0 {
                    out.extend_from_slice(&raw);
                } else {
                    out.extend(self.decompress(&raw, block_size as usize)?);
                }
            }
            if fragment != u32::MAX {
                // The fragment table lists metadata blocks of 16-byte entries.
                let index = fragment as u64;
                self.input.seek(SeekFrom::Start(
                    self.start + self.fragments + (index / 512) * 8,
                ))?;
                let mut location = [0; 8];
                self.input.read_exact(&mut location)?;
                let table = u64::from_le_bytes(location);
                let entry = self.read_meta(table, 0, (index % 512) as usize * 16, 16)?;
                let (start, stored) = (le64(&entry, 0)?, le32(&entry, 8)?);
                self.input.seek(SeekFrom::Start(self.start + start))?;
                let raw = read_exact_vec(self.input, (stored & 0xff_ffff) as u64, block_size)?;
                let block = if stored & 0x100_0000 != 0 {
                    raw
                } else {
                    self.decompress(&raw, block_size as usize)?
                };
                let tail = (size - out.len() as u64) as usize;
                let from = frag_offset as usize;
                out.extend_from_slice(block.get(from..from + tail).ok_or_else(invalid)?);
            }
            out.truncate(size as usize);
            Ok(out)
        }
    }

    pub fn icon(input: &mut (impl Read + Seek)) -> io::Result<Vec<u8>> {
        let start = image_start(input)?;
        input.seek(SeekFrom::Start(start))?;
        let mut sb = [0; 96];
        input.read_exact(&mut sb)?;
        if &sb[..4] != b"hsqs" || le16(&sb, 28)? != 4 {
            return Err(invalid());
        }
        let block_size = le32(&sb, 12)?;
        if !(4096..=1 << 20).contains(&block_size) {
            return Err(invalid());
        }
        let mut image = Image {
            input,
            start,
            compression: le16(&sb, 20)?,
            block_size,
            inodes: le64(&sb, 64)?,
            directories: le64(&sb, 72)?,
            fragments: le64(&sb, 80)?,
        };
        let root = image.inode(le64(&sb, 32)?)?;
        // Follow `.DirIcon` through symlinks (to a path from the root), at most a few.
        let mut path = vec![b".DirIcon".to_vec()];
        for _ in 0..8 {
            let mut dir = root.clone();
            let mut found = None;
            for (i, part) in path.iter().enumerate() {
                let entries = image.list(&dir)?;
                let reference = entries
                    .iter()
                    .find(|(name, _)| name == part)
                    .map(|(_, r)| *r)
                    .ok_or_else(invalid)?;
                let inode = image.inode(reference)?;
                if i + 1 < path.len() {
                    dir = inode;
                } else {
                    found = Some(inode);
                }
            }
            let inode = found.ok_or_else(invalid)?;
            match le16(&inode, 0)? {
                2 | 9 => return image.file(&inode),
                3 | 10 => {
                    let len = le32(&inode, 20)? as usize;
                    let target = inode.get(24..24 + len).ok_or_else(invalid)?;
                    let target = target.strip_prefix(b"./").unwrap_or(target);
                    let target = target.strip_prefix(b"/").unwrap_or(target);
                    path = target
                        .split(|&b| b == b'/')
                        .filter(|p| !p.is_empty() && *p != b".")
                        .map(<[u8]>::to_vec)
                        .collect();
                    if path.is_empty() || path.iter().any(|p| p == b"..") {
                        return Err(invalid());
                    }
                }
                _ => return Err(invalid()),
            }
        }
        Err(invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

    fn flac_block(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(kind.to_be_bytes());
        b.extend(9u32.to_be_bytes());
        b.extend(b"image/png");
        b.extend(0u32.to_be_bytes());
        b.extend([0; 16]);
        b.extend((data.len() as u32).to_be_bytes());
        b.extend(data);
        b
    }
    #[test]
    fn finds_flac_and_id3_covers_preferring_the_front() {
        let mut flac = b"fLaC".to_vec();
        for (last, block) in [(false, flac_block(4, b"back")), (true, flac_block(3, PNG))] {
            flac.push(if last { 0x86 } else { 0x06 });
            flac.extend(&(block.len() as u32).to_be_bytes()[1..]);
            flac.extend(block);
        }
        assert_eq!(picture(&mut io::Cursor::new(flac)).unwrap(), PNG);

        let mut frame = vec![0];
        frame.extend(b"image/png\0");
        frame.push(3);
        frame.extend(b"cover\0");
        frame.extend(PNG);
        let mut tag = b"APIC".to_vec();
        tag.extend((frame.len() as u32).to_be_bytes());
        tag.extend([0, 0]);
        tag.extend(&frame);
        let mut id3 = b"ID3\x03\x00\x00".to_vec();
        let n = tag.len();
        id3.extend([
            (n >> 21) as u8 & 0x7f,
            (n >> 14) as u8 & 0x7f,
            (n >> 7) as u8 & 0x7f,
            n as u8 & 0x7f,
        ]);
        id3.extend(tag);
        id3.extend(b"\xff\xfbaudio");
        assert_eq!(picture(&mut io::Cursor::new(id3)).unwrap(), PNG);
    }
    #[test]
    fn finds_mp4_and_ogg_covers() {
        fn atom(name: &[u8], body: &[u8]) -> Vec<u8> {
            let mut a = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            a.extend(name);
            a.extend(body);
            a
        }
        let mut data = vec![0, 0, 0, 14, 0, 0, 0, 0];
        data.extend(PNG);
        let mut meta = vec![0; 4];
        meta.extend(atom(b"ilst", &atom(b"covr", &atom(b"data", &data))));
        let moov = atom(b"moov", &atom(b"udta", &atom(b"meta", &meta)));
        let mut m4a = atom(b"ftyp", b"M4A \0\0\0\0");
        m4a.extend(moov);
        assert!(sniff(&m4a));
        assert_eq!(picture(&mut io::Cursor::new(m4a)).unwrap(), PNG);

        let encoded = {
            let raw = flac_block(3, PNG);
            let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut out = Vec::new();
            for chunk in raw.chunks(3) {
                let n = chunk
                    .iter()
                    .enumerate()
                    .fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
                for i in 0..4 {
                    out.push(if i <= chunk.len() {
                        table[(n >> (18 - 6 * i)) as usize & 63]
                    } else {
                        b'='
                    });
                }
            }
            out
        };
        let mut comment = b"METADATA_BLOCK_PICTURE=".to_vec();
        comment.extend(encoded);
        let mut tags = b"OpusTags".to_vec();
        tags.extend(0u32.to_le_bytes());
        tags.extend(1u32.to_le_bytes());
        tags.extend((comment.len() as u32).to_le_bytes());
        tags.extend(&comment);
        let page = |packets: &[&[u8]]| {
            let mut lacing = Vec::new();
            let mut body: Vec<u8> = Vec::new();
            for p in packets {
                let mut left = p.len();
                while left >= 255 {
                    lacing.push(255);
                    left -= 255;
                }
                lacing.push(left as u8);
                body.extend(*p);
            }
            let mut out = b"OggS".to_vec();
            out.extend([0; 22]);
            out.push(lacing.len() as u8);
            out.extend(lacing);
            out.extend(body);
            out
        };
        let mut ogg = page(&[b"OpusHead........"]);
        ogg.extend(page(&[&tags]));
        assert_eq!(picture(&mut io::Cursor::new(ogg)).unwrap(), PNG);
    }
}

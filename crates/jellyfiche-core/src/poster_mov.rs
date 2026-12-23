//! MP4 and MOV details mp4 0.14 doesn't give: the visual sample description
//! for JPEG and hvc1, the top-level boxes, random access points, and samples in
//! fragmented files. Offsets, lengths, sync tables and timestamps otherwise
//! come from mp4.
use heic_rs::boxes::{BoxHeader, BoxIter};
use std::io::{self, Read, Seek, SeekFrom};
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn child<'a>(data: &'a [u8], code: &[u8; 4]) -> io::Result<&'a [u8]> {
    Ok(BoxIter::new(data)
        .require(code, "MOV metadata")
        .map_err(err)?
        .payload)
}
/// The boxes after a visual sample entry's fixed fields. QuickTime may close
/// the list with a 32-bit zero terminator, as iPhone video does; it is not a
/// box, and reading it as one fails.
fn entry_boxes(payload: &[u8]) -> io::Result<&[u8]> {
    let boxes = payload.get(78..).ok_or_else(invalid)?;
    let whole = |end: usize| {
        let mut at = 0;
        while at < end {
            let Some(size) = boxes.get(at..at + 4) else {
                return false;
            };
            let size = u32::from_be_bytes(size.try_into().unwrap()) as usize;
            if size < 8 {
                return false;
            }
            at += size;
        }
        at == end
    };
    Ok(match boxes.len().checked_sub(4) {
        Some(end) if boxes[end..] == [0; 4] && whole(end) => &boxes[..end],
        _ => boxes,
    })
}
pub enum Codec {
    Jpeg,
    Hevc(Vec<u8>, heic_rs::Nclx),
    /// Sequence header OBUs from `av1C`.
    Av1(Vec<u8>),
}
/// The largest movie index read for a poster. Long recordings index every
/// frame: an hour of phone video takes about 5 MB.
pub const MOOV_MAX: u64 = 32 << 20;
pub fn description(input: &mut (impl Read + Seek), size: u64, id: u32) -> io::Result<Codec> {
    input.rewind()?;
    let mut pos = 0;
    for _ in 0..4096 {
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let mut length = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        let mut overhead = 8;
        if length == 1 {
            let mut ext = [0; 8];
            input.read_exact(&mut ext)?;
            length = u64::from_be_bytes(ext);
            overhead = 16;
        }
        if length == 0 {
            length = size - pos
        }
        let end = pos
            .checked_add(length)
            .filter(|&n| n <= size && length >= overhead)
            .ok_or_else(invalid)?;
        if &header[4..] == b"moov" {
            if length - overhead > MOOV_MAX {
                return Err(io::Error::other("MOV metadata exceeds poster budget"));
            }
            let mut data = vec![0; (length - overhead) as usize];
            input.read_exact(&mut data)?;
            for track in BoxIter::new(&data) {
                let track = track.map_err(err)?;
                if !track.is(b"trak") {
                    continue;
                }
                let tkhd = child(track.payload, b"tkhd")?;
                let start = match tkhd.first() {
                    Some(0) => 12,
                    Some(1) => 20,
                    _ => return Err(invalid()),
                };
                if tkhd.get(start..start + 4) != Some(&id.to_be_bytes()) {
                    continue;
                }
                let mut stsd = track.payload;
                for code in [b"mdia", b"minf", b"stbl", b"stsd"] {
                    stsd = child(stsd, code)?
                }
                if stsd.get(4..8) != Some(&1u32.to_be_bytes()) {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                let entry = BoxIter::new(&stsd[8..])
                    .next()
                    .ok_or_else(invalid)?
                    .map_err(err)?;
                return match &entry.boxtype {
                    b"jpeg" => Ok(Codec::Jpeg),
                    b"av01" => {
                        let boxes = entry_boxes(entry.payload)?;
                        let config = child(boxes, b"av1C")?;
                        Ok(Codec::Av1(config.get(4..).ok_or_else(invalid)?.to_vec()))
                    }
                    b"hvc1" | b"hev1" => {
                        let boxes = entry_boxes(entry.payload)?;
                        let config = child(boxes, b"hvcC")?.to_vec();
                        let mut color = heic_rs::Nclx::default();
                        if let Some(colr) = BoxIter::new(boxes).find(b"colr").map_err(err)? {
                            let p = colr.payload;
                            if p.len() < 10
                                || !matches!(&p[..4], b"nclc" | b"nclx")
                                || p.starts_with(b"nclx") && p.len() < 11
                            {
                                return Err(io::ErrorKind::Unsupported.into());
                            }
                            color.primaries = u16::from_be_bytes([p[4], p[5]]);
                            color.transfer = u16::from_be_bytes([p[6], p[7]]);
                            color.matrix_code = u16::from_be_bytes([p[8], p[9]]);
                            if !(matches!(color.transfer, 1 | 2 | 6 | 13)
                                && matches!(color.matrix_code, 1 | 5 | 6)
                                || matches!(color.transfer, 16 | 18)
                                    && color.primaries == 9
                                    && color.matrix_code == 9)
                            {
                                return Err(io::ErrorKind::Unsupported.into());
                            }
                            color.matrix =
                                heic_rs::MatrixCoefficients::from_code(color.matrix_code);
                            if p.starts_with(b"nclx") && p.get(10).is_some_and(|v| v & 128 != 0) {
                                color.range = heic_rs::Range::Full
                            }
                        }
                        // Only the explicitly backwards-compatible Dolby Vision base
                        // layers are usable; never treat profile 5 as ordinary HEVC.
                        for tag in [b"dvcC", b"dvvC"] {
                            if let Some(dv) = BoxIter::new(boxes).find(tag).map_err(err)? {
                                let p = dv.payload;
                                if p.len() < 24
                                    || p[2] >> 1 != 8
                                    || p[3] & 3 != 1
                                    || !matches!((p[4] >> 4, color.transfer), (4, 18) | (1, 16))
                                {
                                    return Err(io::ErrorKind::Unsupported.into());
                                }
                            }
                        }
                        Ok(Codec::Hevc(config, color))
                    }
                    _ => Err(io::ErrorKind::Unsupported.into()),
                };
            }
            break;
        }
        if end == size {
            break;
        }
        input.seek(SeekFrom::Start(end))?;
        pos = end;
    }
    Err(io::ErrorKind::Unsupported.into())
}
impl Codec {
    pub fn decode(&self, sample: &[u8]) -> io::Result<image::DynamicImage> {
        match self {
            Self::Jpeg if sample.starts_with(&[0xff, 0xd8]) => {
                crate::media::decode_still(sample.to_vec())
            }
            Self::Jpeg => Err(invalid()),
            Self::Av1(config) => crate::poster_av1::decode(config, sample),
            Self::Hevc(config, color) => {
                let config = heic_rs::props::hvcc::parse(&BoxHeader {
                    boxtype: *b"hvcC",
                    payload: config,
                    uuid: None,
                    offset: 0,
                })
                .map_err(err)?;
                let mut sets = config.parameter_sets();
                let nals = config.split_nals(sample).map_err(err)?;
                let mut slices = Vec::new();
                for nal in nals {
                    let kind = (nal.first().ok_or_else(invalid)? >> 1) & 63;
                    match kind {
                        32..=34 => sets.push(nal),
                        16..=21 => slices.push(nal),
                        0..=31 => return Err(io::ErrorKind::Unsupported.into()),
                        _ => (),
                    }
                }
                if slices.is_empty() {
                    return Err(invalid());
                }
                let info = heic_rs::hevc::probe(&sets).map_err(err)?;
                if !matches!(info.bit_depth, 8 | 10) {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                if u64::from(info.width) * u64::from(info.height) > 12_000_000 {
                    return Err(io::Error::other("HEVC poster exceeds pixel budget"));
                }
                let frame = heic_rs::hevc::decode_still(&sets, &slices).map_err(err)?;
                let hdr = matches!(color.transfer, 16 | 18);
                let rgb = heic_rs::color::convert(
                    &frame,
                    None,
                    *color,
                    if hdr {
                        heic_rs::PixelLayout::Rgba16
                    } else {
                        heic_rs::PixelLayout::Rgba8
                    },
                    12_000_000,
                    Some(1),
                )
                .map_err(err)?;
                if hdr {
                    return crate::poster_color::hdr_poster(
                        rgb.width,
                        rgb.height,
                        &rgb.data,
                        color.transfer,
                    );
                }
                image::RgbaImage::from_raw(rgb.width, rgb.height, rgb.data)
                    .map(image::DynamicImage::ImageRgba8)
                    .ok_or_else(invalid)
            }
        }
    }
}

/// Walks top-level boxes from `from`, calling `visit(kind, start, header,
/// end)` until it returns false, the file ends or a header is malformed.
/// Only headers are read, so with an unbuffered reader a long fragmented
/// file costs about 16 bytes per box.
pub fn top_level_boxes(
    input: &mut (impl Read + Seek),
    from: u64,
    size: u64,
    mut visit: impl FnMut(&[u8; 4], u64, u64, u64) -> bool,
) -> io::Result<()> {
    let mut pos = from;
    for _ in 0..2_000_000 {
        if pos + 8 > size {
            break;
        }
        input.seek(SeekFrom::Start(pos))?;
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let mut length = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        let mut overhead = 8;
        if length == 1 {
            let mut ext = [0; 8];
            input.read_exact(&mut ext)?;
            length = u64::from_be_bytes(ext);
            overhead = 16;
        } else if length == 0 {
            length = size - pos;
        }
        if length < overhead || length > size - pos {
            break;
        }
        let kind: [u8; 4] = header[4..].try_into().unwrap();
        if !visit(&kind, pos, overhead, pos + length) {
            break;
        }
        pos += length;
    }
    Ok(())
}

/// Keyframes of track `id` listed in a trailing `mfra` index, which many
/// muxers write: `(decode time, moof offset)`, sorted by time, for keyframes
/// that begin their fragment. Empty when the file has no usable index.
pub fn random_access_points(input: &mut (impl Read + Seek), size: u64, id: u32) -> Vec<(u64, u64)> {
    let mut read = || -> io::Result<Vec<(u64, u64)>> {
        let mut points = Vec::new();
        if size < 16 {
            return Ok(points);
        }
        input.seek(SeekFrom::End(-16))?;
        let mut tail = [0; 16];
        input.read_exact(&mut tail)?;
        let length = u64::from(u32::from_be_bytes(tail[12..].try_into().unwrap()));
        if &tail[4..8] != b"mfro" || !(16..=(4 << 20)).contains(&length) || length > size {
            return Ok(points);
        }
        input.seek(SeekFrom::Start(size - length))?;
        let mut mfra = vec![0; length as usize];
        input.read_exact(&mut mfra)?;
        if &mfra[4..8] != b"mfra" {
            return Ok(points);
        }
        let number = |data: &[u8], at: usize, bytes: usize| -> io::Result<u64> {
            let field = data.get(at..at + bytes).ok_or_else(invalid)?;
            Ok(field.iter().fold(0, |n, &b| n << 8 | u64::from(b)))
        };
        for tfra in BoxIter::new(&mfra[8..]).flatten().filter(|b| b.is(b"tfra")) {
            let p = tfra.payload;
            if number(p, 4, 4)? != u64::from(id) {
                continue;
            }
            let wide = if p.first() == Some(&1) { 8 } else { 4 };
            let sizes = number(p, 8, 4)?;
            let [traf, run, sample] = [4, 2, 0].map(|shift| ((sizes >> shift) & 3) as usize + 1);
            let mut at = 16;
            for _ in 0..number(p, 12, 4)?.min(1_000_000) {
                let time = number(p, at, wide)?;
                let offset = number(p, at + wide, wide)?;
                at += 2 * wide;
                let first = [traf, run, sample].into_iter().all(|bytes| {
                    let n = number(p, at, bytes);
                    at += bytes;
                    n.is_ok_and(|n| n == 1)
                });
                if first && offset < size {
                    points.push((time, offset));
                }
            }
        }
        points.sort_unstable();
        Ok(points)
    };
    read().unwrap_or_default()
}

/// Top-level `moof` offsets for files without an `mfra` index, walked from
/// box headers only as far as a candidate needs.
pub struct FragmentWalk {
    next: u64,
    offsets: Vec<u64>,
    done: bool,
}
impl FragmentWalk {
    pub fn new(from: u64) -> Self {
        Self {
            next: from,
            offsets: Vec::new(),
            done: false,
        }
    }
    /// The last fragment starting at or before byte `target`.
    pub fn before(
        &mut self,
        input: &mut (impl Read + Seek),
        size: u64,
        target: u64,
    ) -> Option<u64> {
        if !self.done && self.next <= target {
            let (offsets, mut next) = (&mut self.offsets, self.next);
            let walked = top_level_boxes(input, self.next, size, |kind, start, _, end| {
                if kind == b"moof" {
                    offsets.push(start);
                }
                next = end;
                end <= target
            });
            self.done = walked.is_err() || next >= size || next == self.next;
            self.next = next;
        }
        let at = self.offsets.partition_point(|&offset| offset <= target);
        at.checked_sub(1).map(|i| self.offsets[i])
    }
}

/// Resolve the first sync sample of the selected fragmented track, walking
/// top-level boxes from the one at `start` (0, or a `moof` offset). This
/// narrow adapter avoids mp4 0.14's incomplete fragmented sample-offset
/// calculation. Unsupported implicit bases/runs fail closed; no movie-wide
/// frame scan.
pub fn fragment_sample_at(
    input: &mut (impl Read + Seek),
    size: u64,
    id: u32,
    start: u64,
) -> io::Result<Vec<u8>> {
    fn word(data: &[u8], at: usize) -> io::Result<u32> {
        Ok(u32::from_be_bytes(
            data.get(at..at + 4)
                .ok_or_else(invalid)?
                .try_into()
                .unwrap(),
        ))
    }
    input.seek(SeekFrom::Start(start))?;
    let mut pos = start;
    let mut sample = None;
    for _ in 0..4096 {
        if pos == size {
            break;
        }
        let mut header = [0; 8];
        input.read_exact(&mut header)?;
        let mut length = u64::from(u32::from_be_bytes(header[..4].try_into().unwrap()));
        let mut overhead = 8;
        if length == 1 {
            let mut ext = [0; 8];
            input.read_exact(&mut ext)?;
            length = u64::from_be_bytes(ext);
            overhead = 16;
        } else if length == 0 {
            length = size - pos;
        }
        let end = pos
            .checked_add(length)
            .filter(|&n| n <= size && length >= overhead)
            .ok_or_else(invalid)?;
        if &header[4..] == b"moof" && sample.is_none() {
            if length - overhead > 2 << 20 {
                return Err(io::Error::other("Fragment metadata exceeds poster budget"));
            }
            let mut data = vec![0; (length - overhead) as usize];
            input.read_exact(&mut data)?;
            for (index, traf) in BoxIter::new(&data)
                .filter(|b| b.as_ref().map_or(true, |b| b.is(b"traf")))
                .enumerate()
            {
                let traf = traf.map_err(err)?;
                let tfhd = child(traf.payload, b"tfhd")?;
                if word(tfhd, 4)? != id {
                    continue;
                }
                let flags = word(tfhd, 0)?;
                if flags & !0x03003b != 0 || flags & 0x010000 != 0 {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                let mut at = 8;
                let base = if flags & 1 != 0 {
                    let base = u64::from_be_bytes(
                        tfhd.get(at..at + 8)
                            .ok_or_else(invalid)?
                            .try_into()
                            .unwrap(),
                    );
                    at += 8;
                    base
                } else if flags & 0x020000 != 0 || index == 0 {
                    pos
                } else {
                    return Err(io::ErrorKind::Unsupported.into());
                };
                if flags & 2 != 0 {
                    if word(tfhd, at)? != 1 {
                        return Err(io::ErrorKind::Unsupported.into());
                    }
                    at += 4;
                }
                if flags & 8 != 0 {
                    word(tfhd, at)?;
                    at += 4;
                }
                let default_size = if flags & 16 != 0 {
                    let n = word(tfhd, at)?;
                    at += 4;
                    Some(n)
                } else {
                    None
                };
                let default_flags = if flags & 32 != 0 {
                    Some(word(tfhd, at)?)
                } else {
                    None
                };
                let runs: Vec<_> = BoxIter::new(traf.payload)
                    .filter(|b| b.as_ref().map_or(true, |b| b.is(b"trun")))
                    .collect();
                if runs.len() != 1 {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                let run = runs.into_iter().next().unwrap().map_err(err)?;
                let run = run.payload;
                let flags = word(run, 0)?;
                if flags & !0x01000f05 != 0 || word(run, 4)? == 0 || flags & 1 == 0 {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                let count = u64::from(word(run, 4)?);
                let header_bytes = 12 + if flags & 4 != 0 { 4 } else { 0 };
                let words = ((flags >> 8) & 15).count_ones();
                if header_bytes + count * u64::from(words) * 4 != run.len() as u64 {
                    return Err(invalid());
                }
                let offset = base
                    .checked_add_signed(i64::from(word(run, 8)? as i32))
                    .ok_or_else(invalid)?;
                let mut at = 12;
                let first_flags = if flags & 4 != 0 {
                    let n = word(run, at)?;
                    at += 4;
                    Some(n)
                } else {
                    None
                };
                if flags & 0x100 != 0 {
                    word(run, at)?;
                    at += 4;
                }
                let length = if flags & 0x200 != 0 {
                    let n = word(run, at)?;
                    at += 4;
                    n
                } else {
                    default_size.ok_or(io::ErrorKind::Unsupported)?
                };
                let sample_flags = if flags & 0x400 != 0 {
                    if first_flags.is_some() {
                        return Err(invalid());
                    }
                    word(run, at)?
                } else {
                    first_flags
                        .or(default_flags)
                        .ok_or(io::ErrorKind::Unsupported)?
                };
                if sample_flags & 0x10000 != 0 || (sample_flags >> 24) & 3 == 1 {
                    return Err(io::ErrorKind::Unsupported.into());
                }
                if length == 0 || length > 4 << 20 {
                    return Err(io::Error::other("Fragment sample exceeds poster budget"));
                }
                let sample_end = offset
                    .checked_add(u64::from(length))
                    .filter(|&n| n <= size)
                    .ok_or_else(invalid)?;
                sample = Some((offset, sample_end, length));
                break;
            }
        } else if &header[4..] == b"mdat"
            && let Some((offset, sample_end, length)) = sample
            && offset >= pos + overhead
            && sample_end <= end
        {
            input.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; length as usize];
            input.read_exact(&mut bytes)?;
            return Ok(bytes);
        }
        input.seek(SeekFrom::Start(end))?;
        pos = end;
    }
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod fragment_tests {
    use super::*;
    fn atom(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend(tag);
        bytes.extend(body);
        bytes
    }
    #[test]
    fn dolby_vision_only_admits_explicit_compatible_base_layers() {
        for (profile, compatibility, layer_flags, transfer, valid) in [
            (8, 4, 5, 18, true),
            (8, 1, 5, 16, true),
            (5, 4, 5, 18, false),
            (8, 0, 5, 18, false),
            (8, 4, 7, 18, false),
            (8, 4, 4, 18, false),
            (8, 4, 5, 16, false),
        ] {
            let mut config = vec![0; 24];
            config[2] = profile << 1;
            config[3] = layer_flags;
            config[4] = compatibility << 4;
            let mut colour = b"nclx".to_vec();
            colour.extend(9u16.to_be_bytes());
            colour.extend((transfer as u16).to_be_bytes());
            colour.extend(9u16.to_be_bytes());
            colour.push(0);
            let mut entry = vec![0; 78];
            entry.extend(atom(b"hvcC", &[0; 23]));
            entry.extend(atom(b"colr", &colour));
            entry.extend(atom(b"dvvC", &config));
            let mut stsd = vec![0; 4];
            stsd.extend(1u32.to_be_bytes());
            stsd.extend(atom(b"hvc1", &entry));
            let mut tkhd = vec![0; 12];
            tkhd.extend(7u32.to_be_bytes());
            let mut trak = atom(b"tkhd", &tkhd);
            trak.extend(atom(
                b"mdia",
                &atom(b"minf", &atom(b"stbl", &atom(b"stsd", &stsd))),
            ));
            let movie = atom(b"moov", &atom(b"trak", &trak));
            assert_eq!(
                description(&mut io::Cursor::new(&movie), movie.len() as u64, 7).is_ok(),
                valid
            );
        }
    }
    fn fixture(offset: i32, flags: u32, sample_size: u32) -> Vec<u8> {
        let mut tfhd = 0x020000u32.to_be_bytes().to_vec();
        tfhd.extend(7u32.to_be_bytes());
        let mut trun = 0x601u32.to_be_bytes().to_vec();
        trun.extend(1u32.to_be_bytes());
        trun.extend(offset.to_be_bytes());
        trun.extend(sample_size.to_be_bytes());
        trun.extend(flags.to_be_bytes());
        let mut traf = atom(b"tfhd", &tfhd);
        traf.extend(atom(b"trun", &trun));
        let mut data = atom(b"free", b"prefix");
        data.extend(atom(b"moof", &atom(b"traf", &traf)));
        data.extend(atom(b"mdat", b"sample!!"));
        data
    }
    #[test]
    fn resolves_moof_relative_sample_and_rejects_invalid_ranges() {
        // 8 moof + 8 traf + 16 tfhd + 28 trun + 8 mdat header.
        let data = fixture(68, 0, 8);
        assert_eq!(
            fragment_sample_at(&mut io::Cursor::new(&data), data.len() as u64, 7, 0).unwrap(),
            b"sample!!"
        );
        for data in [
            fixture(0, 0, 8),
            fixture(-1, 0, 8),
            fixture(68, 0x10000, 8),
            fixture(68, 0, 9),
            fixture(68, 0, 5 << 20),
        ] {
            assert!(
                fragment_sample_at(&mut io::Cursor::new(&data), data.len() as u64, 7, 0).is_err()
            );
        }
    }
}

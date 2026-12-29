//! AVI (Microsoft's RIFF, and OpenDML's index for files past a gigabyte).
//! It counts frames, and says neither when one shows out of order nor much
//! else: times come from the count.
use crate::{
    Time,
    mp4::{Movie, Sample, Track},
    own::{Framing, From, Heard, numbered},
    source::{Codec, Colour, PACKET, Picture, bad, size},
};
use std::{fs::File, io, os::unix::fs::FileExt};
use symphonia::core::{audio::Channels, codecs::audio::AudioCodecParameters};

/// The largest header, and the largest index, read.
const HEADER: u64 = 16 << 20;
const INDEX: u64 = 128 << 20;

/// Numbers, their lowest byte first; nought past the end.
struct Low<'a>(&'a [u8]);
impl Low<'_> {
    fn u16(&self, at: usize) -> u16 {
        let bytes = self.0.get(at..at + 2);
        bytes.map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from(self.u16(at)) | u32::from(self.u16(at + 2)) << 16
    }
    fn u64(&self, at: usize) -> u64 {
        u64::from(self.u32(at)) | u64::from(self.u32(at + 4)) << 32
    }
}
/// The chunks in some bytes: each one's name and what's in it.
fn chunks(mut bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (head, rest) = bytes.split_first_chunk::<8>()?;
        let long = (Low(head).u32(4) as usize).min(rest.len());
        bytes = rest.get(long.next_multiple_of(2)..).unwrap_or_default();
        Some(([head[0], head[1], head[2], head[3]], &rest[..long]))
    })
}
fn read(file: &File, at: u64, long: u64, most: u64) -> io::Result<Vec<u8>> {
    if long > most {
        return Err(bad("A part that can’t be"));
    }
    let mut bytes = vec![0; long as usize];
    file.read_exact_at(&mut bytes, at)?;
    Ok(bytes)
}

struct Lane {
    kind: [u8; 4],
    handler: [u8; 4],
    /// A unit's time is `scale / rate` seconds, from `start` units on.
    scale: u64,
    rate: u64,
    start: u64,
    /// Bytes a unit, or nought: each chunk is one.
    unit: u64,
    format: Vec<u8>,
    index: Vec<u8>,
    samples: Vec<Sample>,
    /// Units so far.
    count: u64,
}
impl Lane {
    fn add(&mut self, left: &mut usize, offset: u64, size: u32, key: bool) {
        let units = self.start + self.count;
        let at = u128::from(units) * 1_000_000_000 * u128::from(self.scale);
        self.count += match self.unit {
            0 => 1,
            unit => u64::from(size) / unit,
        };
        // An empty one is the picture before, for longer.
        if size > 0 && size as usize <= PACKET && *left > 0 {
            *left -= 1;
            self.samples.push(Sample {
                offset,
                size,
                at: (at / u128::from(self.rate)) as Time,
                key,
            });
        }
    }
    fn length(&self) -> Time {
        let units = u128::from(self.start + self.count);
        (units * 1_000_000_000 * u128::from(self.scale) / u128::from(self.rate)) as Time
    }
}

pub(crate) fn open(file: &File) -> io::Result<Movie> {
    let end = file.metadata()?.len();
    let (mut lanes, mut movies, mut old) = (Vec::new(), Vec::new(), None);
    // Every RIFF of the file: one past a gigabyte has several.
    let mut at = 0;
    while at + 12 <= end {
        let head = read(file, at, 12, 12)?;
        if &head[..4] != b"RIFF" {
            break;
        }
        let stop = (at + 8 + u64::from(Low(&head).u32(4))).min(end);
        let mut inside = at + 12;
        while inside + 12 <= stop {
            let head = read(file, inside, 12, 12)?;
            let long = u64::from(Low(&head).u32(4));
            match (&head[..4], &head[8..]) {
                (b"LIST", b"hdrl") if lanes.is_empty() => {
                    let header = read(file, inside + 12, long.saturating_sub(4), HEADER)?;
                    lanes = read_header(&header);
                }
                (b"LIST", b"movi") => {
                    // Cut short, it goes to the end of the file.
                    let to = inside + 8 + if long == 0 { end } else { long };
                    movies.push((inside + 8, to.min(end)));
                }
                (b"idx1", _) => old = Some((inside + 8, long.min(end - inside - 8))),
                _ => {}
            }
            inside += 8 + long.next_multiple_of(2);
        }
        at = stop.next_multiple_of(2).max(at + 12);
    }
    let first = *movies.first().ok_or_else(|| bad("No film"))?;
    let mut remaining = crate::mp4::SAMPLES;
    let mut budget = INDEX;
    if lanes.iter().any(|lane| !lane.index.is_empty()) {
        for lane in &mut lanes {
            open_dml(file, lane, end, &mut budget, &mut remaining)?;
        }
    } else if let Some((at, long)) = old {
        old_index(
            &read(file, at, long, INDEX)?,
            first.0,
            file,
            &mut lanes,
            &mut remaining,
        )?;
    }
    if lanes.iter().all(|lane| lane.samples.is_empty()) {
        // No index: along it, a chunk at a time.
        for (from, to) in movies {
            walk(file, from + 4, to, &mut lanes, &mut remaining)?;
        }
    }
    film(file, lanes)
}

fn read_header(header: &[u8]) -> Vec<Lane> {
    let lists =
        chunks(header).filter(|(name, inside)| name == b"LIST" && inside.starts_with(b"strl"));
    let lanes = lists.take(100).map(|(_, inside)| {
        let mut lane = Lane {
            kind: [0; 4],
            handler: [0; 4],
            scale: 1,
            rate: 1,
            start: 0,
            unit: 0,
            format: Vec::new(),
            index: Vec::new(),
            samples: Vec::new(),
            count: 0,
        };
        for (name, inside) in chunks(&inside[4..]) {
            let said = Low(inside);
            match &name {
                b"strh" => {
                    lane.kind = said.u32(0).to_le_bytes();
                    lane.handler = said.u32(4).to_le_bytes();
                    lane.scale = said.u32(20).max(1).into();
                    lane.rate = said.u32(24).max(1).into();
                    lane.start = said.u32(28).into();
                    lane.unit = said.u32(44).into();
                }
                b"strf" => lane.format = inside.to_vec(),
                b"indx" => lane.index = inside.to_vec(),
                _ => {}
            }
        }
        if &lane.kind == b"vids" {
            lane.unit = 0;
        }
        lane
    });
    lanes.collect()
}

/// Whose a chunk is, by its name: "01wb" is the second lane's.
fn lane_of(name: &[u8]) -> Option<usize> {
    let digit = |at: usize| char::from(*name.get(at)?).to_digit(10);
    Some((digit(0)? * 10 + digit(1)?) as usize)
}

fn open_dml(
    file: &File,
    lane: &mut Lane,
    end: u64,
    budget: &mut u64,
    remaining: &mut usize,
) -> io::Result<()> {
    let index = std::mem::take(&mut lane.index);
    let said = Low(&index);
    let mut one = |bytes: &[u8]| {
        let said = Low(bytes);
        let base = said.u64(12);
        let (rows, _) = bytes.get(24..).unwrap_or_default().as_chunks::<8>();
        for row in rows.iter().take(said.u32(4) as usize) {
            let (offset, size) = (Low(row).u32(0), Low(row).u32(4));
            let place = base.saturating_add(offset.into());
            if place < end {
                lane.add(remaining, place, size & 0x7fff_ffff, size >> 31 == 0);
            }
        }
    };
    if index.get(3) == Some(&1) {
        one(&index);
        return Ok(());
    }
    let (rows, _) = index.get(24..).unwrap_or_default().as_chunks::<16>();
    // All of them aren't more than an index can be.
    for row in rows.iter().take(said.u32(4) as usize) {
        let (at, long) = (Low(row).u64(0), Low(row).u32(8));
        if at.saturating_add(8) < end && long > 8 {
            let long = u64::from(long - 8).min(end - at - 8);
            let Some(less) = budget.checked_sub(long) else {
                break;
            };
            *budget = less;
            one(&read(file, at + 8, long, INDEX)?);
        }
    }
    Ok(())
}

fn old_index(
    index: &[u8],
    movie: u64,
    file: &File,
    lanes: &mut [Lane],
    remaining: &mut usize,
) -> io::Result<()> {
    let (rows, _) = index.as_chunks::<16>();
    // Places are from the film's start, or, by some writers, the file's.
    let Some(first) = rows.iter().find(|row| lane_of(&row[..]).is_some()) else {
        return Ok(());
    };
    let place = u64::from(Low(first).u32(8));
    let mut there = [0; 4];
    let _ = file.read_exact_at(&mut there, movie + place);
    let base = if there == first[..4] { movie } else { 0 };
    for row in rows {
        if let Some(lane) = lane_of(&row[..]).and_then(|which| lanes.get_mut(which)) {
            let said = Low(row);
            let offset = base + u64::from(said.u32(8)) + 8;
            lane.add(remaining, offset, said.u32(12), said.u32(4) & 0x10 != 0);
        }
    }
    Ok(())
}

fn walk(
    file: &File,
    mut at: u64,
    end: u64,
    lanes: &mut [Lane],
    remaining: &mut usize,
) -> io::Result<()> {
    let mut head = [0; 12];
    while at + 12 <= end {
        file.read_exact_at(&mut head, at)?;
        if &head[..4] == b"LIST" {
            at += 12;
            continue;
        }
        let size = Low(&head).u32(4);
        if let Some(lane) = lane_of(&head).and_then(|which| lanes.get_mut(which))
            && at + 8 + u64::from(size) <= end
        {
            let codec = coded(lane);
            let start = codec.filter(|_| size > 0).map(|codec| {
                let mut start = vec![0; size.min(256) as usize];
                let read = file.read_exact_at(&mut start, at + 8);
                read.is_ok() && begins(codec, &start)
            });
            lane.add(remaining, at + 8, size, start.unwrap_or(true));
        }
        at += 8 + u64::from(size).next_multiple_of(2);
    }
    Ok(())
}
/// Whether a frame stands alone, where no index says.
fn begins(codec: Codec, start: &[u8]) -> bool {
    match codec {
        Codec::H264 => start
            .windows(4)
            .any(|w| w[..3] == [0, 0, 1] && matches!(w[3] & 31, 5 | 7)),
        codec => crate::source::stands_alone(codec, start),
    }
}

/// The codec of a lane of pictures.
fn coded(lane: &Lane) -> Option<Codec> {
    if &lane.kind != b"vids" {
        return None;
    }
    let by = |name: [u8; 4]| four(&name.map(|letter| letter.to_ascii_uppercase()));
    by(Low(&lane.format).u32(16).to_le_bytes()).or_else(|| by(lane.handler))
}
/// The codec by the four letters Windows knows it by.
pub(crate) fn four(name: &[u8; 4]) -> Option<Codec> {
    Some(match name {
        b"H264" | b"X264" | b"AVC1" | b"DAVC" | b"VSSH" => Codec::H264,
        b"HEVC" | b"H265" | b"HVC1" | b"HEV1" | b"X265" => Codec::Hevc,
        b"XVID" | b"DIVX" | b"DX50" | b"FMP4" | b"MP4V" | b"MP4S" | b"M4S2" | b"3IV2" | b"RMP4" => {
            Codec::Mpeg4
        }
        b"MJPG" | b"AVRN" | b"DMB1" | b"JPEG" | b"LJPG" => Codec::Jpeg,
        b"MPEG" | b"MPG1" | b"MPG2" | b"PIM1" | [0x01 | 0x02, 0, 0, 0x10] => Codec::Mpeg2,
        b"VP80" => Codec::Vp8,
        b"VP90" => Codec::Vp9,
        b"AV01" => Codec::Av1,
        b"APCH" | b"APCN" | b"APCS" | b"APCO" | b"AP4H" => Codec::ProRes,
        _ => return None,
    })
}

fn film(file: &File, lanes: Vec<Lane>) -> io::Result<Movie> {
    let (mut film, mut sounds) = (None, Vec::new());
    for lane in lanes {
        if let Some(codec) = coded(&lane)
            && film.is_none()
            && !lane.samples.is_empty()
        {
            let said = Low(&lane.format);
            // Upside down is how plain ones are kept, and says nothing here.
            let high = u64::from((said.u32(8) as i32).unsigned_abs());
            let first = &lane.samples[0];
            let mut start = vec![0; (first.size as usize).min(1 << 12)];
            file.read_exact_at(&mut start, first.offset)?;
            let picture = Picture {
                codec,
                width: size(said.u32(4).into())?,
                height: size(high)?,
                config: crate::source::sets(codec, &start),
                colour: Colour::default(),
                turn: 0,
                frame: ((lane.scale * 1_000_000_000 / lane.rate) as Time).max(1),
                unordered: true,
            };
            let length = lane.length();
            film = Some((picture, length, Track::new(lane.samples)?));
        } else if &lane.kind == b"auds" {
            sounds.extend(heard(lane));
        }
    }
    let (picture, length, track) = film.ok_or(io::ErrorKind::Unsupported)?;
    Ok(Movie {
        picture,
        length,
        track,
        sounds,
    })
}

fn heard(lane: Lane) -> Option<Heard> {
    let said = Low(&lane.format);
    let (tag, bits) = (said.u16(0), said.u16(14));
    // The newer form has the old number at the start of its long name.
    let tag = if tag == 0xfffe { said.u16(24) } else { tag };
    let (codec, framing) = numbered(tag, bits)?;
    let channels = said.u16(2);
    let mut about = AudioCodecParameters::new();
    about
        .for_codec(codec)
        .with_sample_rate(said.u32(4))
        .with_channels(Channels::Discrete(channels));
    let block = u64::from(said.u16(12)).max(1);
    if framing == Framing::Whole {
        let most = lane
            .samples
            .iter()
            .map(|sample| u64::from(sample.size))
            .max()?;
        about.with_max_frames_per_packet(most.div_ceil(block));
        if let Some(more) = lane.format.get(18..).filter(|more| !more.is_empty()) {
            about.with_extra_data(more.into());
        }
    }
    Some(Heard {
        about,
        framing,
        language: None,
        from: From::Samples(lane.samples),
    })
}

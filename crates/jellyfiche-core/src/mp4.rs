//! Jellyfiche's own MP4 and QuickTime reader: only what a video's poster needs,
//! and nothing that writes. From the movie's index (`moov`) it takes each
//! track's kind, rotation, timing and keyframe tables, an H.264 track's
//! parameter sets, and the cover art; then it reads one sample at a time.
//! Every other box is skipped unread, so a sound description, handler name
//! or metadata type it doesn't know can't make a file unreadable.
//!
//! It replaces the `mp4` crate (0.14.0, unmaintained since 2023), of which
//! posters used a small part. It runs in the poster worker's sandbox, on
//! input from anywhere: every count is checked against the bytes that hold
//! it before anything is allocated, and nothing in it panics on bad input.
use std::{
    collections::BTreeMap,
    io::{self, Read, Seek, SeekFrom},
};

/// The most a movie's index may be: Jellyfiche's poster code turns larger ones
/// away first (`poster_mov::MOOV_MAX`).
const MOOV_LIMIT: u64 = 64 << 20;
/// The largest sample read: a 4K keyframe is a few megabytes.
const SAMPLE_LIMIT: u32 = 64 << 20;

/// A movie's index, as a poster reads it.
#[derive(Debug, Default)]
pub struct Movie {
    tracks: BTreeMap<u32, Track>,
    cover: Option<Vec<u8>>,
    fragmented: bool,
}

/// One track.
#[derive(Debug, Default)]
pub struct Track {
    pub id: u32,
    /// Its handler says video (`vide`).
    pub video: bool,
    /// The display matrix's rotation part (a, b, c, d), in 16.16.
    pub matrix: [i32; 4],
    pub timescale: u32,
    pub duration: u64,
    /// The H.264 configuration of an `avc1` sample entry.
    pub avc: Option<Avc>,
    /// Time to sample: runs of (count, delta).
    pub stts: Vec<(u32, u32)>,
    /// Sync samples (1-based), when not every sample is one.
    pub stss: Option<Vec<u32>>,
    sizes: Sizes,
    /// Sample to chunk: runs of (first chunk, samples per chunk), 1-based.
    stsc: Vec<(u32, u32)>,
    chunks: Vec<u64>,
}

#[derive(Debug, Default)]
enum Sizes {
    #[default]
    None,
    Fixed(u32, u32),
    Each(Vec<u32>),
}

/// An `avcC` box: how long each NAL's length is, and the sequence and
/// picture parameter sets, in that order.
#[derive(Debug, Default)]
pub struct Avc {
    pub length_size: u8,
    pub parameter_sets: Vec<Vec<u8>>,
}

/// One sample's bytes.
pub struct Sample {
    pub bytes: Vec<u8>,
    pub is_sync: bool,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("MP4: {what}"))
}

/// A box's bytes, read from the front.
#[derive(Clone, Copy)]
struct Data<'a>(&'a [u8]);

impl<'a> Data<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if n > self.0.len() {
            return Err(invalid("box ends early"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn skip(&mut self, n: usize) -> io::Result<()> {
        self.take(n).map(drop)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// A full box's version, its flags skipped.
    fn version(&mut self) -> io::Result<u8> {
        let version = self.u8()?;
        self.skip(3)?;
        Ok(version)
    }
    /// A table's entry count, checked against the room for its entries, so
    /// nothing is allocated for entries that aren't there.
    fn count(&mut self, entry: usize) -> io::Result<usize> {
        let count = self.u32()? as usize;
        if count.checked_mul(entry).is_none_or(|n| n > self.0.len()) {
            return Err(invalid("table longer than its box"));
        }
        Ok(count)
    }
    /// The boxes in these bytes: their kinds and contents.
    fn boxes(self) -> Boxes<'a> {
        Boxes(self)
    }
}

struct Boxes<'a>(Data<'a>);

impl<'a> Iterator for Boxes<'a> {
    type Item = io::Result<([u8; 4], Data<'a>)>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.0.0.len() < 8 {
            return None;
        }
        let item = (|| {
            let size = self.0.u32()?;
            let kind: [u8; 4] = self.0.take(4)?.try_into().unwrap();
            let body = match size {
                // To the end of its parent.
                0 => self.0.0.len(),
                1 => (self.0.u64()?.checked_sub(16)).ok_or_else(|| invalid("box size"))? as usize,
                n => (n as usize)
                    .checked_sub(8)
                    .ok_or_else(|| invalid("box size"))?,
            };
            Ok((kind, Data(self.0.take(body)?)))
        })();
        if item.is_err() {
            // Nothing after a bad box can be trusted.
            self.0.0 = &[];
        }
        Some(item)
    }
}

impl Movie {
    /// Reads the movie's boxes up to byte `size`: the index, and whether
    /// fragments follow it. Media data is skipped, not read.
    pub fn read<R: Read + Seek>(reader: &mut R, size: u64) -> io::Result<Movie> {
        let mut movie = Movie::default();
        let mut at = reader.stream_position()?;
        let mut moov = false;
        while at + 8 <= size {
            let mut head = [0; 8];
            reader.read_exact(&mut head)?;
            let short = u32::from_be_bytes(head[..4].try_into().unwrap()) as u64;
            let kind: [u8; 4] = head[4..].try_into().unwrap();
            let (length, header) = match short {
                0 => (size - at, 8),
                1 => {
                    let mut large = [0; 8];
                    reader.read_exact(&mut large)?;
                    (u64::from_be_bytes(large), 16)
                }
                n => (n, 8),
            };
            if length < header || at.checked_add(length).is_none_or(|end| end > size) {
                // A box past the end of what's given: a truncated file.
                break;
            }
            match &kind {
                b"moov" if !moov => {
                    if length - header > MOOV_LIMIT {
                        return Err(invalid("index too large"));
                    }
                    let mut body = vec![0; (length - header) as usize];
                    reader.read_exact(&mut body)?;
                    movie.moov(Data(&body))?;
                    moov = true;
                }
                b"moof" => movie.fragmented = true,
                _ => {}
            }
            at += length;
            reader.seek(SeekFrom::Start(at))?;
        }
        if !moov {
            return Err(invalid("no movie index"));
        }
        Ok(movie)
    }

    fn moov(&mut self, data: Data) -> io::Result<()> {
        for item in data.boxes() {
            let (kind, body) = item?;
            match &kind {
                b"trak" => {
                    if let Some(track) = Track::read(body)? {
                        self.tracks.entry(track.id).or_insert(track);
                    }
                }
                b"mvex" => self.fragmented = true,
                b"udta" => {
                    for item in body.boxes() {
                        let (kind, body) = item?;
                        if &kind == b"meta" {
                            self.meta(body);
                        }
                    }
                }
                // QuickTime keeps its metadata in the movie itself.
                b"meta" => self.meta(body),
                _ => {}
            }
        }
        Ok(())
    }

    /// Cover art (`ilst`'s `covr`), whatever its picture's type: metadata
    /// that can't be read is no cover, never an unreadable movie.
    fn meta(&mut self, mut body: Data) {
        // ISO's `meta` is a full box; QuickTime's has its boxes straight in.
        if body.0.get(4..8) != Some(b"hdlr") && body.skip(4).is_err() {
            return;
        }
        let cover = body
            .boxes()
            .map_while(Result::ok)
            .filter(|(kind, _)| kind == b"ilst")
            .flat_map(|(_, list)| list.boxes().map_while(Result::ok))
            .filter(|(kind, _)| kind == b"covr")
            .flat_map(|(_, item)| item.boxes().map_while(Result::ok))
            .find(|(kind, _)| kind == b"data")
            // A type word and a locale, then the picture.
            .and_then(|(_, mut data)| data.skip(8).ok().map(|()| data.0.to_vec()));
        if self.cover.is_none() {
            self.cover = cover.filter(|picture| !picture.is_empty());
        }
    }

    /// The tracks, by id.
    pub fn tracks(&self) -> &BTreeMap<u32, Track> {
        &self.tracks
    }

    /// The cover art's encoded picture, if the movie has one.
    pub fn cover_art(&self) -> Option<&[u8]> {
        self.cover.as_deref()
    }

    /// Whether its samples are in fragments after the index (`moof`, or an
    /// `mvex` saying they will be) rather than in its own tables.
    pub fn is_fragmented(&self) -> bool {
        self.fragmented
    }

    /// Sample `n` (1-based) of track `id`, from the file the movie was read
    /// from: None if the track has no such sample.
    pub fn read_sample<R: Read + Seek>(
        &self,
        reader: &mut R,
        id: u32,
        n: u32,
    ) -> io::Result<Option<Sample>> {
        let Some(track) = self.tracks.get(&id) else {
            return Ok(None);
        };
        let Some((offset, size)) = track.locate(n) else {
            return Ok(None);
        };
        if size > SAMPLE_LIMIT {
            return Err(invalid("sample too large"));
        }
        reader.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0; size as usize];
        reader.read_exact(&mut bytes)?;
        let is_sync = track
            .stss
            .as_ref()
            .is_none_or(|sync| sync.binary_search(&n).is_ok());
        Ok(Some(Sample { bytes, is_sync }))
    }
}

impl Track {
    /// A track's boxes: None for one without a header (`tkhd`).
    fn read(data: Data) -> io::Result<Option<Track>> {
        let mut track = Track::default();
        let mut header = false;
        for item in data.boxes() {
            let (kind, body) = item?;
            match &kind {
                b"tkhd" => {
                    track.tkhd(body)?;
                    header = true;
                }
                b"mdia" => track.mdia(body)?,
                _ => {}
            }
        }
        Ok(header.then_some(track))
    }

    fn tkhd(&mut self, mut body: Data) -> io::Result<()> {
        let version = body.version()?;
        // Created and modified, then the id, a reserved word and the
        // duration: 64-bit times in version 1.
        let wide = if version == 1 { 8 } else { 4 };
        body.skip(2 * wide)?;
        self.id = body.u32()?;
        body.skip(4 + wide)?;
        // Reserved, layer, alternate group, volume and reserved again.
        body.skip(8 + 2 + 2 + 2 + 2)?;
        // The matrix: a, b, u, c, d, v, x, y, w.
        let mut matrix = [0i32; 9];
        for value in &mut matrix {
            *value = body.u32()? as i32;
        }
        self.matrix = [matrix[0], matrix[1], matrix[3], matrix[4]];
        Ok(())
    }

    fn mdia(&mut self, data: Data) -> io::Result<()> {
        for item in data.boxes() {
            let (kind, mut body) = item?;
            match &kind {
                b"mdhd" => {
                    let version = body.version()?;
                    if version == 1 {
                        body.skip(16)?;
                        self.timescale = body.u32()?;
                        self.duration = body.u64()?;
                    } else {
                        body.skip(8)?;
                        self.timescale = body.u32()?;
                        self.duration = u64::from(body.u32()?);
                    }
                }
                b"hdlr" => {
                    // Only its type: its name may be anything at all.
                    body.version()?;
                    body.skip(4)?;
                    self.video = body.take(4)? == b"vide";
                }
                b"minf" => {
                    for item in body.boxes() {
                        let (kind, body) = item?;
                        if &kind == b"stbl" {
                            self.stbl(body)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn stbl(&mut self, data: Data) -> io::Result<()> {
        for item in data.boxes() {
            let (kind, mut body) = item?;
            match &kind {
                b"stsd" => {
                    body.version()?;
                    body.u32()?;
                    // Only an H.264 entry is read; the rest (sound
                    // descriptions among them) are skipped whole.
                    for item in body.boxes() {
                        let (kind, entry) = item?;
                        if &kind == b"avc1" && self.avc.is_none() {
                            self.avc = Some(avc1(entry)?);
                        }
                    }
                }
                b"stts" => {
                    body.version()?;
                    let count = body.count(8)?;
                    self.stts = (0..count)
                        .map(|_| Ok((body.u32()?, body.u32()?)))
                        .collect::<io::Result<_>>()?;
                }
                b"stss" => {
                    body.version()?;
                    let count = body.count(4)?;
                    let mut sync: Vec<u32> =
                        (0..count).map(|_| body.u32()).collect::<io::Result<_>>()?;
                    // Searched later: in order, as they should already be.
                    sync.sort_unstable();
                    self.stss = Some(sync);
                }
                b"stsz" => {
                    body.version()?;
                    let size = body.u32()?;
                    if size != 0 {
                        self.sizes = Sizes::Fixed(size, body.u32()?);
                    } else {
                        let count = body.count(4)?;
                        self.sizes =
                            Sizes::Each((0..count).map(|_| body.u32()).collect::<io::Result<_>>()?);
                    }
                }
                b"stsc" => {
                    body.version()?;
                    let count = body.count(12)?;
                    self.stsc = (0..count)
                        .map(|_| {
                            let first = body.u32()?;
                            let per_chunk = body.u32()?;
                            body.u32()?;
                            Ok((first, per_chunk))
                        })
                        .collect::<io::Result<_>>()?;
                }
                b"stco" => {
                    body.version()?;
                    let count = body.count(4)?;
                    self.chunks = (0..count)
                        .map(|_| body.u32().map(u64::from))
                        .collect::<io::Result<_>>()?;
                }
                b"co64" => {
                    body.version()?;
                    let count = body.count(8)?;
                    self.chunks = (0..count).map(|_| body.u64()).collect::<io::Result<_>>()?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn sample_size(&self, n: u32) -> Option<u32> {
        match &self.sizes {
            Sizes::None => None,
            Sizes::Fixed(size, count) => (n <= *count).then_some(*size),
            Sizes::Each(sizes) => sizes.get(n.checked_sub(1)? as usize).copied(),
        }
    }

    /// Where sample `n` (1-based) is in the file, and how long it is.
    fn locate(&self, n: u32) -> Option<(u64, u32)> {
        let size = self.sample_size(n)?;
        let mut first_sample = 1u64;
        for (i, &(first_chunk, per_chunk)) in self.stsc.iter().enumerate() {
            if per_chunk == 0 || first_chunk == 0 {
                return None;
            }
            // This run of chunks lasts to the next run's first chunk, or to
            // the last chunk.
            let end_chunk = self
                .stsc
                .get(i + 1)
                .map_or(self.chunks.len() as u64 + 1, |&(next, _)| u64::from(next));
            let chunks = end_chunk.checked_sub(u64::from(first_chunk))?;
            let samples = chunks * u64::from(per_chunk);
            if u64::from(n) < first_sample + samples {
                let index = u64::from(n) - first_sample;
                let chunk = u64::from(first_chunk) + index / u64::from(per_chunk);
                let mut offset = *self.chunks.get(usize::try_from(chunk - 1).ok()?)?;
                // The samples before it in its chunk.
                let start = n - (index % u64::from(per_chunk)) as u32;
                for before in start..n {
                    offset = offset.checked_add(u64::from(self.sample_size(before)?))?;
                }
                return Some((offset, size));
            }
            first_sample += samples;
        }
        None
    }
}

/// An `avc1` sample entry's `avcC`.
fn avc1(mut entry: Data) -> io::Result<Avc> {
    // The visual sample entry's fixed fields: reserved, data reference,
    // pre-defined and reserved, size, resolution, reserved, frame count,
    // compressor name, depth and pre-defined.
    entry.skip(6 + 2 + 16 + 4 + 8 + 4 + 2 + 32 + 2 + 2)?;
    for item in entry.boxes() {
        let (kind, mut avcc) = item?;
        if &kind != b"avcC" {
            continue;
        }
        // Version, profile, compatibility and level.
        avcc.skip(4)?;
        let length_size = (avcc.u8()? & 3) + 1;
        let mut parameter_sets = Vec::new();
        for mask in [0x1f, 0xff] {
            let count = avcc.u8()? & mask;
            for _ in 0..count {
                let length = avcc.u16()? as usize;
                parameter_sets.push(avcc.take(length)?.to_vec());
            }
        }
        return Ok(Avc {
            length_size,
            parameter_sets,
        });
    }
    Err(invalid("avc1 without avcC"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/").to_owned() + name,
        )
        .unwrap()
    }

    fn read(bytes: &[u8]) -> io::Result<Movie> {
        Movie::read(&mut Cursor::new(bytes), bytes.len() as u64)
    }

    #[test]
    fn reads_an_h264_movie_and_its_keyframes() {
        let bytes = fixture("red-avc.mp4");
        let movie = read(&bytes).unwrap();
        let (&id, track) = movie.tracks().iter().find(|(_, t)| t.video).unwrap();
        let avc = track.avc.as_ref().unwrap();
        assert!(matches!(avc.length_size, 1 | 2 | 4));
        assert!(avc.parameter_sets.len() >= 2);
        assert!(track.timescale > 0 && !track.stts.is_empty());
        let sample = movie
            .read_sample(&mut Cursor::new(&bytes), id, 1)
            .unwrap()
            .unwrap();
        assert!(sample.is_sync && !sample.bytes.is_empty());
        assert!(
            movie
                .read_sample(&mut Cursor::new(&bytes), id, u32::MAX)
                .unwrap()
                .is_none()
        );
    }

    /// What made the old crate turn files away is skipped: QuickTime sound
    /// descriptions of version 1 and 2, a handler name with no terminator.
    #[test]
    fn reads_quicktime_movies_the_old_crate_rejected() {
        for name in [
            "red-avc-qt-audio-moov-last.mov",
            "red-hevc-qt-terminator.mov",
        ] {
            let movie = read(&fixture(name)).unwrap();
            assert!(movie.tracks().values().any(|t| t.video), "{name}");
        }
    }

    #[test]
    fn finds_cover_art_and_fragments() {
        assert!(
            read(&fixture("poster-cover-art.mp4"))
                .unwrap()
                .cover_art()
                .is_some()
        );
        assert!(
            read(&fixture("red-fragmented.mp4"))
                .unwrap()
                .is_fragmented()
        );
        assert!(!read(&fixture("red-avc.mp4")).unwrap().is_fragmented());
    }

    /// Damaged files are refused or read in part, never a panic: every
    /// length cut short, and bytes changed throughout.
    #[test]
    fn damaged_files_never_panic() {
        for name in [
            "red-avc.mp4",
            "red-avc-qt-audio-moov-last.mov",
            "poster-cover-art.mp4",
        ] {
            let bytes = fixture(name);
            for len in (0..bytes.len()).step_by(7) {
                let _ = read(&bytes[..len]);
            }
            let mut seed = 0x9e37_79b9_7f4a_7c15u64;
            for _ in 0..3000 {
                let mut damaged = bytes.clone();
                for _ in 0..4 {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    let at = (seed % damaged.len() as u64) as usize;
                    damaged[at] = (seed >> 32) as u8;
                }
                if let Ok(movie) = read(&damaged) {
                    for &id in movie.tracks().keys() {
                        for n in [1, 2, 50] {
                            let _ = movie.read_sample(&mut Cursor::new(&damaged), id, n);
                        }
                    }
                }
            }
        }
    }
}

//! A video file, read a packet at a time from any keyframe.
use crate::{
    Time, avi, flv, mp4, stream,
    subtitles::{self, Subtitles, Written},
};
use matroska_demuxer::{MatroskaFile, TrackType};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Vp9,
    Av1,
    // Those below no chip decodes now: the processor does.
    Vp8,
    Mpeg2,
    /// MPEG-4's own, as in DivX and Xvid.
    Mpeg4,
    /// Microsoft's before it, as in DivX 3.
    MsMpeg4,
    ProRes,
    /// Every frame a JPEG.
    Jpeg,
}

/// How a picture's colours are written, by the numbers of ITU-T H.273, which
/// every container uses. 2 is unsaid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full: bool,
}
impl Default for Colour {
    fn default() -> Self {
        Colour {
            primaries: 2,
            transfer: 2,
            matrix: 2,
            full: false,
        }
    }
}
impl Colour {
    /// Brighter than ordinary white: HDR10's curve, or HLG's.
    pub fn hdr(self) -> bool {
        matches!(self.transfer, 16 | 18)
    }
}

/// The picture track.
#[derive(Clone, Debug)]
pub struct Picture {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    /// Its codec's configuration box, without the box's header.
    pub config: Vec<u8>,
    pub colour: Colour,
    /// Quarters clockwise to turn it upright.
    pub turn: u8,
    /// One frame's time.
    pub frame: Time,
    /// Its packets' times are when they're decoded, not when they show: the
    /// file doesn't say those.
    pub unordered: bool,
}

pub struct Packet {
    /// When its frame shows.
    pub at: Time,
    pub key: bool,
    pub bytes: Vec<u8>,
}

/// A file read from a place of its own, so that its sound and its pictures,
/// read apart, don't move each other's.
#[derive(Clone)]
pub struct Place {
    file: Arc<File>,
    at: u64,
}
impl Place {
    pub fn new(file: Arc<File>) -> Self {
        Place { file, at: 0 }
    }
    pub fn length(&self) -> Option<u64> {
        self.file.metadata().ok().map(|about| about.len())
    }
}
impl Read for Place {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let got = self.file.read_at(bytes, self.at)?;
        self.at += got as u64;
        Ok(got)
    }
}
impl Seek for Place {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(to) => Some(to),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.file.metadata()?.len().checked_add_signed(by),
        };
        self.at = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// The kinds of file a film comes in.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Container {
    Mp4,
    Matroska,
    Avi,
    Flash,
    Stream,
}
/// Whether a file's a transport stream, whatever its name says.
pub fn is_recording(path: &std::path::Path) -> bool {
    File::open(path).is_ok_and(|file| matches!(container(&file), Ok(Container::Stream)))
}
pub(crate) fn container(file: &File) -> io::Result<Container> {
    let mut head = [0; 192 * 6];
    let read = file.read_at(&mut head, 0)?;
    Ok(match &head[..read] {
        [0x1a, 0x45, 0xdf, 0xa3, ..] => Container::Matroska,
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'A',
            b'V',
            b'I',
            b' ',
            ..,
        ] => Container::Avi,
        [b'F', b'L', b'V', 1, ..] => Container::Flash,
        head if stream::is(head) => Container::Stream,
        _ => Container::Mp4,
    })
}

pub struct Source {
    pub picture: Picture,
    pub length: Time,
    /// What's said, as it's read past.
    pub subtitles: Arc<Subtitles>,
    kind: Kind,
}
enum Kind {
    /// With the keyframe a seek found, read already.
    Stream(Box<stream::Frames>, Option<Packet>),
    /// Every packet's place is known: MP4, AVI and Flash.
    Indexed {
        file: Arc<File>,
        track: mp4::Track,
        next: usize,
    },
    Matroska {
        file: Box<MatroskaFile<BufReader<Place>>>,
        track: u64,
        /// Nanoseconds for a tick of the file's clock.
        tick: u64,
        frame: matroska_demuxer::Frame,
        /// The keyframe a seek found, read already.
        found: Option<Packet>,
        /// The tracks of subtitles: each one's number, how it's written and
        /// its place among them.
        says: Vec<(u64, Written, usize)>,
    },
}

/// The largest packet read: a keyframe of an 8K film is about ten megabytes.
pub(crate) const PACKET: usize = 64 << 20;

pub(crate) fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

impl Source {
    pub fn open(file: Arc<File>) -> io::Result<Self> {
        let movie = match container(&file)? {
            Container::Matroska => return Self::matroska(file),
            Container::Stream => {
                let (picture, length, frames) = stream::frames(file)?;
                return Ok(Source {
                    picture,
                    length,
                    subtitles: Arc::default(),
                    kind: Kind::Stream(Box::new(frames), None),
                });
            }
            Container::Avi => avi::open(&file)?,
            Container::Flash => flv::open(&file)?,
            Container::Mp4 => mp4::read(&file)?,
        };
        Ok(Source {
            picture: movie.picture,
            length: movie.length,
            subtitles: Arc::default(),
            kind: Kind::Indexed {
                file,
                track: movie.track,
                next: 0,
            },
        })
    }

    fn matroska(file: Arc<File>) -> io::Result<Self> {
        let file = MatroskaFile::open(BufReader::with_capacity(1 << 18, Place::new(file)))
            .map_err(io::Error::other)?;
        let tick = file.info().timestamp_scale().get();
        let (track, codec) = file
            .tracks()
            .iter()
            .filter(|t| t.track_type() == TrackType::Video && t.flag_enabled())
            .find_map(|track| {
                // Some writers end the name with a NUL.
                let codec = match track.codec_id().trim_end_matches('\0') {
                    "V_MPEG4/ISO/AVC" => Codec::H264,
                    "V_MPEGH/ISO/HEVC" => Codec::Hevc,
                    "V_VP9" => Codec::Vp9,
                    "V_AV1" => Codec::Av1,
                    "V_VP8" => Codec::Vp8,
                    "V_MPEG1" | "V_MPEG2" => Codec::Mpeg2,
                    "V_MPEG4/ISO/SP" | "V_MPEG4/ISO/ASP" | "V_MPEG4/ISO/AP" => Codec::Mpeg4,
                    "V_MPEG4/MS/V3" => Codec::MsMpeg4,
                    "V_PRORES" => Codec::ProRes,
                    "V_MJPEG" => Codec::Jpeg,
                    // As AVI has it: its header, whole.
                    "V_MS/VFW/FOURCC" => {
                        let name = track.codec_private()?.get(16..20)?.first_chunk::<4>()?;
                        avi::four(&name.map(|letter| letter.to_ascii_uppercase()))?
                    }
                    _ => return None,
                };
                Some((track, codec))
            })
            .ok_or(io::ErrorKind::Unsupported)?;
        if track.content_encodings().is_some() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let video = track.video().ok_or_else(|| bad("No picture"))?;
        let windows = track.codec_id().starts_with("V_MS");
        let mut colour = Colour::default();
        if let Some(said) = video.colour() {
            colour = matroska_colour(said);
        }
        let picture = Picture {
            codec,
            width: size(video.pixel_width().get())?,
            height: size(video.pixel_height().get())?,
            config: match windows {
                true => track.codec_private().and_then(|old| old.get(40..)),
                false => track.codec_private(),
            }
            .unwrap_or_default()
            .to_vec(),
            colour,
            turn: 0,
            frame: track
                .default_duration()
                .map_or(1_000_000_000 / 30, |d| d.get() as Time),
            // Many writers give MPEG-4's the times they're decoded at.
            unordered: windows || codec == Codec::Mpeg4,
        };
        let subtitles = Arc::<Subtitles>::default();
        let mut says = Vec::new();
        for track in file.tracks() {
            let written = match track.codec_id().trim_end_matches('\0') {
                "S_TEXT/UTF8" | "S_TEXT/ASCII" | "S_TEXT/WEBVTT" => Written::Plain,
                "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => Written::Styled,
                _ => continue,
            };
            // Squeezed, which few are, their words can't be read.
            if track.content_encodings().is_some() {
                continue;
            }
            let language = track.language_bcp47().or(track.language());
            let name = match (track.name(), language) {
                (Some(name), _) if !name.trim().is_empty() => name.trim(),
                (_, Some("und") | None) => "",
                (_, Some(language)) => language,
            };
            says.push((track.track_number().get(), written, subtitles.add(name)));
        }
        let length = file.info().duration().unwrap_or(0.) * tick as f64;
        let track = track.track_number().get();
        Ok(Source {
            picture,
            length: length as Time,
            subtitles,
            kind: Kind::Matroska {
                file: Box::new(file),
                track,
                tick,
                frame: matroska_demuxer::Frame::default(),
                found: None,
                says,
            },
        })
    }

    /// Goes to the last keyframe at or before `to`: the next packet is it.
    /// Returns when it shows.
    pub fn seek(&mut self, to: Time) -> io::Result<Time> {
        // Where only the time each is decoded at is known, a keyframe shows
        // up to a few frames later than it says.
        let to = match self.picture.unordered {
            true => (to - 3 * self.picture.frame).max(0),
            false => to,
        };
        if let Kind::Indexed { track, next, .. } = &mut self.kind {
            *next = track.key_before(to);
            return Ok(track.samples[*next].at);
        }
        if let Kind::Stream(frames, found) = &mut self.kind {
            let key = frames.seek(to)?.ok_or_else(|| bad("No keyframe"))?;
            return Ok(found.insert(key).at);
        }
        // The file's index of keyframes may point past a time between two of
        // them, or a little before one: step back until it's behind.
        let mut from = to;
        for back in [0, 1, 4, 16, 64, 256] {
            from = (to - back * 1_000_000_000).max(0).min(from);
            if let Some(at) = self.matroska_key(from)?
                && (at <= to || from == 0)
            {
                return Ok(at);
            }
        }
        self.matroska_key(0)?.ok_or_else(|| bad("No keyframe"))
    }
    fn matroska_key(&mut self, from: Time) -> io::Result<Option<Time>> {
        let Kind::Matroska {
            file, tick, found, ..
        } = &mut self.kind
        else {
            return Ok(None);
        };
        *found = None;
        file.seek(from as u64 / *tick).map_err(io::Error::other)?;
        while let Some(packet) = self.next()? {
            if packet.key {
                let at = packet.at;
                if let Kind::Matroska { found, .. } = &mut self.kind {
                    *found = Some(packet);
                }
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    /// The next packet, in the order they're decoded in.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<Packet>> {
        let codec = self.picture.codec;
        match &mut self.kind {
            Kind::Stream(frames, found) => match found.take() {
                Some(packet) => Ok(Some(packet)),
                None => frames.next(),
            },
            Kind::Indexed { file, track, next } => {
                let Some(sample) = track.samples.get(*next) else {
                    return Ok(None);
                };
                let mut bytes = vec![0; sample.size as usize];
                file.read_exact_at(&mut bytes, sample.offset)?;
                *next += 1;
                Ok(Some(Packet {
                    at: sample.at,
                    key: sample.key,
                    bytes,
                }))
            }
            Kind::Matroska {
                file,
                track,
                tick,
                frame,
                found,
                says,
            } => {
                if let Some(packet) = found.take() {
                    return Ok(Some(packet));
                }
                loop {
                    if !file.next_frame(frame).map_err(io::Error::other)? {
                        return Ok(None);
                    }
                    let mut says = says.iter().filter(|(number, ..)| *number == frame.track);
                    if let Some((_, written, to)) = says.next() {
                        let at = (frame.timestamp * *tick) as Time;
                        let lasts = frame.duration.map(|lasts| (lasts * *tick) as Time);
                        let words = subtitles::words(*written, &frame.data);
                        self.subtitles.line(*to, at, lasts, words);
                    }
                    if frame.track == *track && frame.data.len() <= PACKET {
                        return Ok(Some(Packet {
                            at: (frame.timestamp * *tick) as Time,
                            // A block in a group doesn't say.
                            key: frame
                                .is_keyframe
                                .unwrap_or_else(|| stands_alone(codec, &frame.data)),
                            bytes: std::mem::take(&mut frame.data),
                        }));
                    }
                }
            }
        }
    }
}

/// What follows the first start code of `kind`.
pub(crate) fn header(bytes: &[u8], kind: u8) -> Option<&[u8]> {
    let at = bytes.windows(4).position(|four| four == [0, 0, 1, kind])?;
    bytes.get(at + 4..)
}

/// Whether a packet can be decoded without those before it.
pub(crate) fn stands_alone(codec: Codec, bytes: &[u8]) -> bool {
    let units = || {
        let mut rest = bytes;
        std::iter::from_fn(move || {
            let (length, after) = rest.split_first_chunk::<4>()?;
            let length = u32::from_be_bytes(*length) as usize;
            rest = after.get(length..)?;
            after.first().copied()
        })
    };
    match codec {
        Codec::H264 => units().any(|unit| unit & 31 == 5),
        Codec::Hevc => units().any(|unit| (16..=23).contains(&(unit >> 1 & 63))),
        // Two bits of mark, the profile's two, one that shows another again,
        // then nought for a keyframe.
        Codec::Vp9 => bytes
            .first()
            .is_some_and(|first| first & 0b1100_1100 == 0b1000_0000),
        // One begins with the sequence's own header, after its delimiter.
        Codec::Av1 => {
            let kind = |at: usize| bytes.get(at).map(|unit| unit >> 3 & 15);
            kind(0) == Some(1) || kind(0) == Some(2) && kind(2) == Some(1)
        }
        Codec::Vp8 => bytes.first().is_some_and(|first| first & 1 == 0),
        // The picture's header: its kind is after ten bits of number.
        Codec::Mpeg2 => header(bytes, 0).is_some_and(|h| h.get(1).is_some_and(|b| b >> 3 & 7 == 1)),
        Codec::Mpeg4 => header(bytes, 0xb6).is_some_and(|h| h.first().is_some_and(|b| b >> 6 == 0)),
        Codec::MsMpeg4 => bytes.first().is_some_and(|first| first >> 6 == 0),
        Codec::ProRes | Codec::Jpeg => true,
    }
}

/// What comes before the picture in the first frame of a film whose packets
/// have start codes: some say it only there, and every keyframe needs it.
pub(crate) fn sets(codec: Codec, bytes: &[u8]) -> Vec<u8> {
    let mut starts: Vec<usize> = Vec::new();
    let mut at = 0;
    while let Some(&[a, b, c]) = bytes.get(at..at + 3) {
        match (a, b, c) {
            (0, 0, 1) => {
                starts.push(at);
                at += 3;
            }
            (.., 2..) => at += 3,
            _ => at += 1,
        }
    }
    let mut sets = Vec::new();
    for (i, at) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(bytes.len(), |end| *end);
        let Some(kind) = bytes.get(at + 3) else {
            break;
        };
        let wanted = match codec {
            Codec::H264 => matches!(kind & 31, 7 | 8),
            Codec::Hevc => (32..=34).contains(&(kind >> 1 & 63)),
            Codec::Mpeg4 => matches!(kind, 0..=0x2f | 0xb0 | 0xb5),
            _ => false,
        };
        if wanted {
            sets.push(0);
            sets.extend(&bytes[*at..end]);
        }
    }
    sets
}

pub(crate) fn size(side: u64) -> io::Result<u32> {
    match side {
        1..=16_384 => Ok(side as u32),
        _ => Err(bad("A picture of no size")),
    }
}

/// The demuxer names what the file numbers; back to the numbers.
fn matroska_colour(said: &matroska_demuxer::Colour) -> Colour {
    use matroska_demuxer::{
        MatrixCoefficients as M, Primaries as P, Range, TransferCharacteristics as T,
    };
    Colour {
        primaries: match said.primaries() {
            Some(P::Bt709) => 1,
            Some(P::Bt601) => 5,
            Some(P::Smpte170) => 6,
            Some(P::Bt2020) => 9,
            Some(P::SmpteRp432_2) => 11,
            Some(P::SmpteEg432_2) => 12,
            _ => 2,
        },
        transfer: match said.transfer_characteristics() {
            Some(T::Bt709) => 1,
            Some(T::Bt220_10) => 14,
            Some(T::Bt2100) => 16,
            Some(T::Hlg) => 18,
            _ => 2,
        },
        matrix: match said.matrix_coefficients() {
            Some(M::Bt709) => 1,
            Some(M::Bt470bg) => 5,
            Some(M::Smpte170) => 6,
            Some(M::Bt2020Ncl) => 9,
            _ => 2,
        },
        full: said.range() == Some(Range::Full),
    }
}

//! The sound of films in the containers the sound library doesn't read:
//! AVI, Flash video, and MPEG's streams. To it, this is one more format.
use crate::{
    Time,
    mp4::Sample,
    source::{PACKET, bad},
    stream::Stream,
};
use std::{collections::VecDeque, fs::File, io, os::unix::fs::FileExt, sync::Arc};
use symphonia::core::{
    audio::Channels,
    codecs::{
        CodecParameters,
        audio::{AudioCodecId, AudioCodecParameters, well_known as id},
    },
    errors::{Result, SeekErrorKind, seek_error},
    formats::{FORMAT_ID_NULL, FormatInfo, FormatReader, SeekMode, SeekTo, SeekedTo, Track},
    io::MediaSourceStream,
    meta::{Metadata, MetadataLog},
    packet::Packet,
    units::{Duration, TimeBase, Timestamp},
};

/// How a stretch of bytes parts into frames, which say their own size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Framing {
    /// MPEG's own: MP3 and those before it.
    Mpeg,
    Dolby,
    Dts,
    /// AAC, each frame with a header.
    Adts,
    /// Each packet is a frame.
    Whole,
}
/// What a frame's header says.
struct About {
    codec: AudioCodecId,
    bytes: usize,
    rate: u32,
    channels: u16,
    /// Moments in it.
    count: u32,
}
impl Framing {
    fn about(self, bytes: &[u8]) -> Option<About> {
        match self {
            Framing::Mpeg => mpeg(bytes),
            Framing::Dolby => {
                let header = filmcraft_ac3::parse_header(bytes).ok()?;
                Some(About {
                    codec: id::CODEC_ID_AC3,
                    bytes: header.frame_bytes,
                    rate: header.sample_rate,
                    channels: 2,
                    count: u32::from(header.blocks) * 256,
                })
            }
            Framing::Dts => {
                let header = oxideav_dts::parse_frame_header(bytes).ok()?;
                Some(About {
                    codec: id::CODEC_ID_DCA,
                    bytes: header.frame_size_bytes.into(),
                    rate: header.sample_rate_hz()?,
                    channels: header.channel_count()?.into(),
                    count: 32 * (u32::from(header.blocks_per_frame) + 1),
                })
            }
            Framing::Adts => {
                let header = rusty_aac::parse_adts(bytes).ok()?;
                Some(About {
                    codec: id::CODEC_ID_AAC,
                    bytes: header.frame_length,
                    rate: header.sample_rate,
                    channels: header.channels,
                    count: 1024,
                })
            }
            Framing::Whole => None,
        }
        .filter(|about| about.bytes > 0 && about.rate > 0)
    }
}
impl Framing {
    /// Whether what follows a frame may: another, or the rest of DTS's, for
    /// players that know its higher forms.
    fn goes_on(self, next: &[u8]) -> bool {
        self.about(next).is_some()
            || self == Framing::Dts && next.starts_with(&[0x64, 0x58, 0x20, 0x25])
    }
}
/// The header of a frame of MPEG audio (ISO 11172-3 2.4.2.3, and 13818-3).
fn mpeg(bytes: &[u8]) -> Option<About> {
    let [0xff, b, c, d, ..] = *bytes else {
        return None;
    };
    let (version, layer) = (b >> 3 & 3, b >> 1 & 3);
    let (rate, squeezed) = (usize::from(c >> 2 & 3), usize::from(c >> 4));
    if b < 0xe0 || version == 1 || layer == 0 || rate == 3 || matches!(squeezed, 0 | 15) {
        return None;
    }
    let whole = version == 3;
    #[rustfmt::skip]
    const KILOBITS: [[u32; 14]; 5] = [
        [32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
        [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
        [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
        [32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let (row, codec, count) = match (layer, whole) {
        (3, true) => (0, id::CODEC_ID_MP1, 384),
        (2, true) => (1, id::CODEC_ID_MP2, 1152),
        (1, true) => (2, id::CODEC_ID_MP3, 1152),
        (3, false) => (3, id::CODEC_ID_MP1, 384),
        (2, false) => (4, id::CODEC_ID_MP2, 1152),
        _ => (4, id::CODEC_ID_MP3, 576),
    };
    let bits = KILOBITS[row][squeezed - 1] * 1000;
    let rate = [44_100, 48_000, 32_000][rate] >> [2, 0, 1, 0][usize::from(version)];
    let more = u32::from(c >> 1 & 1);
    let bytes = match layer {
        3 => (12 * bits / rate + more) * 4,
        _ => count / 8 * bits / rate + more,
    };
    Some(About {
        codec,
        bytes: bytes as usize,
        rate,
        channels: if d >> 6 == 3 { 1 } else { 2 },
        count,
    })
}

/// Parts what it's given into whole frames, each with its time.
struct Framer {
    framing: Framing,
    held: Vec<u8>,
    /// Where in `held` the last time given is from.
    mark: Option<(usize, Time)>,
    now: Time,
}
impl Framer {
    fn new(framing: Framing) -> Self {
        Framer {
            framing,
            held: Vec::new(),
            mark: None,
            now: 0,
        }
    }
    fn give(&mut self, at: Option<Time>, bytes: &[u8], out: &mut VecDeque<(Time, Time, Vec<u8>)>) {
        if self.framing == Framing::Whole {
            self.now = at.unwrap_or(self.now);
            out.push_back((self.now, 0, bytes.to_vec()));
            return;
        }
        if let Some(at) = at {
            self.mark = Some((self.held.len(), at));
        }
        self.held.extend_from_slice(bytes);
        let mut from = 0;
        while let Some(rest) = self.held.get(from..).filter(|rest| rest.len() >= 16) {
            let Some(about) = self.framing.about(rest) else {
                // Not where a frame starts: on to where one may.
                from += 1;
                continue;
            };
            let Some(frame) = rest.get(..about.bytes) else {
                break;
            };
            // By chance, bytes may look like a header: the next one says.
            let next = rest.get(about.bytes..).filter(|next| next.len() >= 16);
            if next.is_some_and(|next| !self.framing.goes_on(next)) {
                from += 1;
                continue;
            }
            if let Some((_, at)) = self.mark.take_if(|(place, _)| *place <= from) {
                self.now = at;
            }
            let lasts = Time::from(about.count) * 1_000_000_000 / Time::from(about.rate);
            out.push_back((self.now, lasts, frame.to_vec()));
            self.now += lasts;
            from += about.bytes;
        }
        self.held.drain(..from);
        if let Some((place, _)) = &mut self.mark {
            *place = place.saturating_sub(from);
        }
    }
}

/// A track of sound.
pub(crate) struct Heard {
    pub about: AudioCodecParameters,
    pub framing: Framing,
    pub language: Option<String>,
    pub from: From,
}
pub(crate) enum From {
    /// Places in the file.
    Samples(Vec<Sample>),
    /// A stream in one of MPEG's, by its number.
    Stream(u32),
}
impl Heard {
    /// Sound whose frames say what they are: `bytes` are of its start.
    pub fn framed(
        framing: Framing,
        bytes: &[u8],
        language: Option<String>,
        from: From,
    ) -> Option<Self> {
        let first = (0..bytes.len().saturating_sub(16)).find_map(|at| {
            let about = framing.about(&bytes[at..])?;
            // Two in a row, or the last there is.
            let next = bytes
                .get(at + about.bytes..)
                .filter(|next| next.len() >= 16);
            next.is_none_or(|next| framing.goes_on(next))
                .then_some(about)
        })?;
        let mut about = AudioCodecParameters::new();
        about
            .for_codec(first.codec)
            .with_sample_rate(first.rate)
            .with_channels(Channels::Discrete(first.channels));
        Some(Heard {
            about,
            framing,
            language,
            from,
        })
    }
}

/// The format, as the sound library sees one.
pub(crate) struct Own {
    file: Arc<File>,
    heard: Vec<Heard>,
    tracks: Vec<Track>,
    /// Which track's read, and how far.
    which: usize,
    next: usize,
    stream: Option<Stream>,
    framer: Framer,
    ready: VecDeque<(Time, Time, Vec<u8>)>,
    said: MetadataLog,
    info: symphonia::core::formats::MediaInfo,
}
const INFO: FormatInfo = FormatInfo {
    format: FORMAT_ID_NULL,
    short_name: "film",
    long_name: "A film's sound",
};
impl Own {
    pub fn new(file: Arc<File>, heard: Vec<Heard>, length: Time) -> io::Result<Self> {
        let clock = TimeBase::try_new(1, 1_000_000_000).ok_or_else(|| bad("No clock"))?;
        let tracks = heard.iter().enumerate().map(|(i, heard)| {
            let mut track = Track::new(i as u32);
            track
                .with_codec_params(CodecParameters::Audio(heard.about.clone()))
                .with_time_base(clock);
            track.language = heard.language.clone();
            track.duration = Some(Duration::new(length.max(0) as u64));
            track
        });
        let mut own = Own {
            tracks: tracks.collect(),
            file,
            which: 0,
            next: 0,
            stream: None,
            framer: Framer::new(Framing::Whole),
            ready: VecDeque::new(),
            said: MetadataLog::default(),
            info: Default::default(),
            heard,
        };
        own.go(0, 0)?;
        Ok(own)
    }
    fn go(&mut self, which: usize, to: Time) -> io::Result<()> {
        let heard = self.heard.get(which).ok_or(io::ErrorKind::Unsupported)?;
        self.which = which;
        self.ready.clear();
        self.framer = Framer::new(heard.framing);
        match &heard.from {
            From::Samples(samples) => {
                self.next = samples.partition_point(|s| s.at <= to).saturating_sub(1);
            }
            From::Stream(number) => {
                let mut stream = match &self.stream {
                    Some(stream) => stream.afresh(self.file.clone(), *number),
                    None => Stream::open(self.file.clone(), *number)?,
                };
                // Sound and picture of one moment may be a second apart.
                stream.near(to - 1_000_000_000)?;
                self.stream = Some(stream);
            }
        }
        Ok(())
    }
    fn more(&mut self) -> io::Result<bool> {
        let Some(heard) = self.heard.get(self.which) else {
            return Ok(false);
        };
        match (&heard.from, &mut self.stream) {
            (From::Samples(samples), _) => {
                let Some(sample) = samples.get(self.next) else {
                    return Ok(false);
                };
                self.next += 1;
                let mut bytes = vec![0; (sample.size as usize).min(PACKET)];
                self.file.read_exact_at(&mut bytes, sample.offset)?;
                self.framer.give(Some(sample.at), &bytes, &mut self.ready);
            }
            (From::Stream(_), Some(stream)) => {
                let Some(part) = stream.next()? else {
                    return Ok(false);
                };
                self.framer.give(part.at, &part.bytes, &mut self.ready);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
impl FormatReader for Own {
    fn format_info(&self) -> &FormatInfo {
        &INFO
    }
    fn media_info(&self) -> &symphonia::core::formats::MediaInfo {
        &self.info
    }
    fn metadata(&mut self) -> Metadata<'_> {
        self.said.metadata()
    }
    fn tracks(&self) -> &[Track] {
        &self.tracks
    }
    fn seek(&mut self, _: SeekMode, to: SeekTo) -> Result<SeekedTo> {
        let (at, track) = match to {
            SeekTo::Time { time, track_id } => (time.as_nanos() as Time, track_id.unwrap_or(0)),
            SeekTo::Timestamp { ts, track_id } => (ts.get(), track_id),
        };
        if self.go(track as usize, at).is_err() {
            return seek_error(SeekErrorKind::Unseekable);
        }
        // Those before it are read past.
        while self
            .ready
            .front()
            .is_none_or(|(from, lasts, _)| from + lasts < at)
        {
            if self.ready.pop_front().is_none() && !self.more()? {
                return seek_error(SeekErrorKind::OutOfRange);
            }
        }
        let actual = self.ready.front().map_or(at, |(from, ..)| *from);
        Ok(SeekedTo {
            track_id: track,
            required_ts: Timestamp::new(at),
            actual_ts: Timestamp::new(actual),
        })
    }
    fn next_packet(&mut self) -> Result<Option<Packet>> {
        loop {
            if let Some((at, lasts, bytes)) = self.ready.pop_front() {
                let lasts = Duration::new(lasts as u64);
                return Ok(Some(Packet::new(
                    self.which as u32,
                    Timestamp::new(at),
                    lasts,
                    bytes,
                )));
            }
            if !self.more()? {
                return Ok(None);
            }
        }
    }
    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        let place = crate::source::Place::new(self.file);
        MediaSourceStream::new(Box::new(place), Default::default())
    }
}

/// What Windows calls a kind of sound, by its number, and how it's framed.
pub(crate) fn numbered(tag: u16, bits: u16) -> Option<(AudioCodecId, Framing)> {
    Some(match (tag, bits) {
        (1, 8) => (id::CODEC_ID_PCM_U8, Framing::Whole),
        (1, 16) => (id::CODEC_ID_PCM_S16LE, Framing::Whole),
        (1, 24) => (id::CODEC_ID_PCM_S24LE, Framing::Whole),
        (1, 32) => (id::CODEC_ID_PCM_S32LE, Framing::Whole),
        (3, 32) => (id::CODEC_ID_PCM_F32LE, Framing::Whole),
        (6, _) => (id::CODEC_ID_PCM_ALAW, Framing::Whole),
        (7, _) => (id::CODEC_ID_PCM_MULAW, Framing::Whole),
        (0x50, _) => (id::CODEC_ID_MP2, Framing::Mpeg),
        (0x55, _) => (id::CODEC_ID_MP3, Framing::Mpeg),
        (0xff, _) => (id::CODEC_ID_AAC, Framing::Whole),
        (0x1600, _) => (id::CODEC_ID_AAC, Framing::Adts),
        (0x2001, _) => (id::CODEC_ID_DCA, Framing::Dts),
        (0x2000, _) => (id::CODEC_ID_AC3, Framing::Dolby),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A silent frame of MP3: 128 kbit/s at 44,100 Hz is 417 bytes.
    fn frame() -> Vec<u8> {
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        frame
    }

    #[test]
    fn frames_are_found_wherever_they_were_cut() {
        let whole = [&[1, 2, 3][..], &frame(), &frame(), &frame()].concat();
        for cut in [1, 5, 100, 420, 421, 900] {
            let mut framer = Framer::new(Framing::Mpeg);
            let mut out = VecDeque::new();
            let (first, second) = whole.split_at(cut);
            framer.give(Some(1000), first, &mut out);
            framer.give(None, second, &mut out);
            let times: Vec<Time> = out.iter().map(|(at, ..)| *at).collect();
            let each = 1152 * 1_000_000_000 / 44_100;
            assert_eq!(times, [1000, 1000 + each, 1000 + 2 * each], "cut at {cut}");
            assert!(out.iter().all(|(.., bytes)| *bytes == frame()));
        }
    }
    #[test]
    fn a_time_is_of_the_frame_that_begins_after_it() {
        let mut framer = Framer::new(Framing::Mpeg);
        let mut out = VecDeque::new();
        let two = [frame(), frame()].concat();
        framer.give(Some(0), &two[..600], &mut out);
        // The second frame's end, then a third, which this is the time of.
        let rest = [&two[600..], &frame()].concat();
        framer.give(Some(9_000_000_000), &rest, &mut out);
        let times: Vec<Time> = out.iter().map(|(at, ..)| at / 1_000_000).collect();
        assert_eq!(times, [0, 26, 9000]);
    }
}

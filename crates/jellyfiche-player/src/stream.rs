//! MPEG's streams (ISO 13818-1): transport streams, as recorded from the air
//! or on a Blu-ray disc, and program streams, as on a DVD. They've no index:
//! a time is found by looking in the middle, again and again.
use crate::{
    Time,
    own::{Framing, From, Heard},
    source::{Codec, Colour, Packet, Picture, Place, bad, stands_alone},
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
    sync::Arc,
};

/// How much of the start is looked at for what's in it.
const HEAD: usize = 6 << 20;
/// The longest one part goes on for.
const PART: usize = crate::source::PACKET;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    /// Packets of 188 bytes, some with four before each.
    Transport {
        size: u64,
        before: u64,
    },
    Program,
}

/// A part of a stream, with the time it says.
pub(crate) struct Part {
    pub at: Option<Time>,
    /// When it's decoded, where that's another time.
    decoded: Option<Time>,
    pub bytes: Vec<u8>,
    /// Where in the file it begins.
    from: u64,
}

/// One of a file's streams, read part by part.
pub(crate) struct Stream {
    file: BufReader<Place>,
    form: Form,
    number: u32,
    at: u64,
    end: u64,
    /// The time its first picture shows, in ticks: the film's start.
    start: i64,
    length: Time,
    making: Option<Part>,
}
/// Ticks of 1/90,000 s, counted in 33 bits, since `start`.
fn since(start: i64, ticks: i64) -> Time {
    let apart = (ticks - start).rem_euclid(1 << 33);
    let apart = if apart > 1 << 32 {
        apart - (1 << 33)
    } else {
        apart
    };
    apart * 100_000 / 9
}

pub(crate) fn is(head: &[u8]) -> bool {
    form(head).is_some()
}
fn form(head: &[u8]) -> Option<Form> {
    let every = |size: usize, before: usize| {
        let marks = head.iter().skip(before).step_by(size);
        marks.clone().count() >= 3 && marks.take(5).all(|mark| *mark == 0x47)
    };
    match head {
        [0, 0, 1, 0xba, ..] => Some(Form::Program),
        _ if every(188, 0) => Some(Form::Transport {
            size: 188,
            before: 0,
        }),
        _ if every(192, 4) => Some(Form::Transport {
            size: 192,
            before: 4,
        }),
        _ => None,
    }
}

/// The header of a part: its times, and how long the header is.
fn times(bytes: &[u8]) -> Option<(Option<i64>, Option<i64>, usize)> {
    let [_, _, _, _, _, _, marks, flags, long, ..] = *bytes else {
        return None;
    };
    if marks >> 6 != 2 {
        // MPEG-1's: filling, a buffer's size, then the times.
        let mut at = 6;
        while bytes.get(at) == Some(&0xff) {
            at += 1;
        }
        if bytes.get(at)? >> 6 == 1 {
            at += 2;
        }
        return Some(match bytes.get(at)? >> 4 {
            2 => (ticks(bytes, at), None, at + 5),
            3 => (ticks(bytes, at), ticks(bytes, at + 5), at + 10),
            _ => (None, None, at + 1),
        });
    }
    let shown = (flags & 0x80 != 0).then(|| ticks(bytes, 9)).flatten();
    let decoded = (flags & 0x40 != 0).then(|| ticks(bytes, 14)).flatten();
    Some((shown, decoded, 9 + usize::from(long)))
}
fn ticks(bytes: &[u8], at: usize) -> Option<i64> {
    let [a, b, c, d, e] = *bytes.get(at..)?.first_chunk::<5>()?;
    let [a, b, c, d, e] = [a, b, c, d, e].map(i64::from);
    Some((a >> 1 & 7) << 30 | b << 22 | (c >> 1) << 15 | d << 7 | e >> 1)
}

impl Stream {
    pub fn open(file: Arc<File>, number: u32) -> io::Result<Self> {
        let mut head = vec![0; 192 * 6];
        let read = file.read_at(&mut head, 0)?;
        let form = form(&head[..read]).ok_or(io::ErrorKind::Unsupported)?;
        let end = file.metadata()?.len();
        let mut stream = Stream {
            file: BufReader::with_capacity(1 << 17, Place::new(file.clone())),
            form,
            number,
            at: 0,
            end,
            start: 0,
            length: 0,
            making: None,
        };
        (stream.start, stream.length) = span(&file, form, end)?;
        Ok(stream)
    }
    /// The same file's, from the front, or another part's of it: where it
    /// starts and ends is known.
    pub(crate) fn afresh(&self, file: Arc<File>, number: u32) -> Self {
        Stream {
            start: self.start,
            length: self.length,
            ..Stream::begin(file, self.form, number, self.end)
        }
    }
    fn begin(file: Arc<File>, form: Form, number: u32, end: u64) -> Self {
        Stream {
            file: BufReader::with_capacity(1 << 17, Place::new(file)),
            form,
            number,
            at: 0,
            end,
            start: 0,
            length: 0,
            making: None,
        }
    }
    fn go(&mut self, to: u64) -> io::Result<()> {
        let to = match self.form {
            Form::Transport { size, .. } => to / size * size,
            Form::Program => to,
        };
        self.making = None;
        self.at = to;
        self.file.seek(SeekFrom::Start(to))?;
        Ok(())
    }

    /// The next part of it.
    pub fn next(&mut self) -> io::Result<Option<Part>> {
        match self.form {
            Form::Transport { size, before } => self.next_carried(size as usize, before as usize),
            Form::Program => self.next_plain(),
        }
    }
    fn part(&self, bytes: &[u8], from: u64) -> Option<Part> {
        let (shown, decoded, header) = times(bytes)?;
        let time = |ticks: Option<i64>| ticks.map(|ticks| since(self.start, ticks));
        Some(Part {
            at: time(shown),
            decoded: time(decoded),
            bytes: bytes.get(header..)?.to_vec(),
            from,
        })
    }

    fn next_carried(&mut self, size: usize, before: usize) -> io::Result<Option<Part>> {
        let mut packet = [0; 192];
        let packet = &mut packet[..size];
        loop {
            if self.at + size as u64 > self.end {
                return Ok(self.making.take());
            }
            self.file.read_exact(packet)?;
            let from = self.at;
            self.at += size as u64;
            let packet = &packet[before..];
            if packet[0] != 0x47 {
                // Bytes lost: on to where packets begin again.
                self.file.seek_relative(1 - size as i64)?;
                self.at = from + 1;
                self.making = None;
                continue;
            }
            let number = u32::from(packet[1] & 31) << 8 | u32::from(packet[2]);
            if number != self.number || packet[3] & 0x10 == 0 {
                continue;
            }
            let skip = match packet[3] & 0x20 {
                0 => 4,
                _ => 5 + usize::from(packet[4]),
            };
            let Some(inside) = packet.get(skip..) else {
                continue;
            };
            if packet[1] & 0x40 != 0 {
                let part = match inside.starts_with(&[0, 0, 1]) {
                    true => self.part(inside, from),
                    false => None,
                };
                let whole = std::mem::replace(&mut self.making, part);
                if whole.is_some() {
                    return Ok(whole);
                }
            } else if let Some(part) = &mut self.making
                && part.bytes.len() < PART
            {
                part.bytes.extend_from_slice(inside);
            }
        }
    }
    fn next_plain(&mut self) -> io::Result<Option<Part>> {
        let mut head = [0; 6];
        loop {
            if self.at + 6 > self.end {
                return Ok(None);
            }
            self.file.read_exact(&mut head)?;
            let from = self.at;
            let on = |stream: &mut Self, by: i64| -> io::Result<()> {
                stream.file.seek_relative(by - 6)?;
                stream.at = from + by as u64;
                Ok(())
            };
            if head[..3] != [0, 0, 1] || head[3] < 0xb9 {
                on(self, 1)?;
                continue;
            }
            let long = usize::from(head[4]) << 8 | usize::from(head[5]);
            match head[3] {
                0xb9 => on(self, 4)?,
                // A pack's header: ten bytes and filling, or MPEG-1's eight.
                0xba if head[4] >> 6 == 1 => {
                    let mut rest = [0; 8];
                    if self.at + 14 > self.end {
                        return Ok(None);
                    }
                    self.file.read_exact(&mut rest)?;
                    self.at = from + 14 + u64::from(rest[7] & 7);
                    self.file.seek_relative(i64::from(rest[7] & 7))?;
                }
                0xba => on(self, 12)?,
                kind => {
                    let stop = from + 6 + long as u64;
                    let ours = kind == (self.number & 0xff) as u8;
                    if !ours || stop > self.end {
                        self.file.seek_relative(long as i64)?;
                        self.at = stop;
                        continue;
                    }
                    let mut bytes = vec![0; 6 + long];
                    self.file.read_exact(&mut bytes[6..])?;
                    self.at = stop;
                    let Some(mut part) = self.part(&bytes, from) else {
                        continue;
                    };
                    if kind == 0xbd {
                        // One of several: which, then how many frames begin.
                        if part.bytes.first().copied().map(u32::from) != Some(self.number >> 8) {
                            continue;
                        }
                        part.bytes.drain(..4.min(part.bytes.len()));
                    }
                    return Ok(Some(part));
                }
            }
        }
    }

    /// Goes to a little before what shows, or is heard, at `to`.
    pub fn near(&mut self, to: Time) -> io::Result<()> {
        if to <= 0 {
            return self.go(0);
        }
        let (mut low, mut high) = (0, self.end);
        // Near enough: read on from there.
        while high - low > 1 << 18 {
            let middle = low + (high - low) / 2;
            self.go(middle)?;
            match self.stamped(high)? {
                Some(at) if at < to => low = middle,
                _ => high = middle,
            }
        }
        self.go(low)
    }
    /// The first time said from here on, before `limit`.
    fn stamped(&mut self, limit: u64) -> io::Result<Option<Time>> {
        while self.at < limit {
            match self.next()? {
                Some(part) if part.at.is_some() => return Ok(part.at),
                Some(_) => {}
                None => return Ok(None),
            }
        }
        Ok(None)
    }
}

/// What a file has: each stream's number and kind, and its language.
struct Lane {
    number: u32,
    kind: Kind,
    language: Option<String>,
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Picture(Codec),
    Sound(Framing),
}

fn lanes(head: &[u8], form: Form) -> Vec<Lane> {
    match form {
        Form::Transport { size, before } => carried(head, size as usize, before as usize),
        Form::Program => plain(head),
    }
}
/// The program's map, which says each stream's kind.
fn carried(head: &[u8], size: usize, before: usize) -> Vec<Lane> {
    let packets = || {
        head.chunks_exact(size).filter_map(|packet| {
            let packet = &packet[before..];
            let number = u32::from(packet[1] & 31) << 8 | u32::from(packet[2]);
            let skip = match packet[3] & 0x20 {
                0 => 4,
                _ => 5 + usize::from(packet[4]),
            };
            let begins = packet[1] & 0x40 != 0;
            (packet[0] == 0x47).then_some((number, begins, packet.get(skip..)?))
        })
    };
    // A table may go on over several packets.
    let table = |wanted: u32| -> Option<Vec<u8>> {
        let mut table = Vec::new();
        for (_, begins, inside) in packets().filter(|(number, ..)| *number == wanted) {
            match (begins, table.is_empty()) {
                (true, true) => {
                    table.extend(inside.get(1 + usize::from(*inside.first()?)..)?);
                }
                (false, false) => table.extend(inside),
                (true, false) => break,
                _ => continue,
            }
            let long = usize::from(*table.get(1)? & 15) << 8 | usize::from(*table.get(2)?);
            if table.len() >= 3 + long {
                // Without the check at its end.
                table.truncate((3 + long).saturating_sub(4));
                return Some(table);
            }
        }
        None
    };
    let read = || -> Option<Vec<Lane>> {
        let programs = table(0)?;
        let (programs, _) = programs.get(8..)?.as_chunks::<4>();
        // The first with a picture in it.
        let mut best = None;
        for [a, b, c, d] in programs.iter().filter(|p| p[..2] != [0, 0]) {
            let _ = (a, b);
            let Some(map) = table(u32::from(c & 31) << 8 | u32::from(*d)) else {
                continue;
            };
            let lanes = mapped(&map);
            if lanes.iter().any(|l| matches!(l.kind, Kind::Picture(_))) {
                return Some(lanes);
            }
            best = best.or(Some(lanes));
        }
        best
    };
    read().unwrap_or_default()
}
fn mapped(map: &[u8]) -> Vec<Lane> {
    let word = |at: usize| match map.get(at..at + 2) {
        Some([a, b]) => usize::from(a & 15) << 8 | usize::from(*b),
        _ => 0,
    };
    let mut at = 12 + word(10);
    let mut lanes = Vec::new();
    while let Some(row) = map.get(at..at + 5) {
        let number = u32::from(row[1] & 31) << 8 | u32::from(row[2]);
        let said = word(at + 3);
        let mut more = map.get(at + 5..at + 5 + said).unwrap_or_default();
        at += 5 + said;
        let (mut language, mut dolby) = (None, false);
        while let [tag, long, rest @ ..] = more {
            let (inside, rest) = rest.split_at(usize::from(*long).min(rest.len()));
            match tag {
                0x0a => {
                    let name = inside
                        .get(..3)
                        .and_then(|name| std::str::from_utf8(name).ok());
                    language = name.map(str::to_owned);
                }
                0x6a | 0x7a => dolby = true,
                0x05 if matches!(inside, b"AC-3" | b"EAC3") => dolby = true,
                _ => {}
            }
            more = rest;
        }
        let kind = match row[0] {
            1 | 2 => Kind::Picture(Codec::Mpeg2),
            0x10 => Kind::Picture(Codec::Mpeg4),
            0x1b => Kind::Picture(Codec::H264),
            0x24 => Kind::Picture(Codec::Hevc),
            3 | 4 => Kind::Sound(Framing::Mpeg),
            0x0f => Kind::Sound(Framing::Adts),
            0x82 | 0x85 | 0x86 | 0x8a => Kind::Sound(Framing::Dts),
            0x81 | 0x84 | 0x87 => Kind::Sound(Framing::Dolby),
            6 if dolby => Kind::Sound(Framing::Dolby),
            _ => continue,
        };
        lanes.push(Lane {
            number,
            kind,
            language,
        });
    }
    lanes
}
/// A program stream says no more than each part's own number.
fn plain(head: &[u8]) -> Vec<Lane> {
    let mut lanes: Vec<Lane> = Vec::new();
    let mut at = 0;
    while let Some(part) = head.get(at..).filter(|rest| rest.len() > 16) {
        if part[..3] != [0, 0, 1] || part[3] < 0xb9 {
            at += 1;
            continue;
        }
        let long = usize::from(part[4]) << 8 | usize::from(part[5]);
        let inside = times(part).and_then(|(.., header)| part.get(header..));
        let found = match part[3] {
            kind @ 0xe0..=0xef => Some((u32::from(kind), Kind::Picture(Codec::Mpeg2))),
            kind @ 0xc0..=0xdf => Some((u32::from(kind), Kind::Sound(Framing::Mpeg))),
            0xbd => inside.and_then(|inside| match inside.first() {
                Some(which @ 0x88..=0x8f) => {
                    let number = u32::from(*which) << 8 | 0xbd;
                    Some((number, Kind::Sound(Framing::Dts)))
                }
                Some(which @ (0x80..=0x87 | 0xc0..=0xcf)) => {
                    let number = u32::from(*which) << 8 | 0xbd;
                    Some((number, Kind::Sound(Framing::Dolby)))
                }
                _ => None,
            }),
            _ => None,
        };
        if let Some((number, mut kind)) = found
            && !lanes.iter().any(|lane| lane.number == number)
        {
            // Newer pictures in the old form, which says nothing of it.
            if let (Kind::Picture(codec), Some(inside)) = (&mut kind, inside) {
                let unit = |of: u8| inside.windows(4).take(200).any(|w| w == [0, 0, 1, of]);
                if unit(0x67) || unit(0x27) {
                    *codec = Codec::H264;
                } else if unit(0xb0) || unit(0x20) {
                    *codec = Codec::Mpeg4;
                }
            }
            lanes.push(Lane {
                number,
                kind,
                language: None,
            });
        }
        at += match part[3] {
            0xb9 => 4,
            0xba if part[4] >> 6 == 1 => 14 + usize::from(part[13] & 7),
            0xba => 12,
            _ => 6 + long,
        };
    }
    lanes
}

/// The first picture's time in ticks, and the film's length.
fn span(file: &Arc<File>, form: Form, end: u64) -> io::Result<(i64, Time)> {
    let mut head = vec![0; HEAD.min(end as usize)];
    file.read_exact_at(&mut head, 0)?;
    let lanes = lanes(&head, form);
    let picture = lanes.iter().find(|l| matches!(l.kind, Kind::Picture(_)));
    let lane = picture
        .or(lanes.first())
        .ok_or(io::ErrorKind::Unsupported)?;
    let mut stream = Stream::begin(file.clone(), form, lane.number, end);
    // The earliest of the first few: they're not in the order they show.
    let mut first: Option<i64> = None;
    for _ in 0..12 {
        let Some(part) = stream.next()? else { break };
        // Whole ticks again: there's no start to count from yet.
        if let Some(at) = part.at {
            let ticks = (at * 9 + 50_000).div_euclid(100_000);
            first = Some(first.map_or(ticks, |first| first.min(ticks)));
        }
    }
    let start = first.ok_or_else(|| bad("No time"))?;
    stream.start = start;
    let mut last = 0;
    for back in [2u64 << 20, 16 << 20, 64 << 20] {
        stream.go(end.saturating_sub(back))?;
        while let Some(part) = stream.next()? {
            last = last.max(part.at.unwrap_or(0));
        }
        if last > 0 || back >= end {
            break;
        }
    }
    Ok((start, last))
}

/// What's in a file, as far as its sound goes.
pub(crate) fn heard(file: &Arc<File>) -> io::Result<(Vec<Heard>, Time)> {
    let (lanes, form, end) = look(file)?;
    let (_, length) = span(file, form, end)?;
    let mut all = Vec::new();
    for lane in lanes {
        let Kind::Sound(framing) = lane.kind else {
            continue;
        };
        let mut stream = Stream::begin(file.clone(), form, lane.number, end);
        let mut start = Vec::new();
        while start.len() < 1 << 14 && stream.at < HEAD as u64 {
            let Some(part) = stream.next()? else { break };
            start.extend(part.bytes);
        }
        let from = From::Stream(lane.number);
        all.extend(Heard::framed(framing, &start, lane.language, from));
    }
    Ok((all, length))
}
fn look(file: &Arc<File>) -> io::Result<(Vec<Lane>, Form, u64)> {
    let end = file.metadata()?.len();
    let mut head = vec![0; HEAD.min(end as usize)];
    file.read_exact_at(&mut head, 0)?;
    let form = form(&head).ok_or(io::ErrorKind::Unsupported)?;
    Ok((lanes(&head, form), form, end))
}

/// The pictures of one, a frame at a time.
pub(crate) struct Frames {
    stream: Stream,
    codec: Codec,
    /// What's read and not yet a whole frame, and the times in it, by place.
    held: Vec<u8>,
    marks: VecDeque<(usize, Stamp)>,
    /// How far `held` has been looked through.
    looked: usize,
    /// Where a frame begins in what's held, once one does, and its number
    /// once it has its picture.
    begun: Option<usize>,
    pictured: Option<u16>,
    ready: VecDeque<Unit>,
    clock: Clock,
    each: Time,
    over: bool,
}
#[derive(Clone, Copy, Default)]
struct Stamp {
    shown: Option<Time>,
    decoded: Option<Time>,
    from: u64,
}
/// A whole frame.
struct Unit {
    bytes: Vec<u8>,
    key: bool,
    stamp: Stamp,
    /// MPEG-2's number for it, among those since the last keyframe's group.
    number: u16,
}
/// How a frame's time is known.
enum Clock {
    /// Each says it.
    Said,
    /// Some say it; the rest count from the group they're in, whose first
    /// frame shows at `group`. The next group follows the latest frame.
    Counted { group: Option<Time>, latest: Time },
    /// Some say when they're decoded, and all show later by this.
    Decoded { late: Time, now: Option<Time> },
}

/// What a start code begins.
enum Begins {
    /// Something that comes before a frame's picture.
    Header,
    /// A picture: its number, if there is one.
    Picture(u16),
    /// More of the same picture, or what's after it.
    More,
}
fn begins(codec: Codec, unit: &[u8]) -> Begins {
    let [kind, first, second, ..] = *unit else {
        return Begins::More;
    };
    match codec {
        Codec::H264 => match kind & 31 {
            6..=9 => Begins::Header,
            1 | 5 if first & 0x80 != 0 => Begins::Picture(0),
            _ => Begins::More,
        },
        Codec::Hevc => match kind >> 1 & 63 {
            32..=35 | 39 => Begins::Header,
            0..=31 if second & 0x80 != 0 => Begins::Picture(0),
            _ => Begins::More,
        },
        Codec::Mpeg2 => match kind {
            0xb3 | 0xb8 => Begins::Header,
            0 => Begins::Picture(1 + (u16::from(first) << 2 | u16::from(second >> 6))),
            _ => Begins::More,
        },
        _ => match kind {
            0xb0 | 0xb3 | 0xb5 | 0x20..=0x2f | 0..=0x1f => Begins::Header,
            0xb6 => Begins::Picture(0),
            _ => Begins::More,
        },
    }
}

impl Frames {
    /// Reads one part more, and takes the frames it completes.
    fn read(&mut self) -> io::Result<()> {
        let Some(part) = self.stream.next()? else {
            self.over = true;
            if let Some(begun) = self.begun.filter(|_| self.pictured.is_some()) {
                self.cut(begun, self.held.len());
            }
            return Ok(());
        };
        let stamp = Stamp {
            shown: part.at,
            decoded: part.decoded,
            from: part.from,
        };
        self.marks.push_back((self.held.len(), stamp));
        self.held.extend(part.bytes);
        if self.held.len() > PART {
            return Err(bad("A frame too large"));
        }
        // Three bytes follow a start code, for what it begins to be known.
        while self.looked + 6 < self.held.len() {
            let at = self.looked;
            let rest = &self.held[at..];
            if rest[2] > 1 {
                self.looked += 3;
                continue;
            }
            if rest[..3] != [0, 0, 1] {
                self.looked += 1;
                continue;
            }
            // A nought before the code belongs to it.
            let start = at - usize::from(at > 0 && self.held[at - 1] == 0);
            let what = begins(self.codec, &rest[3..]);
            self.looked += 3;
            let another = match what {
                Begins::More => continue,
                Begins::Header => self.pictured.is_some(),
                // The other half of an interlaced one has the same number.
                Begins::Picture(number) => {
                    let had = self.pictured;
                    had.is_some_and(|had| had != number || number == 0)
                }
            };
            if let Some(begun) = self.begun.filter(|_| another) {
                self.cut(begun, start);
                self.pictured = None;
            }
            // Cutting moved what's held.
            let start = self.looked.saturating_sub(3);
            let start = start - usize::from(start > 0 && self.held[start - 1] == 0);
            self.begun.get_or_insert(start);
            if let Begins::Picture(number) = what {
                self.pictured = Some(number);
            }
        }
        Ok(())
    }
    fn cut(&mut self, begun: usize, end: usize) {
        let mut stamp = None;
        while let Some((_, one)) = self.marks.pop_front_if(|(place, _)| *place <= begun) {
            stamp = Some(one);
        }
        let from = self.ready.back().map_or(0, |unit| unit.stamp.from);
        let bytes = self.held[begun..end].to_vec();
        let key = match self.codec {
            Codec::H264 | Codec::Hevc => bytes.windows(4).any(|w| {
                w[..3] == [0, 0, 1]
                    && match self.codec {
                        Codec::H264 => matches!(w[3] & 31, 5 | 7),
                        _ => (16..=23).contains(&(w[3] >> 1 & 63)),
                    }
            }),
            Codec::Mpeg2 => {
                crate::source::header(&bytes, 0xb3).is_some() && stands_alone(self.codec, &bytes)
            }
            codec => stands_alone(codec, &bytes),
        };
        self.ready.push_back(Unit {
            bytes,
            key,
            stamp: stamp.unwrap_or(Stamp {
                from,
                ..Stamp::default()
            }),
            number: self.pictured.unwrap_or(1).saturating_sub(1),
        });
        self.held.drain(..end);
        for (place, _) in &mut self.marks {
            *place = place.saturating_sub(end);
        }
        self.looked = self.looked.saturating_sub(end);
        self.begun = None;
    }
    fn unit(&mut self) -> io::Result<Option<Unit>> {
        while self.ready.is_empty() && !self.over {
            self.read()?;
        }
        Ok(self.ready.pop_front())
    }
    /// The next frame with a time that's known, and where it's from.
    fn frame(&mut self) -> io::Result<Option<(Packet, u64)>> {
        while let Some(unit) = self.unit()? {
            let (stamp, each) = (unit.stamp, self.each);
            let at = match &mut self.clock {
                Clock::Said => stamp.shown,
                Clock::Counted { group, latest } => {
                    let number = Time::from(unit.number);
                    if unit.key || group.is_none() {
                        let next = group.map(|_| *latest + each);
                        let said = stamp.shown.map(|at| at - number * each);
                        *group = said.or(next);
                    }
                    let at = stamp.shown.or(group.map(|group| group + number * each));
                    *latest = (*latest).max(at.unwrap_or(0));
                    at
                }
                Clock::Decoded { late, now } => {
                    let said = stamp.decoded.or(stamp.shown).map(|at| at + *late);
                    *now = said.or(now.map(|now| now + each));
                    *now
                }
            };
            if let Some(at) = at {
                let packet = Packet {
                    at,
                    key: unit.key,
                    bytes: unit.bytes,
                };
                return Ok(Some((packet, stamp.from)));
            }
        }
        Ok(None)
    }
    pub fn next(&mut self) -> io::Result<Option<Packet>> {
        Ok(self.frame()?.map(|(packet, _)| packet))
    }
    fn go(&mut self, place: u64) -> io::Result<()> {
        self.stream.go(place)?;
        self.held.clear();
        self.marks.clear();
        self.ready.clear();
        (self.looked, self.begun, self.pictured, self.over) = (0, None, None, false);
        match &mut self.clock {
            Clock::Said => {}
            Clock::Counted { group, latest } => (*group, *latest) = (None, 0),
            Clock::Decoded { now, .. } => *now = None,
        }
        Ok(())
    }
    /// Goes to the last keyframe at or before `to`, and gives it.
    pub fn seek(&mut self, to: Time) -> io::Result<Option<Packet>> {
        for back in [1, 3, 10, 30, 120] {
            let from = to - back * 1_000_000_000;
            self.stream.near(from)?;
            let place = self.stream.at;
            self.go(place)?;
            let mut best = None;
            while let Some((packet, place)) = self.frame()? {
                if packet.key && packet.at <= to {
                    best = Some((packet.at, place));
                }
                // Those that show before it may still come after it.
                if packet.at > to + 1_000_000_000 {
                    break;
                }
            }
            if let Some((at, place)) = best {
                self.go(place)?;
                while let Some((packet, _)) = self.frame()? {
                    if packet.key && packet.at >= at - self.each / 2 {
                        return Ok(Some(packet));
                    }
                }
            }
            if from <= 0 {
                break;
            }
        }
        // The first there is.
        self.go(0)?;
        while let Some((packet, _)) = self.frame()? {
            if packet.key {
                return Ok(Some(packet));
            }
        }
        Ok(None)
    }
}

pub(crate) fn frames(file: Arc<File>) -> io::Result<(Picture, Time, Frames)> {
    let (lanes, _, _) = look(&file)?;
    let (number, codec) = lanes
        .iter()
        .find_map(|lane| match lane.kind {
            Kind::Picture(codec) => Some((lane.number, codec)),
            Kind::Sound(_) => None,
        })
        .ok_or(io::ErrorKind::Unsupported)?;
    let stream = Stream::open(file, number)?;
    let length = stream.length;
    let mut frames = Frames {
        stream,
        codec,
        held: Vec::new(),
        marks: VecDeque::new(),
        looked: 0,
        begun: None,
        pictured: None,
        ready: VecDeque::new(),
        clock: Clock::Said,
        each: 1,
        over: false,
    };
    // The first few say its size, how long each shows, and whether each has
    // a time of its own.
    let (mut shown, mut late, mut some, mut start) = (Vec::new(), None, 0, Vec::new());
    while some < 48 && frames.stream.at < HEAD as u64 {
        let Some(unit) = frames.unit()? else { break };
        some += 1;
        shown.extend(unit.stamp.shown);
        let apart = unit.stamp.shown.zip(unit.stamp.decoded);
        late = late.or(apart.map(|(shown, decoded)| shown - decoded));
        if unit.key && start.is_empty() {
            start = unit.bytes;
        }
    }
    if start.is_empty() {
        return Err(bad("No keyframe"));
    }
    let all_said = shown.len() == some;
    shown.sort_unstable();
    let mut apart: Vec<Time> = shown.windows(2).map(|w| w[1] - w[0]).collect();
    apart.sort_unstable();
    let middle = apart.get(apart.len() / 2).copied();
    let each = match codec {
        Codec::Mpeg2 => paced(&start).or(middle),
        _ => middle.filter(|_| all_said),
    };
    let each = each.filter(|each| *each > 1_000_000).unwrap_or(40_000_000);
    frames.each = each;
    frames.clock = match codec {
        _ if all_said => Clock::Said,
        Codec::Mpeg2 => Clock::Counted {
            group: None,
            latest: 0,
        },
        _ => Clock::Decoded {
            late: late.unwrap_or(0),
            now: None,
        },
    };
    let (width, height) = sized(codec, &start);
    let picture = Picture {
        codec,
        width,
        height,
        config: crate::source::sets(codec, &start),
        colour: Colour::default(),
        turn: 0,
        frame: each,
        unordered: matches!(frames.clock, Clock::Decoded { .. }),
    };
    frames.go(0)?;
    Ok((picture, length + each, frames))
}

/// MPEG-2's time for a frame, from its first header.
fn paced(start: &[u8]) -> Option<Time> {
    let header = crate::source::header(start, 0xb3)?;
    let (over, under) = match header.get(3)? & 15 {
        1 => (24_000, 1001),
        2 => (24, 1),
        3 => (25, 1),
        4 => (30_000, 1001),
        5 => (30, 1),
        6 => (50, 1),
        7 => (60_000, 1001),
        8 => (60, 1),
        _ => return None,
    };
    Some(1_000_000_000 * under / over)
}

/// H.265's size, less its margins, from its sequence's own header
/// (ITU-T H.265 7.3.2.2).
fn hevc_size(start: &[u8]) -> Option<(u32, u32)> {
    let at = start
        .windows(4)
        .position(|w| w[..3] == [0, 0, 1] && w[3] >> 1 & 63 == 33)?;
    let mut bytes = Vec::new();
    for byte in start.get(at + 5..)?.iter().take(256) {
        // A three put in to keep start codes out.
        if *byte != 3 || !bytes.ends_with(&[0, 0]) {
            bytes.push(*byte);
        }
    }
    let mut bits = Bits { bytes, at: 0 };
    bits.take(4)?;
    let layers = bits.take(3)?;
    bits.take(1)?;
    bits.at += 96;
    let mut more = 0;
    for _ in 0..layers {
        more += bits.take(1)? * 88 + bits.take(1)? * 8;
    }
    bits.at += (if layers > 0 { (8 - layers) * 2 } else { 0 } + more) as usize;
    bits.counted()?;
    let colour = bits.counted()?;
    if colour == 3 {
        bits.take(1)?;
    }
    let (mut wide, mut high) = (bits.counted()?, bits.counted()?);
    if bits.take(1)? == 1 {
        let across = if matches!(colour, 1 | 2) { 2 } else { 1 };
        let down = if colour == 1 { 2 } else { 1 };
        let sides = bits.counted()?.checked_add(bits.counted()?)?;
        let ends = bits.counted()?.checked_add(bits.counted()?)?;
        wide = wide.checked_sub(sides.checked_mul(across)?)?;
        high = high.checked_sub(ends.checked_mul(down)?)?;
    }
    Some((wide, high))
}
struct Bits {
    bytes: Vec<u8>,
    at: usize,
}
impl Bits {
    fn take(&mut self, count: u32) -> Option<u32> {
        let mut said = 0;
        for _ in 0..count {
            let byte = self.bytes.get(self.at / 8)?;
            said = said << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(said)
    }
    /// A number led by as many noughts as it has digits after its first.
    fn counted(&mut self) -> Option<u32> {
        let mut noughts = 0;
        while self.take(1)? == 0 {
            noughts += 1;
            if noughts > 31 {
                return None;
            }
        }
        Some((1 << noughts | self.take(noughts)?) - 1)
    }
}

/// A picture's size, from its first frame or its configuration: a guess when
/// neither says, which the decoder puts right.
pub(crate) fn sized(codec: Codec, start: &[u8]) -> (u32, u32) {
    let size = match codec {
        Codec::Mpeg2 => crate::source::header(start, 0xb3)
            .and_then(|h| h.first_chunk::<3>())
            .map(|[a, b, c]| {
                let wide = u32::from(*a) << 4 | u32::from(b >> 4);
                (wide, u32::from(b & 15) << 8 | u32::from(*c))
            }),
        Codec::H264 => {
            use rust_h264::nal;
            let sets = nal::parse_avcc_config(start)
                .map(|config| config.sps_nals)
                .ok();
            let units = sets
                .filter(|sets| !sets.is_empty())
                .unwrap_or(nal::parse_annex_b(start));
            units
                .iter()
                .find_map(|unit| nal::parse_sps_info(unit).ok())
                .map(|said| (said.width, said.height))
        }
        Codec::Hevc => hevc_size(start),
        _ => None,
    };
    size.filter(|(wide, high)| (1..=16_384).contains(wide) && (1..=16_384).contains(high))
        .unwrap_or((1920, 1080))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_from_its_33_bits() {
        // 90,000 ticks: a second.
        assert_eq!(ticks(&[0x21, 0x00, 0x05, 0xbf, 0x21], 0), Some(90_000));
        assert_eq!(since(0, 90_000), 1_000_000_000);
        // Past where the count begins again, and before the start.
        assert_eq!(since((1 << 33) - 90_000, 90_000), 2_000_000_000);
        assert_eq!(since(180_000, 90_000), -1_000_000_000);
    }
    #[test]
    fn a_disc_or_a_recording_is_known_by_its_start() {
        let mut air = vec![0; 188 * 6];
        air.iter_mut().step_by(188).for_each(|mark| *mark = 0x47);
        assert_eq!(
            form(&air),
            Some(Form::Transport {
                size: 188,
                before: 0
            })
        );
        let mut disc = vec![0; 192 * 6];
        disc.iter_mut()
            .skip(4)
            .step_by(192)
            .for_each(|mark| *mark = 0x47);
        assert_eq!(
            form(&disc),
            Some(Form::Transport {
                size: 192,
                before: 4
            })
        );
        assert_eq!(form(&[0, 0, 1, 0xba, 0x44]), Some(Form::Program));
        assert_eq!(form(b"GGGGGGGGGG"), None);
    }
}

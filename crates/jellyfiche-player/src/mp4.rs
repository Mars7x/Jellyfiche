//! MP4 and QuickTime: the film's index, read whole, since every packet's
//! place and time is in it. Nothing in it is trusted: counts are checked
//! against the bytes that hold them, and nothing panics on a bad file.
use crate::{
    Time,
    source::{Codec, Colour, PACKET, Picture, bad, size},
    subtitles::{self, Subtitles, Written},
};
use std::{fs::File, io, os::unix::fs::FileExt};

/// The largest index read. A three-hour film's is about ten megabytes.
const INDEX: u64 = 256 << 20;

pub(crate) struct Movie {
    pub picture: Picture,
    pub length: Time,
    pub track: Track,
    /// Its sound, where the sound library can't read the container.
    pub sounds: Vec<crate::own::Heard>,
}
pub(crate) struct Track {
    /// In decoding order.
    pub samples: Vec<Sample>,
    /// Which are keyframes, by when they show.
    keys: Vec<(Time, usize)>,
    /// Where the film ends: what shows from then on isn't part of it, though
    /// others may be made from it.
    pub until: Time,
}
/// The most samples of a track: days of film. A few bytes can say there are
/// thousands of millions.
pub(crate) const SAMPLES: usize = 8 << 20;
#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub offset: u64,
    pub size: u32,
    pub at: Time,
    pub key: bool,
}
impl Track {
    pub fn new(samples: Vec<Sample>) -> io::Result<Self> {
        let keyed = samples.iter().enumerate().filter(|(_, sample)| sample.key);
        let mut keys: Vec<_> = keyed.map(|(i, sample)| (sample.at, i)).collect();
        keys.sort_unstable();
        match keys.is_empty() {
            true => Err(bad("No keyframe")),
            false => Ok(Track {
                samples,
                keys,
                until: Time::MAX,
            }),
        }
    }
    /// Without what's past the end of a file that was cut short, and how long
    /// it is then.
    pub fn there(mut self, end: u64, length: Time, frame: Time) -> io::Result<(Self, Time)> {
        let past = |sample: &Sample| sample.offset.saturating_add(sample.size.into()) > end;
        let Some(first) = self.samples.iter().position(past) else {
            return Ok((self, length));
        };
        self.samples.truncate(first);
        let last = self.samples.iter().map(|sample| sample.at).max();
        let length = last.map_or(0, |last| length.min(last + frame));
        let until = self.until;
        let track = Track::new(self.samples)?;
        Ok((Track { until, ..track }, length))
    }
    pub fn key_before(&self, to: Time) -> usize {
        let after = self.keys.partition_point(|(at, _)| *at <= to);
        self.keys
            .get(after.saturating_sub(1))
            .map_or(0, |key| key.1)
    }
}

/// Bytes read from the front.
#[derive(Clone, Copy)]
pub(crate) struct Bytes<'a>(pub(crate) &'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or_else(|| bad("Cut short"))?;
        self.0 = rest;
        Ok(head)
    }
    fn number<const N: usize>(&mut self) -> io::Result<u64> {
        let bytes = self.take(N)?;
        Ok(bytes.iter().fold(0, |sum, b| sum << 8 | u64::from(*b)))
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.number::<1>()? as u8)
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(self.number::<2>()? as u16)
    }
    pub(crate) fn u32(&mut self) -> io::Result<u32> {
        Ok(self.number::<4>()? as u32)
    }
    fn u64(&mut self) -> io::Result<u64> {
        self.number::<8>()
    }
    /// A table's rows of `N` bytes, its count before them.
    pub(crate) fn rows<const N: usize>(&mut self) -> io::Result<impl Iterator<Item = &'a [u8; N]>> {
        let count = self.u32()? as usize;
        let bytes = self.take(count.checked_mul(N).ok_or_else(|| bad("Too many"))?)?;
        Ok(bytes.as_chunks::<N>().0.iter())
    }
    pub(crate) fn boxes(self) -> Boxes<'a> {
        Boxes(self)
    }
    pub(crate) fn find(self, kind: &[u8; 4]) -> Option<Bytes<'a>> {
        self.boxes().find(|(k, _)| k == kind).map(|(_, b)| b)
    }
    pub(crate) fn path(self, kinds: &[&[u8; 4]]) -> Option<Bytes<'a>> {
        kinds.iter().try_fold(self, |at, kind| at.find(kind))
    }
}
pub(crate) struct Boxes<'a>(Bytes<'a>);
impl<'a> Iterator for Boxes<'a> {
    type Item = ([u8; 4], Bytes<'a>);
    fn next(&mut self) -> Option<Self::Item> {
        let whole = self.0.0.len();
        let size = self.0.u32().ok()?;
        let kind = self.0.take(4).ok()?.try_into().ok()?;
        let size = match size {
            0 => whole,
            1 => self.0.u64().ok()?.try_into().ok()?,
            size => size as usize,
        };
        let inside = size.checked_sub(whole - self.0.0.len())?;
        // One that runs past its parent is taken as far as it goes.
        let inside = inside.min(self.0.0.len());
        Some((kind, Bytes(self.0.take(inside).ok()?)))
    }
}
pub(crate) fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |sum, b| sum << 8 | u64::from(*b))
}

/// An outermost box's kind and size, and how much of that is its header.
fn outermost(file: &File, at: u64, end: u64) -> io::Result<([u8; 4], u64, u64)> {
    let mut head = [0; 16];
    let read = head.len().min((end - at) as usize);
    file.read_exact_at(&mut head[..read], at)?;
    let (size, before) = match number(&head[..4]) {
        0 => (end - at, 8),
        1 => (number(&head[8..]), 16),
        size => (size, 8),
    };
    if size < before || at.checked_add(size).is_none() {
        return Err(bad("A box of no size"));
    }
    Ok(([head[4], head[5], head[6], head[7]], size, before))
}

/// Finds the index among the file's outermost boxes: often it's at the end.
pub(crate) fn index(file: &File) -> io::Result<Vec<u8>> {
    let end = file.metadata()?.len();
    let mut at = 0;
    while at + 8 <= end {
        let (kind, size, before) = outermost(file, at, end)?;
        if &kind == b"moov" {
            if size > INDEX || at.checked_add(size).is_none_or(|to| to > end) {
                return Err(bad("An index that can’t be"));
            }
            let mut bytes = vec![0; (size - before) as usize];
            file.read_exact_at(&mut bytes, at + before)?;
            return Ok(bytes);
        }
        at = at.checked_add(size).ok_or_else(|| bad("Too large"))?;
    }
    Err(bad("No index"))
}

pub(crate) fn read(file: &File) -> io::Result<Movie> {
    let index = index(file)?;
    let moov = Bytes(&index);
    // In pieces, as a stream is saved: each has an index of its own.
    let pieces = moov.find(b"mvex");
    let mut header = moov.find(b"mvhd").ok_or_else(|| bad("No header"))?;
    let film_clock = clock(&mut header)?.0;
    for (kind, trak) in moov.boxes() {
        if &kind != b"trak" {
            continue;
        }
        let handler = trak.path(&[b"mdia", b"hdlr"]);
        if handler.is_none_or(|h| h.0.get(8..12) != Some(b"vide")) {
            continue;
        }
        let film = match pieces {
            Some(defaults) => pieced(file, trak, defaults, film_clock),
            None => film(trak, film_clock, file.metadata()?.len()),
        };
        match film {
            Err(error) if error.kind() == io::ErrorKind::Unsupported => continue,
            film => return film,
        }
    }
    Err(io::ErrorKind::Unsupported.into())
}

/// Each track's number, and what of it comes before the film's start: a sound
/// begins with a moment of nothing its codec needs, or was cut at a packet.
pub(crate) fn starts(file: &File) -> io::Result<Vec<(u32, Time)>> {
    let index = index(file)?;
    let moov = Bytes(&index);
    let mut header = moov.find(b"mvhd").ok_or_else(|| bad("No header"))?;
    let film_clock = clock(&mut header)?.0;
    let start = |trak: Bytes| {
        let ticks = clock(&mut trak.path(&[b"mdia", b"mdhd"])?).ok()?.0;
        let start = i128::from(begins(trak, film_clock, ticks));
        let start = start * 1_000_000_000 / i128::from(ticks);
        Some((numbered(trak).ok()?, Time::try_from(start).ok()?))
    };
    let traks = moov.boxes().filter(|(kind, _)| kind == b"trak");
    Ok(traks.filter_map(|(_, trak)| start(trak)).collect())
}

/// A film's own subtitles, each track in turn.
pub(crate) fn subtitles(file: &File, said: &Subtitles) -> io::Result<()> {
    let index = index(file)?;
    let moov = Bytes(&index);
    let mut header = moov.find(b"mvhd").ok_or_else(|| bad("No header"))?;
    let film_clock = clock(&mut header)?.0;
    let size = file.metadata()?.len();
    let chapters = chapters(moov);
    for (kind, trak) in moov.boxes() {
        if numbered(trak).is_ok_and(|number| chapters.contains(&number)) {
            continue;
        }
        let handler = trak.path(&[b"mdia", b"hdlr"]);
        let handler = handler.and_then(|handler| handler.0.get(8..12));
        if &kind != b"trak" || !matches!(handler, Some(b"sbtl" | b"text" | b"subt")) {
            continue;
        }
        let path: [&[u8; 4]; 4] = [b"mdia", b"minf", b"stbl", b"stsd"];
        let format = trak.path(&path).and_then(|stsd| stsd.0.get(12..16));
        if !matches!(format, Some(b"tx3g" | b"text")) {
            continue;
        }
        let Ok((track, length)) = indexed(trak, film_clock, size, &mut 0) else {
            continue;
        };
        let to = said.add(&language(trak));
        for (i, sample) in track.samples.iter().enumerate() {
            // The words follow their length; styling may follow them.
            let mut bytes = vec![0; (sample.size as usize).min(4096)];
            if bytes.len() < 3 || file.read_exact_at(&mut bytes, sample.offset).is_err() {
                continue;
            }
            let words = usize::from(u16::from_be_bytes([bytes[0], bytes[1]]));
            let words = &bytes[2..(2 + words).min(bytes.len())];
            let until = track.samples.get(i + 1).map_or(length, |next| next.at);
            let words = subtitles::words(Written::Plain, words);
            said.line(to, sample.at, Some(until - sample.at), words);
        }
    }
    Ok(())
}
/// A track's language, three letters in fifteen bits; nothing for none.
fn language(trak: Bytes) -> String {
    let header = trak
        .path(&[b"mdia", b"mdhd"])
        .map_or(&[][..], |mdhd| mdhd.0);
    let at = if header.first() == Some(&1) { 32 } else { 20 };
    let packed = header.get(at..at + 2).map_or(0, number) as u16;
    let letters = [10, 5, 0].map(|shift| char::from((packed >> shift & 31) as u8 + 0x60));
    match letters {
        ['u', 'n', 'd'] => String::new(),
        letters if letters.iter().all(char::is_ascii_lowercase) => letters.iter().collect(),
        _ => String::new(),
    }
}

/// The clock's ticks a second and the length in them, from `mvhd` or `mdhd`.
pub(crate) fn clock(header: &mut Bytes) -> io::Result<(u64, u64)> {
    let long = header.u32()? >> 24 == 1;
    header.take(if long { 16 } else { 8 })?;
    let clock = header.u32()?;
    let length = if long {
        header.u64()?
    } else {
        header.u32()?.into()
    };
    match clock {
        0 => Err(bad("A clock that doesn’t tick")),
        clock => Ok((clock.into(), length)),
    }
}

fn film(trak: Bytes, film_clock: u64, file_size: u64) -> io::Result<Movie> {
    let path: [&[u8; 4]; 4] = [b"mdia", b"minf", b"stbl", b"stsd"];
    let mut described_by = trak.path(&path).ok_or_else(|| bad("A table is missing"))?;
    described_by.u32()?;
    let mut picture = described(described_by)?;
    picture.turn = turned(trak);
    let (track, length) = indexed(trak, film_clock, file_size, &mut picture.frame)?;
    Ok(Movie {
        length,
        picture,
        track,
        sounds: Vec::new(),
    })
}

/// A film whose index is in pieces, one before each stretch of it.
fn pieced(file: &File, trak: Bytes, defaults: Bytes, film_clock: u64) -> io::Result<Movie> {
    let missing = || bad("A table is missing");
    let path: [&[u8; 4]; 4] = [b"mdia", b"minf", b"stbl", b"stsd"];
    let mut described_by = trak.path(&path).ok_or_else(missing)?;
    described_by.u32()?;
    let mut picture = described(described_by)?;
    picture.turn = turned(trak);
    let (samples, length) = gathered(file, trak, defaults, film_clock)?;
    picture.frame = (length / samples.len().max(1) as Time).max(1);
    Ok(Movie {
        picture,
        length,
        track: Track::new(samples)?,
        sounds: Vec::new(),
    })
}
/// How long a track of sound goes on, in a file whose index is in pieces.
pub(crate) fn lasts(file: &File, wanted: u32) -> io::Result<Time> {
    let index = index(file)?;
    let moov = Bytes(&index);
    let missing = || bad("A table is missing");
    let defaults = moov.find(b"mvex").ok_or_else(missing)?;
    let mut header = moov.find(b"mvhd").ok_or_else(missing)?;
    let film_clock = clock(&mut header)?.0;
    let mut traks = moov.boxes().filter(|(kind, _)| kind == b"trak");
    let trak = traks.find(|(_, trak)| numbered(*trak).is_ok_and(|number| number == wanted));
    let (_, trak) = trak.ok_or_else(missing)?;
    Ok(gathered(file, trak, defaults, film_clock)?.1)
}
/// The numbers of the tracks that hold the names of a film's chapters. They're
/// text as subtitles are, but not something said.
pub(crate) fn chapters(moov: Bytes) -> Vec<u32> {
    let traks = moov.boxes().filter(|(kind, _)| kind == b"trak");
    traks
        .filter_map(|(_, trak)| trak.path(&[b"tref", b"chap"]))
        .flat_map(|numbers| numbers.0.as_chunks().0)
        .map(|number| u32::from_be_bytes(*number))
        .collect()
}
pub(crate) fn numbered(trak: Bytes) -> io::Result<u32> {
    let mut about = trak.find(b"tkhd").ok_or_else(|| bad("No header"))?;
    let long = about.u32()? >> 24 == 1;
    about.take(if long { 16 } else { 8 })?;
    about.u32()
}
/// Every piece's samples of a track, and its length.
fn gathered(
    file: &File,
    trak: Bytes,
    defaults: Bytes,
    film_clock: u64,
) -> io::Result<(Vec<Sample>, Time)> {
    let missing = || bad("A table is missing");
    let number = numbered(trak)?;
    let mut mdhd = trak.path(&[b"mdia", b"mdhd"]).ok_or_else(missing)?;
    let ticks = clock(&mut mdhd)?.0;
    let start = begins(trak, film_clock, ticks);
    // Unsaid, a frame lasts, weighs and is as its track says.
    let mut usual = [0; 3];
    for (_, mut trex) in defaults.boxes().filter(|(kind, _)| kind == b"trex") {
        trex.u32()?;
        if trex.u32()? == number {
            trex.u32()?;
            usual = [trex.u32()?, trex.u32()?, trex.u32()?];
        }
    }
    let end = file.metadata()?.len();
    let (mut at, mut samples, mut when) = (0, Vec::new(), 0i64);
    while at + 8 <= end {
        let (kind, size, before) = outermost(file, at, end)?;
        if &kind == b"moof" && size <= INDEX {
            // Cut short in the middle of one, what's before it is there.
            if at + size > end {
                break;
            }
            let mut moof = vec![0; (size - before) as usize];
            file.read_exact_at(&mut moof, at + before)?;
            let moof = Bytes(&moof);
            for (_, traf) in moof.boxes().filter(|(kind, _)| kind == b"traf") {
                piece(traf, number, at, usual, &mut when, &mut samples)?;
            }
        }
        at += size;
    }
    let time = |t: i64| (i128::from(t) * 1_000_000_000 / i128::from(ticks)) as Time;
    for sample in &mut samples {
        sample.at = time(sample.at - start);
    }
    Ok((samples, time(when - start)))
}
/// One piece's frames of one track. `moof` is where the piece begins.
fn piece(
    traf: Bytes,
    number: u32,
    moof: u64,
    usual: [u32; 3],
    when: &mut i64,
    samples: &mut Vec<Sample>,
) -> io::Result<()> {
    let missing = || bad("A table is missing");
    let mut head = traf.find(b"tfhd").ok_or_else(missing)?;
    let marks = head.u32()?;
    if head.u32()? != number {
        return Ok(());
    }
    let base = if marks & 1 != 0 { head.u64()? } else { moof };
    if marks & 2 != 0 {
        head.u32()?;
    }
    let mut usual = usual;
    for (which, usual) in usual.iter_mut().enumerate() {
        if marks & 8 << which != 0 {
            *usual = head.u32()?;
        }
    }
    if let Some(mut from) = traf.find(b"tfdt") {
        *when = match from.u32()? >> 24 {
            1 => from.u64()? as i64,
            _ => from.u32()?.into(),
        };
    }
    let mut offset = base;
    for (_, mut run) in traf.boxes().filter(|(kind, _)| kind == b"trun") {
        let marks = run.u32()?;
        let count = run.u32()?;
        if samples.len() + count as usize > SAMPLES {
            return Err(bad("Too many frames"));
        }
        if marks & 1 != 0 {
            offset = base.saturating_add_signed((run.u32()? as i32).into());
        }
        let mut first = if marks & 4 != 0 {
            Some(run.u32()?)
        } else {
            None
        };
        for _ in 0..count {
            let mut said = |mark: u32, usual: u32| match marks & mark {
                0 => Ok(usual),
                _ => run.u32(),
            };
            let (lasts, size) = (said(0x100, usual[0])?, said(0x200, usual[1])?);
            let about = said(0x400, first.take().unwrap_or(usual[2]))?;
            let late = said(0x800, 0)? as i32;
            if size as usize > PACKET {
                return Err(bad("A frame too large"));
            }
            samples.push(Sample {
                offset,
                size,
                at: *when + i64::from(late),
                // Marked as one that needs others.
                key: about & 0x1_0000 == 0,
            });
            *when += i64::from(lasts);
            offset += u64::from(size);
        }
    }
    Ok(())
}

/// Where a track's samples are and when, its length, and one's time.
pub(crate) fn indexed(
    trak: Bytes,
    film_clock: u64,
    file_size: u64,
    each_lasts: &mut Time,
) -> io::Result<(Track, Time)> {
    let missing = || bad("A table is missing");
    let mdia = trak.find(b"mdia").ok_or_else(missing)?;
    let (ticks, length) = clock(&mut mdia.find(b"mdhd").ok_or_else(missing)?)?;
    let time = |t: i64| (i128::from(t) * 1_000_000_000 / i128::from(ticks)) as Time;
    let stbl = mdia.path(&[b"minf", b"stbl"]).ok_or_else(missing)?;
    let table = |kind| -> io::Result<Bytes> {
        let mut table = stbl.find(kind).ok_or_else(missing)?;
        table.u32()?;
        Ok(table)
    };
    // How long each is, how large, where, and which stand alone.
    let mut sizes = table(b"stsz")?;
    let (each, count) = (sizes.u32()?, sizes.u32()? as usize);
    if each == 0 && sizes.0.len() / 4 < count {
        return Err(bad("Fewer sizes than frames"));
    }
    if count as u64 > file_size || count > SAMPLES {
        return Err(bad("More frames than bytes"));
    }
    let mut samples: Vec<Sample> = Vec::with_capacity(count);
    for i in 0..count {
        let size = match each {
            0 => number(&sizes.0[4 * i..4 * i + 4]) as u32,
            each => each,
        };
        if size as usize > PACKET {
            return Err(bad("A frame too large"));
        }
        samples.push(Sample {
            offset: 0,
            size,
            at: 0,
            key: false,
        });
    }

    let mut when: i64 = 0;
    let mut left = samples.iter_mut();
    for row in table(b"stts")?.rows::<8>()? {
        let (count, delta) = (number(&row[..4]) as usize, number(&row[4..]) as i64);
        for sample in left.by_ref().take(count) {
            sample.at = when;
            when = when.saturating_add(delta);
        }
    }
    if let Ok(mut later) = table(b"ctts") {
        let mut left = samples.iter_mut();
        for row in later.rows::<8>()? {
            // Signed, whatever the version says: writers mix them up.
            let (count, by) = (number(&row[..4]) as usize, number(&row[4..]) as u32 as i32);
            for sample in left.by_ref().take(count) {
                sample.at = sample.at.saturating_add(by.into());
            }
        }
    }

    let chunks: Vec<u64> = match table(b"stco") {
        Ok(mut table) => table.rows::<4>()?.map(|row| number(row)).collect(),
        Err(_) => table(b"co64")?
            .rows::<8>()?
            .map(|row| number(row))
            .collect(),
    };
    let runs: Vec<(usize, usize)> = table(b"stsc")?
        .rows::<12>()?
        .map(|row| (number(&row[..4]) as usize, number(&row[4..8]) as usize))
        .collect();
    let mut left = samples.iter_mut().peekable();
    for (i, (first, each)) in runs.iter().enumerate() {
        if *first == 0 || *each == 0 || (i > 0 && *first <= runs[i - 1].0) {
            return Err(bad("Invalid sample-to-chunk table"));
        }
        let end = runs
            .get(i + 1)
            .map_or(chunks.len(), |next| next.0.saturating_sub(1));
        let held = chunks.get(first.saturating_sub(1)..end).unwrap_or_default();
        for chunk in held {
            if left.peek().is_none() {
                break;
            }
            let mut offset = *chunk;
            for sample in left.by_ref().take(*each) {
                sample.offset = offset;
                offset = offset.saturating_add(sample.size.into());
            }
        }
    }

    match table(b"stss") {
        Ok(mut table) => {
            for row in table.rows::<4>()? {
                if let Some(sample) = samples.get_mut((number(row) as usize).wrapping_sub(1)) {
                    sample.key = true;
                }
            }
        }
        Err(_) => samples.iter_mut().for_each(|sample| sample.key = true),
    }

    // The edit says which moment of the track the film starts at: frames
    // shown out of order are all late by the same bit.
    let start = begins(trak, film_clock, ticks);
    for sample in &mut samples {
        sample.at = time(sample.at.saturating_sub(start));
    }
    let last = samples.iter().map(|sample| sample.at).max().unwrap_or(0);
    *each_lasts = (time(when) / count.max(1) as i64).max(1);
    let length = time(length as i64).min(last + *each_lasts).max(last);
    // It may also say where to stop, which cuts the end off as well.
    let Some(shown) = lasts_for(trak, film_clock).filter(|shown| *shown < length) else {
        return Ok((Track::new(samples)?, length));
    };
    let kept = samples.iter().rposition(|sample| sample.at < shown);
    samples.truncate(kept.map_or(samples.len(), |last| last + 1));
    let mut track = Track::new(samples)?;
    track.until = shown;
    Ok((track, shown))
}
/// How long a track shows from where the film starts, if it's in one piece
/// that says so.
fn lasts_for(trak: Bytes, film_clock: u64) -> Option<Time> {
    let mut list = trak.path(&[b"edts", b"elst"])?;
    let long = list.u32().ok()? >> 24 == 1;
    let (mut before, mut shown) = (0u64, None);
    for _ in 0..list.u32().ok()?.min(16) {
        let (length, from) = match long {
            true => (list.u64().ok()?, list.u64().ok()? as i64),
            false => (list.u32().ok()?.into(), i64::from(list.u32().ok()? as i32)),
        };
        list.u32().ok()?;
        match from {
            -1 if shown.is_none() => before = before.saturating_add(length),
            -1 => {}
            _ if shown.is_some() || length == 0 => return None,
            _ => shown = Some(length),
        }
    }
    let ticks = u128::from(before.saturating_add(shown?));
    // Rounded to the film's clock, which may be coarse: not a frame less.
    Time::try_from((ticks + 1) * 1_000_000_000 / u128::from(film_clock)).ok()
}

/// The moment of the track, in its own ticks, that shows first.
pub(crate) fn begins(trak: Bytes, film_clock: u64, ticks: u64) -> i64 {
    let read = || -> Option<i64> {
        let mut list = trak.path(&[b"edts", b"elst"])?;
        let long = list.u32().ok()? >> 24 == 1;
        let mut start = 0;
        for _ in 0..list.u32().ok()?.min(16) {
            let (length, from) = match long {
                true => (list.u64().ok()?, list.u64().ok()? as i64),
                false => (list.u32().ok()?.into(), i64::from(list.u32().ok()? as i32)),
            };
            list.u32().ok()?;
            match from {
                // Nothing for a while, then the track.
                -1 => {
                    start -=
                        (u128::from(length) * u128::from(ticks) / u128::from(film_clock)) as i64
                }
                from => return Some(from.saturating_add(start)),
            }
        }
        None
    };
    read().unwrap_or(0)
}

pub(crate) fn turned(trak: Bytes) -> u8 {
    let read = || -> Option<[i32; 4]> {
        let mut header = trak.find(b"tkhd")?;
        let long = header.u32().ok()? >> 24 == 1;
        header.take(if long { 32 } else { 20 } + 16).ok()?;
        let mut m = [0; 5];
        for value in &mut m {
            *value = (header.u32().ok()? as i32).signum();
        }
        Some([m[0], m[1], m[3], m[4]])
    };
    match read() {
        Some([0, 1, -1, 0]) => 1,
        Some([-1, 0, 0, -1]) => 2,
        Some([0, -1, 1, 0]) => 3,
        _ => 0,
    }
}

fn described(mut stsd: Bytes) -> io::Result<Picture> {
    stsd.u32()?;
    let (kind, mut entry) = stsd.boxes().next().ok_or_else(|| bad("No format"))?;
    let (codec, config) = match &kind {
        b"avc1" | b"avc3" => (Codec::H264, b"avcC"),
        b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => (Codec::Hevc, b"hvcC"),
        b"vp09" => (Codec::Vp9, b"vpcC"),
        b"av01" => (Codec::Av1, b"av1C"),
        b"vp08" => (Codec::Vp8, b"vpcC"),
        b"mp4v" => (Codec::Mpeg4, b"esds"),
        b"apch" | b"apcn" | b"apcs" | b"apco" | b"ap4h" | b"ap4x" => (Codec::ProRes, b"none"),
        b"jpeg" | b"mjpa" => (Codec::Jpeg, b"none"),
        b"m2v1" | b"mp2v" | b"hdv1" | b"hdv2" | b"hdv3" => (Codec::Mpeg2, b"none"),
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    entry.take(24)?;
    let (width, height) = (entry.u16()?, entry.u16()?);
    entry.take(50)?;
    let config = match entry.find(config) {
        Some(config) => config.0.to_vec(),
        // The rest say all they need in their packets.
        None if !matches!(codec, Codec::H264 | Codec::Hevc | Codec::Av1) => Vec::new(),
        None => return Err(bad("No configuration")),
    };
    let mut colour = Colour::default();
    if let Some(mut said) = entry.find(b"colr")
        && matches!(said.take(4)?, b"nclx" | b"nclc")
    {
        (colour.primaries, colour.transfer) = (said.u16()? as u8, said.u16()? as u8);
        colour.matrix = said.u16()? as u8;
        colour.full = said.u8().is_ok_and(|flags| flags & 0x80 != 0);
    }
    Ok(Picture {
        codec,
        width: size(width.into())?,
        height: size(height.into())?,
        config,
        colour,
        turn: 0,
        frame: 1,
        unordered: false,
    })
}

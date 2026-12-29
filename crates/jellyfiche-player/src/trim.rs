//! Saves part of an MP4, or one turned, without decoding it: its packets are
//! copied as they are, so nothing is lost and it takes as long as a copy.
//!
//! A video can only be decoded from a keyframe, and the start asked for is
//! often between two. The packets from the keyframe on are kept, and the
//! file's own edit list says which frame it starts at, as every player and
//! editor reads it. What's cut off otherwise isn't in the new file.
use crate::{
    Time,
    mp4::{self, Bytes, Sample, number},
    source::bad,
};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    os::unix::fs::FileExt,
};

/// What to save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    /// The first frame's time, or near it: it's that of the nearest frame.
    pub from: Time,
    /// The end of the last one, or near it.
    pub until: Time,
    /// Quarter turns clockwise.
    pub turn: u8,
}

/// Decoders build on a little of the sound before: this much more is kept.
const BEFORE: Time = 80_000_000;
/// Copied at once.
const PIECE: usize = 1 << 20;

/// One sample's time in its track's own ticks.
#[derive(Clone, Copy, Default)]
struct When {
    /// In the order they're decoded in.
    at: i64,
    lasts: u32,
    /// How much later than that it shows.
    late: i32,
}
impl When {
    fn shows(self) -> i64 {
        self.at + i64::from(self.late)
    }
}

/// What's kept of a track.
struct Kept<'a> {
    trak: Bytes<'a>,
    samples: Vec<Sample>,
    when: Vec<When>,
    video: bool,
    /// Ticks from the start of what's kept to what shows first.
    begins: i64,
    /// Before it shows, and how long it does, in the film's own ticks.
    empty: u64,
    length: u64,
    /// Its media's length, in its own.
    media: u64,
    /// Where each run of its samples is in the new file, and how many.
    chunks: Vec<(u64, u32)>,
}

/// Whether [`save`] can do this file.
pub fn can(file: &File) -> bool {
    let read = || {
        let index = mp4::index(file)?;
        let moov = Bytes(&index);
        keep(
            file,
            moov,
            &Edit {
                from: 0,
                until: Time::MAX / 4,
                turn: 0,
            },
        )
        .map(|_| ())
    };
    read().is_ok()
}

/// Writes the part of `file` that `edit` says to `to`. `going` hears how far
/// it is, from 0 to 1, and stops it by saying no.
pub fn save(
    file: &File,
    to: &File,
    edit: &Edit,
    mut going: impl FnMut(f32) -> bool,
) -> io::Result<()> {
    let index = mp4::index(file)?;
    let moov = Bytes(&index);
    let mut kept = keep(file, moov, edit)?;
    let kind = first_box(file)?;

    // Every packet in the order it's in the file, so it's read straight
    // through; those of a track that follow each other are one chunk.
    let mut order: Vec<(usize, usize)> = kept
        .iter()
        .enumerate()
        .flat_map(|(track, kept)| (0..kept.samples.len()).map(move |i| (track, i)))
        .collect();
    order.sort_unstable_by_key(|(track, i)| (kept[*track].samples[*i].offset, *track, *i));
    // A track's own samples stay in their order.
    let in_order = kept
        .iter()
        .all(|kept| kept.samples.is_sorted_by_key(|sample| sample.offset));
    if !in_order {
        order.sort_unstable();
    }
    let mut last = None;
    let mut size = 0;
    for (track, i) in &order {
        let kept = &mut kept[*track];
        match kept.chunks.last_mut() {
            Some((_, count)) if last == Some(*track) => *count += 1,
            _ => kept.chunks.push((size, 1)),
        }
        last = Some(*track);
        size += u64::from(kept.samples[*i].size);
    }

    // Its size doesn't depend on what the places in it are.
    let head = kind.len() as u64 + 16;
    let length = film(moov, &kept, edit.turn, 0)?.len() as u64;
    let film = film(moov, &kept, edit.turn, head + length)?;
    let mut out = BufWriter::with_capacity(PIECE, to);
    out.write_all(&kind)?;
    out.write_all(&film)?;
    out.write_all(&1u32.to_be_bytes())?;
    out.write_all(b"mdat")?;
    out.write_all(&(size + 16).to_be_bytes())?;

    let mut places = order
        .iter()
        .map(|(track, i)| &kept[*track].samples[*i])
        .map(|sample| (sample.offset, u64::from(sample.size)))
        .peekable();
    let mut buffer = vec![0; PIECE];
    let mut done = 0;
    while let Some((mut from, mut run)) = places.next() {
        while let Some((_, more)) = places.next_if(|(offset, _)| *offset == from + run) {
            run += more;
        }
        while run > 0 {
            let piece = &mut buffer[..run.min(PIECE as u64) as usize];
            file.read_exact_at(piece, from)?;
            out.write_all(piece)?;
            let copied = piece.len() as u64;
            (from, run, done) = (from + copied, run - copied, done + copied);
            if !going(done as f32 / size.max(1) as f32) {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
    }
    out.flush()
}

/// The file's first box, which says what kind of file it is.
fn first_box(file: &File) -> io::Result<Vec<u8>> {
    let mut head = [0; 8];
    file.read_exact_at(&mut head, 0)?;
    let size = number(&head[..4]) as usize;
    if &head[4..] != b"ftyp" || !(16..4096).contains(&size) {
        // An old QuickTime film has none.
        return Ok(boxed(b"ftyp", &[b"qt  \0\0\0\0qt  "]));
    }
    let mut bytes = vec![0; size];
    file.read_exact_at(&mut bytes, 0)?;
    Ok(bytes)
}

fn keep<'a>(file: &File, moov: Bytes<'a>, edit: &Edit) -> io::Result<Vec<Kept<'a>>> {
    let mut header = moov.find(b"mvhd").ok_or_else(|| bad("No header"))?;
    let film_clock = mp4::clock(&mut header)?.0;
    let size = file.metadata()?.len();
    if moov.find(b"mvex").is_some() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    // All of it is cut where a frame of the picture begins: each track by its
    // own nearest would put them out of step.
    let mut edit = *edit;
    let of_picture = |trak: &Bytes| {
        let handler = trak.path(&[b"mdia", b"hdlr"]);
        handler.is_some_and(|handler| handler.0.get(8..12) == Some(b"vide"))
    };
    let mut traks = moov.boxes().filter(|(kind, _)| kind == b"trak");
    if let Some((_, trak)) = traks.find(|(_, trak)| of_picture(trak)) {
        (edit.from, edit.until) = at_frames(trak, film_clock, size, &edit)?;
    }
    let mut kept = Vec::new();
    let mut samples_left = mp4::SAMPLES;
    let mut bytes_left = size;
    let chapters = mp4::chapters(moov);
    for (index, (kind, trak)) in moov.boxes().filter(|(kind, _)| kind == b"trak").enumerate() {
        if index >= 32 {
            return Err(bad("Too many tracks"));
        }
        debug_assert_eq!(&kind, b"trak");
        // Nor would where its chapters begin.
        if mp4::numbered(trak).is_ok_and(|number| chapters.contains(&number)) {
            continue;
        }
        let handler = trak.path(&[b"mdia", b"hdlr"]);
        let (video, before) = match handler.and_then(|handler| handler.0.get(8..12)) {
            Some(b"vide") => (true, 0),
            Some(b"soun") => (false, BEFORE),
            Some(b"sbtl" | b"text" | b"subt") => (false, 0),
            // Time codes and the like, which would no longer be true.
            _ => continue,
        };
        if let Some(track) = keep_track(trak, film_clock, size, &edit, (video, before))? {
            samples_left = samples_left
                .checked_sub(track.samples.len())
                .ok_or_else(|| bad("Too many samples"))?;
            for sample in &track.samples {
                bytes_left = bytes_left
                    .checked_sub(u64::from(sample.size))
                    .ok_or_else(|| bad("Samples larger than the file"))?;
            }
            kept.push(track);
        }
    }
    match kept.iter().any(|kept| kept.video) {
        true => Ok(kept),
        false => Err(io::ErrorKind::Unsupported.into()),
    }
}

/// The times nearest to an edit's at which a frame begins, or the last ends.
/// Before the first frame, there's none to begin at, and it stays as it is.
fn at_frames(trak: Bytes, film_clock: u64, size: u64, edit: &Edit) -> io::Result<(Time, Time)> {
    let mut frame = 0;
    let (track, length) = mp4::indexed(trak, film_clock, size, &mut frame)?;
    let shows = || track.samples.iter().map(|sample| sample.at);
    let first = shows().min().unwrap_or(0);
    let shown = shows().filter(|at| *at < track.until);
    let mut times: Vec<Time> = shown.chain([length]).collect();
    times.sort_unstable();
    let nearest = |to: Time| {
        let after = times.partition_point(|at| *at < to);
        let near = times[after.saturating_sub(1)..].iter().take(2);
        near.min_by_key(|at| (**at - to).abs())
            .copied()
            .unwrap_or(to)
    };
    let from = match edit.from < first {
        true => edit.from,
        false => nearest(edit.from),
    };
    // Asked for all of it, sound that goes on after the picture is kept too.
    let until = match edit.until >= length {
        true => edit.until,
        false => nearest(edit.until),
    };
    Ok((from, until))
}

fn keep_track<'a>(
    trak: Bytes<'a>,
    film_clock: u64,
    size: u64,
    edit: &Edit,
    (video, before): (bool, Time),
) -> io::Result<Option<Kept<'a>>> {
    let missing = || bad("A table is missing");
    let mdia = trak.find(b"mdia").ok_or_else(missing)?;
    let ticks = mp4::clock(&mut mdia.find(b"mdhd").ok_or_else(missing)?)?.0;
    let stbl = mdia.path(&[b"minf", b"stbl"]).ok_or_else(missing)?;
    let table = |kind| -> io::Result<Bytes> {
        let mut table = stbl.find(kind).ok_or_else(missing)?;
        table.u32()?;
        Ok(table)
    };
    // Several formats, or put together from pieces: neither can be kept by
    // one cut.
    if table(b"stsd")?.u32()? != 1 || pieces(trak) > 1 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let (track, _) = mp4::indexed(trak, film_clock, size, &mut 0)?;
    let samples = &track.samples;
    let mut when = vec![When::default(); samples.len()];
    let mut at = 0i64;
    let mut left = when.iter_mut();
    for row in table(b"stts")?.rows::<8>()? {
        let (count, lasts) = (number(&row[..4]) as usize, number(&row[4..]) as u32);
        for one in left.by_ref().take(count) {
            (one.at, one.lasts) = (at, lasts);
            at = at.saturating_add(lasts.into());
        }
    }
    if let Ok(mut later) = table(b"ctts") {
        let mut left = when.iter_mut();
        for row in later.rows::<8>()? {
            let (count, by) = (number(&row[..4]) as usize, number(&row[4..]) as u32 as i32);
            for one in left.by_ref().take(count) {
                one.late = by;
            }
        }
    }

    let start = mp4::begins(trak, film_clock, ticks);
    let tick = |time: Time| {
        let ticks = i128::from(time) * i128::from(ticks);
        ((ticks + 500_000_000).div_euclid(1_000_000_000)) as i64
    };
    // What the film itself cut off stays off.
    let until = edit.until.min(track.until);
    let (from, until) = (tick(edit.from) + start, tick(until).saturating_add(start));
    let first = match video {
        true => (0..samples.len()).rfind(|i| samples[*i].key && when[*i].shows() <= from),
        false => {
            let early = from - tick(before);
            Some(when.partition_point(|one| one.at + i64::from(one.lasts) <= early))
        }
    };
    let first = first
        .or(samples.iter().position(|sample| sample.key))
        .unwrap_or(0);
    let last = (first..samples.len()).rfind(|i| when[*i].shows() < until);
    let Some(last) = last else {
        return Ok(None);
    };
    let (samples, when) = (samples[first..=last].to_vec(), when[first..=last].to_vec());

    let shows = when.iter().map(|one| one.shows()).min().unwrap_or(0);
    let ends = when
        .iter()
        .map(|one| one.shows() + i64::from(one.lasts))
        .max();
    let begins = from.max(shows);
    let ends = ends.unwrap_or(0).min(until);
    if ends <= begins {
        return Ok(None);
    }
    let base = when[0].at;
    let in_film = |ticks_: i64| {
        let ticks = u128::from(ticks);
        ((ticks_ as u128 * u128::from(film_clock) + ticks / 2) / ticks) as u64
    };
    Ok(Some(Kept {
        trak,
        video,
        begins: begins - base,
        empty: in_film(begins - from),
        length: in_film(ends - begins),
        media: when.iter().map(|one| u64::from(one.lasts)).sum(),
        chunks: Vec::new(),
        samples,
        when,
    }))
}
/// How many pieces of its media a track shows, one after another.
fn pieces(trak: Bytes) -> usize {
    let read = || -> Option<usize> {
        let mut list = trak.path(&[b"edts", b"elst"])?;
        let long = list.u32().ok()? >> 24 == 1;
        let from = |row: &[u8]| match long {
            true => number(&row[8..16]) as i64,
            false => i64::from(number(&row[4..8]) as u32 as i32),
        };
        let shown = |row: &[u8]| from(row) != -1;
        Some(match long {
            true => list
                .rows::<20>()
                .ok()?
                .filter(|row| shown(&row[..]))
                .count(),
            false => list
                .rows::<12>()
                .ok()?
                .filter(|row| shown(&row[..]))
                .count(),
        })
    };
    read().unwrap_or(1)
}

fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut made = Vec::with_capacity(size);
    made.extend((size as u32).to_be_bytes());
    made.extend(kind);
    parts.iter().for_each(|part| made.extend(*part));
    made
}
/// A table: its version and flags, how many rows, and they.
fn table(kind: &[u8; 4], rows: usize, row: impl IntoIterator<Item = u8>) -> Vec<u8> {
    let rows_: Vec<u8> = row.into_iter().collect();
    boxed(kind, &[&[0; 4], &(rows as u32).to_be_bytes(), &rows_])
}
/// Rows that say how many in turn are the same.
fn runs(kind: &[u8; 4], values: impl Iterator<Item = u32>) -> Vec<u8> {
    let mut rows: Vec<(u32, u32)> = Vec::new();
    for value in values {
        match rows.last_mut() {
            Some((count, last)) if *last == value => *count += 1,
            _ => rows.push((1, value)),
        }
    }
    let count = rows.len();
    let bytes = rows.into_iter();
    table(
        kind,
        count,
        bytes
            .flat_map(|(n, value)| [n, value])
            .flat_map(u32::to_be_bytes),
    )
}

/// The film's index, for media that begins at `media` in the new file.
fn film(moov: Bytes, kept: &[Kept], turn: u8, media: u64) -> io::Result<Vec<u8>> {
    let length = kept
        .iter()
        .map(|kept| kept.empty + kept.length)
        .max()
        .unwrap_or(0);
    let mut inside = Vec::new();
    for (kind, body) in moov.boxes() {
        match &kind {
            b"mvhd" => {
                let mut header = body.0.to_vec();
                set_length(&mut header, (16, 24), length)?;
                inside.extend(boxed(&kind, &[&header]));
            }
            // What it's called, and by whom, but not its chapters.
            b"udta" if body.find(b"chpl").is_some() => {
                let others = body.boxes().filter(|(kind, _)| kind != b"chpl");
                let others: Vec<u8> = others
                    .flat_map(|(kind, body)| boxed(&kind, &[body.0]))
                    .collect();
                inside.extend(boxed(&kind, &[&others]));
            }
            b"udta" | b"meta" => inside.extend(boxed(&kind, &[body.0])),
            _ => {}
        }
    }
    for kept in kept {
        inside.extend(track(kept, turn, media)?);
    }
    Ok(boxed(b"moov", &[&inside]))
}
/// Sets a header's length, whose place depends on its version.
fn set_length(header: &mut [u8], (short, long): (usize, usize), length: u64) -> io::Result<()> {
    let cut = || bad("Cut short");
    if header.first() == Some(&1) {
        let to = header.get_mut(long..long + 8).ok_or_else(cut)?;
        to.copy_from_slice(&length.to_be_bytes());
    } else {
        let to = header.get_mut(short..short + 4).ok_or_else(cut)?;
        to.copy_from_slice(&u32::try_from(length).unwrap_or(u32::MAX).to_be_bytes());
    }
    Ok(())
}

fn track(kept: &Kept, turn: u8, media: u64) -> io::Result<Vec<u8>> {
    let mut inside = Vec::new();
    for (kind, body) in kept.trak.boxes() {
        match &kind {
            b"tkhd" => {
                let mut header = body.0.to_vec();
                set_length(&mut header, (20, 28), kept.empty + kept.length)?;
                if kept.video && !turn.is_multiple_of(4) {
                    set_turn(&mut header, (mp4::turned(kept.trak) + turn) % 4)?;
                }
                inside.extend(boxed(&kind, &[&header]));
                inside.extend(edits(kept));
            }
            b"mdia" => {
                let mut mdia = Vec::new();
                for (kind, body) in body.boxes() {
                    match &kind {
                        b"mdhd" => {
                            let mut header = body.0.to_vec();
                            set_length(&mut header, (16, 24), kept.media)?;
                            mdia.extend(boxed(&kind, &[&header]));
                        }
                        b"minf" => {
                            let mut minf = Vec::new();
                            for (kind, body) in body.boxes() {
                                match &kind {
                                    b"stbl" => minf.extend(tables(kept, body, media)),
                                    _ => minf.extend(boxed(&kind, &[body.0])),
                                }
                            }
                            mdia.extend(boxed(&kind, &[&minf]));
                        }
                        _ => mdia.extend(boxed(&kind, &[body.0])),
                    }
                }
                inside.extend(boxed(&kind, &[&mdia]));
            }
            b"udta" | b"meta" => inside.extend(boxed(&kind, &[body.0])),
            _ => {}
        }
    }
    Ok(boxed(b"trak", &[&inside]))
}
/// What shows first, and for how long.
fn edits(kept: &Kept) -> Vec<u8> {
    let row = |length: u64, from: i64| {
        let mut row = length.to_be_bytes().to_vec();
        row.extend(from.to_be_bytes());
        row.extend([0, 1, 0, 0]);
        row
    };
    let mut rows = Vec::new();
    if kept.empty > 0 {
        rows.extend(row(kept.empty, -1));
    }
    rows.extend(row(kept.length, kept.begins));
    let count = (rows.len() / 20) as u32;
    let list = boxed(b"elst", &[&[1, 0, 0, 0], &count.to_be_bytes(), &rows]);
    boxed(b"edts", &[&list])
}
fn set_turn(header: &mut [u8], turn: u8) -> io::Result<()> {
    const ONE: i32 = 1 << 16;
    let at = if header.first() == Some(&1) { 52 } else { 40 };
    let cut = || bad("Cut short");
    let sides = header.get(at + 36..at + 44).ok_or_else(cut)?;
    let (width, height) = (number(&sides[..4]) as i32, number(&sides[4..]) as i32);
    let [a, b, c, d, x, y] = match turn {
        1 => [0, ONE, -ONE, 0, height, 0],
        2 => [-ONE, 0, 0, -ONE, width, height],
        3 => [0, -ONE, ONE, 0, 0, width],
        _ => [ONE, 0, 0, ONE, 0, 0],
    };
    let matrix = [a, b, 0, c, d, 0, x, y, 1 << 30];
    let bytes: Vec<u8> = matrix.into_iter().flat_map(i32::to_be_bytes).collect();
    header
        .get_mut(at..at + 36)
        .ok_or_else(cut)?
        .copy_from_slice(&bytes);
    Ok(())
}
fn tables(kept: &Kept, stbl: Bytes, media: u64) -> Vec<u8> {
    let format = stbl.find(b"stsd").map_or(&[][..], |format| format.0);
    let mut inside = boxed(b"stsd", &[format]);
    inside.extend(runs(b"stts", kept.when.iter().map(|one| one.lasts)));
    if kept.when.iter().any(|one| one.late != 0) {
        let mut later = runs(b"ctts", kept.when.iter().map(|one| one.late as u32));
        // Its version, for one that may be early.
        later[8] = 1;
        inside.extend(later);
    }
    if kept.samples.iter().any(|sample| !sample.key) {
        let keys = (1u32..).zip(&kept.samples).filter(|(_, sample)| sample.key);
        let keys: Vec<u32> = keys.map(|(i, _)| i).collect();
        let rows = keys.iter().flat_map(|i| i.to_be_bytes());
        inside.extend(table(b"stss", keys.len(), rows));
    }
    // Which chunks have how many: said where that changes.
    let mut held: Vec<[u32; 3]> = Vec::new();
    for (i, (_, count)) in (1u32..).zip(&kept.chunks) {
        if held.last().is_none_or(|last| last[1] != *count) {
            held.push([i, *count, 1]);
        }
    }
    let rows = held.iter().flatten().flat_map(|n| n.to_be_bytes());
    inside.extend(table(b"stsc", held.len(), rows));
    let sizes: Vec<u8> = kept
        .samples
        .iter()
        .flat_map(|sample| sample.size.to_be_bytes())
        .collect();
    let count = (kept.samples.len() as u32).to_be_bytes();
    inside.extend(boxed(b"stsz", &[&[0; 8], &count, &sizes]));
    let places = kept
        .chunks
        .iter()
        .flat_map(|(at, _)| (media + at).to_be_bytes());
    inside.extend(table(b"co64", kept.chunks.len(), places));
    boxed(b"stbl", &[&inside])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Ten frames, a keyframe every five, thirty a second; each packet is
    /// its own number.
    fn made() -> (std::path::PathBuf, File) {
        static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("trim-{}-{number}.mp4", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let clock = |after: usize| {
            let mut header = vec![0; 12];
            header.extend(3000u32.to_be_bytes());
            header.extend(1000u32.to_be_bytes());
            header.extend(vec![0; after]);
            header
        };
        let mut tkhd = vec![0; 40];
        for n in [
            1 << 16,
            0,
            0,
            0,
            1 << 16,
            0,
            0,
            0,
            1 << 30,
            64 << 16,
            48 << 16,
        ] {
            tkhd.extend(i32::to_be_bytes(n));
        }
        let mut format = vec![0, 0, 0, 0, 0, 0, 0, 1];
        let mut entry = vec![0; 24];
        entry.extend([0, 64, 0, 48]);
        entry.extend(vec![0; 50]);
        entry.extend(boxed(b"avcC", &[&[1, 66, 0, 10, 255, 224]]));
        format.extend(boxed(b"avc1", &[&entry]));
        let keys = [1u32, 6].into_iter().flat_map(u32::to_be_bytes);
        let sizes: Vec<u8> = [4u32; 10].into_iter().flat_map(u32::to_be_bytes).collect();
        let ftyp = boxed(b"ftyp", &[b"isom\0\0\0\0isom"]);
        let place = ftyp.len() as u32 + 8;
        let stbl = [
            boxed(b"stsd", &[&format]),
            runs(b"stts", [100; 10].into_iter()),
            table(b"stss", 2, keys),
            table(
                b"stsc",
                1,
                [1u32, 10, 1].into_iter().flat_map(u32::to_be_bytes),
            ),
            boxed(b"stsz", &[&[0; 8], &10u32.to_be_bytes(), &sizes]),
            table(b"stco", 1, place.to_be_bytes()),
        ]
        .concat();
        let minf = boxed(b"minf", &[&boxed(b"stbl", &[&stbl])]);
        let hdlr = boxed(b"hdlr", &[&[0; 8], b"vide", &[0; 12]]);
        let mdia = boxed(b"mdia", &[&boxed(b"mdhd", &[&clock(4)]), &hdlr, &minf]);
        let trak = boxed(b"trak", &[&boxed(b"tkhd", &[&tkhd]), &mdia]);
        let moov = boxed(b"moov", &[&boxed(b"mvhd", &[&clock(80)]), &trak]);
        let media: Vec<u8> = (0..10u32).flat_map(u32::to_be_bytes).collect();
        let whole = [ftyp, boxed(b"mdat", &[&media]), moov].concat();
        file.write_all_at(&whole, 0).unwrap();
        (path, file)
    }
    const FRAME: Time = 1_000_000_000 / 30;

    fn saved(edit: &Edit) -> crate::source::Source {
        let ((from, file), (path, to)) = (made(), made());
        to.set_len(0).unwrap();
        save(&file, &to, edit, |_| true).unwrap();
        for path in [from, path] {
            std::fs::remove_file(path).unwrap();
        }
        crate::source::Source::open(Arc::new(to)).unwrap()
    }

    #[test]
    fn a_part_begins_on_its_own_frame_with_the_keyframe_before_it() {
        // Frames 7 and 8: the keyframe is 5.
        let edit = Edit {
            from: 7 * FRAME,
            until: 9 * FRAME,
            turn: 0,
        };
        let mut part = saved(&edit);
        let mut packets = Vec::new();
        while let Some(packet) = part.next().unwrap() {
            let which = u32::from_be_bytes(packet.bytes.try_into().unwrap());
            packets.push((which, packet.key, packet.at / 1_000_000));
        }
        // Those before what shows first are before the film's start.
        assert_eq!(
            packets,
            [
                (5, true, -66),
                (6, false, -33),
                (7, false, 0),
                (8, false, 33)
            ]
        );
        assert!(
            (part.length - 2 * FRAME).abs() < 1_000_000,
            "{}",
            part.length
        );
    }
    #[test]
    fn a_time_near_a_frame_is_that_frame() {
        let edit = |off| Edit {
            from: 7 * FRAME + off,
            until: 9 * FRAME - off,
            turn: 0,
        };
        for off in [0, FRAME / 3, -FRAME / 3] {
            let mut part = saved(&edit(off));
            let mut shown = 0;
            while let Some(packet) = part.next().unwrap() {
                shown += u32::from(packet.at >= 0);
            }
            assert_eq!(shown, 2, "{off} off");
        }
    }
    #[test]
    fn all_of_it_stays_as_it_was_and_can_be_turned() {
        let edit = Edit {
            from: 0,
            until: 10 * FRAME,
            turn: 1,
        };
        let mut turned = saved(&edit);
        assert_eq!(turned.picture.turn, 1);
        let mut count = 0;
        while turned.next().unwrap().is_some() {
            count += 1;
        }
        assert_eq!(count, 10);
    }
    #[test]
    fn a_file_cut_short_ends_with_its_last_whole_frame() {
        let (path, file) = made();
        let whole = file.metadata().unwrap().len();
        let mut bytes = vec![0; whole as usize];
        file.read_exact_at(&mut bytes, 0).unwrap();
        // Its index first, as in a film that's still coming down, then all
        // but the last three frames and a half.
        let ftyp = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
        let moov = bytes[ftyp + 48..].to_vec();
        let (first, frames) = (ftyp + moov.len() + 8, &bytes[ftyp + 8..ftyp + 48]);
        let old = (ftyp as u32 + 8).to_be_bytes();
        let mut moov = moov;
        let at = moov.windows(4).position(|at| at == b"stco").unwrap() + 12;
        assert_eq!(moov[at..at + 4], old);
        moov[at..at + 4].copy_from_slice(&(first as u32).to_be_bytes());
        let mdat = [&48u32.to_be_bytes()[..], b"mdat", &frames[..26]].concat();
        file.set_len(0).unwrap();
        let cut = [&bytes[..ftyp], &moov, &mdat].concat();
        file.write_all_at(&cut, 0).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut film = crate::source::Source::open(Arc::new(file)).unwrap();
        let mut count = 0;
        while film.next().unwrap().is_some() {
            count += 1;
        }
        assert_eq!(count, 6);
        assert!(
            (film.length - 6 * FRAME).abs() < 1_000_000,
            "{}",
            film.length
        );
    }
    #[test]
    fn chapters_are_not_subtitles_and_are_left_out_of_a_part() {
        let track = |number: u32, more: &[u8]| {
            let header = [&[0; 12][..], &number.to_be_bytes(), &[0; 68]].concat();
            boxed(b"trak", &[&boxed(b"tkhd", &[&header]), more])
        };
        let names = boxed(b"tref", &[&boxed(b"chap", &[&3u32.to_be_bytes()])]);
        let about = [boxed(b"chpl", &[&[1; 9]]), boxed(b"name", &[b"Harbour"])].concat();
        let moov = [
            track(1, &names),
            track(2, &[]),
            track(3, &[]),
            boxed(b"udta", &[&about]),
        ]
        .concat();
        assert_eq!(mp4::chapters(Bytes(&moov)), [3]);
        let film = film(Bytes(&moov), &[], 0, 0).unwrap();
        assert_eq!(
            film,
            boxed(
                b"moov",
                &[&boxed(b"udta", &[&boxed(b"name", &[b"Harbour"])])]
            )
        );
    }
    #[test]
    fn it_stops_when_told_to() {
        let ((from, file), (path, to)) = (made(), made());
        let edit = Edit {
            from: 0,
            until: FRAME,
            turn: 0,
        };
        let error = save(&file, &to, &edit, |_| false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(can(&file));
        for path in [from, path] {
            std::fs::remove_file(path).unwrap();
        }
    }
}

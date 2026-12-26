//! Matroska's and WebM's packets, and the way to any keyframe in a file of any
//! length. What's in a file, `matroska-demuxer` reads; it goes to the first
//! packet after a time, where a film needs the last keyframe before one.
//!
//! Going there takes only the few bytes before each packet, never what's in
//! them. The file's index says where to begin; without one, its clusters are
//! found by halving the file, so a long one takes hardly longer than a short.
use crate::source::PACKET;
use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::FileExt,
    sync::Arc,
};

const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const CUES: u32 = 0x1C53_BB6B;
const CUE: u32 = 0xBB;
const CUE_TIME: u32 = 0xB3;
const CUE_PLACES: u32 = 0xB7;
const CUE_CLUSTER: u32 = 0xF1;
const CLUSTER: u32 = 0x1F43_B675;
const CLOCK: u32 = 0xE7;
const SIMPLE: u32 = 0xA3;
const GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const LASTS: u32 = 0x9B;
const REFERS: u32 = 0xFB;

/// Two places the index knows further apart than this have more looked for
/// between them.
const SPARSE: u64 = 128 << 20;
/// Nearer than this, clusters are gone through one by one.
const CLOSE: u64 = 1 << 20;

/// A file read a little at a time where it's jumped about in, and more where
/// it's read on.
pub(crate) struct Near {
    file: Arc<File>,
    length: u64,
    at: u64,
    window: Vec<u8>,
    from: u64,
    /// A name to hide, by its place: it's read as one that means nothing.
    hidden: Option<u64>,
}
impl Near {
    const LEAST: usize = 4 << 10;
    const MOST: usize = 256 << 10;
    pub fn new(file: Arc<File>) -> io::Result<Self> {
        Ok(Near {
            length: file.metadata()?.len(),
            file,
            at: 0,
            window: Vec::new(),
            from: 0,
            hidden: None,
        })
    }
    /// As many bytes from `at` as there are about, `least` or more unless the
    /// file ends.
    fn peek(&mut self, at: u64, least: usize) -> io::Result<&[u8]> {
        let end = self.from + self.window.len() as u64;
        if at < self.from || at.saturating_add(least as u64) > end && end < self.length || at > end
        {
            let on = (self.from..=end).contains(&at) && !self.window.is_empty();
            let size = match on {
                true => (self.window.len() * 4).min(Self::MOST),
                false => Self::LEAST,
            };
            self.window.resize(size.max(least), 0);
            let mut got = 0;
            while got < self.window.len() {
                match self.file.read_at(&mut self.window[got..], at + got as u64) {
                    Ok(0) => break,
                    Ok(more) => got += more,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => {
                        self.window.clear();
                        return Err(error);
                    }
                }
            }
            self.window.truncate(got);
            self.from = at;
            if let Some(last) = self.hidden.and_then(|at| (at + 3).checked_sub(self.from))
                && let Some(byte) = self.window.get_mut(last as usize)
            {
                *byte ^= 1;
            }
        }
        Ok(&self.window[(at - self.from) as usize..])
    }
    /// What begins at `at`: its name, where what's in it begins, and how long
    /// that is if it says. `None` past the end, or where nothing can begin.
    fn head(&mut self, at: u64) -> io::Result<Option<(u32, u64, Option<u64>)>> {
        let bytes = self.peek(at, 12)?;
        let Some((name, long)) = number(bytes, true).filter(|(_, long)| *long <= 4) else {
            return Ok(None);
        };
        let Some((size, more)) = number(&bytes[long..], false) else {
            return Ok(None);
        };
        let known = size != (1 << (7 * more)) - 1;
        let inside = at + (long + more) as u64;
        Ok(Some((name as u32, inside, known.then_some(size))))
    }
    /// A whole number of `size` bytes.
    fn whole(&mut self, at: u64, size: u64) -> io::Result<u64> {
        let size = size.min(8) as usize;
        let bytes = self.peek(at, size)?;
        let bytes = bytes.get(..size).ok_or(io::ErrorKind::UnexpectedEof)?;
        Ok(bytes.iter().fold(0, |sum, b| sum << 8 | u64::from(*b)))
    }
}
impl Read for Near {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let had = self.peek(self.at, to.len().min(1))?;
        let count = had.len().min(to.len());
        to[..count].copy_from_slice(&had[..count]);
        self.at += count as u64;
        Ok(count)
    }
}
impl Seek for Near {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(to) => Some(to),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.length.checked_add_signed(by),
        };
        self.at = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

/// A number that says its own length, and that length; a name keeps the bits
/// that say it.
fn number(bytes: &[u8], name: bool) -> Option<(u64, usize)> {
    let first = *bytes.first()?;
    let long = first.leading_zeros() as usize + 1;
    if long > 8 {
        return None;
    }
    let rest = bytes.get(1..long)?;
    let first = match name {
        true => u64::from(first),
        false => u64::from(first) & ((1 << (8 - long)) - 1),
    };
    let all = rest.iter().fold(first, |sum, b| sum << 8 | u64::from(*b));
    Some((all, long))
}

/// The file for `matroska-demuxer` to read what's in it; `plainly` without
/// its list of what's where, which in a file cut short points past the end.
pub(crate) fn whole(file: &Arc<File>, plainly: bool) -> io::Result<Near> {
    let mut near = Near::new(file.clone())?;
    if plainly {
        let (_, mut at) = segment(&mut near)?;
        for _ in 0..4 {
            match near.head(at)? {
                Some((SEEK_HEAD, ..)) => {
                    near = Near::new(file.clone())?;
                    near.hidden = Some(at);
                    break;
                }
                Some((_, inside, Some(size))) => at = inside + size,
                _ => break,
            }
        }
    }
    Ok(near)
}
/// Where the segment begins, and what's in it.
fn segment(near: &mut Near) -> io::Result<(u64, u64)> {
    let mut at = 0;
    loop {
        match near.head(at)? {
            Some((SEGMENT, inside, _)) => return Ok((at, inside)),
            Some((_, inside, Some(size))) => at = inside + size,
            _ => return Err(crate::source::bad("No segment")),
        }
    }
}

/// A packet, not read yet. Times are in the file's own ticks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Block {
    pub track: u64,
    pub at: i64,
    /// Whether it says it's a keyframe: one in a group can only say it isn't.
    pub key: Option<bool>,
    pub lasts: Option<u64>,
    place: u64,
    pub size: usize,
}
/// Where a block begins, and the clock there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    place: u64,
    clock: i64,
}

pub(crate) struct Blocks {
    near: Near,
    /// Where each cluster known begins, by a time in it.
    starts: BTreeMap<i64, u64>,
    /// The first of them.
    first: u64,
    /// They're from the file's index.
    indexed: bool,
    here: Spot,
    /// Those that came in one with the last.
    laced: VecDeque<Block>,
}
impl Blocks {
    pub fn open(file: Arc<File>) -> io::Result<Self> {
        let mut near = Near::new(file)?;
        let (_, inside) = segment(&mut near)?;
        let (mut at, mut index) = (inside, None);
        // What comes before the first cluster; the index may be after the last.
        let first = loop {
            match near.head(at)? {
                Some((CLUSTER, ..)) => break at,
                Some((name, data, Some(size))) => {
                    match name {
                        CUES => index = Some(at),
                        SEEK_HEAD => {
                            let said = said_cues(&mut near, data, data + size)?;
                            index = index.or(said.map(|said| inside.saturating_add(said)));
                        }
                        _ => {}
                    }
                    at = data + size;
                }
                _ => return Err(crate::source::bad("No clusters")),
            }
        };
        let mut starts = BTreeMap::new();
        if let Some(at) = index.filter(|at| *at < near.length) {
            // A broken index is as good as none.
            let _ = cues(&mut near, at, inside, first, &mut starts);
        }
        Ok(Blocks {
            indexed: !starts.is_empty(),
            near,
            starts,
            first,
            here: Spot {
                place: first,
                clock: 0,
            },
            laced: VecDeque::new(),
        })
    }

    /// The next packet of any track, and where it begins.
    fn step(&mut self) -> io::Result<Option<(Block, Spot)>> {
        loop {
            let at = self.here.place;
            let Some((name, inside, size)) = self.near.head(at)? else {
                // Past the end; or bytes that mean nothing, and what's after.
                match self.find(at + 1, self.near.length)? {
                    Some((_, place)) => self.here.place = place,
                    None => return Ok(None),
                }
                continue;
            };
            let spot = self.here;
            let after = size.map(|size| inside.saturating_add(size));
            match (name, after) {
                (SEGMENT | CLUSTER, _) | (GROUP, None) => self.here.place = inside,
                (CLOCK, Some(after)) => {
                    self.here = Spot {
                        place: after,
                        clock: self.near.whole(inside, after - inside)? as i64,
                    };
                }
                (SIMPLE | BLOCK | GROUP, Some(after)) => {
                    self.here.place = after;
                    let block = match name {
                        GROUP => self.group(inside, after)?,
                        _ => self.block(inside, after, name == SIMPLE)?,
                    };
                    if let Some(block) = block {
                        return Ok(Some((block, spot)));
                    }
                }
                (_, Some(after)) if after <= self.near.length => self.here.place = after,
                (_, _) => match self.find(inside, self.near.length)? {
                    Some((_, place)) => self.here.place = place,
                    None => return Ok(None),
                },
            }
        }
    }
    fn group(&mut self, mut at: u64, end: u64) -> io::Result<Option<Block>> {
        let (mut block, mut lasts, mut refers) = (None, None, false);
        while at < end {
            let Some((name, inside, Some(size))) = self.near.head(at)? else {
                break;
            };
            at = inside.saturating_add(size);
            match name {
                BLOCK if at <= end => block = self.block(inside, at, false)?,
                LASTS => lasts = Some(self.near.whole(inside, size)?),
                REFERS => refers = true,
                _ => {}
            }
        }
        Ok(block.map(|block| Block {
            lasts,
            key: refers.then_some(false),
            ..block
        }))
    }
    fn block(&mut self, at: u64, end: u64, simple: bool) -> io::Result<Option<Block>> {
        if end > self.near.length {
            return Ok(None);
        }
        let bytes = self.near.peek(at, 12)?;
        let Some((track, long)) = number(bytes, false) else {
            return Ok(None);
        };
        let Some(&[high, low, flags]) = bytes.get(long..long + 3) else {
            return Ok(None);
        };
        let place = at + long as u64 + 3;
        let block = Block {
            track,
            at: self.here.clock + i64::from(i16::from_be_bytes([high, low])),
            key: simple.then_some(flags & 0x80 != 0),
            lasts: None,
            place,
            size: end.saturating_sub(place) as usize,
        };
        Ok(match flags >> 1 & 3 {
            0 => Some(block),
            lacing => {
                // One that's damaged is left out, not the end.
                self.laced = match self.lace(&block, lacing) {
                    Err(error) if error.kind() == io::ErrorKind::InvalidData => Vec::new(),
                    apart => apart?,
                }
                .into();
                self.laced.pop_front()
            }
        })
    }
    /// Several packets in one block, apart.
    fn lace(&mut self, whole: &Block, lacing: u8) -> io::Result<Vec<Block>> {
        let bytes = self.near.peek(whole.place, 2048.min(whole.size))?;
        let bytes = &bytes[..bytes.len().min(whole.size)];
        let sizes = laces(bytes, whole.size, lacing).ok_or_else(|| crate::source::bad("Laced"))?;
        let mut place = whole.place + (whole.size - sizes.iter().sum::<usize>()) as u64;
        let apart = sizes.into_iter().map(|size| {
            let one = Block {
                place,
                size,
                ..whole.clone()
            };
            place += size as u64;
            one
        });
        Ok(apart.collect())
    }

    pub fn next(&mut self) -> io::Result<Option<Block>> {
        match self.laced.pop_front() {
            Some(block) => Ok(Some(block)),
            None => Ok(self.step()?.map(|(block, _)| block)),
        }
    }
    /// What's in a packet.
    pub fn read(&self, block: &Block) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; block.size];
        self.near.file.read_exact_at(&mut bytes, block.place)?;
        Ok(bytes)
    }

    /// The first whole cluster that begins from `from` on and before `until`:
    /// its time and its place.
    fn find(&mut self, mut from: u64, until: u64) -> io::Result<Option<(i64, u64)>> {
        let mut bytes = vec![0; 64 << 10];
        while from < until {
            let got = self.near.file.read_at(&mut bytes, from)?;
            if got < 4 {
                break;
            }
            let mut at = 0;
            while let Some(next) = bytes[at..got].iter().position(|b| *b == 0x1f) {
                at += next;
                let place = from + at as u64;
                if place >= until {
                    return Ok(None);
                }
                if bytes[at..got].starts_with(&CLUSTER.to_be_bytes())
                    && let Some(clock) = self.clock(place)?
                {
                    return Ok(Some((clock, place)));
                }
                at += 1;
            }
            from += (got - 3) as u64;
            if bytes.len() < 1 << 20 {
                bytes.resize(1 << 20, 0);
            }
        }
        Ok(None)
    }
    /// The time a cluster begins with, if that's one at `place`.
    fn clock(&mut self, place: u64) -> io::Result<Option<i64>> {
        let Some((CLUSTER, mut at, _)) = self.near.head(place)? else {
            return Ok(None);
        };
        // Its time comes first, but for a sum to check it by, or room.
        for _ in 0..3 {
            match self.near.head(at)? {
                Some((CLOCK, inside, Some(size @ 0..=8))) => {
                    return Ok(self.near.whole(inside, size).ok().map(|at| at as i64));
                }
                Some((0xEC | 0xBF, inside, Some(size))) => at = inside.saturating_add(size),
                _ => break,
            }
        }
        Ok(None)
    }
    /// Where to begin looking for what's at `to`: the last cluster known to
    /// begin by then, once there's one near enough.
    fn start(&mut self, to: i64) -> io::Result<(i64, u64)> {
        loop {
            let before = self.starts.range(..=to).next_back();
            let (clock, from) = before.map_or((i64::MIN, self.first), |(at, place)| (*at, *place));
            let after = self.starts.range(to.saturating_add(1)..).next();
            let mut until = after.map_or(self.near.length, |(_, place)| *place);
            let far = if self.indexed { SPARSE } else { CLOSE };
            if until.saturating_sub(from) <= far {
                return Ok((clock, from));
            }
            let known = self.starts.len();
            // By halves, to one that begins by `to` or none between.
            while until.saturating_sub(from) > CLOSE {
                let middle = from + (until - from) / 2;
                let found = self.find(middle, until)?;
                if let Some((at, place)) = found {
                    self.starts.insert(at, place);
                    if at <= to {
                        break;
                    }
                }
                until = middle;
            }
            let better = self.starts.range(..=to).next_back();
            if self.starts.len() == known || better.is_none_or(|(_, place)| *place <= from) {
                return Ok((clock, from));
            }
        }
    }
    /// Goes to the last keyframe of `track` at or before `to`, which is the
    /// next packet then; or to its first, if that's later. When it shows.
    /// One within `near` before `to` does, though there may be a later one:
    /// finding that takes reading past every packet between.
    ///
    /// `stands` looks into a packet that doesn't say whether it's one, and
    /// `reorder` is how much later one may come than others that show after it.
    pub fn seek(
        &mut self,
        track: u64,
        to: i64,
        near: i64,
        reorder: i64,
        stands: impl Fn(&[u8]) -> bool,
    ) -> io::Result<Option<i64>> {
        // What's been gone through begins here.
        let mut done = u64::MAX;
        let (mut by, mut back) = (to, reorder.max(1));
        loop {
            let (clock, place) = self.start(by)?;
            if place < done {
                self.go(Spot { place, clock: 0 });
                let mut best = None;
                while let Some((block, spot)) = self.step()? {
                    if spot.place >= done || block.at > to.saturating_add(reorder) {
                        break;
                    }
                    if self.is_key(&block, track, &stands)? {
                        if block.at > to {
                            break;
                        }
                        best = Some((block.at, spot));
                        if block.at >= to.saturating_sub(near) {
                            break;
                        }
                    }
                }
                if let Some((at, spot)) = best {
                    self.go(spot);
                    return Ok(Some(at));
                }
                done = place;
            }
            if place <= self.first {
                break;
            }
            // None from there on: from further back.
            by = clock.min(by).saturating_sub(back);
            back = back.saturating_mul(2);
        }
        // The film begins after `to`.
        self.go(Spot {
            place: self.first,
            clock: 0,
        });
        while let Some((block, spot)) = self.step()? {
            if self.is_key(&block, track, &stands)? {
                self.go(spot);
                return Ok(Some(block.at));
            }
        }
        Ok(None)
    }
    /// When the last packet of a track shows. The next is the first again.
    pub fn last(&mut self, track: u64) -> io::Result<i64> {
        let (mut last, mut by) = (0, i64::MAX);
        // The track may end before others do.
        for _ in 0..8 {
            let (clock, place) = self.start(by)?;
            self.go(Spot { place, clock: 0 });
            while let Some((block, _)) = self.step()? {
                if block.track == track {
                    last = last.max(block.at);
                }
            }
            if last > 0 || place <= self.first {
                break;
            }
            by = clock - 1;
        }
        self.go(Spot {
            place: self.first,
            clock: 0,
        });
        Ok(last)
    }
    fn go(&mut self, to: Spot) {
        self.laced.clear();
        self.here = to;
    }
    fn is_key(
        &self,
        block: &Block,
        track: u64,
        stands: &impl Fn(&[u8]) -> bool,
    ) -> io::Result<bool> {
        // One that says it's larger is broken, and there may not be room for it.
        Ok(block.track == track
            && block.size <= PACKET
            && match block.key {
                Some(key) => key,
                None => stands(&self.read(block)?),
            })
    }
}

/// How long each of the packets in one is.
fn laces(bytes: &[u8], whole: usize, lacing: u8) -> Option<Vec<usize>> {
    let count = usize::from(*bytes.first()?) + 1;
    let (mut at, mut sizes) = (1, Vec::with_capacity(count));
    if lacing == 2 {
        // All as long.
        let each = (whole - 1) / count;
        return (each * count == whole - 1).then(|| vec![each; count]);
    }
    for i in 0..count - 1 {
        sizes.push(match lacing {
            1 => {
                let mut size = 0;
                loop {
                    let more = *bytes.get(at)?;
                    at += 1;
                    size += usize::from(more);
                    if more < 255 {
                        break size;
                    }
                }
            }
            _ => {
                let (said, long) = number(bytes.get(at..)?, false)?;
                at += long;
                match i {
                    0 => said as usize,
                    // By how much it's longer than the one before.
                    _ => {
                        let middle = (1i64 << (7 * long - 1)) - 1;
                        let before = *sizes.last()? as i64;
                        usize::try_from(before + said as i64 - middle).ok()?
                    }
                }
            }
        });
    }
    let others = sizes
        .iter()
        .try_fold(at, |sum, size| sum.checked_add(*size))?;
    sizes.push(whole.checked_sub(others)?);
    Some(sizes)
}

/// Where the list of what's where says the index is.
fn said_cues(near: &mut Near, mut at: u64, end: u64) -> io::Result<Option<u64>> {
    while at < end {
        let Some((name, mut inside, Some(size))) = near.head(at)? else {
            break;
        };
        at = inside.saturating_add(size);
        // A Seek, with the name of what it's for and its place.
        if name != 0x4DBB {
            continue;
        }
        let (mut cues, mut place) = (false, None);
        while inside < at {
            let Some((name, data, Some(size))) = near.head(inside)? else {
                break;
            };
            match name {
                0x53AB => cues = near.whole(data, size)? == u64::from(CUES),
                0x53AC => place = Some(near.whole(data, size)?),
                _ => {}
            }
            inside = data.saturating_add(size);
        }
        if cues {
            return Ok(place);
        }
    }
    Ok(None)
}
/// Reads the index: a time, and the cluster what's there is in.
fn cues(
    near: &mut Near,
    at: u64,
    inside: u64,
    first: u64,
    starts: &mut BTreeMap<i64, u64>,
) -> io::Result<()> {
    let Some((CUES, mut at, Some(size))) = near.head(at)? else {
        return Ok(());
    };
    let end = at + size;
    while at < end {
        let Some((name, mut cue, Some(size))) = near.head(at)? else {
            break;
        };
        at = cue.saturating_add(size);
        if name != CUE {
            continue;
        }
        let (mut time, mut cluster) = (None, None);
        while cue < at {
            let Some((name, data, Some(size))) = near.head(cue)? else {
                break;
            };
            match name {
                CUE_TIME => time = Some(near.whole(data, size)? as i64),
                // Into it: what's in it is looked at next.
                CUE_PLACES => {
                    cue = data;
                    continue;
                }
                CUE_CLUSTER => cluster = cluster.or(Some(near.whole(data, size)?)),
                _ => {}
            }
            cue = data.saturating_add(size);
        }
        if let (Some(time), Some(cluster)) = (time, cluster) {
            let place = inside.saturating_add(cluster);
            // One cut off isn't there to go to.
            if (first..near.length).contains(&place) {
                starts.insert(time, place);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn part(name: u32, inside: &[u8]) -> Vec<u8> {
        let name = name.to_be_bytes();
        let from = name.iter().position(|b| *b != 0).unwrap_or(3);
        let mut out = name[from..].to_vec();
        out.extend((1u64 << 56 | inside.len() as u64).to_be_bytes());
        out.extend(inside);
        out
    }
    /// A block of the first track, whose bytes are its own time.
    fn block(at: i64, clock: i64, key: bool, group: bool) -> Vec<u8> {
        let mut bytes = vec![0x81];
        bytes.extend(((at - clock) as i16).to_be_bytes());
        bytes.push(if key && !group { 0x80 } else { 0 });
        bytes.extend(at.to_be_bytes());
        bytes.extend([u8::from(key); 200]);
        match (group, key) {
            (false, _) => part(SIMPLE, &bytes),
            (true, true) => part(GROUP, &part(BLOCK, &bytes)),
            (true, false) => part(GROUP, &[part(BLOCK, &bytes), part(REFERS, &[1])].concat()),
        }
    }
    #[derive(Clone, Copy, Default)]
    struct Way {
        index: bool,
        groups: bool,
        /// Its clusters don't say how long they are.
        live: bool,
        /// Something's written over in the middle.
        broken: bool,
        /// How much of it there is, in thousandths.
        cut: Option<usize>,
    }
    /// A packet every ten ticks, a keyframe every `apart` packets and a
    /// cluster every `each`.
    fn film(count: i64, apart: i64, each: i64, way: Way) -> Arc<File> {
        let (mut clusters, mut index) = (Vec::new(), Vec::new());
        for from in (0..count).step_by(each as usize) {
            let clock = from * 10;
            index.push((clock, clusters.len() as u64));
            let mut inside = part(CLOCK, &clock.to_be_bytes());
            for n in from..(from + each).min(count) {
                inside.extend(block(n * 10, clock, n % apart == 0, way.groups));
            }
            match way.live {
                true => {
                    clusters.extend(CLUSTER.to_be_bytes());
                    clusters.push(0xff);
                    clusters.extend(inside);
                }
                false => clusters.extend(part(CLUSTER, &inside)),
            }
        }
        // As long whatever's in it.
        let table = |before: u64| {
            let cue = |(clock, place): &(i64, u64)| {
                let places = part(
                    CUE_PLACES,
                    &part(CUE_CLUSTER, &(before + place).to_be_bytes()),
                );
                part(
                    CUE,
                    &[part(CUE_TIME, &clock.to_be_bytes()), places].concat(),
                )
            };
            part(CUES, &index.iter().map(cue).collect::<Vec<_>>().concat())
        };
        let mut inside = if way.index {
            table(table(0).len() as u64)
        } else {
            Vec::new()
        };
        if way.broken {
            let middle = clusters.len() / 2;
            clusters[middle..middle + 900].fill(0);
        }
        inside.extend(clusters);
        let mut all = part(0x1A45_DFA3, &[]);
        all.extend(part(SEGMENT, &inside));
        if let Some(cut) = way.cut {
            all.truncate(all.len() * cut / 1000);
        }
        let mut file =
            File::from(rustix::fs::memfd_create("film", rustix::fs::MemfdFlags::CLOEXEC).unwrap());
        file.write_all(&all).unwrap();
        Arc::new(file)
    }
    fn stands(bytes: &[u8]) -> bool {
        bytes[8] == 1
    }
    fn ways() -> impl Iterator<Item = Way> {
        (0..8).map(|bits| Way {
            index: bits & 1 > 0,
            groups: bits & 2 > 0,
            live: bits & 4 > 0,
            ..Way::default()
        })
    }

    #[test]
    fn a_seek_is_to_the_last_keyframe_there_is() {
        // Keyframes closer than clusters, further, and one alone.
        for (apart, each) in [(7, 50), (130, 40), (100_000, 60)] {
            for way in ways() {
                let mut blocks = Blocks::open(film(9000, apart, each, way)).unwrap();
                for to in [0, 9, 75, 44_444, 13_000, 13_001, 89_990, 500_000, 12_999] {
                    let key = (to / 10).min(8999) / apart * apart * 10;
                    assert_eq!(
                        blocks.seek(1, to, 0, 100, stands).unwrap(),
                        Some(key),
                        "{to}"
                    );
                    let first = blocks.next().unwrap().unwrap();
                    assert_eq!(first.at, key);
                    assert_eq!(blocks.read(&first).unwrap()[..8], key.to_be_bytes());
                    if key < 89_990 {
                        assert_eq!(blocks.next().unwrap().unwrap().at, key + 10);
                    }
                }
            }
        }
    }
    #[test]
    fn one_near_enough_is_found_without_going_on() {
        let way = Way {
            index: true,
            ..Way::default()
        };
        let mut blocks = Blocks::open(film(9000, 10, 50, way)).unwrap();
        assert_eq!(
            blocks.seek(1, 44_444, 0, 100, stands).unwrap(),
            Some(44_400)
        );
        assert_eq!(
            blocks.seek(1, 44_444, 450, 100, stands).unwrap(),
            Some(44_000)
        );
    }
    #[test]
    fn a_long_file_without_an_index_is_hardly_read() {
        let mut blocks = Blocks::open(film(60_000, 50, 50, Way::default())).unwrap();
        blocks.seek(1, 412_345, 0, 100, stands).unwrap();
        // Of its 1200 clusters, those halfway, and halfway again.
        assert!(blocks.starts.len() < 12, "{}", blocks.starts.len());
    }
    #[test]
    fn every_packet_is_read_through() {
        for way in ways() {
            let mut blocks = Blocks::open(film(500, 20, 30, way)).unwrap();
            for n in 0..500 {
                assert_eq!(blocks.next().unwrap().unwrap().at, n * 10);
            }
            assert_eq!(blocks.next().unwrap(), None);
            assert_eq!(blocks.last(1).unwrap(), 4990);
        }
    }
    #[test]
    fn a_file_cut_short_or_broken_plays_what_there_is() {
        for index in [true, false] {
            let cut = Way {
                index,
                cut: Some(600),
                ..Way::default()
            };
            let mut blocks = Blocks::open(film(9000, 10, 40, cut)).unwrap();
            let last = blocks.seek(1, 89_990, 0, 100, stands).unwrap().unwrap();
            assert!((50_000..56_000).contains(&last), "{last}");
            let broken = Way {
                index,
                broken: true,
                ..Way::default()
            };
            let mut blocks = Blocks::open(film(9000, 10, 40, broken)).unwrap();
            assert_eq!(
                blocks.seek(1, 80_000, 0, 100, stands).unwrap(),
                Some(80_000)
            );
            blocks.seek(1, 0, 0, 100, stands).unwrap();
            let count = std::iter::from_fn(|| blocks.next().unwrap()).count();
            assert!((8900..9000).contains(&count), "{count}");
        }
    }
    #[test]
    fn a_number_is_no_longer_than_eight_bytes() {
        assert_eq!(number(&[0x01, 0, 0, 0, 0, 0, 0, 9], false), Some((9, 8)));
        assert_eq!(number(&[0; 12], false), None);
        assert_eq!(number(&[0; 12], true), None);
    }
    #[test]
    fn a_packet_too_large_to_be_one_is_not_read() {
        let blocks = Blocks::open(film(10, 5, 5, Way::default())).unwrap();
        let block = Block {
            track: 1,
            at: 0,
            key: None,
            lasts: None,
            place: 0,
            size: PACKET + 1,
        };
        let stands = |_: &[u8]| panic!("It was read");
        assert!(!blocks.is_key(&block, 1, &stands).unwrap());
    }
    #[test]
    fn packets_in_one_come_apart() {
        // As long; each less than 255; and by how much more than the last.
        assert_eq!(laces(&[2, 9, 9, 9, 9, 9, 9], 7, 2), Some(vec![2, 2, 2]));
        assert_eq!(laces(&[2, 3, 2, 0], 14, 1), Some(vec![3, 2, 6]));
        assert_eq!(laces(&[2, 0x84, 0xC1], 20, 3), Some(vec![4, 6, 7]));
        assert_eq!(laces(&[9, 255], 20, 1), None);
    }
}

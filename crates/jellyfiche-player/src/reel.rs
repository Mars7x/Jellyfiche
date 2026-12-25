//! Frames for a finger on the seek bar: those round it, smaller than the
//! film's own, kept in memory so that any of them shows at once, going either
//! way and however fast. It has a decoder of its own, at work only while
//! there's a finger.
//!
//! A frame can't be had by itself: it takes every one since the keyframe
//! before it. Going back, that's the whole way again for each. Here the way
//! is gone once, and what came out on it is kept.
use crate::{
    Time,
    chip::{Back, Frame, Shape, kernel as k},
    decode::{Decoder, Turn},
    soft::Pool,
    source::{Colour, Source},
    strip::{self, Small},
};
use std::{
    collections::BTreeMap,
    fs::File,
    io,
    ops::Range,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

const SECOND: f64 = 1e9;
/// Memory for the frames kept.
const KEPT: usize = 96 << 20;
/// The longer side of one is no more than this.
const LONG: u32 = 800;
/// How long they're kept once the finger's gone: it often comes back.
const LINGERS: Duration = Duration::from_secs(4);
/// A finger that hasn't moved for this long has stopped.
const STOPPED: Duration = Duration::from_millis(50);
/// A frame this far from its keyframe takes a while.
const FAR: Time = 250_000_000;
/// A finger this many times as fast as frames can be made is shown keyframes
/// alone.
const PASSES: f64 = 4.;
/// The share of the frames kept for where the finger's going.
const AHEAD: f64 = 0.65;

/// A frame made smaller, eight bits a sample.
pub(crate) struct Mini {
    pub(crate) shape: Shape,
    pub(crate) bytes: Vec<u8>,
}
#[derive(Default)]
struct State {
    /// Where the finger is, and how fast it goes: seconds of film a second.
    at: Time,
    speed: f64,
    back: bool,
    moved: Option<Instant>,
    on: bool,
    /// A finger's likely to come: the chip's kept at hand.
    awaited: bool,
    over: bool,
    /// By their times, each with when the next one shows.
    kept: BTreeMap<Time, (Time, Arc<Mini>)>,
    /// The last one made under the finger, as it came: the film's own size.
    whole: Option<Arc<Frame>>,
}
impl State {
    /// How fast the finger goes now: one that has stopped says nothing more.
    fn pace(&self) -> f64 {
        let still = |moved: Instant| moved.elapsed() > STOPPED;
        match self.moved.is_none_or(still) {
            true => 0.,
            false => self.speed.abs(),
        }
    }
    /// The one that shows at `at`.
    fn shows(&self, at: Time) -> Option<(Time, &Arc<Mini>)> {
        let (from, (until, mini)) = self.kept.range(..=at).next_back()?;
        (at < *until).then_some((*from, mini))
    }
    /// The first time from `at` on, or back, with no frame, as far as `to`.
    fn hole(&self, at: Time, to: Time) -> Option<Time> {
        let mut here = at;
        while (at <= to && here < to) || (at > to && here > to) {
            let Some((from, _)) = self.shows(here) else {
                return Some(here);
            };
            here = match at <= to {
                true => self.kept[&from].0,
                false => from - 1,
            };
        }
        None
    }
    fn keep(&mut self, at: Time, until: Time, mini: Arc<Mini>, most: usize) {
        self.kept.insert(at, (until, mini));
        while self.kept.len() > most {
            // The furthest from the finger.
            let first = self.kept.keys().next().map_or(0, |at| self.at - at);
            let last = self.kept.keys().next_back().map_or(0, |at| at - self.at);
            match first >= last {
                true => _ = self.kept.pop_first(),
                false => _ = self.kept.pop_last(),
            }
        }
    }
}

struct Shared {
    state: Mutex<State>,
    asked: Condvar,
}
impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|broken| broken.into_inner())
    }
}
/// The frames a player has round a finger, for its seek bar's own pictures:
/// none, until there's been one.
#[derive(Clone, Default)]
pub struct Round(Arc<Mutex<Weak<Shared>>>);
impl Round {
    /// A small picture of the frame that shows at `at`, if that's one.
    pub(crate) fn small(
        &self,
        at: Time,
        size: (u32, u32),
        colour: Colour,
        turn: u8,
    ) -> Option<Small> {
        let shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = shared.upgrade()?;
        let (from, mini) = {
            let state = shared.state();
            let (from, mini) = state.shows(at)?;
            (from, mini.clone())
        };
        let small = strip::shrunk(&mini.bytes, mini.shape, colour, turn, size);
        Some(Small { at: from, ..small })
    }
}
pub(crate) struct Reel {
    shared: Arc<Shared>,
    pool: Arc<Pool>,
}
impl Drop for Reel {
    fn drop(&mut self) {
        self.shared.state().over = true;
        self.shared.asked.notify_one();
    }
}
impl Reel {
    pub fn open(file: Arc<File>, round: &Round) -> io::Result<Self> {
        let pool = Arc::<Pool>::default();
        // Whether this computer can show them at all.
        pool.back(Some(pool.take(4096)?));
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            asked: Condvar::new(),
        });
        *round.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::downgrade(&shared);
        let of = shared.clone();
        std::thread::Builder::new()
            .name("video reel".into())
            .spawn(move || {
                // Without it, the player finds each frame by itself.
                let _ = Work::open(&file, &of).and_then(|mut work| work.run());
                of.state().over = true;
            })?;
        Ok(Reel { shared, pool })
    }
    /// The finger is at `at` now.
    pub fn near(&self, at: Time) {
        let mut state = self.shared.state();
        let now = Instant::now();
        let since = state.moved.map(|moved| now - moved);
        match since.filter(|since| *since < Duration::from_millis(150)) {
            Some(since) => {
                let took = since.as_secs_f64().max(1e-3);
                let speed = (at - state.at) as f64 / SECOND / took;
                // Over about 40 ms, so one uneven step doesn't count.
                let share = 1. - (-took / 0.04).exp();
                state.speed += (speed - state.speed) * share;
            }
            None => state.speed = 0.,
        }
        if at != state.at {
            state.back = at < state.at;
        }
        (state.at, state.moved, state.on) = (at, Some(now), true);
        self.shared.asked.notify_one();
    }
    /// A pointer's come over the bar, with the film at `at`, or gone from it:
    /// what takes time to begin is done before it's pressed.
    pub fn await_finger(&self, at: Time, comes: bool) {
        let mut state = self.shared.state();
        state.awaited = comes;
        if !state.on {
            state.at = at;
        }
        self.shared.asked.notify_one();
    }
    /// The finger's gone.
    pub fn rest(&self) {
        let mut state = self.shared.state();
        (state.on, state.speed) = (false, 0.);
        self.shared.asked.notify_one();
    }
    /// How much film the finger goes through in a moment.
    pub fn soon(&self) -> Time {
        (self.shared.state().pace() * 0.12 * SECOND) as Time
    }
    /// Whether it has the frame that shows at `at`.
    pub fn has(&self, at: Time) -> bool {
        self.shared.state().shows(at).is_some()
    }
    pub fn works(&self) -> bool {
        !self.shared.state().over
    }
    /// The time of the frame that shows at `at`, or of the nearest there is.
    pub fn nearest(&self, at: Time) -> Option<Time> {
        let state = self.shared.state();
        if let Some((from, _)) = state.shows(at) {
            return Some(from);
        }
        let before = state.kept.range(..=at).next_back().map(|(at, _)| *at);
        let after = state.kept.range(at..).next().map(|(at, _)| *at);
        let off = |one: &Time| (one - at).abs();
        before.into_iter().chain(after).min_by_key(off)
    }
    /// The frame of that time, to show.
    pub fn frame(&self, at: Time) -> io::Result<Arc<Frame>> {
        let mini = {
            let state = self.shared.state();
            if let Some(whole) = state.whole.as_ref().filter(|whole| whole.at == at) {
                return Ok(whole.clone());
            }
            let kept = state.kept.get(&at);
            kept.map(|(_, mini)| mini.clone())
                .ok_or(io::ErrorKind::NotFound)?
        };
        self.pool.frame(at, mini.shape, &mini.bytes).map(Arc::new)
    }
}

struct Work<'a> {
    shared: &'a Shared,
    source: Source,
    /// Finds keyframes, while the other goes on from where it is.
    scout: Source,
    chip: Option<Decoder>,
    /// The last frame to come out, of those the decoder is going on from.
    here: Option<Time>,
    /// The keyframe it began from.
    from: Time,
    /// It's been given the last packet there is.
    ended: bool,
    /// Seconds of film decoded a second.
    pace: f64,
    /// How many frames are kept.
    most: usize,
    /// The film's first frame.
    first: Time,
}
/// What to do next.
enum Next {
    /// The keyframe before a time: the finger's too fast for more.
    /// Or one that's near enough to it.
    Key(Time, Time),
    /// Every frame there: to where, and which of those on the way are kept.
    Fill {
        at: Time,
        until: Time,
        keep: Range<Time>,
    },
}

impl<'a> Work<'a> {
    fn open(file: &Arc<File>, shared: &'a Shared) -> io::Result<Self> {
        let source = Source::open(file.clone())?;
        let (_, shape) = shape_of(source.picture.width, source.picture.height, LONG);
        Ok(Work {
            shared,
            scout: Source::open(file.clone())?,
            chip: None,
            here: None,
            from: 0,
            ended: false,
            pace: 3.,
            most: (KEPT / (shape.chroma as usize / 2 * 3)).max(24),
            first: 0,
            source,
        })
    }
    fn frame(&self) -> Time {
        self.source.picture.frame
    }

    fn run(&mut self) -> io::Result<()> {
        loop {
            let (next, fast, round) = {
                let mut state = self.shared.state();
                loop {
                    if state.over {
                        return Ok(());
                    }
                    if !state.on && state.awaited && self.chip.is_none() {
                        let at = state.at;
                        drop(state);
                        if !self.key(at, 0)? {
                            self.chip = Some(Decoder::open(&self.source.picture)?);
                        }
                        state = self.shared.state();
                        continue;
                    }
                    if !state.on && state.awaited {
                        let waited = self.shared.asked.wait(state);
                        state = waited.unwrap_or_else(|broken| broken.into_inner());
                        continue;
                    }
                    if !state.on {
                        // The chip is let go of, for others.
                        (self.chip, self.here) = (None, None);
                        let empty = state.kept.is_empty();
                        let wait = if empty { LINGERS * 900 } else { LINGERS };
                        let waited = self.shared.asked.wait_timeout(state, wait);
                        let (again, late) = waited.unwrap_or_else(|broken| broken.into_inner());
                        state = again;
                        if late.timed_out() && !state.on {
                            state.kept.clear();
                            state.whole = None;
                        }
                        continue;
                    }
                    let fast = state.pace() > 0.8 * self.pace;
                    let round = !fast && state.shows(state.at).is_some();
                    let waits = round && Turn::Round.waits();
                    if !waits && let Some(next) = self.next(&state, fast) {
                        break (next, fast, round);
                    }
                    let wait = Duration::from_millis(if waits { 4 } else { 200 });
                    let waited = self.shared.asked.wait_timeout(state, wait);
                    state = waited.unwrap_or_else(|broken| broken.into_inner()).0;
                }
            };
            let _working = if round { Turn::Round } else { Turn::Now }.take();
            match next {
                Next::Key(at, near) => {
                    if self.key(at, near)? {
                        continue;
                    }
                    let state = self.shared.state();
                    if state.pace() > PASSES * self.pace {
                        // Frames begun here would come once it's long past.
                        let wait = Duration::from_millis(4);
                        drop(self.shared.asked.wait_timeout(state, wait));
                        continue;
                    }
                    drop(state);
                    // That one's there. Between it and the next, what can be.
                    let keep = at - self.window(AHEAD)..at + self.window(AHEAD);
                    let until = at + self.window(AHEAD) / 2;
                    self.fill(at, until, &keep, fast)?;
                }
                Next::Fill { at, until, keep } => {
                    // Far from its keyframe, that's shown on the way.
                    if !round && !self.goes_on_to(at) && at - self.scout.seek(at)? > FAR {
                        self.key(at, 0)?;
                    }
                    self.fill(at, until, &keep, fast)?;
                }
            }
        }
    }
    /// How long a share of the frames kept lasts.
    fn window(&self, share: f64) -> Time {
        (self.most as f64 * share) as Time * self.frame()
    }
    fn next(&self, state: &State, fast: bool) -> Option<Next> {
        let last = (self.source.length - self.frame()).max(self.first);
        let within = |at: Time| at.clamp(self.first, last);
        let at = within(state.at);
        if fast {
            // Where it'll be by the time there's one.
            let ahead = (state.speed * 0.04 * SECOND) as Time;
            let near = match state.pace() > PASSES * self.pace {
                true => ahead.abs(),
                false => 0,
            };
            return Some(Next::Key(within(at + ahead), near));
        }
        let (ahead, behind) = (self.window(AHEAD), self.window(1. - AHEAD - 0.05));
        let (on, back) = match state.back {
            false => (within(at + ahead), within(at - behind)),
            true => (within(at + behind), within(at - ahead)),
        };
        let keep = back..on + self.frame();
        let forward = |until: Time| {
            state.hole(at, until).map(|hole| Next::Fill {
                at: hole,
                // Not all at once: the finger may turn.
                until: (hole + (SECOND / 2.) as Time).min(until),
                keep: keep.clone(),
            })
        };
        let backward = |until: Time| {
            state.hole(at, until).map(|hole| Next::Fill {
                at: hole,
                until: hole,
                keep: keep.clone(),
            })
        };
        let here = state.shows(at).is_none().then_some(Next::Fill {
            at,
            until: at,
            keep: keep.clone(),
        });
        here.or_else(|| match state.back {
            false => forward(on).or_else(|| backward(back)),
            true => backward(back).or_else(|| forward(on)),
        })
    }

    /// Makes the keyframe before `at`; false if it's there already.
    fn key(&mut self, at: Time, near: Time) -> io::Result<bool> {
        let key = self.scout.seek_near(at, near)?;
        if self.shared.state().kept.contains_key(&key) {
            return Ok(false);
        }
        self.source.seek_near(at, near)?;
        let picture = self.source.picture.clone();
        let chip = match &mut self.chip {
            Some(chip) => chip,
            none => none.insert(Decoder::open(&picture)?),
        };
        self.here = None;
        if let Some(packet) = self.source.next()?
            && let Some(frame) = chip.alone(packet, strip::LONGEST)?
        {
            // As the file says it, to be found again by.
            self.keep(key, frame)?;
        }
        Ok(true)
    }
    fn keep(&self, at: Time, mut frame: Frame) -> io::Result<()> {
        if self.shared.state().kept.contains_key(&at) {
            return Ok(());
        }
        let mini = Arc::new(shrunk(&frame, LONG)?);
        let until = at + self.frame();
        let mut state = self.shared.state();
        if (at..until).contains(&state.at) {
            frame.at = at;
            state.whole = Some(Arc::new(frame));
        }
        state.keep(at, until, mini, self.most);
        Ok(())
    }

    /// Whether a time is a little further on than it's got to.
    fn goes_on_to(&self, at: Time) -> bool {
        let near = (0.5 * SECOND) as Time;
        self.here
            .is_some_and(|here| (here..here + near).contains(&at))
    }
    /// Makes every frame from about `at` until `until`.
    fn fill(&mut self, at: Time, until: Time, keep: &Range<Time>, fast: bool) -> io::Result<()> {
        // The finger's own frame is there already.
        let round = !fast && {
            let state = self.shared.state();
            state.shows(state.at).is_some()
        };
        // A little further on is reached by going on.
        if !self.goes_on_to(at) || self.ended || self.chip.is_none() {
            let picture = self.source.picture.clone();
            let key = self.source.seek(at)?;
            if key > at {
                self.first = self.first.max(key);
            }
            match &mut self.chip {
                Some(chip) => chip.restart()?,
                none => *none = Some(Decoder::open(&picture)?),
            }
            (self.here, self.from, self.ended) = (None, key, false);
        }
        let from = self.here;
        let (since, mut out) = (Instant::now(), 0u32);
        let mut looked = Instant::now();
        loop {
            let Some(chip) = &mut self.chip else {
                return Ok(());
            };
            while !self.ended && chip.hungry()? {
                match self.source.next()? {
                    Some(packet) => {
                        let seen = keep.contains(&packet.at);
                        chip.give(packet, seen)?;
                    }
                    None => {
                        self.ended = true;
                        chip.finish()?;
                    }
                }
            }
            let Some(frame) = chip.frame()? else {
                if chip.finished() {
                    // The last frame shows until the end, whatever that is.
                    let mut state = self.shared.state();
                    if let Some(kept) = self.here.and_then(|here| state.kept.get_mut(&here)) {
                        kept.0 = Time::MAX;
                    }
                    self.here = None;
                    return Ok(());
                }
                chip.wait(Duration::from_millis(3))?;
                if since.elapsed() > Duration::from_secs(4) && out == 0 {
                    return Err(io::Error::other("No frames"));
                }
                if self.left(fast, &mut looked)? {
                    self.here = None;
                    return Ok(());
                }
                continue;
            };
            let at = frame.at;
            self.keep(at, frame)?;
            let before = self.here.replace(at);
            out += 1;
            {
                let mut state = self.shared.state();
                if let Some(kept) = before.and_then(|before| state.kept.get_mut(&before)) {
                    kept.0 = at;
                }
            }
            if out >= 12 {
                let made = f64::from(out) * self.frame() as f64 / SECOND;
                let pace = made / since.elapsed().as_secs_f64();
                self.pace += (pace - self.pace) * 0.05;
            }
            if at > until || from.is_none() && at + self.frame() > until {
                return Ok(());
            }
            if self.left(fast, &mut looked)? || round && Turn::Round.waits() {
                return Ok(());
            }
        }
    }
    /// Whether the finger has gone where this isn't on the way to.
    fn left(&mut self, fast: bool, looked: &mut Instant) -> io::Result<bool> {
        if looked.elapsed() < Duration::from_millis(4) {
            return Ok(false);
        }
        *looked = Instant::now();
        let (finger, there) = {
            let state = self.shared.state();
            if state.over || !state.on {
                return Ok(true);
            }
            // It's come to a speed that calls for another way.
            if !fast && state.pace() > self.pace {
                return Ok(true);
            }
            (state.at, state.shows(state.at).is_some())
        };
        if there {
            return Ok(false);
        }
        // On from the same keyframe, it's on the way; or behind it, not.
        let here = self.here.unwrap_or(self.from);
        if finger < here {
            return Ok(true);
        }
        let near = finger < here + (0.3 * SECOND) as Time;
        Ok(!near && self.scout.seek(finger)? > here)
    }
}

/// By how much a picture's sides are divided for the longer to be no more than
/// `long`, and what comes of it.
pub(crate) fn shape_of(width: u32, height: u32, long: u32) -> (u32, Shape) {
    let by = width.max(height).div_ceil(long).max(1);
    let (width, height) = ((width / by).max(2) & !1, (height / by).max(2) & !1);
    let stride = width.next_multiple_of(256);
    let shape = Shape {
        width,
        height,
        stride,
        chroma: stride * height,
        deep: false,
    };
    (by, shape)
}
pub(crate) fn shrunk(frame: &Frame, long: u32) -> io::Result<Mini> {
    let (by, shape) = shape_of(frame.shape.width, frame.shape.height, long);
    let of = frame.shape;
    let mut bytes = vec![0; (shape.chroma / 2 * 3) as usize];
    frame.read(|from| {
        // Of ten bits in two bytes, the second has the first eight.
        let wide = 1 + usize::from(of.deep);
        let (by, stride) = (by as usize, shape.stride as usize);
        let (light, colour) = bytes.split_at_mut(shape.chroma as usize);
        let rows = light.chunks_exact_mut(stride).take(shape.height as usize);
        // The mean of two samples in each of two rows.
        let half = by / 2;
        for (y, row) in rows.enumerate() {
            let above = &from[y * by * of.stride as usize..];
            let below = &from[(y * by + half) * of.stride as usize..];
            for (x, out) in row[..shape.width as usize].iter_mut().enumerate() {
                let (a, b) = (x * by, x * by + half);
                let at = |x: usize| x * wide + wide - 1;
                let sum = u16::from(above[at(a)])
                    + u16::from(above[at(b)])
                    + u16::from(below[at(a)])
                    + u16::from(below[at(b)]);
                *out = (sum / 4) as u8;
            }
        }
        let rows = colour.chunks_exact_mut(stride);
        for (y, row) in rows.enumerate() {
            let from = &from[of.chroma as usize + y * by * of.stride as usize..];
            let (pairs, _) = row[..shape.width as usize].as_chunks_mut::<2>();
            for (x, out) in pairs.iter_mut().enumerate() {
                let at = x * by * 2 * wide + wide - 1;
                *out = [from[at], from[at + wide]];
            }
        }
    })?;
    Ok(Mini { shape, bytes })
}

impl Pool {
    /// A frame of `bytes`, laid out as `shape` says.
    pub(crate) fn frame(
        self: &Arc<Self>,
        at: Time,
        shape: Shape,
        bytes: &[u8],
    ) -> io::Result<Frame> {
        let mut memory = self.take(bytes.len())?;
        k::writing(&memory.shared, true)?;
        memory.bytes.bytes()[..bytes.len()].copy_from_slice(bytes);
        k::writing(&memory.shared, false)?;
        Ok(Frame {
            at,
            shape,
            buffer: memory.shared.clone(),
            key: memory.key,
            lent: Back::Pool(self.clone(), Some(memory)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(kept: &[(Time, Time)], at: Time) -> State {
        let (_, shape) = shape_of(64, 64, LONG);
        let mini = Arc::new(Mini {
            shape,
            bytes: vec![],
        });
        let kept = kept
            .iter()
            .map(|(at, until)| (*at, (*until, mini.clone())))
            .collect();
        State {
            at,
            kept,
            ..State::default()
        }
    }
    #[test]
    fn a_hole_is_found_either_way() {
        let state = state(&[(0, 10), (10, 20), (30, 40)], 12);
        assert_eq!(state.hole(12, 100), Some(20));
        assert_eq!(state.hole(12, 0), None);
        assert_eq!(state.hole(35, 0), Some(29));
        assert_eq!(state.hole(35, 38), None);
        assert_eq!(state.hole(25, 38), Some(25));
    }
    #[test]
    fn the_furthest_from_the_finger_goes_first() {
        let mut state = state(&[(0, 10), (10, 20), (20, 30)], 22);
        let mini = state.kept[&0].1.clone();
        state.keep(30, 40, mini.clone(), 3);
        assert_eq!(state.kept.keys().copied().collect::<Vec<_>>(), [10, 20, 30]);
        state.at = 9;
        state.keep(0, 10, mini, 3);
        assert_eq!(state.kept.keys().copied().collect::<Vec<_>>(), [0, 10, 20]);
    }
    #[test]
    fn a_smaller_one_has_even_sides_and_the_films_shape() {
        let (by, shape) = shape_of(3840, 2160, LONG);
        assert_eq!((by, shape.width, shape.height), (5, 768, 432));
        let (by, shape) = shape_of(1080, 1919, LONG);
        assert_eq!((by, shape.width, shape.height), (3, 360, 638));
        assert_eq!(shape_of(320, 240, LONG).0, 1);
    }
}

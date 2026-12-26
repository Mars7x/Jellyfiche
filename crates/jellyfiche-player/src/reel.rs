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
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

const SECOND: f64 = 1e9;
/// Memory for the frames kept.
const KEPT: usize = 192 << 20;
/// The longer side of one is no more than this.
const LONG: u32 = 800;
/// Of the nearest to the finger there's a sharp one too, this long at the
/// most, in memory of its own.
const SHARP: u32 = 2560;
const KEPT_SHARP: usize = 224 << 20;
/// How long they're kept once the finger's gone: it often comes back.
const LINGERS: Duration = Duration::from_secs(4);
/// A finger that hasn't moved for this long has stopped.
const STOPPED: Duration = Duration::from_millis(50);
/// The frames this far on from a finger come before the sharp one under it.
const NEAR: Time = 400_000_000;
/// An open bar shows about this much on either side of it: that's next.
const SIDES: Time = 1_000_000_000;
/// The chip has others to serve, and may refuse: it's tried again this often
/// with nothing to show for it.
const TRIES: u32 = 8;
/// A decoder that takes and gives nothing for this long has stopped.
const STUCK: Duration = Duration::from_secs(3);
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
    /// There's nothing more to make round the finger.
    whole_way: bool,
    /// By their times, each with when the next one shows.
    kept: BTreeMap<Time, (Time, Arc<Mini>)>,
    /// Those of them that are sharp.
    sharp: BTreeMap<Time, Arc<Mini>>,
    /// The last one made under the finger, or for one going by fast, as it
    /// came: the film's own size.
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
    /// The first from `at` on, until `to`, that's kept but isn't sharp.
    fn dull(&self, at: Time, to: Time) -> Option<Time> {
        let mut kept = self.kept.range(at..=to).map(|(at, _)| *at);
        kept.find(|at| !self.sharp.contains_key(at))
    }
    fn keep(&mut self, at: Time, until: Time, mini: Arc<Mini>, most: usize) {
        // Files round their times: what's left between two that follow each
        // other isn't a frame to be looked for.
        let near = (until - at) * 6 / 5;
        let next = self.kept.range(at + 1..=at + near).next();
        let until = next.map_or(until, |(next, _)| *next);
        if let Some((_, before)) = self.kept.range_mut(at - near..at).next_back() {
            before.0 = at;
        }
        self.kept.insert(at, (until, mini));
        thin_out(&mut self.kept, self.at, most);
    }
}
/// Keeps `most` of them, those nearest to `at`.
fn thin_out<T>(kept: &mut BTreeMap<Time, T>, at: Time, most: usize) {
    while kept.len() > most {
        let first = kept.keys().next().map_or(0, |first| at - first);
        let last = kept.keys().next_back().map_or(0, |last| last - at);
        match first >= last {
            true => _ = kept.pop_first(),
            false => _ = kept.pop_last(),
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
/// Says that it's over once whoever has it is done.
struct Over(Arc<Shared>);
impl Drop for Over {
    fn drop(&mut self) {
        self.0.state().over = true;
    }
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
                // Without it, however that comes, the player finds each frame
                // by itself.
                let _over = Over(of.clone());
                let _ = Work::open(&file, &of).and_then(|mut work| work.keep_on());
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
            state.whole_way = false;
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
    /// The time of the frame that shows at `at`, if it has that.
    pub fn shows(&self, at: Time) -> Option<Time> {
        self.shared.state().shows(at).map(|(at, _)| at)
    }
    /// Whether it has that and those a finger may go on to: the chip can be
    /// had for the sharp one.
    pub fn is_round(&self, at: Time) -> bool {
        let state = self.shared.state();
        state.shows(at).is_some() && (state.whole_way || state.hole(at, at + NEAR).is_none())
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
            let small = || state.kept.get(&at).map(|(_, mini)| mini);
            let kept = state.sharp.get(&at).or_else(small);
            kept.cloned().ok_or(io::ErrorKind::NotFound)?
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
    /// The keyframe it began from, and a time with no other before it.
    from: Time,
    same: Time,
    /// Frames from before this aren't kept, but for the keyframe.
    early: Time,
    /// It's been given the last packet there is.
    ended: bool,
    /// Seconds of film decoded a second.
    pace: f64,
    /// How many frames are kept, and how many sharp ones: none if the film
    /// itself is as small as the others.
    most: usize,
    most_sharp: usize,
    /// The film's first frame.
    first: Time,
    /// It has made a frame since it last began.
    made: bool,
}
/// What to do next.
enum Next {
    /// The keyframe before a time: the finger's too fast for more.
    /// Or one that's near enough to it.
    Key(Time, Time),
    /// Every frame from a time until another.
    Fill(Time, Time),
}

impl<'a> Work<'a> {
    fn open(file: &Arc<File>, shared: &'a Shared) -> io::Result<Self> {
        let source = Source::open(file.clone())?;
        let (width, height) = (source.picture.width, source.picture.height);
        let bytes = |long| {
            let (by, shape) = shape_of(width, height, long);
            (by, shape.chroma as usize / 2 * 3)
        };
        let ((small, size), (sharp, sharp_size)) = (bytes(LONG), bytes(SHARP));
        Ok(Work {
            shared,
            scout: Source::open(file.clone())?,
            chip: None,
            here: None,
            from: 0,
            same: 0,
            early: 0,
            ended: false,
            pace: 3.,
            most: (KEPT / size).max(24),
            most_sharp: match sharp < small {
                true => (KEPT_SHARP / sharp_size).max(12),
                false => 0,
            },
            first: 0,
            made: false,
            source,
        })
    }
    fn frame(&self) -> Time {
        self.source.picture.frame
    }

    /// Works, and after an error begins again.
    fn keep_on(&mut self) -> io::Result<()> {
        let mut tried = 0;
        loop {
            self.made = false;
            let Err(error) = self.run() else {
                return Ok(());
            };
            (self.chip, self.here) = (None, None);
            tried = if self.made { 1 } else { tried + 1 };
            if tried > TRIES {
                return Err(error);
            }
            std::thread::sleep(Duration::from_millis(20) * tried);
        }
    }
    fn run(&mut self) -> io::Result<()> {
        loop {
            let (next, round) = {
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
                            state.sharp.clear();
                            state.whole = None;
                        }
                        continue;
                    }
                    let fast = state.pace() > 0.8 * self.pace;
                    let round = !fast && self.is_near(&state);
                    let waits = round && Turn::Round.waits();
                    if !waits {
                        if let Some(next) = self.next(&state, fast) {
                            break (next, round);
                        }
                        state.whole_way = true;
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
                    let until = at + self.window(AHEAD) / 2;
                    self.fill(at, until, round)?;
                }
                Next::Fill(at, until) => self.fill(at, until, round)?,
            }
        }
    }
    /// How long a share of the frames kept lasts.
    fn window(&self, share: f64) -> Time {
        (self.most as f64 * share) as Time * self.frame()
    }
    /// The finger's own frame is there, and those just after.
    fn is_near(&self, state: &State) -> bool {
        let last = (self.source.length - self.frame()).max(self.first);
        let at = state.at.clamp(self.first, last);
        state.shows(at).is_some() && state.hole(at, (at + NEAR).min(last)).is_none()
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
        let forward = |until: Time| {
            // Not all at once: the finger may turn.
            let some = |hole: Time| (hole + (SECOND / 2.) as Time).min(until);
            let hole = state.hole(at, until);
            hole.map(|hole| Next::Fill(hole, some(hole)))
        };
        let backward = |until: Time| state.hole(at, until).map(|hole| Next::Fill(hole, hole));
        let here = state.shows(at).is_none().then_some(Next::Fill(at, at));
        // On from it is on the way already.
        let near = || forward(within(at + NEAR));
        let both = |back: Time, on: Time| match state.back {
            false => forward(on).or_else(|| backward(back)),
            true => backward(back).or_else(|| forward(on)),
        };
        // Those from here on may be there from before, and no longer sharp.
        let sharpen = || {
            let near = NEAR.min(self.most_sharp as Time / 3 * self.frame());
            let (from, until) = (state.shows(at)?.0, within(at + near));
            let dull = state.dull(from, until).filter(|_| near > 0)?;
            Some(Next::Fill(dull, until))
        };
        here.or_else(near)
            .or_else(sharpen)
            .or_else(|| both(within(at - SIDES).max(back), within(at + SIDES).min(on)))
            .or_else(|| both(back, on))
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
            self.keep(key, frame, true)?;
        }
        Ok(true)
    }
    /// `passed`: it's what there is to show for a finger going by.
    fn keep(&mut self, at: Time, mut frame: Frame, passed: bool) -> io::Result<()> {
        self.made = true;
        let (small, sharp) = {
            let state = self.shared.state();
            // Further off, it'd be the first to go again.
            let far = self.most_sharp as Time / 2 * self.frame();
            let sharp = (at - state.at).abs() > far || state.sharp.contains_key(&at);
            (state.kept.contains_key(&at), sharp)
        };
        if small && sharp {
            return Ok(());
        }
        let make = |there: bool, long: u32| -> io::Result<_> {
            Ok(match there {
                true => None,
                false => Some(Arc::new(shrunk(&frame, long)?)),
            })
        };
        let (mini, sharp) = (make(small, LONG)?, make(sharp, SHARP)?);
        let until = at + self.frame();
        let mut state = self.shared.state();
        if passed || (at..until).contains(&state.at) {
            frame.at = at;
            state.whole = Some(Arc::new(frame));
        }
        if let Some(sharp) = sharp {
            state.sharp.insert(at, sharp);
            let finger = state.at;
            thin_out(&mut state.sharp, finger, self.most_sharp);
        }
        if let Some(mini) = mini {
            state.keep(at, until, mini, self.most);
        }
        Ok(())
    }

    /// Whether going on from here is the soonest way to a time: it's a little
    /// further on, or there's no keyframe between.
    fn goes_on_to(&mut self, at: Time) -> io::Result<bool> {
        let near = (0.3 * SECOND) as Time;
        let Some(here) = self.here else {
            return Ok(false);
        };
        if at < here || at < here + near || at <= self.same {
            return Ok(at >= here);
        }
        let on = self.scout.seek(at)? <= here;
        if on {
            self.same = at;
        }
        Ok(on)
    }
    /// Makes every frame from about `at` until `until`, and keeps those on
    /// the way there too: they show meanwhile, and are there to go back to.
    fn fill(&mut self, at: Time, until: Time, round: bool) -> io::Result<()> {
        if self.ended || self.chip.is_none() || !self.goes_on_to(at)? {
            let picture = self.source.picture.clone();
            let key = self.source.seek(at)?;
            if key > at {
                self.first = self.first.max(key);
            }
            match &mut self.chip {
                Some(chip) => chip.restart()?,
                none => *none = Some(Decoder::open(&picture)?),
            }
            (self.here, self.from, self.ended) = (Some(key), key, false);
            self.same = at.max(key);
            self.early = at - self.window(1.);
        }
        let (since, mut out) = (Instant::now(), 0u32);
        let mut last = since;
        let mut looked = Instant::now();
        loop {
            let Some(chip) = &mut self.chip else {
                return Ok(());
            };
            while !self.ended && chip.hungry()? {
                match self.source.next()? {
                    Some(packet) => {
                        let seen = packet.at >= self.early || packet.at == self.from;
                        chip.give(packet, seen)?;
                        last = Instant::now();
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
                if last.elapsed() > STUCK {
                    return Err(io::Error::other("No frames"));
                }
                if self.left(&mut looked)? {
                    return Ok(());
                }
                continue;
            };
            let at = frame.at;
            self.keep(at, frame, false)?;
            // Nothing's missing between them, but after a keyframe kept alone.
            let before = self.here.replace(at);
            let before = before.filter(|before| *before < at && *before >= self.early);
            (out, last) = (out + 1, Instant::now());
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
            if at + self.frame() > until {
                return Ok(());
            }
            if self.left(&mut looked)? || round && Turn::Round.waits() {
                return Ok(());
            }
        }
    }
    /// Whether the finger has gone where this isn't on the way to.
    fn left(&mut self, looked: &mut Instant) -> io::Result<bool> {
        if looked.elapsed() < Duration::from_millis(4) {
            return Ok(false);
        }
        *looked = Instant::now();
        let (finger, there) = {
            let state = self.shared.state();
            if state.over || !state.on {
                return Ok(true);
            }
            (state.at, state.shows(state.at).is_some())
        };
        if there {
            return Ok(false);
        }
        // However fast it goes, what's done on the way there isn't lost.
        self.goes_on_to(finger).map(|on| !on)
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
        // These are for each frame of the film, and most of it is these.
        if by <= 2 {
            let width = shape.width as usize;
            let rows = light.chunks_exact_mut(stride).take(shape.height as usize);
            for (y, row) in rows.enumerate() {
                let above = &from[y * by * of.stride as usize..];
                let below = &from[(y * by + by / 2) * of.stride as usize..];
                let row = &mut row[..width];
                match (by, of.deep) {
                    (1, false) => row.copy_from_slice(&above[..width]),
                    (1, true) => picked::<2, 1>(above, row, |[_, a]| [a]),
                    (_, false) => halved::<2>(above, below, row),
                    (_, true) => halved::<4>(above, below, row),
                }
            }
            for (y, row) in colour.chunks_exact_mut(stride).enumerate() {
                let from = &from[of.chroma as usize + y * by * of.stride as usize..];
                let row = &mut row[..width];
                match (by, of.deep) {
                    (1, false) => row.copy_from_slice(&from[..width]),
                    (1, true) => picked::<4, 2>(from, row, |[_, a, _, b]| [a, b]),
                    (_, false) => picked::<4, 2>(from, row, |[a, b, ..]| [a, b]),
                    (_, true) => picked::<8, 2>(from, row, |[_, a, _, b, ..]| [a, b]),
                }
            }
            return;
        }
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

/// Of each `N` bytes, those `pick` takes.
fn picked<const N: usize, const M: usize>(
    from: &[u8],
    out: &mut [u8],
    pick: impl Fn([u8; N]) -> [u8; M],
) {
    let (out, _) = out.as_chunks_mut::<M>();
    for (out, from) in out.iter_mut().zip(from.as_chunks::<N>().0) {
        *out = pick(*from);
    }
}
/// The mean of two samples in each of two rows, both of `N` bytes together.
fn halved<const N: usize>(above: &[u8], below: &[u8], out: &mut [u8]) {
    let rows = above
        .as_chunks::<N>()
        .0
        .iter()
        .zip(below.as_chunks::<N>().0);
    for (out, (above, below)) in out.iter_mut().zip(rows) {
        let two = |row: &[u8; N]| u16::from(row[N / 2 - 1]) + u16::from(row[N - 1]);
        *out = ((two(above) + two(below)) / 4) as u8;
    }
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
    fn between_two_that_follow_each_other_there_is_no_hole() {
        let mut state = state(&[(0, 16), (51, 67)], 0);
        let mini = state.kept[&0].1.clone();
        state.keep(17, 33, mini.clone(), 9);
        assert_eq!(state.hole(0, 60), Some(33));
        state.keep(34, 50, mini, 9);
        assert_eq!(state.hole(0, 60), None);
        assert_eq!(state.hole(60, 0), None);
    }
    #[test]
    fn those_no_longer_sharp_are_found() {
        let mut state = state(&[(0, 10), (10, 20), (20, 30)], 0);
        assert_eq!(state.dull(0, 30), Some(0));
        for at in [0, 20] {
            state.sharp.insert(at, state.kept[&0].1.clone());
        }
        assert_eq!((state.dull(0, 30), state.dull(20, 30)), (Some(10), None));
    }
    #[test]
    fn halving_takes_the_mean_and_the_high_bytes() {
        let mut out = [0; 2];
        halved::<2>(&[10, 20, 0, 4], &[30, 40, 8, 12], &mut out);
        assert_eq!(out, [25, 6]);
        halved::<4>(
            &[9, 10, 9, 20, 9, 0, 9, 4],
            &[9, 30, 9, 40, 9, 8, 9, 12],
            &mut out,
        );
        assert_eq!(out, [25, 6]);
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

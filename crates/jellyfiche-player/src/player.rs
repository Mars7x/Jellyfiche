//! A video playing: a thread that decodes a little ahead, hands on each frame
//! when it's due by the sound's clock, and goes to an exact frame when asked.
//!
//! What it says is a [`Shown`], always the latest: whoever draws it may miss
//! one, and never has a queue of old ones to get through.
use crate::{
    Time,
    chip::Frame,
    decode::{Decoder, Turn, Working},
    mp4,
    reel::{Reel, Round},
    sound::{Song, Sound, Track},
    source::{Picture, Source},
    spread::Spread,
    subtitles::Subtitles,
};
use std::{
    collections::VecDeque,
    fs::File,
    io,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

/// Frames with whoever draws them: the one on screen, and the next.
const DRAWN: usize = 2;
/// The sound starts this long after it's asked for, at the most: past it,
/// the picture goes on without.
const SOUND: Duration = Duration::from_millis(400);
/// The picture's clock is moved to the sound's when they're this far apart;
/// closer, it's brought there bit by bit, which can't be seen.
const APART: Time = 80_000_000;
/// A finger that's stayed this long is looking at what's there.
const STAYED: Duration = Duration::from_millis(50);
/// A finger that comes after this long is another press.
const APRESS: Duration = Duration::from_millis(150);
/// What shows is left up this long after a press, rather than one that's only
/// near: the very one is mostly there by then.
const UNSURE: Duration = Duration::from_millis(250);
/// An error counts for this long towards giving up.
const MENDS: Duration = Duration::from_secs(10);
/// By then the reel has had its time to find a frame alone.
const LATE: Duration = Duration::from_secs(6);

/// What there is to show now.
#[derive(Clone, Default)]
pub struct Shown {
    pub frame: Option<Arc<Frame>>,
    /// Where it is: the frame's time, or, with sound alone, what's heard.
    pub at: Time,
    pub playing: bool,
    /// Its time goes on: it plays, and no longer waits for its sound to start.
    pub going: bool,
    /// It played to its end.
    pub ended: bool,
    /// Looking for the frame asked for.
    pub seeking: bool,
    /// The last ask to go somewhere that's been done.
    reached: u64,
    /// An ask, and the time chosen for it.
    aimed: Option<(u64, Time)>,
    /// It couldn't go on.
    pub failed: bool,
}

/// What a file is.
#[derive(Clone, Debug)]
pub struct About {
    pub picture: Option<Picture>,
    pub length: Time,
    pub tracks: Vec<Track>,
    pub song: Song,
}

/// Plays one file. Dropped, it stops, and its thread ends.
pub struct Player {
    pub about: About,
    /// What's said in it, by track.
    pub subtitles: Arc<Subtitles>,
    /// The frames round a finger on its seek bar.
    pub round: Round,
    asks: Sender<Ask>,
    /// How many times it's been asked to go somewhere.
    went: AtomicU64,
    shown: Arc<Mutex<Shown>>,
}
#[derive(Debug)]
struct Go {
    to: Time,
    exact: bool,
    within: Time,
    number: u64,
}
enum Ask {
    Play,
    Pause,
    /// To a time: exactly there, or, for a finger on its way past, near it.
    /// `within` is how far off is as good: a place on the bar is a stretch of
    /// time, and a keyframe in it shows at once.
    Go(Go),
    /// A pointer's over the bar, or no longer.
    Await(bool),
    Spread,
    Speed(f64),
    Mute(bool),
    Track(Track),
}

impl Player {
    /// Opens a video, or sound alone. `woken` is called on the player's
    /// thread whenever there's something new to show.
    pub fn open(
        file: File,
        path: &Path,
        woken: impl Fn() + Clone + Send + 'static,
    ) -> io::Result<Self> {
        let file = Arc::new(file);
        let kept = file.clone();
        let sound = Sound::open(file.clone());
        // The first frame may show a little after the start.
        let video = Video::open(&file, 0, true);
        let (video, sound) = match (video, sound) {
            (Err(error), Err(_)) => return Err(error),
            (video, sound) => (video.ok(), sound.ok()),
        };
        let heard = sound.as_ref().and_then(|sound| sound.length);
        let about = About {
            picture: video.as_ref().map(|video| video.source.picture.clone()),
            length: match &video {
                Some(video) if video.source.length > 0 => video.source.length,
                _ => heard.unwrap_or(0),
            },
            tracks: sound.as_ref().map_or(vec![], |sound| sound.tracks.clone()),
            song: sound
                .as_ref()
                .map(|sound| sound.song.clone())
                .unwrap_or_default(),
        };
        let subtitles = match &video {
            Some(video) => {
                let said = video.source.subtitles.clone();
                // One in a Matroska file is kept as it's read past instead.
                let _ = mp4::subtitles(&kept, &said);
                said.beside(path);
                said
            }
            None => Arc::default(),
        };
        let (asks, asked) = channel();
        let round = Round::default();
        let shown = Arc::<Mutex<Shown>>::default();
        let playing = Playing {
            video,
            sound,
            length: about.length,
            speed: 1.,
            file: kept.clone(),
            reel: None,
            spread: None,
            soft: false,
            round: round.clone(),
            passed: Instant::now(),
            pressed: None,
            within: 0,
            scout: None,
            turn: None,
            back: false,
            clock: Clock::Still(0),
            target: Some((0, true)),
            number: 0,
            again: false,
            missed: None,
            mended: Vec::new(),
            stuck: 0,
            seen: about.picture.is_some(),
            shown: shown.clone(),
            woken: Box::new(woken.clone()),
        };
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                // However it ends, that's known.
                let shown = playing.shown.clone();
                let run = std::panic::AssertUnwindSafe(|| playing.run(&asked));
                if std::panic::catch_unwind(run).is_err() {
                    let mut said = lock(&shown);
                    (said.failed, said.playing, said.going) = (true, false, false);
                    drop(said);
                    woken();
                }
            })?;
        Ok(Player {
            about,
            subtitles,
            round,
            asks,
            went: AtomicU64::new(0),
            shown,
        })
    }
    pub fn shown(&self) -> Shown {
        let shown = lock(&self.shown).clone();
        Shown {
            seeking: shown.frame.is_none() || shown.reached != self.went.load(Relaxed),
            ..shown
        }
    }
    pub fn play(&self) {
        self.ask(Ask::Play);
    }
    pub fn pause(&self) {
        self.ask(Ask::Pause);
    }
    /// To the frame that shows at `to`.
    pub fn go(&self, to: Time) {
        self.went(to, true, 0);
    }
    /// To what a place on the bar stands for: `to`, or a frame no further from
    /// it than `within` that shows sooner. [`Self::aimed`] says which.
    pub fn go_near(&self, to: Time, within: Time) {
        self.went(to, true, within);
    }
    /// To about `to`, as soon as can be: a finger is on its way past.
    pub fn pass(&self, to: Time) {
        self.went(to, false, 0);
    }
    /// The same, and once the finger stays, as [`Self::go_near`].
    pub fn pass_near(&self, to: Time, within: Time) {
        self.went(to, false, within);
    }
    /// The time chosen for the last place asked for, if it's another.
    pub fn aimed(&self) -> Option<Time> {
        let (number, at) = lock(&self.shown).aimed?;
        (number == self.went.load(Relaxed)).then_some(at)
    }
    fn went(&self, to: Time, exact: bool, within: Time) {
        let number = self.went.fetch_add(1, Relaxed) + 1;
        self.ask(Ask::Go(Go {
            to,
            exact,
            within,
            number,
        }));
    }
    /// A pointer's come over the seek bar, or gone from it: pressed, it has a
    /// picture sooner.
    pub fn await_finger(&self, comes: bool) {
        self.ask(Ask::Await(comes));
    }
    /// Makes small pictures of all of it, for a finger faster than any others
    /// can be made. It reads a little everywhere in the file.
    pub fn spread(&self) {
        self.ask(Ask::Spread);
    }
    pub fn speed(&self, speed: f64) {
        self.ask(Ask::Speed(speed));
    }
    pub fn mute(&self, muted: bool) {
        self.ask(Ask::Mute(muted));
    }
    pub fn track(&self, track: &Track) {
        self.ask(Ask::Track(track.clone()));
    }
    fn ask(&self, ask: Ask) {
        // Refused, its thread has stopped, and said so in what's shown.
        let _ = self.asks.send(ask);
    }
}
/// Whether the frame of `at` is one to go to from the one that's `shown`, for
/// a finger at `to`: nearer to it, unless the finger is less than `soon` from
/// coming to the one shown.
fn nearer(at: Time, shown: Time, to: Time, back: bool, soon: Time) -> bool {
    (at - to).abs() < (shown - to).abs() && !is_soon(shown, to, back, soon)
}
/// Whether a finger will soon come to what's shown.
fn is_soon(shown: Time, to: Time, back: bool, soon: Time) -> bool {
    let past = if back { to - shown } else { shown - to };
    (1..soon).contains(&past)
}
/// Of the keyframe `before` a time, and the last until a little after it, the
/// one to show for it, if either's within that.
fn nearest_key(before: Option<Time>, after: Option<Time>, to: Time, within: Time) -> Option<Time> {
    let off = |at: &Time| (at - to).abs();
    let near = before
        .into_iter()
        .chain(after)
        .filter(|at| off(at) <= within);
    near.min_by_key(off)
}
/// Whether the frame of `earliest`, of those about, shows at `at` though it's
/// later: it's the film's `first`, and there's nothing before.
fn is_first(first: Option<Time>, earliest: Time, at: Time) -> bool {
    first.is_some_and(|first| at < first && earliest <= first)
}
/// Whoever broke it left whole values behind.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// The pictures, decoded in order from a keyframe.
struct Video {
    source: Source,
    chip: Decoder,
    /// Decoded and not due yet.
    ready: VecDeque<Arc<Frame>>,
    /// The frames before the one showing, and it, last.
    behind: VecDeque<Arc<Frame>>,
    /// The latest time of a packet given since the last seek.
    given: Option<Time>,
    /// Frames from before this are decoded and not kept. It's set by a seek and
    /// stays, so that those after it are every one there is.
    early: Time,
    /// Where the last seek was to.
    sought: Option<Time>,
    /// The keyframe a seek began at, when those after it weren't kept.
    lone: Option<Time>,
    /// How many frames can be kept in all.
    room: usize,
    over: bool,
    /// The film's first frame, when that's later than the last place sought:
    /// it shows until then.
    first: Option<Time>,
    /// When something last came of its work, and it was last asked for some.
    moved: Option<Instant>,
    asked: Option<Instant>,
}
/// How long with nothing coming means nothing will.
const STUCK: Duration = Duration::from_secs(4);
impl Video {
    /// Opens a file's pictures, on the way to the one at `to`: with the video
    /// chip if it `may`.
    fn open(file: &Arc<File>, to: Time, may: bool) -> io::Result<Self> {
        let source = Source::open(file.clone())?;
        let chip = match may {
            true => Decoder::open(&source.picture)?,
            false => Decoder::soft(&source.picture)?,
        };
        let mut video = Video {
            source,
            chip,
            ready: VecDeque::new(),
            behind: VecDeque::new(),
            given: None,
            early: Time::MIN,
            sought: None,
            lone: None,
            room: 3,
            over: false,
            first: None,
            moved: None,
            asked: None,
        };
        video.seek(to)?;
        Ok(video)
    }
    fn frame(&self) -> Time {
        self.source.picture.frame
    }
    /// Nothing's come out since the last seek.
    fn cold(&self) -> bool {
        self.given.is_some() && self.ready.is_empty() && self.behind.is_empty()
    }
    /// The end of the file, and every frame of it has come out.
    fn over(&self) -> bool {
        self.chip.finished() && self.ready.is_empty()
    }
    /// Fewer frames are ready than there could be, by more than the one that
    /// has just gone.
    fn short(&self) -> bool {
        !self.over && self.ready.len() + self.behind.len() + 1 < self.room
    }
    /// The frame that shows at `at`, if it's one of those about.
    fn have(&self, at: Time) -> Option<Arc<Frame>> {
        let earliest = self.behind.front().or(self.ready.front());
        if let Some(frame) = earliest.filter(|frame| is_first(self.first, frame.at, at)) {
            return Some(frame.clone());
        }
        let next = self.behind.iter().chain(&self.ready).skip(1);
        // A frame shows until the next, but for one whose next wasn't kept.
        for (frame, next) in self.behind.iter().chain(&self.ready).zip(next) {
            if (frame.at..next.at).contains(&at) && self.lone != Some(frame.at) {
                return Some(frame.clone());
            }
        }
        let last = self.ready.back().or(self.behind.back())?;
        // Nor is there any going on from that one.
        if self.lone == Some(last.at) {
            return None;
        }
        let shows = last.at..last.at + self.frame();
        (shows.contains(&at) || self.chip.finished() && at >= last.at).then(|| last.clone())
    }
    /// Whether going on from here gets to `to`, and soon.
    fn on_the_way(&self, to: Time) -> bool {
        let last = self.ready.back().or(self.behind.back()).map(|f| f.at);
        // Of those before `early` none is kept, but for the keyframe.
        let from = match last.filter(|last| self.lone != Some(*last)) {
            Some(last) => Some(last),
            None => self.sought.map(|_| self.early),
        };
        let until = last.max(self.sought).map(|at| at + 40 * self.frame());
        let near = from.is_some_and(|from| to >= from) && until.is_some_and(|until| to < until);
        near && !self.over && to >= self.early
    }
    /// Starts again from the keyframe before `to`, unless going on from here
    /// gets there sooner.
    fn seek(&mut self, to: Time) -> io::Result<()> {
        if self.on_the_way(to) {
            return Ok(());
        }
        self.ready.clear();
        self.behind.clear();
        let key = self.source.seek(to)?;
        self.first = (key > to).then_some(key);
        self.chip.restart()?;
        self.early = to - (self.room / 2) as Time * self.frame();
        self.sought = Some(to);
        (self.given, self.lone, self.over) = (None, None, false);
        Ok(())
    }
    /// All there's room for has come, and what shows at `to` isn't among it:
    /// waiting on would be for ever.
    fn is_past(&self, to: Time) -> bool {
        let full = self.ready.len() + self.behind.len() >= self.room;
        full && self.have(to).is_none() && self.ready.front().is_some_and(|next| next.at > to)
    }
    /// From the keyframe before `to`, whatever there is.
    fn seek_afresh(&mut self, to: Time) -> io::Result<()> {
        self.sought = None;
        self.ready.clear();
        self.behind.clear();
        self.seek(to)
    }
    /// Gives the chip what it has room for, and takes what's ready.
    fn work(&mut self) -> io::Result<()> {
        let before = (self.given, self.ready.len(), self.behind.len());
        self.work_on()?;
        let full = self.ready.len() + self.behind.len() >= self.room;
        let after = (self.given, self.ready.len(), self.behind.len());
        // Asked again and again with nothing coming of it, it's stuck. Not
        // asked for a while, it had no chance to be.
        let now = Instant::now();
        let asked = self.asked.replace(now);
        if full
            || before != after
            || self.chip.is_soft()
            || self.chip.finished()
            || asked.is_none_or(|asked| now - asked > STUCK / 4)
        {
            self.moved = Some(now);
        }
        match self.moved.is_some_and(|moved| now - moved > STUCK) {
            true => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "The video chip is stuck",
            )),
            false => Ok(()),
        }
    }
    fn work_on(&mut self) -> io::Result<()> {
        while !self.over && self.chip.hungry()? {
            match self.source.next()? {
                Some(packet) => {
                    // The first is kept, to have something to show at once.
                    let seen = packet.at >= self.early || self.given.is_none();
                    let seen = seen && packet.at < self.source.until();
                    if packet.at < self.early && self.given.is_none() {
                        self.lone = Some(packet.at);
                    }
                    self.given = self.given.max(Some(packet.at));
                    self.chip.give(packet, seen)?;
                }
                None => {
                    self.over = true;
                    self.chip.finish()?;
                }
            }
        }
        while self.ready.len() + self.behind.len() < self.room {
            let Some(frame) = self.chip.frame()? else {
                break;
            };
            self.ready.push_back(Arc::new(frame));
            self.room = self.chip.spare().saturating_sub(DRAWN).max(3);
        }
        Ok(())
    }
    /// Moves on to the frame that shows at `at`; it, if that's another.
    fn turn(&mut self, at: Time) -> Option<Arc<Frame>> {
        let mut turned = None;
        while self.ready.front().is_some_and(|frame| frame.at <= at) {
            turned = self.ready.pop_front();
            self.behind.extend(turned.clone());
        }
        while self.behind.len() > self.room / 2 {
            self.behind.pop_front();
        }
        turned
    }
}

/// What time it is in the file.
#[derive(Clone, Copy, Debug)]
enum Clock {
    Still(Time),
    /// Ready to go from here, once the sound's heard, or it's been too long.
    Waiting(Time, Instant),
    Going(Time, Instant),
}

struct Playing {
    video: Option<Video>,
    sound: Option<Sound>,
    length: Time,
    speed: f64,
    file: Arc<File>,
    /// What a finger going past is shown, once one has.
    reel: Option<Reel>,
    /// And one too fast for that.
    spread: Option<Spread>,
    /// What shows is one of those.
    soft: bool,
    round: Round,
    /// When the finger last moved, and since when it's been down in one place.
    passed: Instant,
    pressed: Option<Instant>,
    /// How far off is as good, until what's best there has been looked for.
    within: Time,
    /// Finds keyframes, while the others go on from where they are.
    scout: Option<Source>,
    /// While it's going somewhere, before others that decode for the bar.
    turn: Option<Working>,
    /// Which way: to earlier frames.
    back: bool,
    clock: Clock,
    /// The time asked for and not reached yet, and whether exactly.
    target: Option<(Time, bool)>,
    /// Which ask that is.
    number: u64,
    /// It's to seek afresh once the seek before has shown something.
    again: bool,
    /// The last ask that was gone to twice, having missed it once.
    missed: Option<u64>,
    /// When it was opened again after an error.
    mended: Vec<Instant>,
    /// How often the video chip has stopped answering.
    stuck: u32,
    /// It has pictures, whether or not they're open.
    seen: bool,
    shown: Arc<Mutex<Shown>>,
    woken: Box<dyn Fn() + Send>,
}

/// How long after its end a sound that hasn't said so is over.
const SILENT: Time = 2_000_000_000;

impl Playing {
    fn run(mut self, asked: &Receiver<Ask>) {
        let mut wait = Duration::ZERO;
        loop {
            let first = match asked.recv_timeout(wait) {
                Ok(ask) => Some(ask),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // Only the last place asked for matters.
            let mut go = None;
            for ask in first.into_iter().chain(asked.try_iter()) {
                match ask {
                    Ask::Go(to) => {
                        self.number = to.number;
                        go = Some(to);
                    }
                    ask => self.does(ask),
                }
            }
            let done = match go {
                Some(go) => self.go_or_near(go),
                None => Ok(()),
            };
            match done.and_then(|()| self.step()) {
                Ok(next) => wait = next,
                Err(error) if self.mends(&error) => wait = Duration::ZERO,
                Err(_) => {
                    self.stop();
                    let number = self.number;
                    (self.target, self.turn) = (None, None);
                    self.say(|shown| (shown.failed, shown.reached) = (true, number));
                    // Until it's to go on, or go somewhere else: what's wrong
                    // may be only here, or be over by then.
                    loop {
                        let mut plays = false;
                        match asked.recv() {
                            Ok(Ask::Go(go)) => {
                                self.number = go.number;
                                self.target = Some((go.to, true));
                            }
                            Ok(Ask::Play) => plays = true,
                            Ok(ask) => {
                                self.does(ask);
                                continue;
                            }
                            Err(_) => return,
                        }
                        self.mended.clear();
                        self.stuck = 0;
                        if !self.seen || self.mend() {
                            if plays {
                                self.start();
                            }
                            break;
                        }
                        // It's still wrong.
                        self.target = None;
                        let number = self.number;
                        self.say(|shown| shown.reached = number);
                    }
                    self.say(|shown| shown.failed = false);
                    wait = Duration::ZERO;
                }
            }
        }
    }

    /// As [`Playing::mend`]; a chip that's stuck a second time is done without.
    fn mends(&mut self, error: &io::Error) -> bool {
        if error.kind() == io::ErrorKind::TimedOut {
            self.stuck += 1;
        }
        self.mend()
    }
    /// After an error, opens the pictures again and goes to where it was: the
    /// chip has others to serve, and may have had no room just then. False if
    /// that has been tried again and again.
    fn mend(&mut self) -> bool {
        if !self.seen {
            return false;
        }
        self.mended.retain(|when| when.elapsed() < MENDS);
        let to = self.target.map_or(self.now(), |(to, _)| to);
        // Closed first, for what it has of the chip.
        self.video = None;
        while self.mended.len() < 3 {
            self.mended.push(Instant::now());
            if let Ok(video) = Video::open(&self.file, to, self.stuck < 2) {
                self.video = Some(video);
                return self.go(to, true).is_ok();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    fn does(&mut self, ask: Ask) {
        match ask {
            Ask::Play => {
                if lock(&self.shown).ended {
                    // Again, from the start.
                    let _ = self.go(0, true);
                }
                self.start();
            }
            Ask::Pause => self.stop(),
            Ask::Await(comes) => {
                if comes && self.video.is_some() && self.reel.is_none() {
                    self.reel = Reel::open(self.file.clone(), &self.round).ok();
                }
                let at = self.now();
                self.reel
                    .iter()
                    .for_each(|reel| reel.await_finger(at, comes));
            }
            Ask::Spread => {
                if self.video.is_some() && self.spread.is_none() {
                    self.spread = Spread::open(self.file.clone()).ok();
                }
            }
            Ask::Speed(speed) => {
                let going = self.going();
                self.stop();
                self.speed = speed.clamp(0.1, 8.);
                if going {
                    self.start();
                }
            }
            Ask::Mute(muted) => {
                if let Some(sound) = &self.sound {
                    sound.mute(muted);
                }
            }
            Ask::Track(track) => {
                let going = self.going();
                self.stop();
                if let Some(sound) = &self.sound {
                    sound.choose(&track);
                }
                if going {
                    self.start();
                }
            }
            Ask::Go(_) => {}
        }
    }

    fn going(&self) -> bool {
        !matches!(self.clock, Clock::Still(_))
    }
    fn now(&self) -> Time {
        match self.clock {
            Clock::Still(at) | Clock::Waiting(at, _) => at,
            Clock::Going(at, since) => {
                at + (since.elapsed().as_nanos() as f64 * self.speed) as Time
            }
        }
    }
    fn start(&mut self) {
        if self.going() {
            return;
        }
        let from = self.target.map_or(self.now(), |(to, _)| to);
        self.clock = Clock::Waiting(from, Instant::now());
        if self.target.is_none() {
            self.sound_from(from);
        }
        self.say(|shown| (shown.playing, shown.ended) = (true, false));
    }
    fn sound_from(&self, from: Time) {
        if let Some(sound) = &self.sound {
            sound.play(from, self.speed);
        }
    }
    fn stop(&mut self) {
        // On the frame that shows, not between it and the next.
        let at = match &self.video {
            Some(video) if self.target.is_none() => video.behind.back().map(|frame| frame.at),
            _ => None,
        };
        self.clock = Clock::Still(at.unwrap_or(self.now()));
        if let Some(sound) = &self.sound {
            sound.pause();
        }
        self.say(|shown| (shown.playing, shown.going) = (false, false));
    }

    fn go_or_near(&mut self, go: Go) -> io::Result<()> {
        let presses = !go.exact && self.passed.elapsed() > APRESS;
        self.within = go.within;
        self.pressed = match go.exact {
            // Let go, it's still the same press.
            true => self.pressed,
            false => presses.then(Instant::now),
        };
        let to = match go.exact || presses {
            true => self.aim(go.to),
            false => go.to,
        };
        self.go(to, go.exact)
    }
    /// The time to go to for a place asked for: a keyframe's, if one's as good.
    fn aim(&mut self, to: Time) -> Time {
        let within = std::mem::take(&mut self.within);
        let Some(video) = &self.video else {
            return to;
        };
        let (frame, unordered) = (video.frame(), video.source.picture.unordered);
        if within < frame || unordered || self.target.is_none() && video.have(to).is_some() {
            return to;
        }
        if self.scout.is_none() {
            self.scout = Source::open(self.file.clone()).ok();
        }
        let Some(scout) = &mut self.scout else {
            return to;
        };
        let mut key = |to: Time| scout.seek(to).ok();
        let before = key(to);
        // One after it is only better if it's nearer.
        let less = before.map_or(within, |at| (to - at).abs().min(within));
        let Some(at) = nearest_key(before, key(to + less), to, within) else {
            return to;
        };
        // Into the frame, not where it meets the one before.
        let at = at + frame / 4;
        let number = self.number;
        self.say(|shown| shown.aimed = Some((number, at)));
        at
    }

    fn go(&mut self, to: Time, exact: bool) -> io::Result<()> {
        let last = self.length - self.video.as_ref().map_or(0, Video::frame);
        let to = to.clamp(0, last.max(0));
        if self.going() {
            // It goes on from there once it's reached.
            self.clock = Clock::Waiting(to, Instant::now());
            if let Some(sound) = &self.sound {
                sound.pause();
            }
        } else {
            self.clock = Clock::Still(to);
        }
        let before = self.target.map_or(lock(&self.shown).at, |(to, _)| to);
        if before != to {
            self.back = to < before;
        }
        self.target = Some((to, exact));
        self.again = false;
        self.turn = exact.then(|| Turn::Now.take());
        if exact {
            self.reel.iter().for_each(Reel::rest);
        } else if self.video.is_some() {
            self.passed = Instant::now();
            if self.reel.is_none() {
                self.reel = Reel::open(self.file.clone(), &self.round).ok();
            }
            self.reel.iter().for_each(|reel| reel.near(to));
        }
        let reel = self.reel.as_ref().is_some_and(Reel::works);
        if let Some(video) = &mut self.video
            && video.have(to).is_none()
            // The reel has a finger's frames, until it stays somewhere.
            && (exact || !reel)
        {
            // A finger dragging asks faster than any frame can come: each
            // seek is let show something before the next begins.
            if !exact && video.cold() {
                self.again = true;
            } else {
                video.seek(to)?;
            }
        }
        self.say(|shown| shown.ended = false);
        Ok(())
    }

    /// Does what there is to do now; how long until there's more.
    fn step(&mut self) -> io::Result<Duration> {
        const SOON: Duration = Duration::from_millis(2);
        const NEVER: Duration = Duration::from_secs(3600);
        if let Some((to, false)) = self.target
            && self.within > 0
            && self.passed.elapsed() > STAYED
        {
            // The finger stays there.
            let aimed = self.aim(to);
            if aimed != to {
                self.go(aimed, false)?;
            }
        }
        if let Some((to, exact)) = self.target {
            let Some(video) = &mut self.video else {
                self.reached(to);
                return Ok(Duration::ZERO);
            };
            let shown = lock(&self.shown).at;
            let reel = self.reel.as_ref().filter(|reel| reel.works());
            let (mut near, mut soft, reeled) = (None, false, reel.is_some());
            // A frame ahead of a finger that'll soon come to it is left up.
            let soon = reel.map_or(0, Reel::soon);
            let reels = reel.and_then(|reel| reel.nearest(to));
            let spread = self.spread.as_ref().filter(|_| !exact);
            let spreads = spread.and_then(|spread| spread.nearest(to));
            let off = |at: Time| (at - to).abs();
            let has = reel.and_then(|reel| reel.shows(to));
            if let (Some(reel), Some(at)) = (reel, has) {
                // The very one: another may begin nearer, and isn't.
                if (at != shown || self.soft) && !is_soon(shown, to, self.back, soon) {
                    near = reel.frame(at).ok();
                }
            } else if let (Some(spread), Some(at)) = (spread, spreads)
                && reels.is_none_or(|reels| off(at) < off(reels))
            {
                if nearer(at, shown, to, self.back, soon) {
                    near = spread.frame(at).ok();
                    soft = near.is_some();
                }
            } else if let (Some(reel), Some(at)) = (reel, reels)
                // The same frame, sharper.
                && (nearer(at, shown, to, self.back, soon) || self.soft && at == shown)
            {
                near = reel.frame(at).ok();
            }
            if !reeled || exact || has.is_some() && video.on_the_way(to) {
                video.work()?;
            } else if self.passed.elapsed() > STAYED
                // It has the frame sooner than the two of them would.
                && (reel.is_some_and(|reel| reel.is_round(to)) || self.passed.elapsed() > LATE)
            {
                if self.turn.is_none() {
                    self.turn = Some(Turn::Sharp.take());
                }
                video.seek(to)?;
                video.work()?;
            }
            if let Some(frame) = video.have(to) {
                video.turn(frame.at);
                let at = frame.at;
                self.show(frame);
                self.reached(at);
                return Ok(Duration::ZERO);
            }
            if exact && video.is_past(to) {
                if self.missed != Some(self.number) {
                    self.missed = Some(self.number);
                    video.seek_afresh(to)?;
                } else if let Some(next) = video.ready.front().cloned() {
                    // It isn't in the film: the next one is.
                    let at = next.at;
                    self.show(next);
                    self.reached(at);
                }
                return Ok(Duration::ZERO);
            }
            if self.again && !video.cold() {
                self.again = false;
                if let Some(frame) = video.ready.front().cloned() {
                    self.show(frame);
                }
                if let Some(video) = &mut self.video {
                    video.seek(to)?;
                }
                return Ok(Duration::ZERO);
            }
            // On the way: whatever's nearest.
            let mut on = video.turn(to).filter(|_| !exact);
            let very = near.as_ref().is_some_and(|near| Some(near.at) == has);
            if let Some(near) = near
                && (very || on.as_ref().is_none_or(|on| on.at < near.at))
            {
                on = Some(near);
            } else {
                soft = false;
            }
            // Never back the way the finger came.
            let unsure = self.pressed.is_some_and(|when| when.elapsed() < UNSURE);
            if let Some(frame) = on.filter(|_| very || !unsure)
                && (very
                    || nearer(frame.at, shown, to, self.back, soon)
                    || self.soft && !soft && frame.at == shown)
            {
                self.show(frame);
                self.soft = soft;
            }
            if self.video.as_ref().is_some_and(Video::over) {
                // Past the last frame, which is as near as can be.
                self.reached(to);
                return Ok(Duration::ZERO);
            }
            if reeled && !exact {
                return Ok(Duration::from_millis(3));
            }
            if let Some(video) = &mut self.video {
                video.chip.wait(Duration::from_millis(4))?;
            }
            return Ok(Duration::ZERO);
        }
        if let Some(video) = &mut self.video {
            video.work()?;
        }
        if let Clock::Waiting(at, since) = self.clock {
            let heard = self.sound.as_ref().map(Sound::now);
            let late = since.elapsed() > SOUND;
            match heard {
                Some(None) if !late => return Ok(SOON),
                Some(Some(heard)) => self.clock = Clock::Going(heard, Instant::now()),
                _ => self.clock = Clock::Going(at, Instant::now()),
            }
            self.say(|shown| shown.going = true);
        }
        let short = self.going() && self.video.as_ref().is_some_and(Video::short);
        if let Some(spread) = &self.spread {
            spread.short(short);
        }
        if !self.going() {
            // Some frames are still on their way, to be ready to play.
            let filling = self
                .video
                .as_ref()
                .is_some_and(|video| video.ready.is_empty() && !video.chip.finished());
            return Ok(if filling { 8 * SOON } else { NEVER });
        }
        self.keep_time();
        let now = self.now();
        let ended = match &self.video {
            Some(video) => video.over() && now >= self.last_ends(),
            // One that isn't heard at all ends too. One that is goes on, as
            // its length may only be a guess.
            None => self.sound.as_ref().is_none_or(|sound| {
                let unheard = || sound.now().is_none();
                sound.ended() || self.length > 0 && now > self.length + SILENT && unheard()
            }),
        };
        if ended {
            self.stop();
            self.say(|shown| shown.ended = true);
            return Ok(NEVER);
        }
        let Some(video) = &mut self.video else {
            self.say(|shown| shown.at = now);
            return Ok(Duration::from_millis(100));
        };
        let turned = video.turn(now);
        let due = video.ready.front().map(|frame| frame.at);
        if let Some(frame) = turned {
            self.show(frame);
        }
        Ok(match due {
            Some(due) => {
                let left = (due - now).max(0) as f64 / self.speed;
                Duration::from_nanos(left as u64)
            }
            // Behind: as soon as there's one.
            None => SOON,
        })
    }

    /// When the last frame has been up for its time.
    fn last_ends(&self) -> Time {
        let video = self.video.as_ref();
        video.map_or(0, |video| {
            video.behind.back().map_or(0, |frame| frame.at) + video.frame()
        })
    }

    /// Brings the clock to the sound's.
    fn keep_time(&mut self) {
        let Clock::Going(at, since) = self.clock else {
            return;
        };
        let Some(heard) = self.sound.as_ref().and_then(Sound::now) else {
            return;
        };
        let apart = heard - self.now();
        let by = match apart.abs() {
            APART.. => apart,
            _ => apart / 32,
        };
        self.clock = Clock::Going(at + by, since);
    }

    /// The place asked for is reached.
    fn reached(&mut self, at: Time) {
        (self.target, self.turn) = (None, None);
        if self.going() {
            self.clock = Clock::Waiting(at, Instant::now());
            self.sound_from(at);
        } else {
            self.clock = Clock::Still(at);
        }
        let number = self.number;
        self.say(|shown| (shown.reached, shown.at, shown.going) = (number, at, false));
    }
    fn show(&mut self, frame: Arc<Frame>) {
        self.soft = false;
        self.say(|shown| {
            shown.at = frame.at;
            shown.frame = Some(frame);
        });
    }
    fn say(&self, change: impl FnOnce(&mut Shown)) {
        change(&mut lock(&self.shown));
        (self.woken)();
    }
}

#[cfg(test)]
mod tests {
    use super::{is_first, nearest_key};

    #[test]
    fn a_keyframe_as_near_as_can_be_told_apart_will_do() {
        let near = |to| nearest_key(Some(100), Some(150), to, 20);
        assert_eq!(near(110), Some(100));
        assert_eq!(near(140), Some(150));
        assert_eq!(near(125), None);
        // There's none in between.
        assert_eq!(nearest_key(Some(100), Some(100), 115, 20), Some(100));
        assert_eq!(nearest_key(None, None, 5, 20), None);
    }
    #[test]
    fn only_before_the_first_frame_does_the_first_do() {
        assert!(is_first(Some(66), 66, 0));
        // Gone on from it, going back a little is a seek like any other.
        assert!(!is_first(Some(66), 900, 500));
        assert!(!is_first(Some(66), 900, 0));
        assert!(!is_first(Some(66), 66, 70));
        assert!(!is_first(None, 66, 0));
    }
}

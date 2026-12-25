//! A video or sound playing in the quick view: the player, and what the seek
//! bar shows of it.
use super::{
    film,
    scrub::Scrub,
    seek::{self, CELL_SIZE},
    trim,
};
use jellyfiche_core::watch::gvfs;
use jellyfiche_player::{
    chip::Frame,
    player::{Player, Shown},
    source::Picture,
    strip::{Small, Strip, Want},
};
use skaera::{
    Bounds, ContentMask, Corners, Pixels, RenderImage, Shapes, VideoColour, VideoFrame, Window, px,
    size, widgets::motion,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs::File,
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const SECOND: f64 = 1e9;
/// How long a small picture takes to come in over the one before it.
const COMES: Duration = Duration::from_millis(220);

/// Where the seek bar is, going on by itself while the video plays.
pub(super) struct Bar {
    at: Cell<f64>,
    since: Cell<Instant>,
    /// Seconds of video a second; nought for one that's still.
    speed: Cell<f64>,
}
impl Bar {
    pub(super) fn now(&self) -> f64 {
        // It never gets far ahead of what's been said.
        let since = self.since.get().elapsed().as_secs_f64().min(0.25);
        self.at.get() + since * self.speed.get()
    }
    pub(super) fn moving(&self) -> bool {
        self.speed.get() != 0.
    }
    fn set(&self, at: f64, speed: f64) {
        self.at.set(at);
        self.since.set(Instant::now());
        self.speed.set(speed);
    }
}

/// What changed with what the player said last.
pub(super) struct Heard {
    /// Something round the picture: the controls.
    pub(super) round: bool,
    /// The subtitles.
    pub(super) said: bool,
}

/// What it takes to play a file, opened off the window's thread.
pub(super) struct Opened {
    path: PathBuf,
    player: Player,
    strip: Option<Strip>,
    /// The small pictures of all of it, if they were kept.
    kept: Vec<(Want, Small)>,
}
/// A small picture, and since when it's been there; `None` for one that was
/// from the start.
type Came = (Arc<RenderImage>, Option<Instant>);

pub(crate) struct Playing {
    path: PathBuf,
    pub(super) player: Rc<Player>,
    pub(super) length: f64,
    pub(super) strip: Option<Strip>,
    /// The small pictures on its strip, those no longer on it, and how many
    /// there have been.
    pub(super) small: BTreeMap<Want, Came>,
    /// Those of all of it, to keep once they're all made.
    whole: BTreeMap<Want, Arc<Small>>,
    /// They're kept already.
    kept: bool,
    hovered: bool,
    /// Those that come are to fade in.
    animate: bool,
    gone: Vec<Arc<RenderImage>>,
    made: usize,
    /// How wide the strip is.
    width: f32,
    /// While it's trimmed, the small pictures are that bar's.
    pub(super) trimmed: bool,
    pub(super) bar: Rc<Bar>,
    pub(super) scrub: Scrub,
    /// It was playing when the bar was taken, and goes on once it's let go.
    resumes: bool,
    pub(super) speed: f64,
    pub(super) muted: bool,
    pub(super) track: usize,
    pub(super) last: Shown,
    /// The second, the playhead's place in half points, and the count of
    /// small pictures, last told of.
    told: (f64, i64, usize),
    /// The track of subtitles chosen, and what it says now.
    pub(super) said: Option<usize>,
    pub(super) saying: Option<String>,
    /// The frames last drawn. The chip writes over one let go of, so the one
    /// before stays until the display has moved on from it.
    drawn: Rc<RefCell<[Option<Arc<Frame>>; 3]>>,
}

impl Playing {
    /// Opens a file. `woken` is called on other threads when there's
    /// something new.
    pub(super) fn open(
        path: &Path,
        woken: impl Fn() + Clone + Send + 'static,
    ) -> io::Result<Opened> {
        let file = File::open(path)?;
        let player = Player::open(file.try_clone()?, path, woken.clone())?;
        let strip = player
            .about
            .picture
            .is_some()
            .then(|| Strip::open(file, player.round.clone(), woken).ok())
            .flatten();
        // On a phone or a share, that much isn't read unasked.
        if !gvfs(path) {
            player.spread();
        }
        let kept = match strip.is_some() {
            true => film::kept(path, player.about.length),
            false => Vec::new(),
        };
        Ok(Opened {
            path: path.to_owned(),
            player,
            strip,
            kept,
        })
    }
    pub(super) fn new(opened: Opened) -> Self {
        let Opened {
            path,
            player,
            strip,
            kept,
        } = opened;
        let length = player.about.length as f64 / SECOND;
        let frame = player
            .about
            .picture
            .as_ref()
            // Sound has none: a tenth of a second is as fine as it goes.
            .map_or(0.1, |picture| picture.frame as f64 / SECOND);
        player.play();
        let small: BTreeMap<Want, Came> = kept
            .iter()
            .filter_map(|(want, small)| Some((*want, (trim::picture(small)?, None))))
            .collect();
        Playing {
            path,
            kept: !small.is_empty(),
            whole: BTreeMap::new(),
            hovered: false,
            animate: true,
            player: Rc::new(player),
            length,
            strip,
            small,
            gone: Vec::new(),
            made: 0,
            width: 300.,
            trimmed: false,
            bar: Rc::new(Bar {
                at: Cell::new(0.),
                since: Cell::new(Instant::now()),
                speed: Cell::new(0.),
            }),
            scrub: Scrub::new(length, frame),
            resumes: false,
            speed: 1.,
            muted: false,
            track: 0,
            last: Shown::default(),
            told: (0., 0, 0),
            said: None,
            saying: None,
            drawn: Rc::default(),
        }
    }
    pub(super) fn picture(&self) -> Option<&Picture> {
        self.player.about.picture.as_ref()
    }
    /// The picture's size, the right way up.
    pub(super) fn upright(&self) -> Option<(f32, f32)> {
        self.picture().map(upright)
    }
    pub(super) fn frame(&self) -> f64 {
        self.picture()
            .map_or(0.1, |picture| picture.frame as f64 / SECOND)
    }
    /// It plays, or goes on once the bar is let go.
    pub(super) fn plays(&self) -> bool {
        match self.scrub.held() {
            true => self.resumes,
            false => self.last.playing,
        }
    }

    /// Takes what the player says now. Whether more than the frame changed:
    /// what's round it is to be drawn again too.
    pub(super) fn heard(&mut self) -> Heard {
        let shown = self.player.shown();
        // Until it has come to where a finger let go, what shows may be from
        // further on, and the bar stays.
        let comes = shown.seeking && self.picture().is_some();
        if !self.scrub.held() && !comes {
            self.scrub.follow(shown.at as f64 / SECOND);
            let speed = match shown.playing && !shown.seeking {
                true => self.speed,
                false => 0.,
            };
            self.bar.set(self.scrub.at(), speed);
        }
        let changed = (shown.playing, shown.ended, shown.failed)
            != (self.last.playing, self.last.ended, self.last.failed)
            || shown.frame.is_some() != self.last.frame.is_some()
            // Still, its time may be told to the frame.
            || !shown.playing && shown.at != self.last.at;
        self.last = shown;
        self.gather();
        let said = self.say();
        // Against what was said last, not a moment ago: the bar goes on by
        // itself, and may have passed into another second since.
        let place = (self.scrub.place() * 2.).round() as i64;
        let told = (self.bar.now().floor(), place, self.made);
        let round = changed || self.told != told;
        self.told = told;
        Heard { round, said }
    }
    /// What the subtitles say now; whether that's something else.
    fn say(&mut self) -> bool {
        let subtitles = &self.player.subtitles;
        let now = self
            .said
            .and_then(|track| subtitles.at(track, self.last.at));
        let changed = now != self.saying;
        self.saying = now;
        changed
    }
    /// The next track of subtitles, then none, then round again.
    pub(super) fn next_said(&mut self) {
        let next = self.said.map_or(0, |track| track + 1);
        self.said = (next < self.player.subtitles.names().len()).then_some(next);
        self.say();
    }
    /// The strip is this wide.
    pub(super) fn measure(&mut self, width: f32) {
        if self.width != width {
            self.width = width;
            self.scrub.measure(width.into());
            self.gather();
        }
    }
    /// Asks for the small pictures that are to be seen, and takes those
    /// there are.
    fn gather(&mut self) {
        let Some(strip) = self.strip.as_ref().filter(|_| !self.trimmed) else {
            return;
        };
        let of = |window: (f64, f64)| {
            let cells = seek::cells(window, self.length, self.width);
            // Further apart than keyframes mostly are, those do.
            let exact = window.1 / f64::from(self.width / seek::CELL) < 1.;
            cells.into_iter().map(move |cell| Want {
                at: (cell.at * SECOND) as i64,
                exact,
                size: CELL_SIZE,
            })
        };
        let window = self.scrub.window();
        let mut wants: Vec<Want> = Vec::new();
        // As it opens there'd be others for each frame of it.
        if window != (0., self.length) && self.scrub.held() && self.scrub.settled() {
            wants.extend(of(window));
        }
        let (length, frame) = self
            .player
            .about
            .picture
            .as_ref()
            .map_or((0, 1), |picture| (self.player.about.length, picture.frame));
        let short = film::is_short(length, frame);
        wants.extend(film::wants(length, false));
        if short && !self.kept {
            wants.extend(film::wants(length, true));
        }
        for want in &wants {
            if !self.small.contains_key(want)
                && let Some(small) = strip.wanted(want)
                && let Some(image) = trim::picture(&small)
            {
                self.small.insert(*want, (image, Some(motion::now())));
                self.made += 1;
                if !self.kept {
                    self.whole.insert(*want, small);
                }
            }
        }
        let missing = |want: &&Want| !self.small.contains_key(want);
        strip.want(wants.iter().filter(missing).copied().collect());
        if !self.kept {
            let last = film::wants(length, short);
            if last.iter().all(|want| self.whole.contains_key(want)) {
                self.kept = true;
                let mut all = std::mem::take(&mut self.whole);
                all.retain(|want, _| last.contains(want));
                let (path, all) = (self.path.clone(), all.into_values().collect::<Vec<_>>());
                let keep = move || film::keep(&path, &all);
                // Unkept, they're made again the next time.
                let _ = std::thread::Builder::new()
                    .name("strip keeper".into())
                    .spawn(keep);
            }
        }
        // Until it has closed, those it was open on are still seen.
        if self.scrub.settled() {
            // The very frames of a short one stay once they're kept.
            let whole = |want: &Want| film::wants(length, want.exact).contains(want);
            let far = |want: &Want, _: &mut Came| !wants.contains(want) && !(short && whole(want));
            let far = self.small.extract_if(.., far).map(|(_, (image, _))| image);
            self.gone.extend(far);
        }
    }
    /// The small pictures nearest a time, of those there are, and how far in
    /// each has come: what's there already, and the one coming in over it.
    pub(super) fn nearest(&self, at: f64) -> Vec<(Arc<RenderImage>, f32)> {
        let at = (at * SECOND) as i64;
        let near = |(want, _): &(&Want, &Came)| ((want.at - at).abs(), !want.exact);
        let (mut before, mut last) = (None, None);
        for (want, came) in &self.small {
            let (one, seen) = ((want, came), self.seen(came));
            let nearer =
                |than: Option<(&Want, &Came)>| than.is_none_or(|than| near(&one) < near(&than));
            if seen >= 1. && nearer(before) {
                before = Some(one);
            }
            if nearer(last) {
                last = Some(one);
            }
        }
        let coming = last.filter(|(_, came)| self.seen(came) < 1.);
        let both = before.into_iter().chain(coming);
        both.map(|(_, came)| (came.0.clone(), self.seen(came)))
            .collect()
    }
    /// How far a small picture has come in, from 0 to 1.
    fn seen(&self, (_, since): &Came) -> f32 {
        match since {
            Some(since) if self.animate => {
                (motion::elapsed(*since).as_secs_f32() / COMES.as_secs_f32()).min(1.)
            }
            _ => 1.,
        }
    }
    /// The small pictures no longer wanted.
    pub(super) fn stale(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.gone)
    }

    pub(super) fn toggle(&mut self) {
        match self.last.playing {
            true => self.player.pause(),
            false => self.player.play(),
        }
    }
    /// A finger comes down at `x` on the strip, and takes the playhead from
    /// within `reach`.
    pub(super) fn press(&mut self, x: f64, reach: f64) {
        if !self.scrub.held() {
            self.resumes = self.last.playing;
        }
        if self.last.playing {
            self.player.pause();
        }
        self.scrub.press(x, reach, Instant::now());
        // The frames round here are made before it's moved.
        self.moved();
    }
    /// A pointer is over the bar, or isn't.
    pub(super) fn hover(&mut self, over: bool) {
        if std::mem::replace(&mut self.hovered, over) != over {
            self.player.await_finger(over);
        }
    }
    pub(super) fn drag(&mut self, x: f64) {
        self.scrub.drag(x, Instant::now());
        self.moved();
    }
    pub(super) fn release(&mut self) {
        // A place on the strip says no more than what a point of it shows.
        let within = self.scrub.window().1 / f64::from(self.width.max(1.));
        self.scrub.release(Instant::now());
        self.bar.set(self.scrub.at(), 0.);
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        let plays = std::mem::take(&mut self.resumes);
        self.player.settle(to, (within * SECOND) as i64, plays);
        if plays {
            self.player.play();
        }
        self.gather();
    }
    /// Goes on with what the strip does by itself; whether there's more.
    pub(super) fn run_on(&mut self, animate: bool) -> bool {
        let (was, settled) = (self.scrub.at(), self.scrub.settled());
        let on = self.scrub.step(Instant::now(), animate);
        self.animate = animate;
        let on = on || self.small.values().any(|came| self.seen(came) < 1.);
        if self.scrub.held() && self.scrub.at() != was {
            self.moved();
        } else if self.scrub.settled() != settled {
            self.gather();
        }
        on
    }
    /// Shows the frame at `to`, a start or an end being chosen: exactly, or
    /// one near it as a finger goes past.
    pub(super) fn look(&mut self, to: f64, exactly: bool) {
        self.scrub.go(to);
        self.bar.set(self.scrub.at(), 0.);
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        match exactly {
            true => self.player.go(to),
            false => self.player.pass(to),
        }
    }
    /// By `frames` on, or back.
    pub(super) fn step(&mut self, frames: i32) {
        if self.last.playing {
            self.player.pause();
        }
        self.go(self.scrub.at() + f64::from(frames) * self.frame());
    }
    pub(super) fn go(&mut self, to: f64) {
        self.scrub.go(to);
        self.bar.set(self.scrub.at(), 0.);
        self.player
            .go(((self.scrub.at() + self.frame() / 4.) * SECOND) as i64);
    }
    /// The bar has moved under a finger: the video goes along.
    fn moved(&mut self) {
        self.bar.set(self.scrub.at(), 0.);
        // Into the frame, as its start may be rounded to the one before.
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        self.player.pass(to);
        self.gather();
    }
    pub(super) fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
        self.player.speed(speed);
    }
    pub(super) fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.player.mute(muted);
    }
    pub(super) fn set_track(&mut self, track: usize) {
        if let Some(chosen) = self.player.about.tracks.get(track) {
            self.track = track;
            self.player.track(chosen);
        }
    }

    /// The frame it's at, to show while it's closed. None while it's still on
    /// its way somewhere: what shows is from somewhere else.
    pub(super) fn still(&self) -> Option<Still> {
        let shown = self.player.shown();
        let frame = shown.frame.filter(|_| !shown.seeking)?;
        let picture = self.picture()?.clone();
        Some(Still { frame, picture })
    }
    /// It has come to where it was sent, or a finger has it.
    pub(super) fn is_there(&self) -> bool {
        self.last.frame.is_some() && (!self.last.seeking || self.scrub.held())
    }

    /// Paints the frame that shows into `area`: all of it, or, `filled`,
    /// covering it. It's painted by itself as others come.
    pub(super) fn paint(
        &self,
        area: Bounds<Pixels>,
        corners: Corners<Pixels>,
        filled: bool,
        w: &mut Window,
    ) {
        let Some((width, height)) = self.upright() else {
            return;
        };
        let (across, down) = (
            f32::from(area.size.width) / width,
            f32::from(area.size.height) / height,
        );
        let scale = match filled {
            true => across.max(down),
            false => across.min(down),
        };
        let place = Bounds::centered_at(area.center(), size(px(width * scale), px(height * scale)));
        // Covering its area, it's cut to it, corners and all.
        let mask = ContentMask {
            bounds: area,
            corner_radii: corners,
            corner_bounds: area,
        };
        self.paint_at(place, Corners::default(), 0., Some(mask), w);
    }
    /// Paints the frame that shows at `place`, then turned about its middle
    /// by `angle`, in radians clockwise.
    pub(super) fn paint_at(
        &self,
        place: Bounds<Pixels>,
        corners: Corners<Pixels>,
        angle: f32,
        mask: Option<ContentMask<Pixels>>,
        w: &mut Window,
    ) {
        let Some(picture) = self.picture().cloned() else {
            return;
        };
        let (player, drawn) = (self.player.clone(), self.drawn.clone());
        let live = move |shapes: &mut Shapes| {
            let Some(frame) = player.shown().frame else {
                return;
            };
            {
                let mut drawn = drawn.borrow_mut();
                if drawn[0]
                    .as_ref()
                    .is_none_or(|last| !Arc::ptr_eq(last, &frame))
                {
                    drawn.rotate_right(1);
                    drawn[0] = Some(frame.clone());
                }
            }
            let frame = VideoFrame {
                angle,
                ..as_drawn(&frame, &picture)
            };
            shapes.paint_video(place, corners, frame);
        };
        w.with_content_mask(mask, |w| w.paint_live(live));
    }
}

fn upright(picture: &Picture) -> (f32, f32) {
    let (width, height) = (picture.width as f32, picture.height as f32);
    match picture.turn % 2 {
        0 => (width, height),
        _ => (height, width),
    }
}
/// The frame a video was left at, with its player closed.
pub(super) struct Still {
    frame: Arc<Frame>,
    picture: Picture,
}
impl Still {
    /// Paints it whole in `area`, as [`Playing::paint`] does.
    pub(super) fn paint(&self, area: Bounds<Pixels>, w: &mut Window) {
        let (width, height) = upright(&self.picture);
        let scale = (f32::from(area.size.width) / width).min(f32::from(area.size.height) / height);
        let place = Bounds::centered_at(area.center(), size(px(width * scale), px(height * scale)));
        let (frame, picture) = (self.frame.clone(), self.picture.clone());
        w.paint_live(move |shapes: &mut Shapes| {
            shapes.paint_video(place, Corners::default(), as_drawn(&frame, &picture));
        });
    }
}
fn as_drawn(frame: &Frame, picture: &Picture) -> VideoFrame {
    let shape = frame.shape;
    let colour = picture.colour;
    VideoFrame {
        fd: frame.buffer.clone(),
        key: frame.key,
        width: shape.width,
        height: shape.height,
        planes: [(0, shape.stride), (shape.chroma, shape.stride)],
        deep: shape.deep,
        modifier: 0,
        colour: VideoColour {
            primaries: colour.primaries,
            transfer: colour.transfer,
            matrix: colour.matrix,
            full: colour.full,
            peak: None,
        },
        turn: picture.turn,
        angle: 0.,
    }
}

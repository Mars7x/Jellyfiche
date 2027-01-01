//! A video or sound playing in the quick view: the player, and what the seek
//! bar shows of it.
use super::scrub::Scrub;
#[cfg(target_os = "ios")]
use crate::playback::{Opened, Picture, Player, Shown};
#[cfg(target_os = "ios")]
type Frame = skaera::RenderImage;
#[cfg(not(target_os = "ios"))]
use jellyfiche_core::watch::gvfs;
#[cfg(not(target_os = "ios"))]
use jellyfiche_player::{
    chip::Frame,
    player::{Player, Shown},
    source::Picture,
    strip::Strip,
};
use skaera::widgets::motion::{self, Fade};
#[cfg(not(target_os = "ios"))]
use skaera::{
    Bounds, ContentMask, Corners, Pixels, Shapes, VideoColour, VideoFrame, Window, px, size,
};
use std::{cell::Cell, io, path::Path, rc::Rc, sync::Arc, time::Instant};
#[cfg(not(target_os = "ios"))]
use std::{cell::RefCell, fs::File};

const SECOND: f64 = 1e9;

/// How far off the seek bar may be, in seconds, before it's put right at once,
/// and how much of what it's off by is made up with each frame.
const STRAYS: f64 = 0.15;
const LEANS: f64 = 0.06;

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
    /// It's told a frame's time as the frame shows, which is now a little
    /// early and now late: going on evenly, it only leans to that.
    fn follow(&self, at: f64, speed: f64) {
        let (now, evenly) = (self.now(), self.speed.get() == speed && speed != 0.);
        let off = at - now;
        match evenly && off.abs() < STRAYS * speed {
            true => self.set(now + off * LEANS, speed),
            false => self.set(at, speed),
        }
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
#[cfg(not(target_os = "ios"))]
pub(super) struct Opened {
    player: Player,
    strip: Option<Strip>,
    spreads: bool,
}

/// How something's set to play: kept while it's closed, as it's gone by.
#[derive(Clone, Copy)]
pub(super) struct Set {
    speed: f64,
    muted: bool,
    track: usize,
    said: Option<usize>,
}

pub(crate) struct Playing {
    pub(super) player: Rc<Player>,
    pub(super) length: f64,
    /// Makes the small pictures it's trimmed on.
    #[cfg(not(target_os = "ios"))]
    pub(super) strip: Option<Strip>,
    /// How loud a sound is along its length, and that coming in.
    wave: Option<(Arc<[f32]>, Fade)>,
    hovered: bool,
    pub(super) bar: Rc<Bar>,
    pub(super) scrub: Scrub,
    /// It was playing when the bar was taken, and goes on once it's let go.
    resumes: bool,
    /// It plays once it's out of the folder, which that would slow. So until
    /// it's heard to.
    awaits: bool,
    /// Small pictures of all of it are still to be made. On a phone or a
    /// share, that much isn't read unasked.
    #[cfg(not(target_os = "ios"))]
    spreads: bool,
    pub(super) speed: f64,
    pub(super) muted: bool,
    pub(super) track: usize,
    pub(super) last: Shown,
    /// The second, and the playhead's place in half points unless it glides,
    /// last told of.
    told: (f64, i64),
    /// The track of subtitles chosen, and what it says now.
    pub(super) said: Option<usize>,
    pub(super) saying: Option<String>,
    /// The frames last drawn. The chip writes over one let go of, so the one
    /// before stays until the display has moved on from it.
    #[cfg(not(target_os = "ios"))]
    drawn: Rc<RefCell<[Option<Arc<Frame>>; 3]>>,
}

impl Playing {
    /// Opens a file. `woken` is called on other threads when there's
    /// something new.
    #[cfg(target_os = "ios")]
    pub(super) fn open(
        path: &Path,
        woken: impl Fn() + Clone + Send + 'static,
    ) -> io::Result<Opened> {
        Opened::open(path, woken)
    }
    #[cfg(not(target_os = "ios"))]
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
        Ok(Opened {
            player,
            strip,
            spreads: !gvfs(path),
        })
    }
    pub(super) fn new(opened: Opened) -> Self {
        #[cfg(target_os = "ios")]
        let player = Player::new(opened);
        #[cfg(not(target_os = "ios"))]
        let Opened {
            player,
            strip,
            spreads,
        } = opened;
        let length = player.about.length as f64 / SECOND;
        let frame = player
            .about
            .picture
            .as_ref()
            // Sound has none: a tenth of a second is as fine as it goes.
            .map_or(0.1, |picture| picture.frame as f64 / SECOND);
        Playing {
            wave: None,
            hovered: false,
            player: Rc::new(player),
            length,
            #[cfg(not(target_os = "ios"))]
            strip,
            bar: Rc::new(Bar {
                at: Cell::new(0.),
                since: Cell::new(Instant::now()),
                speed: Cell::new(0.),
            }),
            scrub: Scrub::new(length, frame),
            resumes: false,
            awaits: false,
            #[cfg(not(target_os = "ios"))]
            spreads,
            speed: 1.,
            muted: false,
            track: 0,
            last: Shown::default(),
            told: (0., 0),
            said: None,
            saying: None,
            #[cfg(not(target_os = "ios"))]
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
    /// The bar goes on by itself. A sound's own shape is drawn again instead.
    fn glides(&self) -> bool {
        self.bar.moving() && !self.scrub.held() && self.wave.is_none()
    }
    /// How loud a sound is along its length, once that's known, and how far
    /// that has come in.
    pub(super) fn wave(&self) -> (Option<&[f32]>, f32) {
        match &self.wave {
            Some((wave, came)) => (Some(wave), came.sample().0),
            None => (None, 0.),
        }
    }
    pub(super) fn set_wave(&mut self, wave: Arc<[f32]>, animate: bool) {
        let mut came = Fade::new(motion::LOAD, 0.);
        came.head_for(1., animate);
        self.wave = Some((wave, came));
    }
    /// How far along a bar `width` wide the playhead is, and whether it's
    /// going on: for what's drawn as it goes, with nothing else drawn again.
    pub(super) fn head(&self, width: f32) -> impl Fn() -> (f32, bool) + Clone + use<> {
        let (bar, place) = (self.bar.clone(), self.scrub.place() as f32);
        let (glides, scrub) = (self.glides(), self.scrub.clone());
        move || {
            let (off, back) = scrub.astray(Instant::now());
            let (at, moving) = match glides {
                true => (scrub.share(bar.now()) as f32 * width, bar.moving()),
                false => (place, false),
            };
            (at + off as f32, moving || back)
        }
    }
    /// A sound that says what it's called, or who it's by.
    pub(super) fn is_named(&self) -> bool {
        let song = &self.player.about.song;
        song.title.is_some() || song.artist.is_some()
    }
    /// Some seconds on, or back, playing on from there.
    pub(super) fn skip(&mut self, seconds: f64) {
        self.go(self.scrub.at() + seconds);
    }
    /// How many seconds of it are left.
    pub(super) fn left(&self) -> f64 {
        match self.scrub.is_last() {
            true => 0.,
            false => (self.length - self.bar.now()).max(0.),
        }
    }
    /// It plays, or goes on once the bar is let go.
    pub(super) fn plays(&self) -> bool {
        match self.scrub.held() {
            true => self.resumes,
            false => self.last.playing || self.awaits,
        }
    }
    /// It's to play, as soon as it's told to [`Self::begin`].
    pub(super) fn await_landing(&mut self) {
        self.awaits = true;
    }
    /// It's as good as out of the folder.
    pub(super) fn begin(&mut self) {
        if self.awaits {
            self.player.play();
        }
    }
    /// Has the small pictures of all of it made, unless they are.
    pub(super) fn spread(&mut self) {
        #[cfg(not(target_os = "ios"))]
        if std::mem::take(&mut self.spreads) {
            self.player.spread();
        }
    }
    #[cfg(test)]
    pub(super) fn awaits(&self) -> bool {
        self.awaits
    }

    /// Takes what the player says now. Whether more than the frame changed:
    /// what's round it is to be drawn again too.
    pub(super) fn heard(&mut self) -> Heard {
        self.hear(self.player.shown())
    }
    fn hear(&mut self, shown: Shown) -> Heard {
        let glided = self.glides();
        // Until it has come to where a finger let go, what shows may be from
        // further on, and the bar stays.
        let comes = shown.seeking && self.picture().is_some();
        if (self.scrub.held() || comes)
            && let Some(at) = self.player.aimed()
        {
            self.scrub.aim(at as f64 / SECOND);
            self.bar.set(self.scrub.at(), 0.);
        }
        if !self.scrub.held() && !comes {
            self.scrub.follow(shown.at as f64 / SECOND);
            // While it waits for its sound, neither does the bar go.
            let speed = match shown.going && !shown.seeking {
                true => self.speed,
                false => 0.,
            };
            self.bar.follow(self.scrub.at(), speed);
            if shown.ended {
                self.scrub.set_last(true);
            }
        }
        let changed = (shown.playing, shown.ended, shown.failed)
            != (self.last.playing, self.last.ended, self.last.failed)
            || shown.frame.is_some() != self.last.frame.is_some()
            // It sets off a moment after it's told to play, and only what's
            // drawn from then on goes along with it.
            || self.glides() != glided
            // Still, its time may be told to the frame.
            || !shown.playing && shown.at != self.last.at;
        self.awaits &= !shown.playing && !shown.failed;
        self.last = shown;
        #[cfg(not(target_os = "ios"))]
        let said = self.say();
        #[cfg(target_os = "ios")]
        let said = false;
        // Against what was said last, not a moment ago: the bar goes on by
        // itself, and may have passed into another second since.
        let place = match self.glides() {
            true => 0,
            false => (self.scrub.place() * 2.).round() as i64,
        };
        let told = (self.bar.now().floor(), place);
        let round = changed || self.told != told;
        self.told = told;
        Heard { round, said }
    }
    /// What the subtitles say now; whether that's something else.
    #[cfg(not(target_os = "ios"))]
    fn say(&mut self) -> bool {
        let subtitles = &self.player.subtitles;
        let now = self
            .said
            .and_then(|track| subtitles.at(track, self.last.at));
        let changed = now != self.saying;
        self.saying = now;
        changed
    }
    #[cfg(not(target_os = "ios"))]
    pub(super) fn set_said(&mut self, track: Option<usize>) {
        self.said = track;
        self.say();
    }
    /// The bar is this wide.
    pub(super) fn measure(&mut self, width: f32) {
        self.scrub.measure(width.into());
    }

    pub(super) fn toggle(&mut self) {
        // Not begun yet, it doesn't.
        match std::mem::take(&mut self.awaits) || self.last.playing {
            true => self.player.pause(),
            false => {
                self.scrub.set_last(false);
                self.player.play();
            }
        }
    }
    pub(super) fn park(&mut self) {
        self.awaits = false;
        self.resumes = false;
        self.last.playing = false;
        self.player.pause();
        if self.scrub.held() {
            self.scrub.cancel();
            self.go(self.scrub.at());
        }
    }
    fn pause(&mut self) {
        if std::mem::take(&mut self.awaits) || self.last.playing {
            self.player.pause();
        }
    }
    /// Something takes hold of it: it waits, and goes on once it's let go.
    fn hold(&mut self) {
        if !self.scrub.held() {
            self.resumes = self.last.playing || self.awaits;
        }
        self.spread();
        self.pause();
    }
    /// The bar's pressed at `x`, by something that takes the handle from this
    /// far.
    pub(super) fn press(&mut self, (x, up): (f32, f32), reach: f64) {
        self.hold();
        self.scrub.press(x.into(), up.into(), reach, Instant::now());
        self.moved();
    }
    /// It's dragged to `x` along the bar, and `up` from it.
    pub(super) fn drag(&mut self, (x, up): (f32, f32)) {
        let was = (self.scrub.at(), self.scrub.within());
        self.scrub.drag(x.into(), up.into());
        if (self.scrub.at(), self.scrub.within()) != was {
            self.moved();
        }
    }
    /// Pushed past the bar's end, it runs on. Whether it still does.
    pub(super) fn run(&mut self) -> bool {
        let (was, runs) = (self.scrub.at(), self.scrub.runs());
        self.scrub.run(Instant::now());
        if self.scrub.at() != was {
            self.moved();
        }
        runs
    }
    /// Two fingers on a touchpad take hold of it, in a view this wide.
    pub(super) fn take(&mut self, room: f32) {
        self.hold();
        self.scrub.take(room.into(), Instant::now());
        // The frames round here are made before it's moved.
        self.moved();
    }
    /// They've moved it so many points on.
    pub(super) fn slide(&mut self, by: f32) {
        let was = self.scrub.at();
        self.scrub.slide(by.into(), Instant::now());
        if self.scrub.at() != was {
            self.moved();
        }
    }
    /// A pointer is over the bar, or isn't. Whether that's news.
    pub(super) fn hover(&mut self, over: bool) -> bool {
        let news = std::mem::replace(&mut self.hovered, over) != over;
        #[cfg(not(target_os = "ios"))]
        if news {
            self.player.await_finger(over);
        }
        news
    }
    pub(super) fn release(&mut self) {
        let within = self.within();
        self.scrub.release(Instant::now());
        self.bar.set(self.scrub.at(), 0.);
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        let plays = std::mem::take(&mut self.resumes);
        self.player.go_near(to, within);
        if plays {
            self.player.play();
        }
    }
    /// The stretch of time a point stands for now: any frame of it is as right
    /// as another.
    fn within(&self) -> i64 {
        (self.scrub.within() * SECOND) as i64
    }
    /// A notch of the wheel: a frame, or a second of sound.
    pub(super) fn notch(&mut self, on: bool) {
        let by = if on { 1 } else { -1 };
        match self.picture() {
            Some(_) => self.step(by),
            None => self.go(self.scrub.at() + f64::from(by)),
        }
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
        self.pause();
        self.go(self.scrub.at() + f64::from(frames) * self.frame());
    }
    pub(super) fn go(&mut self, to: f64) {
        self.scrub.go(to);
        self.bar.set(self.scrub.at(), 0.);
        self.player
            .go(((self.scrub.at() + self.frame() / 4.) * SECOND) as i64);
    }
    /// It has been moved: what shows goes along.
    fn moved(&mut self) {
        self.bar.set(self.scrub.at(), 0.);
        // Into the frame, as its start may be rounded to the one before.
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        self.player.pass_near(to, self.within());
    }
    pub(super) fn as_set(&self) -> Set {
        Set {
            speed: self.speed,
            muted: self.muted,
            track: self.track,
            said: self.said,
        }
    }
    /// As it was before it was closed.
    pub(super) fn set(&mut self, set: Set) {
        self.set_muted(set.muted);
        if set.speed != self.speed {
            self.set_speed(set.speed);
        }
        #[cfg(not(target_os = "ios"))]
        if set.track != self.track {
            self.set_track(set.track);
        }
        self.said = set.said;
    }
    pub(super) fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
        self.player.speed(speed);
    }
    pub(super) fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.player.mute(muted);
    }
    #[cfg(not(target_os = "ios"))]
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
    #[cfg(not(target_os = "ios"))]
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
    #[cfg(not(target_os = "ios"))]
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
    pub(super) frame: Arc<Frame>,
    picture: Picture,
}
#[cfg(not(target_os = "ios"))]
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
#[cfg(not(target_os = "ios"))]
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

#[cfg(test)]
mod tests {
    use super::*;

    /// It's told to play a moment before it goes, and what's drawn is only
    /// drawn again when that's said.
    #[cfg(feature = "ui-tests")]
    #[test]
    fn the_bar_is_drawn_again_as_it_sets_off() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Silence.wav");
        std::fs::write(&path, crate::ui_tests::quick::silence()).unwrap();
        let mut playing = Playing::new(Playing::open(&path, || {}).unwrap());
        let mut told = Shown::default();
        told.playing = true;
        assert!(playing.hear(told.clone()).round);
        assert!(!playing.hear(told.clone()).round && !playing.head(100.)().1);
        told.going = true;
        assert!(playing.hear(told.clone()).round && playing.head(100.)().1);
        // On its way, it goes along by itself.
        assert!(!playing.hear(told).round);
    }
    #[test]
    fn a_frame_shown_early_or_late_leaves_the_bar_going_evenly() {
        let bar = Bar {
            at: Cell::new(0.),
            since: Cell::new(Instant::now()),
            speed: Cell::new(0.),
        };
        bar.follow(2., 1.);
        assert!((bar.now() - 2.).abs() < 0.01);
        // Told of a frame 30 ms early or late, it hardly moves for it.
        for off in [0.03, -0.03] {
            let was = bar.now();
            bar.follow(was + off, 1.);
            assert!((bar.now() - was).abs() < 0.01);
        }
        // Gone somewhere else, or stopped, it's there at once.
        bar.follow(9., 1.);
        assert!((bar.now() - 9.).abs() < 0.01);
        bar.follow(9.1, 0.);
        assert_eq!(bar.now(), 9.1);
    }
}

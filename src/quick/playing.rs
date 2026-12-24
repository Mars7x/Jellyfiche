//! A video or sound playing in the quick view: the player, and what the seek
//! bar shows of it.
use super::scrub::Scrub;
use jellyfiche_player::{
    chip::Frame,
    player::{Player, Shown},
    source::Picture,
    strip::Strip,
};
use skaera::{
    Bounds, ContentMask, Corners, Pixels, RenderImage, Shapes, VideoColour, VideoFrame, Window, px,
    size,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs::File,
    io,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::Instant,
};

const SECOND: f64 = 1e9;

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

pub(crate) struct Playing {
    pub(super) player: Rc<Player>,
    pub(super) length: f64,
    pub(super) strip: Option<Strip>,
    /// The small pictures, by their second.
    pub(super) small: BTreeMap<i64, Arc<RenderImage>>,
    pub(super) bar: Rc<Bar>,
    pub(super) scrub: Scrub,
    /// It was playing when the bar was taken, and goes on once it's let go.
    resumes: bool,
    pub(super) speed: f64,
    pub(super) muted: bool,
    pub(super) track: usize,
    pub(super) last: Shown,
    /// The second, and the count of small pictures, last told of.
    told: (f64, usize),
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
    ) -> io::Result<(Player, Option<Strip>)> {
        let file = File::open(path)?;
        let player = Player::open(file.try_clone()?, path, woken.clone())?;
        // Twice their size on the bar, for a sharp display.
        let strip = player
            .about
            .picture
            .is_some()
            .then(|| Strip::open(file, (48, 68), woken).ok())
            .flatten();
        Ok((player, strip))
    }
    pub(super) fn new((player, strip): (Player, Option<Strip>)) -> Self {
        let length = player.about.length as f64 / SECOND;
        let frame = player
            .about
            .picture
            .as_ref()
            // Sound has none: a tenth of a second is as fine as it goes.
            .map_or(0.1, |picture| picture.frame as f64 / SECOND);
        player.play();
        Playing {
            player: Rc::new(player),
            length,
            strip,
            small: BTreeMap::new(),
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
            told: (0., 0),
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
        let picture = self.picture()?;
        let (width, height) = (picture.width as f32, picture.height as f32);
        Some(match picture.turn % 2 {
            0 => (width, height),
            _ => (height, width),
        })
    }
    pub(super) fn frame(&self) -> f64 {
        self.picture()
            .map_or(0.1, |picture| picture.frame as f64 / SECOND)
    }
    /// It plays, or goes on once the bar is let go.
    pub(super) fn plays(&self) -> bool {
        match self.scrub.busy() {
            true => self.resumes,
            false => self.last.playing,
        }
    }

    /// Takes what the player says now. Whether more than the frame changed:
    /// what's round it is to be drawn again too.
    pub(super) fn heard(&mut self) -> Heard {
        let shown = self.player.shown();
        if !self.scrub.busy() {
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
        let told = (self.bar.now().floor(), self.small.len());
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
    /// Takes the small pictures made since for the seconds near the bar.
    fn gather(&mut self) {
        let Some(strip) = &self.strip else {
            return;
        };
        let at = self.bar.now();
        strip.near((at * SECOND) as i64);
        for second in super::lens::in_sight(at, self.length, 640.) {
            if !self.small.contains_key(&second)
                && let Some(small) = strip.get(second)
                && let Some(pixels) =
                    image::RgbaImage::from_raw(small.width, small.height, small.pixels.clone())
            {
                let image = RenderImage::new([image::Frame::new(pixels)]);
                self.small.insert(second, Arc::new(image));
            }
        }
    }
    /// The small pictures now too far off to be wanted.
    pub(super) fn stale(&mut self) -> Vec<Arc<RenderImage>> {
        let at = self.bar.now().floor() as i64;
        let far: Vec<_> = self
            .small
            .keys()
            .filter(|second| (*second - at).abs() > 40)
            .copied()
            .collect();
        far.iter()
            .filter_map(|second| self.small.remove(second))
            .collect()
    }

    pub(super) fn toggle(&mut self) {
        match self.last.playing {
            true => self.player.pause(),
            false => self.player.play(),
        }
    }
    pub(super) fn press(&mut self, x: f64) {
        if !self.scrub.busy() {
            self.resumes = self.last.playing;
        }
        if self.last.playing {
            self.player.pause();
        }
        self.scrub.press(x, Instant::now());
        self.bar.set(self.scrub.at(), 0.);
    }
    pub(super) fn drag(&mut self, x: f64) {
        self.scrub.drag(x, Instant::now());
        self.moved(false);
    }
    pub(super) fn release(&mut self) {
        self.scrub.release(Instant::now());
        self.moved(!self.scrub.busy());
    }
    /// Goes on with a flick; whether it's still running on.
    pub(super) fn run_on(&mut self) -> bool {
        if !self.scrub.busy() || self.scrub.held() {
            return false;
        }
        let on = self.scrub.step(Instant::now());
        self.moved(!on);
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
    /// The bar has moved: the video goes there, exactly once it's `there`.
    fn moved(&mut self, there: bool) {
        self.bar.set(self.scrub.at(), 0.);
        // Into the frame, as its start may be rounded to the one before.
        let to = ((self.scrub.at() + self.frame() / 4.) * SECOND) as i64;
        if there {
            self.player.go(to);
            if std::mem::take(&mut self.resumes) {
                self.player.play();
            }
        } else {
            self.player.pass(to);
        }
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

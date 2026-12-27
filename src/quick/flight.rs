//! The quick view on its way out of a file and back into it, and the fingers
//! that pull it down to close it.
use crate::motion::now;
use skaera::{Bounds, Pixels, Point, point, px};
use std::time::{Duration, Instant};

/// How quickly it opens and closes, per second.
const OPENS: f32 = 13.;
const CLOSES: f32 = 15.;
/// How quickly it goes back to its place, let go of.
const RETURNS: f32 = 15.;
/// The longest a frame may take and still be on time, in seconds; and how many
/// late ones it waits for in its file. The first are slow to draw: what they
/// show is made then.
const ON_TIME: f32 = 0.025;
const WAITS: u8 = 3;
/// The share of the way after which it's as good as there.
const THERE: f32 = 0.97;
/// The share of the way over which it takes the place of the file's own
/// picture, and hands it back.
const HANDS: f32 = 0.012;
/// How large it is as it begins to open, with no file in sight to open from.
const ARRIVES: f32 = 0.96;
/// How far fingers go before it's plain which way, in points.
const DECIDED: f32 = 6.;
/// The stretch of a pull its speed is taken over.
const SPEED_OVER: Duration = Duration::from_millis(100);
/// Fingers on a touchpad this long still have let go, should nothing say so.
const PAUSE: Duration = Duration::from_millis(1000);
/// How far down it closes, as a share of the window, or how fast, in points a
/// second.
const FAR: f32 = 0.2;
const FAST: f32 = 600.;
/// How much smaller it is, pulled all the way down.
const SMALLER: f32 = 0.45;
/// How much of a pull past the first or the last file it goes along with.
const RESISTS: f32 = 0.35;

/// The file's own picture in the folder: where it is in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Origin {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Swipe {
    #[default]
    None,
    /// How far, before it's plain which way.
    Undecided(Point<f32>),
    Down,
    /// Sideways, past the first or the last file.
    Past,
    /// Sideways, going through a video.
    Along,
    /// For the pages, or what they show.
    Theirs,
}
/// Which ways fingers may pull it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Free {
    pub(super) down: bool,
    /// There's no file before it, and none after.
    pub(super) first: bool,
    pub(super) last: bool,
    /// There's a video to go through, sideways.
    pub(super) along: bool,
}

pub(super) struct Flight {
    /// 0 in the folder, 1 filling the window.
    shown: f32,
    closing: bool,
    landed: bool,
    /// How many frames it has waited in its file.
    waited: u8,
    pub(super) from: Option<Origin>,
    /// How far from its place it's been pulled.
    pull: Point<f32>,
    /// How far down it still is from its place, which has changed.
    nudge: f32,
    swipe: Swipe,
    /// A finger on the screen, whose lifting is always told.
    fingered: bool,
    heard: Option<Instant>,
    samples: Vec<(Instant, f32)>,
    last: Option<Instant>,
}
impl Flight {
    pub(super) fn new(from: Option<Origin>) -> Self {
        Flight {
            shown: 0.,
            closing: false,
            landed: false,
            waited: 0,
            from,
            pull: Point::default(),
            nudge: 0.,
            swipe: Swipe::None,
            fingered: false,
            heard: None,
            samples: vec![],
            last: None,
        }
    }
    /// Opening again a file that was on its way back.
    pub(super) fn turn_back(&mut self, gone: &Flight) {
        (self.shown, self.pull, self.from) = (gone.shown, gone.pull, gone.from);
    }
    pub(super) fn close(&mut self, into: Option<Origin>) {
        (self.closing, self.from, self.swipe) = (true, into, Swipe::None);
    }
    pub(super) fn is_closing(&self) -> bool {
        self.closing
    }
    /// On its way out of the file.
    pub(super) fn is_opening(&self) -> bool {
        !self.closing && self.shown < 1.
    }
    /// What's left of the way can hardly be seen.
    pub(super) fn is_about_there(&self) -> bool {
        self.shown > THERE
    }
    /// Said once, as it gets about there, or turns back before.
    pub(super) fn has_landed(&mut self) -> bool {
        let there = self.closing || self.shown > THERE;
        !std::mem::replace(&mut self.landed, there) && there
    }
    pub(super) fn is_gone(&self) -> bool {
        self.closing && self.shown == 0.
    }
    /// Another file has come: the pull was the last one's.
    pub(super) fn arrive(&mut self) {
        (self.pull, self.swipe) = (Point::default(), Swipe::Theirs);
    }

    /// Its place has moved, by `by` up: it goes there rather than jumps.
    pub(super) fn nudge(&mut self, by: f32) {
        self.nudge += by;
    }
    /// It's in its place, and nothing takes it from there.
    pub(super) fn is_at_rest(&self) -> bool {
        self.shown == 1. && self.pull == Point::default() && self.nudge == 0.
    }

    /// Where it is on its way, and out of what.
    pub(super) fn from(&self) -> Option<(Origin, f32)> {
        self.from
            .filter(|_| self.shown < 1.)
            .map(|from| (from, self.shown))
    }
    pub(super) fn shown(&self) -> f32 {
        self.shown
    }
    /// How much of what it shows covers the file's own picture.
    pub(super) fn covers(&self) -> f32 {
        match self.from {
            Some(_) => (self.shown / HANDS).min(1.),
            None => self.shown,
        }
    }
    fn down(&self, tall: f32) -> f32 {
        (self.pull.y / (tall * 0.6).max(1.)).clamp(0., 1.)
    }
    /// How large it is and how far off its place, by the fingers alone.
    pub(super) fn pulled(&self, tall: f32) -> (f32, Point<Pixels>) {
        let scale = 1. - SMALLER * self.down(tall);
        (scale, point(px(self.pull.x), px(self.pull.y + self.nudge)))
    }
    /// The same, with it a little smaller where it only fades in.
    pub(super) fn placed(&self, tall: f32) -> (f32, Point<Pixels>) {
        let (scale, by) = self.pulled(tall);
        match self.from {
            Some(_) => (scale, by),
            None => (scale * (ARRIVES + (1. - ARRIVES) * self.shown), by),
        }
    }
    /// How black it is behind.
    pub(super) fn dark(&self, tall: f32) -> f32 {
        (self.shown * 1.3).min(1.) * (1. - 0.85 * self.down(tall))
    }
    /// How much of the controls shows: they come last and go first.
    pub(super) fn controls(&self, tall: f32) -> f32 {
        (self.shown * 2. - 1.).clamp(0., 1.) * (1. - 6. * self.down(tall)).max(0.)
    }
    pub(super) fn is_held(&self) -> bool {
        matches!(self.swipe, Swipe::Down | Swipe::Past | Swipe::Along)
    }
    /// They're going through a video.
    pub(super) fn is_along(&self) -> bool {
        self.swipe == Swipe::Along
    }

    /// These fingers are for something else, until they lift.
    pub(super) fn leave_be(&mut self) {
        (self.swipe, self.heard) = (Swipe::Theirs, Some(now()));
    }
    /// A finger has come down on the screen.
    pub(super) fn touched(&mut self) {
        (self.swipe, self.fingered) = (Swipe::None, true);
    }
    /// Fingers have moved, over something `free` to go. Whether it goes with
    /// them.
    pub(super) fn swiped(&mut self, by: Point<f32>, free: Free) -> bool {
        if self.closing {
            return true;
        }
        let at = now();
        let paused = |heard: Instant| at.saturating_duration_since(heard) > PAUSE;
        if !self.fingered && self.heard.is_none_or(paused) {
            self.swipe = Swipe::None;
        }
        self.heard = Some(at);
        let by = match self.swipe {
            Swipe::Theirs => return false,
            Swipe::Down | Swipe::Past | Swipe::Along => by,
            Swipe::None | Swipe::Undecided(_) => {
                let mut total = by;
                if let Swipe::Undecided(before) = self.swipe {
                    total = point(total.x + before.x, total.y + before.y);
                }
                if total.x.abs().max(total.y.abs()) < DECIDED {
                    self.swipe = Swipe::Undecided(total);
                    return false;
                }
                let past = free.first && total.x > 0. || free.last && total.x < 0.;
                let sideways = total.x.abs() >= total.y.abs();
                self.samples.clear();
                self.swipe = match sideways {
                    true if free.along => Swipe::Along,
                    true if past => Swipe::Past,
                    false if free.down && total.y > 0. => Swipe::Down,
                    _ => Swipe::Theirs,
                };
                if self.swipe == Swipe::Theirs {
                    return false;
                }
                total
            }
        };
        match self.swipe {
            Swipe::Down => {
                self.pull = point(self.pull.x + by.x, self.pull.y + by.y);
                self.samples.push((at, by.y));
            }
            // It stays in its place.
            Swipe::Along => {}
            _ => {
                let x = self.pull.x + by.x * RESISTS;
                self.pull.x = x.clamp(
                    if free.last { f32::MIN } else { 0. },
                    if free.first { f32::MAX } else { 0. },
                );
            }
        }
        true
    }
    /// The fingers have gone. Whether that closes it.
    pub(super) fn lifted(&mut self, tall: f32) -> bool {
        (self.heard, self.fingered) = (None, false);
        if std::mem::take(&mut self.swipe) != Swipe::Down {
            return false;
        }
        let at = now();
        let recent =
            |(when, _): &&(Instant, f32)| at.saturating_duration_since(*when) <= SPEED_OVER;
        let moved: f32 = self.samples.iter().filter(recent).map(|(_, by)| by).sum();
        let took = self.samples.iter().find(recent).map_or(0., |(when, _)| {
            at.saturating_duration_since(*when).as_secs_f32()
        });
        let speed = moved / took.max(0.016);
        self.samples.clear();
        // Flicked back up, it stays, however far down.
        speed > FAST && self.pull.y > 0. || self.pull.y > tall * FAR && speed > -FAST / 4.
    }

    /// Goes on by a frame. Whether there's more to come, and whether fingers
    /// that never said so have let go.
    pub(super) fn step(&mut self, animate: bool) -> (bool, bool) {
        let at = now();
        let last = self.last.replace(at).unwrap_or(at);
        // A frame that comes late goes no further than a slow one would. Out of
        // its file it's quickest at first, where that would show the most.
        let mut since = at.saturating_duration_since(last).as_secs_f32().min(0.05);
        if self.is_opening() && since > ON_TIME {
            let waits = self.shown == 0. && self.waited < WAITS;
            self.waited += u8::from(waits);
            since = if waits { 0. } else { ON_TIME };
        }
        let (goal, rate) = if self.closing {
            (0., CLOSES)
        } else {
            (1., OPENS)
        };
        let mut moving = self.shown != goal;
        self.shown = goal + (self.shown - goal) * (-rate * since).exp();
        if !animate || (self.shown - goal).abs() < 0.002 {
            self.shown = goal;
        }
        let forgotten = self.is_held()
            && !self.fingered
            && self
                .heard
                .is_none_or(|heard| at.saturating_duration_since(heard) > PAUSE);
        if self.is_held() {
            moving |= !self.fingered;
        } else if !self.closing && self.pull != Point::default() {
            moving = true;
            let left = (-RETURNS * since).exp();
            self.pull = point(self.pull.x * left, self.pull.y * left);
            if !animate || self.pull.x.abs().max(self.pull.y.abs()) < 0.3 {
                self.pull = Point::default();
            }
        }
        if self.nudge != 0. {
            moving = true;
            self.nudge *= (-RETURNS * since).exp();
            if !animate || self.nudge.abs() < 0.3 {
                self.nudge = 0.;
            }
        }
        if !moving {
            self.last = None;
        }
        (moving, forgotten)
    }
}

/// Between the file's own picture, `shown` of the way, and `to`.
pub(super) fn between(from: Bounds<Pixels>, to: Bounds<Pixels>, shown: f32) -> Bounds<Pixels> {
    let mix = |from: Pixels, to: Pixels| from + (to - from) * shown;
    Bounds {
        origin: point(
            mix(from.origin.x, to.origin.x),
            mix(from.origin.y, to.origin.y),
        ),
        size: skaera::size(
            mix(from.size.width, to.size.width),
            mix(from.size.height, to.size.height),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::freeze_clock;
    use skaera::widgets::motion::advance;

    const TALL: f32 = 600.;
    const ANY: Free = Free {
        down: true,
        first: false,
        last: false,
        along: false,
    };
    fn open() -> Flight {
        freeze_clock(Some(Instant::now()));
        let mut flight = Flight::new(None);
        flight.step(false);
        assert_eq!(flight.step(true), (false, false));
        flight
    }
    /// Pulls by `each`, `times` times 8 ms apart.
    fn pull(flight: &mut Flight, each: (f32, f32), times: u32, free: Free) -> bool {
        let mut taken = false;
        for _ in 0..times {
            advance(Duration::from_millis(8));
            taken = flight.swiped(point(each.0, each.1), free);
        }
        taken
    }

    #[test]
    fn it_opens_and_closes_all_the_way_and_never_turns_back() {
        freeze_clock(Some(Instant::now()));
        let mut flight = Flight::new(None);
        let mut last = 0.;
        while flight.step(true).0 {
            assert!(flight.shown >= last);
            last = flight.shown;
            advance(Duration::from_millis(8));
        }
        assert_eq!(flight.shown, 1.);
        flight.close(None);
        while flight.step(true).0 {
            assert!(flight.shown <= last);
            last = flight.shown;
            advance(Duration::from_millis(8));
        }
        assert!(flight.is_gone());
    }
    #[test]
    fn late_frames_hold_it_up_rather_than_make_it_jump() {
        let ms = Duration::from_millis;
        freeze_clock(Some(Instant::now()));
        let mut flight = Flight::new(None);
        flight.step(true);
        // The first ones, slow to draw, are over before it sets off.
        for late in [46, 35] {
            advance(ms(late));
            assert!(flight.step(true).0);
            assert_eq!(flight.shown, 0.);
        }
        advance(ms(16));
        flight.step(true);
        let first = flight.shown;
        assert!(first > 0.15, "{first}");
        // One late on the way goes hardly further than one on time.
        advance(ms(120));
        flight.step(true);
        let went = (flight.shown - first) / (1. - first);
        assert!(went < 0.3, "{went}");
        // Nor does it wait for ever where every frame is slow.
        let mut flight = Flight::new(None);
        for _ in 0..6 {
            advance(ms(60));
            flight.step(true);
        }
        assert!(flight.shown > 0.4, "{}", flight.shown);
    }
    #[test]
    fn it_goes_with_the_fingers_and_closes_once_far_or_fast_enough() {
        // Slowly and not far: back to its place.
        let mut flight = open();
        flight.touched();
        assert!(pull(&mut flight, (0.5, 3.), 20, ANY));
        assert_eq!(flight.pull, point(10., 60.));
        assert!(flight.dark(TALL) < 1. && flight.controls(TALL) < 0.2);
        assert!(!flight.lifted(TALL));
        while flight.step(true).0 {
            advance(Duration::from_millis(8));
        }
        assert_eq!(flight.pulled(TALL), (1., Point::default()));
        // Far, and held there.
        let mut flight = open();
        pull(&mut flight, (0., 5.), 40, ANY);
        advance(Duration::from_millis(300));
        assert!(flight.lifted(TALL));
        // Quickly, if not far.
        let mut flight = open();
        pull(&mut flight, (0., 12.), 5, ANY);
        assert!(flight.lifted(TALL));
        // Far, and thrown back up.
        let mut flight = open();
        pull(&mut flight, (0., 10.), 30, ANY);
        pull(&mut flight, (0., -10.), 10, ANY);
        assert!(!flight.lifted(TALL));
    }
    #[test]
    fn a_place_that_moves_is_gone_to_and_not_jumped_to() {
        let mut flight = open();
        flight.nudge(80.);
        assert_eq!(flight.pulled(TALL), (1., point(px(0.), px(80.))));
        assert!(!flight.is_at_rest() && flight.dark(TALL) == 1.);
        let mut last = 80.;
        while flight.step(true).0 {
            let now = f32::from(flight.pulled(TALL).1.y);
            assert!(now <= last);
            last = now;
            advance(Duration::from_millis(8));
        }
        assert!(flight.is_at_rest());
    }
    #[test]
    fn only_a_pull_down_or_past_the_end_is_its_own() {
        for (each, free, taken) in [
            ((0., -5.), ANY, false),
            ((8., 3.), ANY, false),
            ((3., 8.), Free::default(), false),
            ((8., 3.), Free { first: true, ..ANY }, true),
            ((-8., 3.), Free { first: true, ..ANY }, false),
            ((-8., 3.), Free { last: true, ..ANY }, true),
        ] {
            let mut flight = open();
            assert_eq!(pull(&mut flight, each, 10, free), taken, "{each:?}");
            // Past the end, it's never closed.
            assert!(!flight.lifted(TALL));
        }
        // It hardly goes past the end, and turned round not past its place.
        let mut flight = open();
        let last = Free { last: true, ..ANY };
        pull(&mut flight, (-10., 0.), 10, last);
        assert!((flight.pull.x + 35.).abs() < 0.1);
        pull(&mut flight, (10., 0.), 30, last);
        assert_eq!(flight.pull.x, 0.);
    }
    #[test]
    fn a_video_is_gone_through_sideways_and_still_pulled_down() {
        let video = Free {
            along: true,
            last: true,
            ..ANY
        };
        let mut flight = open();
        flight.touched();
        assert!(pull(&mut flight, (-8., 3.), 10, video) && flight.is_along());
        // Whichever way they go from then on.
        assert!(pull(&mut flight, (0., 20.), 10, video) && flight.is_along());
        assert_eq!(flight.pull, Point::default());
        assert!(!flight.lifted(TALL) && !flight.is_along());
        assert!(pull(&mut flight, (3., 8.), 10, video) && !flight.is_along());
    }
    #[test]
    fn a_pull_whose_end_isnt_told_ends_by_itself() {
        let mut flight = open();
        pull(&mut flight, (0., 5.), 10, ANY);
        assert_eq!(flight.step(true), (true, false));
        advance(Duration::from_millis(1100));
        assert_eq!(flight.step(true), (true, true));
        // A finger on the screen may rest as long as it likes.
        let mut flight = open();
        flight.touched();
        pull(&mut flight, (0., 5.), 10, ANY);
        advance(Duration::from_millis(1100));
        assert_eq!(flight.step(true), (false, false));
    }
}

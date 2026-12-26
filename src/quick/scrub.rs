//! How a video or a sound is gone through. Along the bar is all of it. Pulled
//! up from the bar, each point is less and less of it, down to a tenth of a
//! frame, and it runs on for as long as it's pushed past the bar's end. Two
//! fingers on a touchpad can't be told up from along that well: there, slowly
//! goes frame by frame, and faster goes further.
use std::time::{Duration, Instant};

/// How far fingers go for each frame, slowly, in points.
const POINTS: f64 = 7.;
/// Up to this fast it's still slowly; from this fast on, it goes as far as it
/// may. In points a second.
const SLOW: f64 = 70.;
const FAST: f64 = 2600.;
/// How many times the view's width it takes to go through all of it, fast.
const ACROSS: f64 = 2.5;
/// How sharply it goes from the one to the other.
const CURVE: f64 = 1.15;
/// How long a speed takes to be believed: fingers tell of it unevenly.
const STEADY: f64 = 0.045;

/// Pulled up this far it begins to go finer, and this far, a frame is `EXACT`
/// points. In points.
const PULL: (f64, f64) = (30., 190.);
const EXACT: f64 = 10.;
/// This near the bar's end it's pushed on, and this much further out it goes
/// as fast as it does. In points, and in points a second.
const EDGE: f64 = 24.;
const PUSHED: f64 = 90.;
const RUNS: (f64, f64) = (40., 900.);
/// It's pushed only once it has gone this far along, pulled up.
const MEANT: f64 = 6.;
/// How long the handle takes to go back to where it is on the bar, let go.
const BACK: Duration = Duration::from_millis(240);

/// Where it is. Times are seconds into it, places are points along the bar.
#[derive(Clone, Debug)]
pub(crate) struct Scrub {
    at: f64,
    length: f64,
    frame: f64,
    width: f64,
    held: Option<Held>,
    /// The very time that shows for where it is, once it's known.
    aimed: Option<f64>,
    /// It's at its last frame, whenever that turns out to be: the length a file
    /// gives may be a little more.
    last: bool,
    /// When the bar was let go, and where along it.
    let_go: Option<(Instant, f64)>,
}
/// A pointer or a finger on the bar.
#[derive(Clone, Copy, Debug)]
struct Pull {
    /// Where the handle is along it, and how far that is from the finger.
    place: f64,
    off: f64,
    /// The finger itself, along the bar and up from it.
    x: f64,
    up: f64,
    /// How fine it is: none of it on the bar, one all the way up.
    fine: f64,
    /// How far it has gone along since it was pulled up.
    went: f64,
    /// When it last ran on.
    ran: Instant,
}
#[derive(Clone, Copy, Debug)]
enum Held {
    /// By the bar.
    Bar(Pull),
    /// By two fingers on a touchpad, at this many points a second.
    Along {
        speed: f64,
        last: Instant,
        room: f64,
    },
}

impl Scrub {
    pub(crate) fn new(length: f64, frame: f64) -> Self {
        Self {
            at: 0.,
            length: length.max(0.001),
            frame: frame.max(0.001),
            width: 300.,
            held: None,
            aimed: None,
            last: false,
            let_go: None,
        }
    }
    /// How wide the bar is.
    pub(crate) fn measure(&mut self, width: f64) {
        self.width = width.max(1.);
    }
    /// Where it is; while it's held, on the frame that shows there.
    pub(crate) fn at(&self) -> f64 {
        match (self.aimed, &self.held) {
            (Some(aimed), _) => aimed,
            (None, Some(_)) => ((self.at / self.frame + 1e-3).floor() * self.frame).max(0.),
            (None, None) => self.at,
        }
    }
    /// What shows for where it is now is the frame at `at`.
    pub(crate) fn aim(&mut self, at: f64) {
        self.aimed = Some(at);
        if self.held.is_none() {
            self.at = at;
        }
    }
    pub(crate) fn held(&self) -> bool {
        self.held.is_some()
    }
    /// How far along the bar it is; the handle, while that's held.
    pub(crate) fn place(&self) -> f64 {
        match self.held {
            Some(Held::Bar(pull)) => pull.place,
            _ => self.share(self.at) * self.width,
        }
    }
    /// How far along the bar a time is: the last frame is at its very end.
    pub(crate) fn share(&self, at: f64) -> f64 {
        match self.last {
            true => 1.,
            false => (at / self.end().max(1e-9)).clamp(0., 1.),
        }
    }
    /// It has come to its end, or starts again from there.
    pub(crate) fn set_last(&mut self, last: bool) {
        self.last = last;
    }
    pub(crate) fn is_last(&self) -> bool {
        self.last
    }
    /// How far the handle still is from its place, let go at `from`, and
    /// whether it's on its way there.
    pub(crate) fn astray(&self, now: Instant) -> (f64, bool) {
        let Some((since, from)) = self.let_go.filter(|_| self.held.is_none()) else {
            return (0., false);
        };
        let gone = now.saturating_duration_since(since).as_secs_f64() / BACK.as_secs_f64();
        let left = (1. - gone).max(0.).powi(3);
        ((from - self.share(self.at) * self.width) * left, gone < 1.)
    }
    /// How far up it's pulled, in points, and how fine that makes it.
    pub(crate) fn pulled(&self) -> Option<(f64, f64)> {
        match self.held {
            Some(Held::Bar(pull)) => Some((pull.up, pull.fine)),
            _ => None,
        }
    }
    /// How much time a point stands for now: any frame of that is as right as
    /// another.
    pub(crate) fn within(&self) -> f64 {
        match self.held {
            Some(Held::Along { speed, room, .. }) => self.gain(speed, room),
            Some(Held::Bar(pull)) => self.rate(pull.fine, self.length / self.width),
            None => self.length / self.width,
        }
    }

    /// Playing, it has come to `at`.
    pub(crate) fn follow(&mut self, at: f64) {
        if self.held.is_none() {
            (self.at, self.aimed) = (at.clamp(0., self.length), None);
        }
    }
    /// Taken straight to a time, by a key or a screen reader.
    pub(crate) fn go(&mut self, at: f64) {
        (self.held, self.aimed) = (None, None);
        self.at = (at / self.frame).round().clamp(0., self.last_frame()) * self.frame;
        self.last = self.at >= self.end();
    }
    fn last_frame(&self) -> f64 {
        ((self.length / self.frame - 0.01).ceil() - 1.).max(0.)
    }
    fn come(&mut self, at: f64) {
        self.at = at.clamp(0., self.end());
        self.last = self.at >= self.end();
        self.aimed = None;
    }
    /// When its last frame is.
    fn end(&self) -> f64 {
        self.last_frame() * self.frame
    }

    /// How many seconds a point is worth: `most` on the bar, and a part of a
    /// frame pulled all the way up.
    fn rate(&self, fine: f64, most: f64) -> f64 {
        let exact = self.frame / EXACT;
        most.max(1e-9) * (exact.min(most.max(1e-9)) / most.max(1e-9)).powf(fine)
    }
    /// The bar's pressed at `x`. Within `reach` of the handle, that's taken as
    /// it is; anywhere else, it comes there.
    pub(crate) fn press(&mut self, x: f64, up: f64, reach: f64, now: Instant) {
        let place = self.place();
        let near = (x - place).abs() <= reach;
        let to = x.clamp(0., self.width);
        self.at = self.at();
        self.held = Some(Held::Bar(Pull {
            place: if near { place } else { to },
            off: if near { place - x } else { 0. },
            x,
            up,
            fine: 0.,
            went: 0.,
            ran: now,
        }));
        if !near {
            self.come(to / self.width * self.end());
        }
    }
    /// It's dragged to `x` along the bar, and `up` from it.
    pub(crate) fn drag(&mut self, x: f64, up: f64) {
        let Some(Held::Bar(mut pull)) = self.held else {
            return;
        };
        let share = ((up - PULL.0) / (PULL.1 - PULL.0)).clamp(0., 1.);
        let fine = share * share * (3. - 2. * share);
        // Finer, it goes on from the frame that shows, which may be seconds
        // from this place on the bar.
        if fine > pull.fine
            && let Some(aimed) = self.aimed.filter(|to| (to - self.at).abs() >= self.frame)
        {
            self.at = aimed;
        }
        pull.fine = fine;
        pull.went = match pull.fine > 0. {
            true => pull.went + (x - pull.x).abs(),
            false => 0.,
        };
        (pull.x, pull.up) = (x, up);
        let to = (x + pull.off).clamp(0., self.width);
        let by = to - pull.place;
        // On the bar, what's left of it always takes it to the end.
        let (room, rest) = match by > 0. {
            true => (self.width - pull.place, self.end() - self.at),
            false => (pull.place, self.at),
        };
        pull.place = to;
        self.held = Some(Held::Bar(pull));
        if by != 0. {
            let rate = self.rate(pull.fine, rest.max(0.) / room.max(0.01));
            self.come(self.at + by * rate);
        }
    }
    /// How hard it's pushed past the bar's end, and which way.
    fn push(&self) -> f64 {
        let Some(Held::Bar(pull)) = self.held else {
            return 0.;
        };
        if pull.fine == 0. || pull.went < MEANT {
            return 0.;
        }
        let (before, after) = (EDGE - pull.x, pull.x - (self.width - EDGE));
        match (after > 0., before > 0.) {
            (true, _) => (after / PUSHED).min(1.),
            (_, true) => -(before / PUSHED).min(1.),
            _ => 0.,
        }
    }
    /// It's pushed on, and has further to go.
    pub(crate) fn runs(&self) -> bool {
        let push = self.push();
        push > 0. && self.at < self.end() || push < 0. && self.at > 0.
    }
    /// It runs on, pushed past the bar's end, faster the further out.
    pub(crate) fn run(&mut self, now: Instant) {
        let push = self.push();
        let Some(Held::Bar(pull)) = &mut self.held else {
            return;
        };
        let took = now.saturating_duration_since(pull.ran).as_secs_f64();
        pull.ran = now;
        let fine = pull.fine;
        if push != 0. {
            let speed = RUNS.0 + (RUNS.1 - RUNS.0) * push * push;
            let rate = self.rate(fine, self.length / self.width);
            self.come(self.at + push.signum() * speed * rate * took.min(0.05));
        }
    }
    /// Two fingers on a touchpad take hold of it, in a view this wide.
    pub(crate) fn take(&mut self, room: f64, now: Instant) {
        self.at = self.at();
        self.held = Some(Held::Along {
            speed: 0.,
            last: now,
            room: room.max(1.),
        });
    }
    /// They've moved it by so many points: to the right goes on.
    pub(crate) fn slide(&mut self, by: f64, now: Instant) {
        let Some(Held::Along { speed, last, room }) = self.held else {
            return;
        };
        // After a pause it's how far they went since, not how long they
        // waited.
        let took = now.saturating_duration_since(last);
        let took = took.clamp(Duration::from_millis(4), Duration::from_millis(120));
        let took = took.as_secs_f64();
        let share = 1. - (-took / STEADY).exp();
        let speed = speed + (by.abs() / took - speed) * share;
        self.held = Some(Held::Along {
            speed,
            last: now,
            room,
        });
        self.come(self.at + by * self.gain(speed, room));
    }
    /// How many seconds a point is worth to fingers this fast.
    fn gain(&self, speed: f64, room: f64) -> f64 {
        let slowest = self.frame / POINTS;
        let fastest = (self.length / ACROSS / room).max(slowest);
        let share = (speed.max(1.) / SLOW).ln() / (FAST / SLOW).ln();
        slowest * (fastest / slowest).powf(share.clamp(0., 1.).powf(CURVE))
    }
    pub(crate) fn release(&mut self, now: Instant) {
        self.at = self.at();
        self.let_go = self.pulled().map(|_| (now, self.place()));
        self.held = None;
    }
}

/// A time as the bar says it: `1:05`, `1:02:03`; and `fine`, the frame in
/// that second too, `1:05.12`.
pub(crate) fn clock(at: f64, frame: f64, fine: bool) -> String {
    // Rounding must not put the last frame of a second into the one before.
    let at = at.max(0.) + 1e-6;
    let whole = at as u64;
    let (hours, minutes, seconds) = (whole / 3600, whole / 60 % 60, whole % 60);
    let mut said = match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    };
    if fine {
        let number = ((at - whole as f64) / frame.max(0.001) + 0.01) as u64;
        said += &format!(".{number:02}");
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1. / 30.;
    /// Goes `points` over, at so many a second, in steps of a frame of a 60 Hz
    /// display.
    fn drag(scrub: &mut Scrub, now: &mut Instant, points: f64, speed: f64) {
        let step = speed / 60. * points.signum();
        for _ in 0..(points / step).round() as usize {
            *now += Duration::from_micros(16_667);
            scrub.slide(step, *now);
        }
    }

    #[test]
    fn slowly_it_goes_frame_by_frame() {
        let mut now = Instant::now();
        // However long it is.
        for length in [20., 600., 4. * 3600.] {
            let mut scrub = Scrub::new(length, FRAME);
            scrub.follow(10.);
            scrub.take(1000., now);
            drag(&mut scrub, &mut now, 70., 60.);
            let frames = (scrub.at() - 10.) / FRAME;
            assert!((9. ..=11.).contains(&frames), "{length}: {frames}");
            drag(&mut scrub, &mut now, -70., 60.);
            assert!((scrub.at() - 10.).abs() < 1.5 * FRAME);
        }
    }
    #[test]
    fn a_few_flicks_go_through_a_film() {
        let mut now = Instant::now();
        let mut scrub = Scrub::new(2. * 3600., FRAME);
        scrub.take(1000., now);
        for _ in 0..5 {
            drag(&mut scrub, &mut now, 600., 3000.);
        }
        assert!(scrub.at() > 3600., "{}", scrub.at());
        // It stops at the end, and turns back from there at once.
        for _ in 0..9 {
            drag(&mut scrub, &mut now, 600., 3000.);
        }
        assert!(scrub.at() > 2. * 3600. - 1.5 * FRAME);
        drag(&mut scrub, &mut now, -300., 3000.);
        assert!(scrub.at() < 7000.);
    }
    #[test]
    fn a_short_one_never_goes_slower_the_faster_its_dragged() {
        let scrub = Scrub::new(1., FRAME);
        let gains = [10., 200., 1000., 5000.].map(|speed| scrub.gain(speed, 1000.));
        assert!(gains.is_sorted());
    }
    #[test]
    fn a_place_on_the_bar_is_a_time() {
        let mut scrub = Scrub::new(60., FRAME);
        scrub.measure(600.);
        let now = Instant::now();
        scrub.press(300., 0., 8., now);
        assert!(scrub.held() && (scrub.at() - 30.).abs() < 1.5 * FRAME);
        scrub.drag(900., 0.);
        assert!((scrub.at() - (60. - FRAME)).abs() < 1e-6);
        // What shows there may be a frame near it, and it stays with that.
        scrub.drag(150., 0.);
        scrub.aim(14.96);
        scrub.release(now);
        assert!(!scrub.held());
        assert_eq!(scrub.at(), 14.96);
    }
    /// A film of two hours, taken in its middle and pulled `up`.
    fn pulled(up: f64, now: Instant) -> Scrub {
        let mut scrub = Scrub::new(7200., FRAME);
        scrub.measure(600.);
        scrub.press(300., 0., 8., now);
        for step in 0..=20 {
            scrub.drag(300., up * f64::from(step) / 20.);
        }
        scrub
    }
    #[test]
    fn pulled_up_it_goes_by_single_frames() {
        let mut scrub = pulled(200., Instant::now());
        // Going up alone moves nothing.
        let from = scrub.at();
        assert!((from - 3600.).abs() < 1.5 * FRAME);
        for x in 301..=350 {
            scrub.drag(x.into(), 200.);
        }
        let frames = (scrub.at() - from) / FRAME;
        assert!((4. ..=6.).contains(&frames), "{frames}");
        // Nor does coming down, and from there it still comes to both ends.
        let was = scrub.at();
        scrub.drag(350., 0.);
        assert_eq!(scrub.at(), was);
        scrub.drag(600., 0.);
        assert!(scrub.at() > 7200. - 1.5 * FRAME);
        scrub.drag(0., 0.);
        assert_eq!(scrub.at(), 0.);
    }
    #[test]
    fn it_goes_finer_from_the_frame_that_shows() {
        let mut scrub = Scrub::new(7200., FRAME);
        scrub.measure(600.);
        scrub.press(300., 0., 8., Instant::now());
        scrub.aim(3604.);
        scrub.drag(300., 200.);
        scrub.drag(330., 200.);
        let frames = (scrub.at() - 3604.) / FRAME;
        assert!((2. ..=4.).contains(&frames), "{frames}");
        // A frame shows from its start, which mustn't hold back small moves.
        for x in 1..=40 {
            scrub.aim((scrub.at() / FRAME + 1e-3).floor() * FRAME);
            scrub.drag(330. + f64::from(x), 200. + f64::from(x));
        }
        let frames = (scrub.at() - 3604.) / FRAME;
        assert!((6. ..=8.).contains(&frames), "{frames}");
    }
    #[test]
    fn further_up_is_finer() {
        let withins = [0., 60., 110., 160., 200.].map(|up| pulled(up, Instant::now()).within());
        assert!(withins.iter().rev().is_sorted(), "{withins:?}");
    }
    #[test]
    fn it_runs_on_while_pushed_past_the_end() {
        let mut now = Instant::now();
        let mut scrub = pulled(200., now);
        let mut second = |scrub: &mut Scrub| {
            let was = scrub.at();
            for _ in 0..60 {
                now += Duration::from_micros(16_667);
                scrub.run(now);
            }
            (scrub.at() - was) / FRAME
        };
        assert!(!scrub.runs() && second(&mut scrub) == 0.);
        scrub.drag(590., 200.);
        let (gently, runs) = (second(&mut scrub), scrub.runs());
        scrub.drag(680., 200.);
        let hard = second(&mut scrub);
        assert!(runs && gently > 3. && hard > 5. * gently, "{gently} {hard}");
        scrub.drag(-80., 200.);
        assert!(second(&mut scrub) < -50.);
        scrub.drag(300., 200.);
        assert!(!scrub.runs() && second(&mut scrub) == 0.);
    }
    #[test]
    fn pressed_by_the_end_and_pulled_up_it_stays() {
        let now = Instant::now();
        let mut scrub = Scrub::new(7200., FRAME);
        scrub.measure(600.);
        scrub.press(595., 0., 8., now);
        scrub.drag(595., 200.);
        assert!(!scrub.runs());
    }
    #[test]
    fn the_handle_is_taken_as_it_is_and_goes_back_once_let_go() {
        let mut now = Instant::now();
        let mut scrub = Scrub::new(7200., FRAME);
        scrub.measure(600.);
        scrub.follow(3600.);
        scrub.press(306., 0., 8., now);
        assert!(scrub.at() == 3600. && (scrub.place() - 300.).abs() < 0.01);
        scrub.drag(306., 200.);
        scrub.drag(406., 200.);
        assert!((scrub.place() - 400.).abs() < 0.01);
        scrub.release(now);
        let (off, moving) = scrub.astray(now);
        assert!(moving && (off - 100.).abs() < 0.1, "{off}");
        now += BACK;
        assert_eq!(scrub.astray(now), (0., false));
    }
    #[test]
    fn a_short_one_reaches_the_end_of_the_bar() {
        let now = Instant::now();
        let mut scrub = Scrub::new(2., 0.1);
        scrub.measure(300.);
        // Skipped past its end, or dragged there.
        scrub.go(12.);
        assert!((scrub.at() - 1.9).abs() < 1e-9 && scrub.place() == 300.);
        scrub.go(1.);
        assert!(scrub.place() < 160.);
        scrub.press(200., 0., 8., now);
        scrub.drag(300., 0.);
        scrub.release(now);
        // The length was a little more than there is.
        scrub.follow(1.8);
        assert_eq!(scrub.place(), 300.);
        // A frame back, or started again, it isn't there.
        scrub.go(1.8);
        assert!(scrub.place() < 299.);
        scrub.go(5.);
        scrub.set_last(false);
        scrub.follow(0.);
        assert_eq!(scrub.place(), 0.);
    }
    #[test]
    fn it_says_its_time() {
        assert_eq!(clock(65.4, FRAME, false), "1:05");
        assert_eq!(clock(3723., FRAME, false), "1:02:03");
        assert_eq!(clock(65. + 12. * FRAME, FRAME, true), "1:05.12");
    }
}

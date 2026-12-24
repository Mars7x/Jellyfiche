//! How the seek bar moves. A place on its strip is a time, and the whole
//! video is there: the playhead stays under the finger, however fast it goes.
//! Held still, the strip opens round the finger, until each frame is wide
//! enough to stop on. Let go, it closes again, and the frame stays.
use std::time::{Duration, Instant};

/// How wide a frame is in the strip once it's all the way open, in points.
const FRAME: f64 = 10.;
/// How many times wider one opening makes it at the most.
const MOST: f64 = 80.;
/// A finger that goes no further than this rests, in points.
const RESTS: f64 = 3.;
/// How long it rests before the strip opens, and before it opens further.
const RESTED: Duration = Duration::from_millis(280);
const AGAIN: Duration = Duration::from_millis(500);
const OPENS: Duration = Duration::from_millis(260);
const CLOSES: Duration = Duration::from_millis(240);
/// This near an end of an open strip, the strip runs on, by up to this many
/// of its widths a second; but not before the finger has gone this far.
const EDGE: f64 = 28.;
const RUNS: f64 = 1.2;
const ARMED: f64 = 6.;

/// The bar's movement. Times are seconds into the video, places are points
/// along its strip.
#[derive(Clone, Debug)]
pub(crate) struct Scrub {
    at: f64,
    length: f64,
    frame: f64,
    width: f64,
    /// Where the playhead is.
    x: f64,
    /// What the strip shows: from when, and how much.
    start: f64,
    span: f64,
    held: Option<Held>,
    /// Since when it closes, and from which place and span.
    closing: Option<(Instant, f64, f64)>,
}
#[derive(Clone, Debug)]
struct Held {
    finger: f64,
    /// From the finger to the playhead, which didn't jump to it.
    off: f64,
    pressed: f64,
    moved: bool,
    /// Where it last came to rest, and when; and how long until it opens.
    rest: (f64, Instant),
    wait: Duration,
    /// How many times it has opened, and where the finger was then.
    opened: u32,
    from: f64,
    armed: bool,
    /// Since when it opens, and between which spans.
    opening: Option<(Instant, f64, f64)>,
    /// When it was last moved on.
    last: Instant,
}

impl Scrub {
    pub(crate) fn new(length: f64, frame: f64) -> Self {
        let length = length.max(0.001);
        Self {
            at: 0.,
            length,
            frame: frame.max(0.001),
            width: 300.,
            x: 0.,
            start: 0.,
            span: length,
            held: None,
            closing: None,
        }
    }
    /// How wide the strip is.
    pub(crate) fn measure(&mut self, width: f64) {
        if self.width != width {
            self.width = width.max(1.);
            if self.held.is_none() {
                self.settle();
            }
        }
    }
    /// Where the bar is; while it's held, on the frame that shows there.
    pub(crate) fn at(&self) -> f64 {
        match self.held {
            Some(_) => ((self.at / self.frame + 1e-3).floor() * self.frame).max(0.),
            None => self.at,
        }
    }
    /// A finger has it.
    pub(crate) fn held(&self) -> bool {
        self.held.is_some()
    }
    /// Where the playhead is.
    pub(crate) fn place(&self) -> f64 {
        self.x
    }
    /// What the strip shows now: its start and its length.
    pub(crate) fn window(&self) -> (f64, f64) {
        (self.start, self.span)
    }
    /// How far it's open, from 0 to 1, for what's drawn only then.
    pub(crate) fn open(&self) -> f64 {
        ((self.length / self.span).ln() / 20f64.ln()).clamp(0., 1.)
    }
    /// It neither opens nor closes.
    pub(crate) fn settled(&self) -> bool {
        let opening = self.held.as_ref().is_some_and(|h| h.opening.is_some());
        self.closing.is_none() && !opening
    }

    /// The video, playing, has come to `at`.
    pub(crate) fn follow(&mut self, at: f64) {
        if self.held.is_none() {
            self.at = at.clamp(0., self.length);
            if self.closing.is_none() {
                self.settle();
            }
        }
    }
    /// Taken straight to a time, by a key or a screen reader.
    pub(crate) fn go(&mut self, at: f64) {
        (self.held, self.closing) = (None, None);
        self.at = (at / self.frame).round().clamp(0., self.last_frame()) * self.frame;
        self.settle();
    }
    fn last_frame(&self) -> f64 {
        ((self.length / self.frame - 0.01).ceil() - 1.).max(0.)
    }
    fn settle(&mut self) {
        (self.start, self.span) = (0., self.length);
        self.x = self.at / self.length * self.width;
    }
    /// The strip goes so that the playhead's time is where it is.
    fn anchor(&mut self) {
        let start = self.at - self.x / self.width * self.span;
        self.start = start.clamp(0., (self.length - self.span).max(0.));
    }

    /// How many times it opens until a frame is `FRAME` wide.
    fn openings(&self) -> u32 {
        let times = self.length / self.closest();
        match times > 1.01 {
            true => (times.ln() / MOST.ln()).ceil().max(1.) as u32,
            false => 0,
        }
    }
    fn closest(&self) -> f64 {
        self.width / FRAME * self.frame
    }
    fn span_at(&self, opened: u32) -> f64 {
        let share = f64::from(opened) / f64::from(self.openings().max(1));
        self.length * (self.closest() / self.length).powf(share)
    }

    /// A finger comes down at `x`. Within `reach` of the playhead it takes it
    /// from there; anywhere else, the playhead comes to it.
    pub(crate) fn press(&mut self, x: f64, reach: f64, now: Instant) {
        // Taken as it closes, it's as if it had closed.
        self.closing = None;
        self.settle();
        let off = self.x - x;
        let off = if off.abs() <= reach { off } else { 0. };
        self.held = Some(Held {
            finger: x,
            off,
            pressed: x,
            moved: false,
            rest: (x, now),
            wait: RESTED,
            opened: 0,
            from: x,
            armed: false,
            opening: None,
            last: now,
        });
        if off == 0. {
            self.come();
        }
    }
    pub(crate) fn drag(&mut self, to: f64, now: Instant) {
        let Some(held) = &mut self.held else {
            return;
        };
        if held.finger == to {
            return;
        }
        held.finger = to;
        held.moved |= (to - held.pressed).abs() > RESTS;
        held.armed |= (to - held.from).abs() > ARMED;
        if (to - held.rest.0).abs() > RESTS {
            (held.rest, held.wait) = ((to, now), RESTED);
        }
        self.come();
    }
    /// The playhead goes to the finger, and the time to the playhead.
    fn come(&mut self) {
        if let Some(held) = &self.held {
            self.x = (held.finger + held.off).clamp(0., self.width);
            self.at = self.start + self.x / self.width * self.span;
            self.at = self.at.min(self.last_frame() * self.frame);
        }
    }
    /// Opens it without waiting, for a finger known to have rested.
    pub(crate) fn rested(&mut self) {
        if let Some(held) = &mut self.held {
            held.wait = Duration::ZERO;
        }
    }
    pub(crate) fn release(&mut self, now: Instant) {
        // Where it was only clicked, it goes, though it took hold of it.
        if let Some(held) = &mut self.held
            && !held.moved
            && held.opened == 0
        {
            held.off = 0.;
            self.come();
        }
        self.at = self.at();
        if self.held.take().is_some() {
            self.closing = Some((now, self.x, self.span));
        }
    }

    /// How much of the strip runs on for a finger at its end, -1 to 1.
    fn running(&self) -> f64 {
        match &self.held {
            Some(held) if held.armed && held.opening.is_none() && held.opened > 0 => {
                let (left, right) = (self.x, self.width - self.x);
                match () {
                    _ if left < EDGE => (left - EDGE) / EDGE,
                    _ if right < EDGE => (EDGE - right) / EDGE,
                    _ => 0.,
                }
            }
            _ => 0.,
        }
    }
    /// Goes on to `now`: what opens, closes or runs on by itself. True while
    /// there's more to come. Without `animate` it opens and closes at once.
    pub(crate) fn step(&mut self, now: Instant, animate: bool) -> bool {
        let through = |since: Instant, takes: Duration| match animate {
            true => (now.saturating_duration_since(since).as_secs_f64() / takes.as_secs_f64())
                .clamp(0., 1.),
            false => 1.,
        };
        let between =
            |from: f64, to: f64, share: f64| (from.ln() * (1. - share) + to.ln() * share).exp();
        if let Some((since, x, span)) = self.closing {
            let share = through(since, CLOSES);
            if share >= 1. {
                self.closing = None;
                self.settle();
                return false;
            }
            // Easing out.
            let share = 1. - (1. - share).powi(3);
            let to = self.at / self.length * self.width;
            self.x = x + (to - x) * share;
            self.span = between(span, self.length, share);
            self.anchor();
            return true;
        }
        let (openings, runs) = (self.openings(), self.running());
        let Some(held) = &mut self.held else {
            return false;
        };
        let took = now.saturating_duration_since(held.last).as_secs_f64();
        held.last = now;
        if held.opening.is_none()
            && held.opened < openings
            && runs == 0.
            && now.saturating_duration_since(held.rest.1) >= held.wait
        {
            held.opened += 1;
            (held.from, held.armed) = (held.finger, false);
            let to = held.opened;
            let opening = Some((now, self.span, self.span_at(to)));
            if let Some(held) = &mut self.held {
                held.opening = opening;
            }
        }
        if let Some((since, from, to)) = self.held.as_ref().and_then(|held| held.opening) {
            let share = through(since, OPENS);
            self.span = between(from, to, share * share * (3. - 2. * share));
            self.anchor();
            if share >= 1.
                && let Some(held) = &mut self.held
            {
                self.span = to;
                held.opening = None;
                (held.rest, held.wait) = ((held.finger, now), AGAIN);
                self.anchor();
            }
            // At an end of the video, the strip can't go where it should.
            self.come();
            return true;
        }
        if runs != 0. {
            let by = runs * self.span * RUNS * took.min(0.05);
            let start = (self.start + by).clamp(0., self.length - self.span);
            let ran = start != self.start;
            self.start = start;
            self.come();
            if let Some(held) = &mut self.held {
                held.rest.1 = now;
            }
            return ran;
        }
        self.held
            .as_ref()
            .is_some_and(|held| held.opened < openings)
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

    const SHOWS: f64 = 1. / 30.;
    const WIDE: f64 = 500.;
    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn frame(at: f64) -> i64 {
        (at / SHOWS).round() as i64
    }
    fn bar(length: f64) -> (Scrub, Instant) {
        let mut bar = Scrub::new(length, SHOWS);
        bar.measure(WIDE);
        (bar, Instant::now())
    }
    /// Lets the display draw until `to`.
    fn draw(bar: &mut Scrub, from: Instant, to: Instant) {
        let mut now = from;
        while now <= to {
            bar.step(now, true);
            now += ms(8);
        }
    }

    #[test]
    fn a_place_is_a_time_however_fast_the_finger_goes() {
        for stride in [1, 5, 50, 400] {
            let (mut bar, start) = bar(100.);
            bar.press(0., 0., start);
            for (i, x) in (0..=400).step_by(stride).enumerate() {
                bar.drag(x as f64, start + ms(8 * i as u64));
            }
            assert!((bar.at() - 80.).abs() < SHOWS, "{}", bar.at());
            assert_eq!(bar.place(), 400.);
        }
    }
    #[test]
    fn near_the_playhead_it_is_taken_without_a_jump() {
        let (mut bar, start) = bar(100.);
        bar.go(20.);
        assert_eq!(bar.place(), 100.);
        bar.press(110., 22., start);
        assert!((bar.at() - 20.).abs() < 1e-6);
        bar.drag(160., start + ms(20));
        assert_eq!(bar.place(), 150.);
        bar.release(start + ms(30));
        // Further off, it comes to the finger; and so it does for a click.
        bar.press(300., 22., start + ms(400));
        assert_eq!(bar.place(), 300.);
        bar.release(start + ms(410));
        bar.press(310., 22., start + ms(900));
        assert_eq!(bar.place(), 300.);
        bar.release(start + ms(910));
        assert!((bar.at() - 62.).abs() < SHOWS);
    }
    #[test]
    fn held_still_it_opens_round_the_finger_to_single_frames() {
        let (mut bar, start) = bar(60.);
        bar.press(250., 0., start);
        let was = bar.at();
        draw(&mut bar, start, start + ms(270));
        assert_eq!(bar.window(), (0., 60.));
        draw(&mut bar, start + ms(272), start + ms(600));
        assert!(bar.settled());
        assert_eq!((bar.at(), bar.place()), (was, 250.));
        assert!((bar.window().1 - 50. * SHOWS).abs() < 1e-6);
        // A frame is ten points wide now, and back is the same way.
        for (i, off) in [10., 20., 30., 20., 10., 0.].into_iter().enumerate() {
            bar.drag(250. + off + 0.01, start + ms(700 + 10 * i as u64));
            assert_eq!(frame(bar.at()) - frame(was), off as i64 / 10);
        }
    }
    #[test]
    fn a_long_film_opens_twice_and_a_short_one_needn_t() {
        let (mut bar, start) = bar(7200.);
        bar.press(250., 0., start);
        draw(&mut bar, start, start + ms(600));
        let once = bar.window().1;
        assert!((60.0..200.).contains(&once), "{once}");
        draw(&mut bar, start + ms(608), start + ms(1500));
        assert!((bar.window().1 - 50. * SHOWS).abs() < 1e-6);
        assert!((bar.at() - 3600.).abs() < SHOWS);
        let mut short = Scrub::new(1., SHOWS);
        short.measure(WIDE);
        short.press(250., 0., start);
        assert!(!short.step(start + ms(400), true));
        assert_eq!(short.window(), (0., 1.));
    }
    #[test]
    fn let_go_the_frame_stays_and_the_strip_closes() {
        let (mut bar, start) = bar(60.);
        bar.press(120., 0., start);
        draw(&mut bar, start, start + ms(700));
        bar.drag(147., start + ms(710));
        let was = bar.at();
        bar.release(start + ms(720));
        assert!(!bar.held());
        assert_eq!(bar.at(), was);
        draw(&mut bar, start + ms(720), start + ms(1000));
        assert_eq!((bar.at(), bar.window()), (was, (0., 60.)));
        assert!((bar.place() - was / 60. * WIDE).abs() < 1e-6);
        assert!(!bar.step(start + ms(1100), true));
    }
    #[test]
    fn at_an_open_strips_end_it_runs_on_to_the_videos() {
        let (mut bar, start) = bar(60.);
        bar.press(20., 0., start);
        draw(&mut bar, start, start + ms(700));
        let was = bar.at();
        // Opened there, it waits for the finger to push.
        draw(&mut bar, start + ms(708), start + ms(1000));
        assert_eq!(bar.at(), was);
        bar.drag(2., start + ms(1010));
        draw(&mut bar, start + ms(1010), start + ms(4000));
        assert_eq!(bar.window().0, 0.);
        assert!(bar.at() < 10. * SHOWS, "{}", bar.at());
    }
    #[test]
    fn it_keeps_inside_the_video_and_opens_at_once_without_motion() {
        let (mut bar, start) = bar(10.);
        bar.press(100., 0., start);
        bar.drag(-9000., start + ms(8));
        assert_eq!(bar.at(), 0.);
        bar.drag(9000., start + ms(16));
        // The last frame, not the end, where there's nothing to see.
        assert_eq!(frame(bar.at()), 299);
        bar.release(start + ms(20));
        bar.step(start + ms(20), false);
        assert!(bar.settled());
        bar.follow(4.);
        assert_eq!((bar.at(), bar.place()), (4., 200.));
        bar.press(200., 22., start + ms(100));
        bar.rested();
        bar.step(start + ms(100), false);
        assert!(bar.settled() && bar.open() > 0.);
    }
    #[test]
    fn times_are_said_as_people_say_them() {
        assert_eq!(clock(0., SHOWS, false), "0:00");
        assert_eq!(clock(65.4, SHOWS, false), "1:05");
        assert_eq!(clock(3723., SHOWS, false), "1:02:03");
        assert_eq!(clock(22. + 20. * SHOWS, SHOWS, true), "0:22.20");
        assert_eq!(clock(11. + 2. * SHOWS, SHOWS, true), "0:11.02");
        assert_eq!(clock(12., SHOWS, true), "0:12.00");
    }
}

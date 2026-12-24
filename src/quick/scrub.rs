//! How the seek bar moves: under a finger the video goes with it, let go
//! it runs on and slows, and it always stops on a frame.
use std::time::{Duration, Instant};

/// How far a finger goes for a second of video, in points.
pub(crate) const SECOND: f64 = 27.;
/// How quickly a flick slows: the share of its speed left after a second.
const RUN_ON: f64 = 0.06;
/// Slower than this, in points a second, a flick is over.
const STILL: f64 = 14.;
/// A finger that rested this long before it let go flicked nothing.
const RESTED: Duration = Duration::from_millis(70);
/// Fine control: moved slower than this, in points a second, a finger goes
/// through the frames one by one.
const FINE: f64 = 45.;
/// How far a finger then goes for a frame, in points.
const FINE_FRAME: f64 = 7.;

/// The bar's movement. Times are seconds into the video.
#[derive(Clone, Debug)]
pub(crate) struct Scrub {
    at: f64,
    length: f64,
    frame: f64,
    doing: Doing,
}
#[derive(Clone, Debug, PartialEq)]
enum Doing {
    Following,
    Held {
        x: f64,
        when: Instant,
        /// The finger's speed, in points a second, smoothed.
        speed: f64,
        /// How fast the video goes, in seconds a second.
        going: f64,
    },
    Running {
        speed: f64,
        when: Instant,
    },
}

impl Scrub {
    pub(crate) fn new(length: f64, frame: f64) -> Self {
        Self {
            at: 0.,
            length,
            frame: frame.max(0.001),
            doing: Doing::Following,
        }
    }
    /// Where the bar is.
    pub(crate) fn at(&self) -> f64 {
        self.at
    }
    /// A finger has it, or it runs on from one.
    pub(crate) fn busy(&self) -> bool {
        self.doing != Doing::Following
    }
    pub(crate) fn held(&self) -> bool {
        matches!(self.doing, Doing::Held { .. })
    }
    /// The video, playing, has come to `at`.
    pub(crate) fn follow(&mut self, at: f64) {
        if !self.busy() {
            self.at = at.clamp(0., self.length);
        }
    }
    /// Taken straight to a time, by a key or a screen reader.
    pub(crate) fn go(&mut self, at: f64) {
        self.doing = Doing::Following;
        self.at = self.on_a_frame(at);
    }
    pub(crate) fn press(&mut self, x: f64, now: Instant) {
        self.doing = Doing::Held {
            x,
            when: now,
            speed: 0.,
            going: 0.,
        };
    }
    /// The finger is at `x`. To the left goes on, as the frames slide by.
    pub(crate) fn drag(&mut self, to: f64, now: Instant) {
        let Doing::Held {
            x,
            when,
            speed,
            going,
        } = &mut self.doing
        else {
            return;
        };
        let moved = *x - to;
        let took = now
            .saturating_duration_since(*when)
            .as_secs_f64()
            .max(0.001);
        // Over about 40 ms, so one uneven step doesn't show.
        let share = 1. - (-took / 0.04).exp();
        *speed += (moved.abs() / took - *speed) * share;
        // From one frame at a time to the bar's own scale, with no step.
        let coarse = 1. / SECOND;
        let fine = (self.frame / FINE_FRAME).min(coarse);
        let blend = ((*speed - FINE) / (3. * FINE)).clamp(0., 1.);
        let blend = blend * blend * (3. - 2. * blend);
        let step = moved * (fine + (coarse - fine) * blend);
        *going += (step / took - *going) * share;
        (*x, *when) = (to, now);
        self.at = (self.at + step).clamp(0., self.length);
    }
    pub(crate) fn release(&mut self, now: Instant) {
        let Doing::Held { when, going, .. } = self.doing else {
            return;
        };
        let flicked =
            now.saturating_duration_since(when) < RESTED && (going * SECOND).abs() > 4. * STILL;
        if flicked {
            self.doing = Doing::Running {
                speed: going,
                when: now,
            };
        } else {
            self.go(self.at);
        }
    }
    /// Moves a flick on to `now`; true while it goes on.
    pub(crate) fn step(&mut self, now: Instant) -> bool {
        let Doing::Running { speed, when } = &mut self.doing else {
            return false;
        };
        let took = now.saturating_duration_since(*when).as_secs_f64();
        let rate = -RUN_ON.ln();
        let left = (-rate * took).exp();
        let to = self.at + *speed * (1. - left) / rate;
        *speed *= left;
        *when = now;
        let over = (*speed * SECOND).abs() < STILL || to <= 0. || to >= self.length;
        self.at = to.clamp(0., self.length);
        if over {
            self.go(self.at);
        }
        !over
    }
    fn on_a_frame(&self, at: f64) -> f64 {
        let last = (self.length / self.frame).ceil() - 1.;
        (at / self.frame).round().clamp(0., last.max(0.)) * self.frame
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
    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn frames(at: f64) -> f64 {
        (at / FRAME - (at / FRAME).round()).abs()
    }

    #[test]
    fn it_goes_with_the_finger_and_stops_on_a_frame() {
        let (mut bar, start) = (Scrub::new(94., FRAME), Instant::now());
        bar.go(20.);
        bar.press(500., start);
        for i in 1..=20 {
            bar.drag(500. - 10. * i as f64, start + ms(8 * i));
        }
        assert!(bar.at() > 25. && bar.at() < 28., "{}", bar.at());
        // Held still, then let go: it stays.
        bar.release(start + ms(400));
        assert!(!bar.busy());
        assert!(frames(bar.at()) < 1e-6);
    }
    #[test]
    fn a_flick_runs_on_and_slows_to_a_frame() {
        let (mut bar, start) = (Scrub::new(94., FRAME), Instant::now());
        bar.go(20.);
        bar.press(500., start);
        for i in 1..=10 {
            bar.drag(500. - 15. * i as f64, start + ms(8 * i));
        }
        let let_go = bar.at();
        bar.release(start + ms(81));
        assert!(bar.busy());
        let (mut now, mut last, mut stride) = (start + ms(81), let_go, f64::MAX);
        while bar.step(now) {
            let went = bar.at() - last;
            assert!(went >= 0. && went <= stride + 1e-9, "it only slows");
            (last, stride) = (bar.at(), if went > 0. { went } else { stride });
            now += ms(8);
        }
        assert!(bar.at() > let_go + 3., "{} from {let_go}", bar.at());
        assert!(now - start < Duration::from_secs(3));
        assert!(frames(bar.at()) < 1e-6);
    }
    #[test]
    fn a_slow_finger_goes_frame_by_frame() {
        let (mut bar, start) = (Scrub::new(94., FRAME), Instant::now());
        bar.go(20.);
        bar.press(500., start);
        // 28 points in just over a second: four frames, not a second.
        for i in 1..=140 {
            bar.drag(500. - 0.2 * i as f64, start + ms(8 * i));
        }
        let went = (bar.at() - 20.) / FRAME;
        assert!((3.0..5.).contains(&went), "{went} frames");
    }
    #[test]
    fn it_keeps_inside_the_video() {
        let (mut bar, start) = (Scrub::new(10., FRAME), Instant::now());
        bar.press(0., start);
        bar.drag(9000., start + ms(8));
        assert_eq!(bar.at(), 0.);
        bar.drag(-9000., start + ms(16));
        assert_eq!(bar.at(), 10.);
        bar.release(start + ms(200));
        // The last frame, not the end, where there's nothing to see.
        assert!((bar.at() - (10. - FRAME)).abs() < 1e-6);
        bar.follow(4.);
        assert_eq!(bar.at(), 4.);
    }
    #[test]
    fn times_are_said_as_people_say_them() {
        assert_eq!(clock(0., FRAME, false), "0:00");
        assert_eq!(clock(65.4, FRAME, false), "1:05");
        assert_eq!(clock(3723., FRAME, false), "1:02:03");
        assert_eq!(clock(22. + 20. * FRAME, FRAME, true), "0:22.20");
        assert_eq!(clock(11. + 2. * FRAME, FRAME, true), "0:11.02");
        assert_eq!(clock(12., FRAME, true), "0:12.00");
    }
}

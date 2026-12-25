//! An arrow key held down scrolls at one steady speed, from the press until
//! it's let go: not a step for each time the key repeats, which pauses after
//! the first and pulses from then on.
use std::time::Instant;

/// How far a tap goes, in points: a held key never goes less.
pub(super) const LINE: f32 = 80.;
/// How fast it scrolls while the key's down, in points a second.
const SPEED: f32 = 1100.;
/// How quickly it gets up to speed, and comes to rest, per second.
const RATE: f32 = 14.;
/// Nearer than this it's there, in points.
const THERE: f32 = 0.5;

#[derive(Default)]
pub(super) struct Drive {
    going: Option<Going>,
}
struct Going {
    /// Down is 1, up -1.
    way: f32,
    held: bool,
    began: f32,
    /// Where it's heading, and where it is, to a fraction of a pixel.
    goal: f32,
    at: f32,
    /// Where it last put the page: anywhere else, something else moved it.
    put: f32,
    last: Instant,
}

impl Drive {
    /// The key goes down, the page being `at` that far down it.
    pub(super) fn press(&mut self, down: bool, at: f32, now: Instant) {
        let way = if down { 1. } else { -1. };
        // Turned round, it starts again from where it is.
        let going = self.going.take().filter(|going| going.way == way);
        let from = going.as_ref().map_or(at, |going| going.goal);
        self.going = Some(Going {
            way,
            held: true,
            began: from,
            goal: from,
            at: going.as_ref().map_or(at, |going| going.at),
            put: at,
            last: going.map_or(now, |going| going.last),
        });
    }
    /// It's let go: it comes to rest, a line on at least.
    pub(super) fn release(&mut self) {
        if let Some(going) = &mut self.going
            && std::mem::take(&mut going.held)
        {
            let least = going.began + going.way * LINE;
            going.goal = match going.way > 0. {
                true => going.goal.max(least),
                false => going.goal.min(least),
            };
        }
    }
    pub(super) fn stop(&mut self) {
        self.going = None;
    }
    #[cfg(test)]
    fn is_going(&self) -> bool {
        self.going.is_some()
    }
    /// Where the page is to be at `now`, given that it's `at` and goes from
    /// 0 to `most`.
    pub(super) fn step(&mut self, at: f32, most: f32, now: Instant) -> Option<f32> {
        let going = self.going.as_mut()?;
        // A frame that comes late goes no further than a slow one would.
        let since = now.saturating_duration_since(going.last).as_secs_f32();
        let since = since.min(0.05);
        going.last = now;
        // The wheel moved it too.
        let moved = at - going.put;
        if moved.abs() > 1. {
            going.at += moved;
            going.goal += moved;
        }
        if going.held {
            going.goal += going.way * SPEED * since;
        }
        going.goal = going.goal.clamp(0., most);
        going.at = going.goal - (going.goal - going.at) * (-RATE * since).exp();
        let there = (going.goal - going.at).abs() < THERE;
        let ended = going.goal == 0. || going.goal == most;
        let to = if there { going.goal } else { going.at };
        going.put = to;
        if there && (!going.held || ended) {
            self.going = None;
        }
        Some(to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Runs `drive` from `at` for `ms` at 120 frames a second: where it is
    /// after each.
    fn run(drive: &mut Drive, at: f32, from: Instant, ms: u64) -> Vec<f32> {
        let mut places = vec![at];
        for frame in 1..=ms * 120 / 1000 {
            let now = from + Duration::from_micros(frame * 8333);
            let last = places[places.len() - 1];
            places.push(drive.step(last, 10_000., now).unwrap_or(last));
        }
        places
    }

    #[test]
    fn a_tap_goes_a_line() {
        let (mut drive, now) = (Drive::default(), Instant::now());
        for (down, at, to) in [(true, 500., 580.), (false, 500., 420.)] {
            drive.press(down, at, now);
            drive.release();
            assert_eq!(run(&mut drive, at, now, 900).pop(), Some(to));
            assert!(!drive.is_going());
        }
    }
    #[test]
    fn a_held_key_never_pauses_or_pulses() {
        let (mut drive, now) = (Drive::default(), Instant::now());
        drive.press(true, 0., now);
        let places = run(&mut drive, 0., now, 1000);
        let steps: Vec<f32> = places.windows(2).map(|two| two[1] - two[0]).collect();
        for two in steps.windows(2) {
            assert!(two[1] > two[0] - 0.01, "it slowed: {two:?}");
        }
        assert!((steps[steps.len() - 1] - SPEED / 120.).abs() < 0.1);
        // Let go, it slows evenly and stops.
        drive.release();
        let at = places[places.len() - 1];
        let after = run(&mut drive, at, now + Duration::from_secs(1), 900);
        assert!(!drive.is_going());
        assert!((40. ..140.).contains(&(after[after.len() - 1] - at)));
    }
    #[test]
    fn it_ends_at_the_end_and_goes_on_from_a_wheel() {
        let (mut drive, now) = (Drive::default(), Instant::now());
        drive.press(false, 30., now);
        assert_eq!(run(&mut drive, 30., now, 900).pop(), Some(0.));
        assert!(!drive.is_going());
        drive.press(true, 100., now);
        let next = now + Duration::from_millis(8);
        let at = drive.step(100., 10_000., next).unwrap();
        let on = drive.step(at + 300., 10_000., next).unwrap();
        assert_eq!(on, at + 300.);
    }
}

//! The click and held-press spring shared by the file views.
use std::time::Instant;

/// One bounded visual press. Layout and activation never wait for it.
pub struct PressSpring {
    /// When the item starts to press in, `HOLD` after the button went down.
    compress_from: Instant,
    /// When the press springs back, and its scale and velocity then.
    release: Option<(Instant, f32, f32)>,
    /// Released before the press showed: a quick click, playing as a tap.
    tapped: bool,
}
impl PressSpring {
    pub fn new(now: Instant) -> Self {
        Self::held(now + std::time::Duration::from_secs_f32(Self::HOLD))
    }

    /// Start compression after the frontend has recognized a hold.
    pub fn held(now: Instant) -> Self {
        Self {
            compress_from: now,
            release: None,
            tapped: false,
        }
    }
    // A critically damped press, and the shared bounce back from it.
    const DEPTH: f32 = 0.08;
    const PRESS_RATE: f32 = 65.;
    const RELEASE_RATE: f32 = 34.;
    /// The press shows only once the button has been held this long. It's past
    /// how long a touchpad's tap holds it (libinput waits 180 ms, in case the
    /// tap becomes a drag), so a tap is as quick a click as any. If the pointer
    /// travels past `SLOP` first, it is a drag and the press never shows;
    /// released first, it is a click and plays as a tap.
    const HOLD: f32 = 0.25;
    /// How far the pointer may travel from where it went down and still be
    /// a click, in logical pixels: Skaera's drag threshold, so the press is
    /// dropped as the drag begins.
    pub const SLOP: f32 = 2.;
    /// Every press presses in for at least this long before springing back
    /// (94% of its depth), so a click looks the same however brief it was.
    const MIN_PRESS: f32 = 0.07;

    /// How long the item has been pressing in at `at`.
    fn pressed(&self, at: Instant) -> f32 {
        at.saturating_duration_since(self.compress_from)
            .as_secs_f32()
    }

    fn response(from: f32, velocity: f32, target: f32, rate: f32, t: f32) -> (f32, f32) {
        let displacement = from - target;
        let coefficient = velocity + rate * displacement;
        let decay = (-rate * t).exp();
        (
            target + (displacement + coefficient * t) * decay,
            (velocity - rate * coefficient * t) * decay,
        )
    }

    /// The release: critically damped, gliding back to full size with no
    /// overshoot. Even the shared bounce's slight overshoot rounds to a
    /// whole-pixel wobble on a thumbnail, so a press doesn't bounce.
    fn bounce(from: f32, velocity: f32, target: f32, t: f32) -> (f32, f32) {
        Self::response(from, velocity, target, Self::RELEASE_RATE, t)
    }

    fn settled(scale: f32, velocity: f32, target: f32) -> bool {
        (scale - target).abs() < 0.00002 && velocity.abs() < 0.002
    }

    fn compression(&self, at: Instant) -> (f32, f32) {
        Self::response(1., 0., 1. - Self::DEPTH, Self::PRESS_RATE, self.pressed(at))
    }
    /// Whether the press has shown yet: a drag that starts before it does
    /// leaves the item still.
    pub fn shown(&self, now: Instant) -> bool {
        now > self.compress_from
    }
    /// The button is up. A click springs back once it has pressed in for
    /// `MIN_PRESS`; one released before its press began presses in from now.
    pub fn release(&mut self, now: Instant) {
        if self.release.is_some() {
            return;
        }
        if now < self.compress_from {
            self.compress_from = now;
            self.tapped = true;
        }
        let at = self.compress_from + std::time::Duration::from_secs_f32(Self::MIN_PRESS);
        let at = at.max(now);
        let (scale, velocity) = self.compression(at);
        self.release = Some((at, scale, velocity));
    }
    /// The item is being dragged: spring back from wherever the press is.
    pub fn release_now(&mut self, now: Instant) {
        let (scale, velocity) = self.compression(now);
        self.release = Some((now, scale, velocity));
    }
    /// Whether this was a quick click, released before its press showed.
    pub fn tapped(&self) -> bool {
        self.tapped
    }
    /// How long until a released click springs back.
    #[cfg(test)]
    fn tap_delay(&self, now: Instant) -> Option<std::time::Duration> {
        let (at, ..) = self.release?;
        Some(at.saturating_duration_since(now))
    }
    pub fn sample(&self, now: Instant) -> (f32, bool, bool) {
        if let Some((at, from, velocity)) = self.release
            && now >= at
        {
            let (scale, speed) = Self::bounce(from, velocity, 1., (now - at).as_secs_f32());
            return if Self::settled(scale, speed, 1.) {
                (1., false, true)
            } else {
                (scale, true, false)
            };
        }
        if now < self.compress_from {
            // Not yet: keep frames coming until the press shows.
            return (1., true, false);
        }
        let (scale, speed) = self.compression(now);
        let target = 1. - Self::DEPTH;
        if self.release.is_none() && Self::settled(scale, speed, target) {
            (target, false, false)
        } else {
            (scale, true, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn every_click_presses_in_fully_before_it_springs_back() {
        let now = Instant::now();
        for held in [5, 20, 50, 70, 200] {
            let mut press = PressSpring::new(now);
            let released_at = press.compress_from + Duration::from_millis(held);
            press.release(released_at);
            let (at, scale, _) = press.release.unwrap();
            assert!(scale < 1. - 0.9 * PressSpring::DEPTH, "{held}: {scale}");
            assert_eq!(
                at - released_at,
                Duration::from_millis(70u64.saturating_sub(held))
            );
            assert_eq!(
                press.sample(at + Duration::from_millis(600)),
                (1., false, true)
            );
        }
    }

    #[test]
    fn the_press_waits_and_a_release_inside_the_wait_taps() {
        let now = Instant::now();
        let mut press = PressSpring::new(now);
        assert!(!press.shown(now));
        assert_eq!(press.sample(now).0, 1.);
        press.release(now);
        assert!(press.tapped());
        assert_eq!(press.tap_delay(now), Some(Duration::from_millis(70)));
        let target = 1. - PressSpring::DEPTH;
        assert!((press.sample(now + Duration::from_millis(55)).0 - target).abs() < 0.012);

        // A touchpad's tap, its button held a while after the finger's gone.
        let mut tap = PressSpring::new(now);
        let up = now + Duration::from_millis(200);
        assert!(!tap.shown(up));
        tap.release(up);
        assert!(tap.tapped());

        let mut hold = PressSpring::new(now);
        let held_at = now + Duration::from_millis(600);
        assert!(hold.shown(held_at));
        assert_eq!(hold.sample(held_at), (target, false, false));
        hold.release_now(held_at);
        assert_eq!(hold.tap_delay(held_at), Some(Duration::ZERO));
        assert_eq!(
            hold.sample(held_at + Duration::from_millis(600)),
            (1., false, true)
        );
    }

    #[test]
    fn releases_are_continuous_and_never_overshoot() {
        for held_ms in [0, 4, 8, 16, 30, 60, 100, 500] {
            let (scale, velocity) = PressSpring::response(
                1.,
                0.,
                1. - PressSpring::DEPTH,
                PressSpring::PRESS_RATE,
                held_ms as f32 / 1000.,
            );
            let (at_release, speed) = PressSpring::bounce(scale, velocity, 1., 0.);
            assert!((at_release - scale).abs() < 0.000001);
            assert!((speed - velocity).abs() < 0.0001);
            // It glides back and never passes full size: no wobble. A press
            // still moving inward carries on a touch first, then only rises.
            let (mut last, mut rising) = (scale, false);
            for ms in 0..=600 {
                let (value, speed) = PressSpring::bounce(scale, velocity, 1., ms as f32 / 1000.);
                assert!(value <= 1. + 1e-6, "hold={held_ms}, t={ms}, scale={value}");
                if value > last + 1e-7 {
                    rising = true;
                }
                assert!(
                    !rising || value >= last - 1e-6,
                    "hold={held_ms}, t={ms}: wobble"
                );
                last = value;
                if ms == 600 {
                    assert!(PressSpring::settled(value, speed, 1.), "{value} {speed}");
                }
            }
        }
    }

    #[test]
    fn a_held_press_and_its_release_both_come_to_rest_exactly() {
        let start = Instant::now();
        let mut press = PressSpring::new(start);
        let held = start + std::time::Duration::from_millis(600);
        // Held, it rests at its depth and asks for no more frames.
        assert_eq!(press.sample(held), (1. - PressSpring::DEPTH, false, false));
        press.release(held);
        // Released, it ends at full size, settled.
        let after = held + std::time::Duration::from_millis(600);
        assert_eq!(press.sample(after), (1., false, true));
    }
}

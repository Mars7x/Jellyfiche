/// The three durations everything moves by. A change of state (selection,
/// a press, the focus ring; hover is instant) takes `HIGHLIGHT_SECONDS`; something moving
/// or appearing (an edge, a glide, a dialog's scrim, a drag's return)
/// `MOVE_SECONDS`; a page coming in at phone width `PAGE_SECONDS`.
/// They are the shared widgets' (`skaera::widgets::motion`), by Aera's names.
pub const HIGHLIGHT_SECONDS: f32 = skaera::widgets::motion::QUICK;
pub const MOVE_SECONDS: f32 = skaera::widgets::motion::MOVE;
pub const PAGE_SECONDS: f32 = skaera::widgets::motion::PAGE;
pub fn reveal(elapsed: std::time::Duration) -> (f32, bool) {
    let t = elapsed.as_secs_f32() / HIGHLIGHT_SECONDS;
    (ease(t), t < 1.)
}
#[cfg(test)]
pub use skaera::widgets::motion::freeze_clock;
/// Motion's time source, the shared widgets': the real clock, which tests
/// may pin per thread with `freeze_clock` so that animation assertions do
/// not depend on scheduling.
pub use skaera::widgets::motion::{elapsed, now};
use std::time::Instant;
#[derive(Clone, Copy)]
pub enum Kind {
    ItemRemove,
    Dialog,
    DialogClose,
}
pub struct Motion {
    pub kind: Kind,
    start: Instant,
}
/// The ease-out every glide in Aera shares, the core's so its curves match.
pub use aera_core::drag_motion::ease;
/// Symmetric ease-in-out (smootherstep): no velocity jump at either end.
pub use skaera::widgets::motion::ease_in_out;
impl Motion {
    pub fn new(kind: Kind) -> Self {
        Self { kind, start: now() }
    }
    /// How far through it is, 0 to 1, as the clock runs.
    pub fn progress(&self) -> f32 {
        (elapsed(self.start).as_secs_f32() * 1000. / self.duration_ms()).min(1.)
    }
    fn duration_ms(&self) -> f32 {
        match self.kind {
            Kind::ItemRemove => 70.,
            // Skaera's: a dialog snaps in on its spring over SNAP and goes
            // over EXIT, as Skaera times its own.
            Kind::DialogClose => skaera::widgets::motion::EXIT * 1000.,
            Kind::Dialog => skaera::widgets::motion::SNAP * 1000.,
        }
    }
    pub fn sample(&self) -> (f32, f32, f32, bool) {
        let t = self.progress();
        match self.kind {
            Kind::ItemRemove => (0., 1. - ease(t), 1. - 0.04 * ease(t), t < 1.),
            Kind::Dialog => (0., ease(t), 1., t < 1.),
            Kind::DialogClose => (0., 1. - ease(t), 1., t < 1.),
        }
    }
}

/// One visual press and the identity of the item receiving it.
pub struct FilePress {
    pub path: std::path::PathBuf,
    pub inode: u64,
    spring: aera_core::item_press::PressSpring,
}
impl FilePress {
    pub fn new(path: std::path::PathBuf, inode: u64) -> Self {
        Self {
            path,
            inode,
            spring: aera_core::item_press::PressSpring::new(now()),
        }
    }

    pub const SLOP: f32 = aera_core::item_press::PressSpring::SLOP;

    pub fn shown(&self) -> bool {
        self.spring.shown(now())
    }

    pub fn release(&mut self) {
        self.spring.release(now());
    }

    pub fn release_now(&mut self) {
        self.spring.release_now(now());
    }

    pub fn tapped(&self) -> bool {
        self.spring.tapped()
    }

    pub fn sample(&self) -> (f32, bool, bool) {
        self.spring.sample(now())
    }
}

pub struct VisibilityFade {
    duration_ms: f32,
    from: f32,
    to: f32,
    start: Instant,
    curve: fn(f32) -> f32,
}
impl Default for VisibilityFade {
    fn default() -> Self {
        Self {
            duration_ms: 140.,
            from: 0.,
            to: 0.,
            start: now(),
            curve: ease,
        }
    }
}
/// How long a header's edge takes to come or go.
pub const EDGE_FADE_MS: f32 = MOVE_SECONDS * 1000.;
/// Eases out gently: under way at once, as a fade answering the scroll
/// must be, and settling over the rest of its time, so it reads as a fade.
pub fn ease_out_soft(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t) * (1. - t)
}
impl VisibilityFade {
    /// The fade every header's edge shares, the tab bar's included: it
    /// starts at once and eases out over `EDGE_FADE_MS`, so it reads as a
    /// fade even where a short list reaches its end in one step. Eased in
    /// too, it was slow to start; over 140 ms with a steeper curve, it popped.
    pub fn edge() -> Self {
        Self::with_duration(EDGE_FADE_MS).with_curve(ease_out_soft)
    }
    pub fn with_duration(duration_ms: f32) -> Self {
        Self {
            duration_ms,
            ..Self::default()
        }
    }
    pub fn with_curve(self, curve: fn(f32) -> f32) -> Self {
        Self { curve, ..self }
    }
    pub fn retarget(&mut self, target: f32, animate: bool) {
        if !animate {
            self.from = target;
            self.to = target;
            return;
        }
        if self.to == target {
            return;
        }
        self.from = self.sample().0;
        self.to = target;
        self.start = now();
    }
    pub fn sample(&self) -> (f32, bool) {
        let t = elapsed(self.start).as_secs_f32() * 1000. / self.duration_ms;
        (
            self.from + (self.to - self.from) * (self.curve)(t),
            t < 1. && self.from != self.to,
        )
    }
}

#[cfg(test)]
mod fade_tests {
    use super::*;
    #[test]
    fn fade_finishes_at_the_exact_rest_state() {
        let mut fade = VisibilityFade::default();
        fade.retarget(0.0001, false);
        fade.retarget(0., true);
        assert!(fade.sample().1);
        fade.start = Instant::now() - std::time::Duration::from_millis(150);
        assert_eq!(fade.sample(), (0., false));
    }
}

#[cfg(test)]
mod switch_tests {
    use super::*;
    #[test]
    fn ease_in_out_is_symmetric_and_starts_and_ends_at_rest() {
        assert_eq!(ease_in_out(0.), 0.);
        assert_eq!(ease_in_out(1.), 1.);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-6);
        for i in 1..50 {
            let t = i as f32 / 100.;
            assert!((ease_in_out(t) + ease_in_out(1. - t) - 1.).abs() < 1e-5);
            assert!(ease_in_out(t + 0.01) > ease_in_out(t));
        }
        // Near-zero slope at both ends: no jump when a transition starts or settles.
        assert!(ease_in_out(0.02) < 0.001 && ease_in_out(0.98) > 0.999);
    }
}

/// The three durations everything moves by. A change of state (selection,
/// a press, the focus ring; hover fades on the shared widgets' times) takes `HIGHLIGHT_SECONDS`; something moving
/// or appearing (an edge, a glide, a dialog's scrim, a drag's return)
/// `MOVE_SECONDS`. Pages
/// slide on the shared widgets' spring (`motion::page_progress`).
/// They are the shared widgets' (`skaera::widgets::motion`), by Jellyfiche's names.
pub const HIGHLIGHT_SECONDS: f32 = skaera::widgets::motion::QUICK;
pub const MOVE_SECONDS: f32 = skaera::widgets::motion::MOVE;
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
/// An item removed from the folder, shrinking a little as it fades.
pub struct Removal(Instant);
/// The ease-out every glide in Jellyfiche shares, the core's so its curves match.
pub use jellyfiche_core::drag_motion::ease;
impl Removal {
    pub fn new() -> Self {
        Self(now())
    }
    /// Its opacity, its scale, and whether it's still going.
    pub fn sample(&self) -> (f32, f32, bool) {
        let t = (elapsed(self.0).as_secs_f32() / 0.07).min(1.);
        (1. - ease(t), 1. - 0.04 * ease(t), t < 1.)
    }
}

/// One visual press and the identity of the item receiving it.
pub struct FilePress {
    pub path: std::path::PathBuf,
    pub inode: u64,
    spring: jellyfiche_core::item_press::PressSpring,
}
impl FilePress {
    pub fn new(path: std::path::PathBuf, inode: u64) -> Self {
        Self {
            path,
            inode,
            spring: jellyfiche_core::item_press::PressSpring::new(now()),
        }
    }

    pub const SLOP: f32 = jellyfiche_core::item_press::PressSpring::SLOP;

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
    /// How long it takes to come, and to go.
    duration_ms: [f32; 2],
    from: f32,
    to: f32,
    start: Instant,
    /// The curve it comes on, and goes on.
    curve: [fn(f32) -> f32; 2],
}
impl Default for VisibilityFade {
    fn default() -> Self {
        Self {
            duration_ms: [140.; 2],
            from: 0.,
            to: 0.,
            start: now(),
            curve: [ease; 2],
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
            duration_ms: [duration_ms; 2],
            ..Self::default()
        }
    }
    /// Coming over `enter` seconds and going over `exit`: Skaera's times.
    pub fn over(enter: f32, exit: f32) -> Self {
        Self {
            duration_ms: [enter * 1000., exit * 1000.],
            ..Self::default()
        }
    }
    pub fn with_curve(self, curve: fn(f32) -> f32) -> Self {
        Self {
            curve: [curve; 2],
            ..self
        }
    }
    /// Snapping in on Skaera's spring, and easing out: its search bar's.
    pub fn snapping() -> Self {
        use skaera::widgets::motion::{EXIT, SNAP, snap};
        let mut fade = Self::over(SNAP, EXIT);
        fade.curve[0] = snap;
        fade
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
        let way = usize::from(self.to < self.from);
        let t = elapsed(self.start).as_secs_f32() * 1000. / self.duration_ms[way];
        (
            self.from + (self.to - self.from) * (self.curve[way])(t),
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

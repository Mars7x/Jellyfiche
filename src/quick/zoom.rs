//! How far in the quick view is zoomed, and where it's looking.
use std::time::Instant;

/// How quickly a zoom gets where it's going, per second.
const RATE: f32 = 15.;
/// The furthest in.
const MOST: f32 = 8.;
/// As small as two fingers make it, until they let go.
const LEAST: f32 = 0.7;
/// What two clicks zoom to.
const CLOSER: f32 = 2.5;

/// How large what shows is, 1 filling the window, and how far its middle is
/// from the window's, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub(super) scale: f32,
    pub(super) x: f32,
    pub(super) y: f32,
}
const WHOLE: Look = Look {
    scale: 1.,
    x: 0.,
    y: 0.,
};

pub(super) struct Zoom {
    now: Look,
    goal: Look,
    /// The point that stays where it is, from the middle.
    pub(super) about: (f32, f32),
    last: Option<Instant>,
    /// Two fingers have hold of it.
    pinched: bool,
}
impl Default for Zoom {
    fn default() -> Self {
        Zoom {
            now: WHOLE,
            goal: WHOLE,
            about: (0., 0.),
            last: None,
            pinched: false,
        }
    }
}
impl Zoom {
    pub(super) fn now(&self) -> Look {
        self.now
    }
    #[cfg(test)]
    pub(super) fn heading(&self) -> f32 {
        self.goal.scale
    }
    pub(super) fn is_in(&self) -> bool {
        self.goal.scale > 1.01
    }
    pub(super) fn is_moving(&self) -> bool {
        self.pinched || self.is_easing()
    }
    /// Whether it goes on by itself.
    pub(super) fn is_easing(&self) -> bool {
        self.now != self.goal
    }
    /// Zooms by `times` about a point, which stays where it is. What shows is
    /// `size` when it fills the window, and there's `room` for it.
    pub(super) fn by(&mut self, times: f32, about: (f32, f32), size: Size, room: Size) {
        let scale = (self.goal.scale * times).clamp(1., MOST);
        // Nearly whole is whole.
        self.head_for(if scale < 1.02 { 1. } else { scale }, about);
        self.keep(size, room);
    }
    fn head_for(&mut self, scale: f32, about: (f32, f32)) {
        let times = scale / self.goal.scale;
        self.goal = Look {
            scale,
            x: about.0 - (about.0 - self.goal.x) * times,
            y: about.1 - (about.1 - self.goal.y) * times,
        };
        self.about = about;
    }
    /// Two fingers, now about a point, have moved `by` and spread by `times`:
    /// what's between them stays there, with nothing eased.
    pub(super) fn pinch(
        &mut self,
        times: f32,
        about: (f32, f32),
        by: (f32, f32),
        size: Size,
        room: Size,
    ) {
        // On from where it is, wherever it was going.
        (self.goal, self.pinched) = (self.now, true);
        (self.goal.x, self.goal.y) = (self.goal.x + by.0, self.goal.y + by.1);
        self.head_for((self.goal.scale * times).clamp(LEAST, MOST), about);
        self.keep(size, room);
        self.now = self.goal;
    }
    /// The fingers have gone. Whether they had hold of it.
    pub(super) fn let_go(&mut self, size: Size, room: Size) -> bool {
        let held = std::mem::take(&mut self.pinched);
        if held {
            self.by(1., self.about, size, room);
        }
        held
    }
    /// Two clicks at a point: closer there, or back to the whole.
    pub(super) fn turn(&mut self, about: (f32, f32), size: Size, room: Size) {
        let times = if self.is_in() { 1. / MOST } else { CLOSER };
        self.by(times, about, size, room);
    }
    /// Moves what shows, as far as there's more of it that way.
    pub(super) fn pan(&mut self, x: f32, y: f32, size: Size, room: Size) {
        let was = self.goal;
        (self.goal.x, self.goal.y) = (was.x + x, was.y + y);
        self.keep(size, room);
        // With the fingers, however far a zoom still has to go.
        self.now.x += self.goal.x - was.x;
        self.now.y += self.goal.y - was.y;
    }
    fn keep(&mut self, size: Size, room: Size) {
        let over = |size: f32, room: f32| ((size * self.goal.scale - room) / 2.).max(0.);
        let (x, y) = (over(size.0, room.0), over(size.1, room.1));
        self.goal.x = self.goal.x.clamp(-x, x);
        self.goal.y = self.goal.y.clamp(-y, y);
    }
    /// On to `now`, at once unless it `animate`s.
    pub(super) fn step(&mut self, now: Instant, animate: bool) {
        if !self.is_easing() {
            self.last = None;
            return;
        }
        let last = self.last.replace(now).unwrap_or(now);
        // A frame that comes late goes no further than a slow one would.
        let since = now.saturating_duration_since(last).as_secs_f32().min(0.05);
        let left = (-RATE * since).exp();
        let Look { scale, x, y } = self.goal;
        // All of it by the same share, so the point zoomed about stays put.
        let step = |now: f32, goal: f32| goal + (now - goal) * left;
        self.now = Look {
            scale: step(self.now.scale, scale),
            x: step(self.now.x, x),
            y: step(self.now.y, y),
        };
        let far = (self.now.x - x).abs().max((self.now.y - y).abs());
        if !animate || ((self.now.scale - scale).abs() < 0.001 && far < 0.3) {
            (self.now, self.last) = (self.goal, None);
        }
    }
}
type Size = (f32, f32);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const ROOM: Size = (1000., 600.);
    const SIZE: Size = (800., 600.);
    fn settle(zoom: &mut Zoom) {
        let start = Instant::now();
        for frame in 0..200 {
            zoom.step(start + Duration::from_millis(8 * frame), true);
        }
        assert!(!zoom.is_moving());
    }

    #[test]
    fn the_point_zoomed_about_stays_put_all_the_way() {
        let mut zoom = Zoom::default();
        let about = (100., -50.);
        zoom.by(3., about, SIZE, ROOM);
        let start = Instant::now();
        for frame in 0..60 {
            zoom.step(start + Duration::from_millis(8 * frame), true);
            let now = zoom.now();
            assert!((about.0 * now.scale + now.x - about.0).abs() < 0.01);
            assert!((about.1 * now.scale + now.y - about.1).abs() < 0.01);
        }
        assert!(zoom.now().scale > 2.9);
    }
    #[test]
    fn it_never_shows_past_the_edge() {
        let mut zoom = Zoom::default();
        zoom.by(2., (0., 0.), SIZE, ROOM);
        zoom.pan(5000., -5000., SIZE, ROOM);
        settle(&mut zoom);
        // 1600 across in 1000, and 1200 down in 600.
        assert_eq!((zoom.now().x, zoom.now().y), (300., -300.));
        // Narrower than the window still, it stays in the middle.
        let mut zoom = Zoom::default();
        zoom.by(1.2, (400., 0.), SIZE, ROOM);
        assert_eq!(zoom.goal.x, 0.);
    }
    #[test]
    fn a_pinch_goes_with_the_fingers() {
        let mut zoom = Zoom::default();
        // However slowly they spread, it's there at once.
        for _ in 0..100 {
            zoom.pinch(1.01, (100., 0.), (0., 0.), SIZE, ROOM);
            assert!(zoom.is_moving() && !zoom.is_easing());
        }
        assert!((zoom.now().scale - 1.01_f32.powi(100)).abs() < 0.01);
        let was = zoom.now();
        zoom.pinch(1., (120., 0.), (20., 0.), SIZE, ROOM);
        assert_eq!(zoom.now().x, was.x + 20.);
        assert!(zoom.let_go(SIZE, ROOM) && !zoom.let_go(SIZE, ROOM));
        assert!(!zoom.is_moving() && zoom.is_in());
        // Let go of nearly whole, it's whole.
        zoom.pinch(1.01 / zoom.now().scale, (0., 0.), (0., 0.), SIZE, ROOM);
        zoom.let_go(SIZE, ROOM);
        settle(&mut zoom);
        assert_eq!(zoom.now(), WHOLE);
    }
    #[test]
    fn two_clicks_go_closer_and_back() {
        let mut zoom = Zoom::default();
        zoom.turn((50., 50.), SIZE, ROOM);
        assert!(zoom.is_in());
        zoom.turn((50., 50.), SIZE, ROOM);
        settle(&mut zoom);
        assert_eq!(zoom.now(), WHOLE);
        zoom.by(0.1, (0., 0.), SIZE, ROOM);
        assert!(!zoom.is_in() && !zoom.is_moving());
        zoom.by(100., (0., 0.), SIZE, ROOM);
        assert_eq!(zoom.goal.scale, MOST);
    }
}

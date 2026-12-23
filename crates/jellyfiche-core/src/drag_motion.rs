//! Toolkit-independent timing and curves for file drag feedback: what's
//! Jellyfiche's own. The drag's look and the drop's flight, ring and bounce are
//! Skaera's (`skaera::widgets::collections::dnd`).
use std::time::Duration;

pub const OPEN_SECONDS: f32 = 0.18;
pub const CLOSE_SECONDS: f32 = 0.16;
pub const RETURN_SECONDS: f32 = 0.24;
pub const COUNT_DELAY: f32 = 0.12;
pub const COUNT_SECONDS: f32 = 0.26;
pub const OVER_SHRINK: f32 = 0.25;
pub const SPRING_DELAY: Duration = Duration::from_millis(1200);

pub fn countdown(elapsed: f32, delay: f32) -> (f32, bool) {
    const BLINK: f32 = 0.24;
    let fill = delay - BLINK;
    if elapsed < fill {
        return ((elapsed / fill).clamp(0., 1.), false);
    }
    let blink = (elapsed - fill) / BLINK;
    (1., blink < 0.25 || (0.5..0.75).contains(&blink))
}

pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// Return cards travel first, then blend into the real artwork as they settle.
pub fn returning(elapsed: f32) -> (f32, f32) {
    let t = (elapsed / RETURN_SECONDS).clamp(0., 1.);
    let settle = ((t - 0.45) / 0.55).clamp(0., 1.);
    (ease(t), settle * settle * (3. - 2. * settle))
}

#[cfg(test)]
mod return_tests {
    use super::*;
    #[test]
    fn the_countdown_fills_then_blinks_twice() {
        let delay = 1.2;
        assert_eq!(countdown(0., delay), (0., false));
        let (half, lit) = countdown(0.48, delay);
        assert!((half - 0.5).abs() < 1e-3 && !lit);
        let fill = delay - 0.24;
        let lit = |t: f32| countdown(fill + t * 0.24, delay).1;
        assert!(lit(0.1) && !lit(0.3) && lit(0.6) && !lit(0.9));
        assert_eq!(countdown(fill + 0.01, delay).0, 1.);
    }
    #[test]
    fn return_travels_before_crossfading() {
        assert_eq!(returning(0.), (0., 0.));
        assert_eq!(returning(RETURN_SECONDS * 0.45).1, 0.);
        let (travel, fade) = returning(RETURN_SECONDS * 0.75);
        assert!(travel > 0.9 && fade > 0. && fade < 1.);
        assert_eq!(returning(RETURN_SECONDS), (1., 1.));
    }
}

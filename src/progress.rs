//! How the Skaera progress bar follows a running operation.
use std::time::Instant;

pub use jellyfiche_core::progress::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct Smooth {
    shown: f32,
    /// The first of two easing stages; `shown` follows it in turn.
    eased: f32,
    at: Option<Instant>,
}
/// Each stage's time constant: the bar trails a steady job by about twice
/// this.
const SMOOTH_SECONDS: f32 = crate::motion::MOVE_SECONDS;
impl Smooth {
    /// Moves toward `target`; returns the value to draw and whether it is
    /// still moving.
    pub fn step(&mut self, target: f32, animations: bool) -> (f32, bool) {
        let target = target.clamp(0., 1.).max(self.shown);
        let now = Instant::now();
        let dt = self
            .at
            .map_or(0., |t| now.duration_since(t).as_secs_f32().min(0.1));
        self.at = Some(now);
        if !animations {
            (self.shown, self.eased) = (target, target);
            return (target, false);
        }
        // Two easing stages one after the other: reports arrive as steps,
        // the first stage turns each into a curve and the second smooths the
        // joins, so the speed changes gradually instead of starting and
        // stopping at every report. Neither overshoots, so the bar never
        // passes the job or moves back.
        let k = 1. - (-dt / SMOOTH_SECONDS).exp();
        self.eased += (target - self.eased) * k;
        self.shown += (self.eased - self.shown) * k;
        if target - self.shown < 0.001 {
            (self.shown, self.eased) = (target, target);
        }
        (self.shown, self.shown < target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lower_report_never_pulls_the_bar_back() {
        let mut smooth = Smooth::default();
        assert_eq!(smooth.step(0.5, false), (0.5, false));
        assert_eq!(smooth.step(0.2, true).0, 0.5);
    }
    #[test]
    fn a_slow_job_glides_at_an_even_speed_without_passing_it() {
        let mut smooth = Smooth::default();
        let tick = std::time::Duration::from_millis(20);
        // Reports every 200 ms, of 2% each: a slow job.
        let mut target = 0.;
        let mut speeds = Vec::new();
        let mut last = (0., Instant::now());
        for report in 0..12 {
            target = 0.02 * (report + 1) as f32;
            for _ in 0..10 {
                let (shown, _) = smooth.step(target, true);
                let now = Instant::now();
                assert!(shown <= target + 1e-6, "never past the job");
                assert!(shown >= last.0, "never back");
                if report >= 6 {
                    speeds.push((shown - last.0) / now.duration_since(last.1).as_secs_f32());
                }
                last = (shown, now);
                std::thread::sleep(tick);
            }
        }
        // Once going, it keeps moving at a steady speed between reports,
        // rather than catching up with each one and stopping.
        let fastest = speeds.iter().copied().fold(0., f32::max);
        let slowest = speeds.iter().copied().fold(f32::MAX, f32::min);
        assert!(
            slowest > fastest * 0.4,
            "speed swings {slowest} to {fastest}"
        );
        assert!(smooth.step(target, true).0 > 0.15);
    }
}

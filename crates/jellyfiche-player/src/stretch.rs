//! Sound faster or slower at the pitch it had (WSOLA): short pieces of it,
//! further apart or closer than they were, each begun where it best carries
//! on from the one before.

/// A moment of sound, left and right.
pub type Pair = [f32; 2];

pub struct Stretch {
    speed: f64,
    /// Sound not used yet, and where in it the next piece should begin.
    from: Vec<Pair>,
    next: f64,
    /// How the last piece would have gone on.
    tail: Vec<Pair>,
    /// A piece's length, how much of it is faded in over the last one's
    /// tail, and how far from its place it may begin.
    piece: usize,
    fade: usize,
    reach: usize,
}

impl Stretch {
    pub fn new(speed: f64, rate: u32) -> Self {
        let ms = |ms: usize| rate as usize * ms / 1000;
        Stretch {
            speed,
            from: Vec::new(),
            next: 0.,
            tail: Vec::new(),
            piece: ms(36).max(8),
            fade: ms(9).max(4),
            reach: ms(9),
        }
    }

    /// Adds `sound`, and gives what can be made of it to `out`.
    pub fn push(&mut self, sound: &[Pair], mut out: impl FnMut(Pair)) {
        if self.speed == 1. {
            return sound.iter().for_each(|pair| out(*pair));
        }
        self.from.extend_from_slice(sound);
        loop {
            let place = self.next as usize;
            if place + self.reach + self.piece + self.fade > self.from.len() {
                break;
            }
            let start = self.best(place);
            let piece = &self.from[start..start + self.piece + self.fade];
            for (i, pair) in piece[..self.piece].iter().enumerate() {
                out(match self.tail.get(i) {
                    Some(old) => {
                        let new = (i as f32 + 0.5) / self.fade as f32;
                        [0, 1].map(|side| old[side] + (pair[side] - old[side]) * new)
                    }
                    None => *pair,
                });
            }
            self.tail.clear();
            self.tail.extend_from_slice(&piece[self.piece..]);
            self.next += self.piece as f64 * self.speed;
        }
        let used = (self.next as usize)
            .saturating_sub(self.reach)
            .min(self.from.len());
        self.from.drain(..used);
        self.next -= used as f64;
    }

    /// Where near `place` the sound is most like the last piece's tail.
    fn best(&self, place: usize) -> usize {
        if self.tail.is_empty() {
            return place;
        }
        // Every fourth moment is enough to find the place by.
        let alike = |start: usize| {
            let (mut both, mut power) = (0f32, 1e-9f32);
            for i in (0..self.fade).step_by(4) {
                let (old, new) = (self.tail[i], self.from[start + i]);
                let (old, new) = (old[0] + old[1], new[0] + new[1]);
                both += old * new;
                power += new * new;
            }
            both / power.sqrt()
        };
        let mut best = (place, alike(place));
        for start in (place.saturating_sub(self.reach)..=place + self.reach).step_by(2) {
            let score = alike(start);
            if score > best.1 {
                best = (start, score);
            }
        }
        best.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often a tone goes up through zero in a second.
    fn pitch(sound: &[Pair], rate: u32) -> f64 {
        let ups = sound.windows(2).filter(|w| w[0][0] < 0. && w[1][0] >= 0.);
        ups.count() as f64 * f64::from(rate) / sound.len() as f64
    }

    #[test]
    fn a_tone_keeps_its_pitch_at_any_speed() {
        let rate = 48_000;
        let tone: Vec<Pair> = (0..rate * 2)
            .map(|i| [(i as f32 / rate as f32 * 440. * std::f32::consts::TAU).sin() * 0.5; 2])
            .collect();
        for speed in [0.25, 0.5, 1., 1.25, 2., 3.] {
            let (mut stretch, mut out) = (Stretch::new(speed, rate), Vec::new());
            for part in tone.chunks(1024) {
                stretch.push(part, |pair| out.push(pair));
            }
            let length = out.len() as f64 * speed / tone.len() as f64;
            // To a piece or two: they aren't cut at the end.
            assert!((0.9..=1.06).contains(&length), "{speed}: {length}");
            let heard = pitch(&out, rate);
            assert!((heard - 440.).abs() < 9., "{speed}: {heard} Hz");
            // No clicks: it never jumps further than the tone itself does.
            let jump = out.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
            assert!(jump.fold(0., f32::max) < 0.06, "{speed}");
        }
    }
}

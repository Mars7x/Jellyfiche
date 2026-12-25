//! The small pictures of a whole video for its seek bar. There are as many
//! however wide the bar is, so they can be kept, and are all there when it's
//! opened again. Those of the videos beside it are made ahead.
use super::seek::CELL_SIZE;
use jellyfiche_core::{film_strips, watch::gvfs};
use jellyfiche_player::strip::{self, Small, Want};
use std::{
    fs::File,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// More than the widest bar has places for.
pub(super) const COUNT: i64 = 32;

/// The times they're of, spread over all of it from the first few on, so it's
/// roughly right at once and gets finer.
pub(super) fn wants(length: i64, exact: bool) -> Vec<Want> {
    let bits = COUNT.trailing_zeros();
    let places = (0..COUNT).map(|n| (n as u32).reverse_bits() >> (32 - bits));
    let want = |place: u32| Want {
        at: length / COUNT * i64::from(place) + length / COUNT / 2,
        exact,
        size: CELL_SIZE,
    };
    let mut wants: Vec<Want> = places.map(want).collect();
    if exact {
        // The frames on the way from one to the next are gone through once.
        wants.sort();
    }
    wants
}
/// Whether there's so little of it that each can be the very frame: its
/// keyframes are likely further apart than they are.
pub(super) fn is_short(length: i64, frame: i64) -> bool {
    length / frame.max(1) <= 900 && length / COUNT < 1_000_000_000
}

/// Those kept from before, by what was wanted.
pub(super) fn kept(path: &Path, length: i64) -> Vec<(Want, Small)> {
    let Some(pictures) = film_strips::load(path, CELL_SIZE, COUNT as usize) else {
        return Vec::new();
    };
    let mut wants = wants(length, false);
    wants.sort();
    let small = |(want, pixels): (Want, Vec<u8>)| {
        let (width, height) = CELL_SIZE;
        let small = Small {
            at: want.at,
            width,
            height,
            pixels,
        };
        (want, small)
    };
    wants.into_iter().zip(pictures).map(small).collect()
}
/// Keeps them, in the order of their times.
pub(super) fn keep(path: &Path, pictures: &[Arc<Small>]) {
    let pixels: Vec<&[u8]> = pictures.iter().map(|small| &small.pixels[..]).collect();
    // Without them, they're made again.
    let _ = film_strips::store(path, CELL_SIZE, &pixels);
}

/// Makes those of a video that isn't open, unless they're there. Dropped, it
/// stops.
pub(super) struct Ahead(Arc<AtomicBool>);
impl Ahead {
    pub(super) fn new(path: &Path) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, path) = (stop.clone(), path.to_owned());
        let make = move || {
            // On a phone or a share it's read once it's opened, and not before.
            if gvfs(&path) || film_strips::load(&path, CELL_SIZE, COUNT as usize).is_some() {
                return;
            }
            let Ok(file) = File::open(&path) else {
                return;
            };
            let wants = |length, frame| {
                let mut wants = wants(length, is_short(length, frame));
                wants.sort();
                wants
            };
            if let Some(made) = strip::ahead(file, wants, || stopped.load(Relaxed)) {
                keep(&path, &made);
            }
        };
        // Without a thread, it's made once it's opened.
        let _ = std::thread::Builder::new()
            .name("strip ahead".into())
            .spawn(make);
        Ahead(stop)
    }
}
impl Drop for Ahead {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_few_are_all_over_it() {
        let length = 3200;
        let first: Vec<i64> = wants(length, false)[..4]
            .iter()
            .map(|want| want.at)
            .collect();
        assert_eq!(first, [50, 1650, 850, 2450]);
        let mut all: Vec<i64> = wants(length, false).iter().map(|want| want.at).collect();
        all.sort_unstable();
        assert_eq!(all, (0..32).map(|n| n * 100 + 50).collect::<Vec<_>>());
        assert!(wants(length, true).is_sorted());
    }
    #[test]
    fn only_a_short_one_has_the_very_frames() {
        let frame = 33_333_333;
        assert!(is_short(20 * 1_000_000_000, frame));
        assert!(!is_short(60 * 1_000_000_000, frame));
        assert!(!is_short(20 * 1_000_000_000, frame / 4));
    }
}

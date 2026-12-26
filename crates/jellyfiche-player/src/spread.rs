//! Pictures spread over a whole film, made while it plays and kept while it's
//! open. A finger can pass over more of a film in a moment than any decoder can
//! make: there's always one of these near it, a little soft, until the reel has
//! the film's own.
use crate::{
    Time,
    chip::Frame,
    decode::{Decoder, Turn, again_and_again},
    reel::{Mini, shape_of, shrunk},
    soft::Pool,
    source::Source,
    strip::{LONGEST, Walk},
};
use std::{
    collections::BTreeMap,
    fs::File,
    io,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// Every few points of the bar. Those of a 16:9 film take about 100 MB.
const COUNT: Time = 128;
/// The longer side of one is no more than this.
const LONG: u32 = 960;
/// With fewer keyframes than this share of them, frames between are made too.
const FEW: usize = COUNT as usize * 3 / 4;
/// How many pixels are decoded for those at the most: fifteen seconds' worth or
/// so of a chip's time.
const WORTH: u64 = 20_000_000_000;
/// The film begins to play before any are made.
const BEGINS: Duration = Duration::from_millis(600);
/// Kept waiting for this long, it lets go of the chip, for others.
const LETS_GO: Duration = Duration::from_millis(150);

type Made = BTreeMap<Time, Arc<Mini>>;
pub(crate) struct Spread {
    made: Arc<Mutex<Made>>,
    over: Arc<AtomicBool>,
    /// The film that plays has few frames ready, and all of the chip.
    short: Arc<AtomicBool>,
    pool: Arc<Pool>,
}
impl Drop for Spread {
    fn drop(&mut self) {
        self.over.store(true, Relaxed);
    }
}
fn lock(made: &Mutex<Made>) -> MutexGuard<'_, Made> {
    made.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl Spread {
    pub fn open(file: Arc<File>) -> io::Result<Self> {
        let spread = Spread {
            made: Arc::default(),
            over: Arc::default(),
            short: Arc::default(),
            pool: Arc::default(),
        };
        let (made, over) = (spread.made.clone(), spread.over.clone());
        let short = spread.short.clone();
        std::thread::Builder::new()
            .name("video spread".into())
            .spawn(move || {
                // Those there are do.
                let _ = again_and_again(|| make(&file, &made, &over, &short));
            })?;
        Ok(spread)
    }
    /// Whether the film that plays is short of frames: none are made then.
    pub fn short(&self, short: bool) {
        self.short.store(short, Relaxed);
    }
    /// The time of the one nearest to `at`.
    pub fn nearest(&self, at: Time) -> Option<Time> {
        nearest(&lock(&self.made), at)
    }
    /// The one of that time, to show.
    pub fn frame(&self, at: Time) -> io::Result<Arc<Frame>> {
        let mini = lock(&self.made).get(&at).cloned();
        let mini = mini.ok_or(io::ErrorKind::NotFound)?;
        self.pool.frame(at, mini.shape, &mini.bytes).map(Arc::new)
    }
}
fn nearest<T>(made: &BTreeMap<Time, T>, at: Time) -> Option<Time> {
    let before = made.range(..=at).next_back();
    let after = made.range(at..).next();
    let times = before.into_iter().chain(after).map(|(at, _)| *at);
    times.min_by_key(|one| (one - at).abs())
}

/// The times they're wanted of, so that the first few are all over it.
fn wants(length: Time) -> impl Iterator<Item = Time> {
    let bits = COUNT.trailing_zeros();
    (0..COUNT as u32).map(move |n| {
        let place = Time::from(n.reverse_bits() >> (32 - bits));
        length / COUNT * place + length / COUNT / 2
    })
}

fn make(
    file: &Arc<File>,
    made: &Mutex<Made>,
    over: &AtomicBool,
    short: &AtomicBool,
) -> io::Result<()> {
    let left = || over.load(Relaxed);
    let waits = || short.load(Relaxed) || Turn::Ahead.waits();
    let rest = |long: Duration, chip: &mut Option<Decoder>| {
        let since = Instant::now();
        while !left() && (since.elapsed() < long || waits()) {
            if since.elapsed() > long + LETS_GO {
                *chip = None;
            }
            // Seldom, once it's waiting on a film that has all it can do.
            let often = if since.elapsed() < long { 5 } else { 40 };
            std::thread::sleep(Duration::from_millis(often));
        }
    };
    let mut chip = None;
    rest(BEGINS, &mut chip);
    if left() {
        return Ok(());
    }
    let mut source = Source::open(file.clone())?;
    let picture = source.picture.clone();
    let (_, shape) = shape_of(picture.width, picture.height, LONG);
    if shape.width == 0 || shape.height == 0 {
        return Ok(());
    }
    for want in wants(source.length) {
        if left() {
            return Ok(());
        }
        let since = Instant::now();
        let key = source.seek(want)?;
        if lock(made).contains_key(&key) {
            continue;
        }
        let by = match &mut chip {
            Some(chip) => chip,
            none => none.insert(Decoder::open(&picture)?),
        };
        if let Some(packet) = source.next()?
            && let Some(frame) = by.alone(packet, LONGEST)?
        {
            let mini = Arc::new(shrunk(&frame, LONG)?);
            lock(made).insert(key, mini);
        }
        // The film that plays has most of the chip.
        rest(since.elapsed() * 2, &mut chip);
    }
    let frames = source.length / picture.frame.max(1);
    let pixels = u64::from(picture.width) * u64::from(picture.height) * frames.max(0) as u64;
    if lock(made).len() >= FEW || pixels > WORTH {
        return Ok(());
    }
    let mut all: Vec<Time> = wants(source.length).collect();
    all.sort_unstable();
    // Asked before each frame on the way, of which there may be hundreds.
    let left = || {
        while short.load(Relaxed) && !over.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(2));
        }
        over.load(Relaxed)
    };
    let mut walk = Walk::default();
    for want in all {
        let since = Instant::now();
        let by = match &mut chip {
            Some(chip) => chip,
            none => {
                walk = Walk::default();
                none.insert(Decoder::open(&picture)?)
            }
        };
        let Some(frame) = walk.to(want, &mut source, by, &left)? else {
            return Ok(());
        };
        let (at, mini) = (frame.at, Arc::new(shrunk(frame, LONG)?));
        lock(made).insert(at, mini);
        rest(since.elapsed(), &mut chip);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_few_are_all_over_the_film() {
        let length = COUNT * 100;
        let first: Vec<Time> = wants(length).take(4).collect();
        assert_eq!(first, [50, 6450, 3250, 9650]);
        let mut all: Vec<Time> = wants(length).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), COUNT as usize);
    }
    #[test]
    fn the_nearest_is_on_either_side() {
        let made = BTreeMap::from([(10, ()), (20, ()), (90, ())]);
        assert_eq!(nearest(&made, 0), Some(10));
        assert_eq!(nearest(&made, 14), Some(10));
        assert_eq!(nearest(&made, 20), Some(20));
        assert_eq!(nearest(&made, 70), Some(90));
        assert_eq!(nearest(&made, 500), Some(90));
        assert_eq!(nearest::<()>(&BTreeMap::new(), 5), None);
    }
}

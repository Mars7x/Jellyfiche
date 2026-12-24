//! Checks a file's sound: `listen FILE…` decodes it all, then plays a
//! second of it, muted, and compares the clock.
use jellyfiche_player::sound::{Reader, Sound};
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

fn main() -> io::Result<()> {
    for path in std::env::args().skip(1) {
        println!("== {path}");
        if let Err(error) = one(&path) {
            println!("  {error}");
        }
    }
    Ok(())
}
fn one(path: &str) -> io::Result<()> {
    let start = Instant::now();
    let mut reader = Reader::open(std::sync::Arc::new(File::open(path)?))?;
    let opened = start.elapsed();
    let (mut count, mut loudest) = (0usize, 0f32);
    while reader.next(|sound| {
        count += sound.len();
        loudest = sound.iter().flatten().fold(loudest, |l, s| l.max(s.abs()));
    }) {}
    println!(
        "  opened in {opened:?}, {} Hz, says {:?} s, has {:.3} s, loudest {loudest:.3}, decoded in {:?}",
        reader.rate,
        reader.length.map(|l| l as f64 / 1e9),
        count as f64 / f64::from(reader.rate),
        start.elapsed()
    );
    let sound = Sound::open(std::sync::Arc::new(File::open(path)?))?;
    sound.mute(true);
    for speed in [1., 2.] {
        let start = Instant::now();
        sound.play(2_000_000_000, speed);
        while sound.now().is_none() && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let (first, heard) = (start.elapsed(), Instant::now());
        let from = sound.now();
        std::thread::sleep(Duration::from_millis(1200));
        let went = sound
            .now()
            .zip(from)
            .map(|(to, from)| (to - from) as f64 / 1e9);
        println!(
            "  {speed}x: heard after {first:?} at {from:?}, went {went:?} s in {:?}",
            heard.elapsed()
        );
    }
    Ok(())
}

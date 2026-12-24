//! Drags through a video as a finger on the seek bar does, and says how well
//! the picture kept up: `drag VIDEO…`.
use jellyfiche_player::player::Player;
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_micros(8333);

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
    let player = Player::open(File::open(path)?, path.as_ref(), || ())?;
    let length = player.about.length as f64 / 1e9;
    let settle = || {
        let since = Instant::now();
        while player.shown().seeking && since.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(1));
        }
        since.elapsed()
    };
    settle();
    // How fast it goes, in seconds of video a second, and from where.
    let ways = [
        ("slowly on", 0.3, 0.3),
        ("on", 2., 0.1),
        ("fast on", 6., 0.05),
        ("flicked on", 20., 0.05),
        ("flung on", 60., 0.05),
        ("slowly back", -0.3, 0.6),
        ("back", -2., 0.9),
        ("fast back", -6., 0.95),
        ("flicked back", -20., 0.95),
        ("flung back", -60., 0.95),
    ];
    let frame = player
        .about
        .picture
        .as_ref()
        .map_or(1, |picture| picture.frame);
    let only = std::env::var("WAY").ok();
    for (name, speed, from) in ways {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let from = from * length;
        player.go((from * 1e9) as i64);
        settle();
        let lasts = (length * 0.8 / f64::abs(speed)).min(2.);
        let (start, mut next) = (Instant::now(), Instant::now());
        let (mut seen, mut turned, mut off, mut count) = (player.shown().at, 0, 0., 0.);
        let (mut wrong, mut changed, mut longest) = (0, Instant::now(), Duration::ZERO);
        while start.elapsed().as_secs_f64() < lasts {
            let to = from + speed * start.elapsed().as_secs_f64();
            player.pass((to * 1e9) as i64);
            let at = player.shown().at;
            if at != seen {
                turned += 1;
                wrong += u32::from(((at - seen) as f64) * speed < 0.);
                longest = longest.max(changed.elapsed());
                (seen, changed) = (at, Instant::now());
            }
            off += (at as f64 / 1e9 - to).abs();
            count += 1.;
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        longest = longest.max(changed.elapsed());
        // It stops, still down: the very frame is there soon.
        // Into a frame, as the app asks: not where one ends and the next begins.
        let to = ((from + speed * lasts) * 1e9) as i64 / frame * frame + frame / 4;
        player.pass(to);
        let stopped = Instant::now();
        let there = |at: i64| (at..at + frame).contains(&to);
        while !there(player.shown().at) && stopped.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let stopped = stopped.elapsed().as_secs_f64() * 1e3;
        player.go(to);
        println!(
            "  {name:<12} {:>5.1} pictures a second, {:>4.0} ms the longest still, {:>5.0} ms off, {wrong} the wrong way, there after {stopped:.0} ms, sharp after {:.0} ms more",
            f64::from(turned) / lasts,
            longest.as_secs_f64() * 1e3,
            off / count * 1e3,
            settle().as_secs_f64() * 1e3
        );
    }
    Ok(())
}

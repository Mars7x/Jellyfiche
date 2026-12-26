//! Sweeps along a video's whole seek bar as a finger does, and says how well the
//! picture kept up: `sweep VIDEO…`. Where `drag` goes so many seconds of video a
//! second, this goes a share of the bar, which in a long film is far faster.
//! `WAY="across in 1 s"` does that one alone.
use jellyfiche_player::player::Player;
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_micros(8333);
/// How wide the bar is, in points.
const WIDE: f64 = 1000.;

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
    let opened = Instant::now();
    let player = Player::open(File::open(path)?, path.as_ref(), || ())?;
    let settle = |most: f64| {
        let since = Instant::now();
        while player.shown().seeking
            && !player.shown().failed
            && since.elapsed().as_secs_f64() < most
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        since.elapsed().as_secs_f64() * 1e3
    };
    settle(10.);
    // As the app does, and some seconds of it playing.
    if std::env::var_os("SOON").is_none() {
        player.spread();
        player.play();
        std::thread::sleep(Duration::from_secs(12));
        player.pause();
    }
    if player.shown().failed {
        return Err(io::Error::other("can't be played"));
    }
    let length = player.about.length as f64;
    let frame = player.about.picture.as_ref().map_or(1, |p| p.frame);
    println!(
        "  {:.0} s long, first frame after {:.0} ms",
        length / 1e9,
        opened.elapsed().as_secs_f64() * 1e3
    );
    // How long it takes, and where on the bar the finger is by then.
    type Way = (&'static str, f64, fn(f64) -> f64);
    let ways: [Way; 8] = [
        ("a flick", 0.4, |t| 0.1 + 0.7 * t),
        ("across in 8 s", 8., |t| 0.02 + 0.96 * t),
        ("across in 3 s", 3., |t| 0.02 + 0.96 * t),
        ("across in 1 s", 1., |t| 0.02 + 0.96 * t),
        ("back in 3 s", 3., |t| 0.98 - 0.96 * t),
        ("back in 1 s", 1., |t| 0.98 - 0.96 * t),
        ("to and fro", 4., |t| {
            0.5 + 0.2 * (t * 4. * std::f64::consts::TAU).sin()
        }),
        ("inching", 4., |t| 0.3 + 0.03 * t),
    ];
    let only = std::env::var("WAY").ok();
    if only.is_none() || only.as_deref() == Some("stop and go") {
        stop_and_go(&player, length)?;
    }
    for (name, lasts, place) in ways {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        player.go((place(0.) * length) as i64);
        settle(5.);
        let (start, mut next) = (Instant::now(), Instant::now());
        let (mut seen, mut turned, mut off, mut count) = (player.shown().at, 0, 0., 0.);
        let (mut changed, mut longest) = (0., 0f64);
        let mut at_most = 0f64;
        let film = player.about.picture.as_ref().map_or(0, |p| p.width);
        let mut fine = 0.;
        while start.elapsed().as_secs_f64() < lasts {
            let now = start.elapsed().as_secs_f64();
            // The bar tells of whole points alone.
            let to = (place(now / lasts) * WIDE).round() / WIDE * length;
            player.pass(to as i64);
            let at = player.shown().at;
            if at != seen {
                turned += 1;
                longest = longest.max(now - changed);
                (seen, changed) = (at, now);
            }
            let by = (at as f64 - to).abs() / length * WIDE;
            fine += f64::from(
                player
                    .shown()
                    .frame
                    .is_some_and(|frame| frame.shape.width >= film.min(1900)),
            );
            off += by;
            at_most = at_most.max(by);
            count += 1.;
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        longest = longest.max(lasts - changed);
        let to = (place(1.) * length) as i64 / frame * frame + frame / 4;
        player.pass(to);
        let since = Instant::now();
        let there = |at: i64| (at..at + frame).contains(&to);
        let close = |at: i64| (at - to).abs() as f64 / length * WIDE < 10.;
        while !close(player.shown().at) && since.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let nigh = since.elapsed().as_secs_f64() * 1e3;
        while !there(player.shown().at) && since.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let stopped = since.elapsed().as_secs_f64() * 1e3;
        player.go(to);
        println!(
            "  {name:<14} {:>5.1} pictures a second, {:>4.0} ms the longest still, {:>5.1} points off, {at_most:>4.0} at most, {:>3.0} % of it sharp, within ten after {nigh:>4.0} ms, there after {stopped:>4.0} ms, sharp after {:.0} ms more",
            f64::from(turned) / lasts,
            longest * 1e3,
            off / count,
            fine / count * 100.,
            settle(5.)
        );
    }
    if only.is_some_and(|only| only != "the rest") {
        return Ok(());
    }
    // Let go of while going by, to within a point of the bar.
    let (mut took, mut off) = (Vec::new(), 0f64);
    for i in 1..=12 {
        let to = (f64::from(i) * 0.618_034).fract() * 0.9;
        for step in 0..20 {
            player.pass(((to + f64::from(step) * 0.002) * length) as i64);
            std::thread::sleep(STEP);
        }
        let to = ((to + 0.04) * length) as i64;
        player.go(to);
        took.push(settle(5.));
        off = off.max((player.shown().at - to).abs() as f64 / length * WIDE);
    }
    took.sort_by(f64::total_cmp);
    println!(
        "  let go         sharp after {:.0} ms mostly, {:.0} ms at most, {off:.1} points off at most",
        took[6], took[11]
    );
    // Clicked as the app is: down, and up soon after, to within a point.
    let (mut first, mut took) = (Vec::new(), Vec::new());
    for i in 1..=12 {
        let to = ((f64::from(i) * 0.618_034).fract() * 0.98 * length) as i64;
        let since = Instant::now();
        let near = (0.02 * length) as i64;
        player.pass(to);
        while (player.shown().at - to).abs() > near && since.elapsed().as_secs() < 5 {
            std::thread::sleep(Duration::from_millis(1));
        }
        first.push(since.elapsed().as_secs_f64() * 1e3);
        let up = Duration::from_millis(80);
        std::thread::sleep(up.saturating_sub(since.elapsed()));
        player.go(to);
        settle(5.);
        took.push(since.elapsed().as_secs_f64() * 1e3);
    }
    first.sort_by(f64::total_cmp);
    took.sort_by(f64::total_cmp);
    println!(
        "  clicked        near it after {:.0} ms mostly, {:.0} ms at most, sharp after {:.0} ms mostly, {:.0} ms at most",
        first[6], first[11], took[6], took[11]
    );
    // Pressed somewhere else, over and over.
    let (mut took, mut off) = (Vec::new(), 0f64);
    for i in 1..=20 {
        let to = ((f64::from(i) * 0.618_034).fract() * 0.98 * length) as i64;
        player.go(to);
        took.push(settle(5.));
        off = off.max((player.shown().at - to).abs() as f64 / frame as f64);
    }
    took.sort_by(f64::total_cmp);
    println!(
        "  pressed        sharp after {:.0} ms mostly, {:.0} ms at most, {off:.1} frames off at most",
        took[10], took[19]
    );
    Ok(())
}

/// Moves, rests and moves again, one way and the other: how long from each time
/// it moves until there's another picture, and between any two as it does.
fn stop_and_go(player: &Player, length: f64) -> io::Result<()> {
    let (mut firsts, mut gaps) = (Vec::new(), Vec::new());
    // The pointer comes over the bar a moment before.
    // A finger on the screen gives no such notice.
    player.await_finger(std::env::var_os("TOUCH").is_none());
    std::thread::sleep(Duration::from_millis(200));
    let mut place = 0.1;
    for turn in 0..12 {
        let way = if turn % 3 == 2 { -1. } else { 1. };
        let (began, mut next) = (Instant::now(), Instant::now());
        let (mut seen, mut since, mut first) = (player.shown().at, began, None);
        while began.elapsed() < Duration::from_millis(400) {
            place += way * 0.15 * STEP.as_secs_f64();
            player.pass(((place * WIDE).round() / WIDE * length) as i64);
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            let at = player.shown().at;
            if at != seen {
                let gap = since.elapsed().as_secs_f64() * 1e3;
                if first.is_none() {
                    first = Some(gap);
                } else {
                    gaps.push(gap);
                }
                (seen, since) = (at, Instant::now());
            }
        }
        firsts.push(first.unwrap_or(400.));
        gaps.push(since.elapsed().as_secs_f64() * 1e3);
        std::thread::sleep(Duration::from_millis([150, 400, 900][turn % 3]));
    }
    let first = firsts.remove(0);
    firsts.sort_by(f64::total_cmp);
    gaps.sort_by(f64::total_cmp);
    println!(
        "  stop and go    first picture after {first:.0} ms, then {:.0} ms mostly and {:.0} at most; between two {:.0} mostly, {:.0} at most",
        firsts[5],
        firsts[10],
        gaps[gaps.len() / 2],
        gaps[gaps.len() - 1]
    );
    Ok(())
}

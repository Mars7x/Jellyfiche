//! Goes all over a video's seek bar, stops as a finger does to open it up, then
//! moves by single frames, and says how well the picture kept up with those:
//! `deep VIDEO…`. `TURNS=20` does it that many times, 12 unless said, and
//! `ONCE=1` moves along the bar opened the first time, not all the way, and
//! `WITHIN=0.3` only in that share of it, for one that's cut short.
use jellyfiche_player::{
    player::Player,
    strip::{Strip, Want},
};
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
    let file = File::open(path)?;
    let player = Player::open(file.try_clone()?, path.as_ref(), || ())?;
    let strip = Strip::open(file, player.round.clone(), || ())?;
    player.spread();
    player.play();
    std::thread::sleep(Duration::from_secs(4));
    if player.shown().failed {
        return Err(io::Error::other("can't be played"));
    }
    player.pause();
    let within = std::env::var("WITHIN").ok().and_then(|n| n.parse().ok());
    let length = player.about.length as f64 * within.unwrap_or(1.);
    let frame = player.about.picture.as_ref().map_or(1, |p| p.frame);
    let turns = std::env::var("TURNS").ok().and_then(|n| n.parse().ok());
    let mut all = Vec::new();
    player.await_finger(true);
    for turn in 1..=turns.unwrap_or(12) {
        let to = (f64::from(turn) * 0.618_034).fract() * 0.96;
        // All over the place, and there.
        let mut next = Instant::now();
        let mut goes = |at: f64| {
            player.pass(at as i64);
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        };
        for i in 0..90 {
            let left = 1. - f64::from(i) / 90.;
            let place = to + 0.25 * left * (f64::from(i) / 7.).sin();
            goes(place.clamp(0., 0.97) * length);
        }
        let start = (to * length) as i64 / frame * frame + frame / 4;
        goes(start as f64);
        // Held still: it opens in 0.28 s, and further 0.76 s later. The small
        // pictures on the bar are asked for then.
        let stopped = Instant::now();
        let there = |at: i64, to: i64| (at - to).abs() / frame;
        let mut came = None;
        let rests = |most: u64, came: &mut Option<f64>| {
            while stopped.elapsed() < Duration::from_millis(most) {
                if came.is_none() && there(player.shown().at, start) == 0 {
                    *came = Some(stopped.elapsed().as_secs_f64() * 1e3);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        rests(1300, &mut came);
        let wants = (-8..8).map(|cell| Want {
            at: start + cell * 5 * frame,
            exact: true,
            size: (120, 68),
        });
        strip.want(wants.collect());
        if std::env::var_os("ONCE").is_some() {
            once(&player, start, length);
            continue;
        }
        // On by 80 frames in 2 s, back by 120 in 2 s, and on again.
        let (mut seen, mut changed) = (player.shown().at, Instant::now());
        let (mut longest, mut right, mut near, mut count, mut turned) = (0f64, 0, 0, 0, 0);
        let film = player.about.picture.as_ref().map_or(0, |p| p.width);
        let mut fine = 0;
        next = Instant::now();
        for i in 0..720 {
            let by = match i {
                0..240 => i / 3,
                240..480 => 80 - (i - 240) / 2,
                _ => -40 + (i - 480) / 3,
            };
            let to = start + i64::from(by) * frame;
            player.pass(to.max(0));
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            let at = player.shown().at;
            if at != seen {
                longest = longest.max(changed.elapsed().as_secs_f64() * 1e3);
                (seen, changed) = (at, Instant::now());
                turned += 1;
            }
            fine += i32::from(
                player
                    .shown()
                    .frame
                    .is_some_and(|frame| frame.shape.width >= film.min(1900)),
            );
            count += 1;
            right += i32::from(there(at, to) <= 1);
            near += i32::from(there(at, to) <= 6);
        }
        longest = longest.max(changed.elapsed().as_secs_f64() * 1e3);
        let to = start + 40 * frame;
        player.go(to);
        let since = Instant::now();
        while player.shown().seeking && since.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let sharp = since.elapsed().as_secs_f64() * 1e3;
        let share = |n: i32| f64::from(n) / f64::from(count) * 100.;
        println!(
            "  at {:>6.1} s: exact after {:>5} ms of rest; then {:>3.0} % right, {:>3.0} % within six, {:>3.0} % sharp, {turned:>3} pictures, {longest:>5.0} ms the longest still, sharp {sharp:>4.0} ms after it's let go",
            start as f64 / 1e9,
            came.map_or("never".into(), |ms| format!("{ms:.0}")),
            share(right),
            share(near),
            share(fine),
        );
        all.push((share(right), longest));
    }
    if all.is_empty() {
        return Ok(());
    }
    let mean = all.iter().map(|(right, _)| right).sum::<f64>() / all.len() as f64;
    let worst = all.iter().fold(0f64, |worst, (_, still)| worst.max(*still));
    println!("  in all: {mean:.0} % right, {worst:.0} ms the longest still");
    Ok(())
}

/// On a bar opened once, on at some speeds and back: how often there's another
/// picture, how far off they are, and how long one stays the most.
fn once(player: &Player, start: i64, length: f64) {
    // As `scrub.rs` has it, for a bar of 500 points and 60 frames a second.
    let point = (length / 1e9 * 50. / 60.).sqrt() * 1e9 / 500.;
    for speed in [20., 60., 200., -60.] {
        let (began, mut next) = (Instant::now(), Instant::now());
        let (mut seen, mut changed) = (player.shown().at, began);
        let (mut turned, mut longest, mut off, mut count) = (0, 0f64, 0., 0.);
        while began.elapsed() < Duration::from_millis(1500) {
            let moved = began.elapsed().as_secs_f64() * speed;
            let to = start as f64 + moved.round() * point;
            player.pass(to as i64);
            next += STEP;
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            let at = player.shown().at;
            if at != seen {
                longest = longest.max(changed.elapsed().as_secs_f64() * 1e3);
                (seen, changed) = (at, Instant::now());
                turned += 1;
            }
            off += (at as f64 - to).abs() / point;
            count += 1.;
        }
        longest = longest.max(changed.elapsed().as_secs_f64() * 1e3);
        println!(
            "  at {:>6.1} s, {speed:>4} points a second: {:>3.0} pictures a second, {:>4.1} points off, {longest:>4.0} ms the longest still",
            start as f64 / 1e9,
            f64::from(turned) / 1.5,
            off / count,
        );
    }
}

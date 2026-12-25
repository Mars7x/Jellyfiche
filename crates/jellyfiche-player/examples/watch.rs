//! Plays a video with nothing drawn, muted, and says how even it was, then
//! drags through it: `watch VIDEO…`.
use jellyfiche_player::{Time, player::Player};
use std::{
    fs::File,
    io,
    sync::mpsc::channel,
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
fn cpu() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let fields: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split(' ').collect();
    let ticks = |i: usize| {
        fields
            .get(i)
            .and_then(|f| f.parse::<f64>().ok())
            .unwrap_or(0.)
    };
    (ticks(12) + ticks(13)) / 100.
}
fn one(path: &str) -> io::Result<()> {
    let (woken, wakes) = channel();
    let start = Instant::now();
    let player = Player::open(File::open(path)?, path.as_ref(), move || {
        let _ = woken.send(());
    })?;
    let frame = player
        .about
        .picture
        .as_ref()
        .map_or(33_333_333, |p| p.frame);
    // Waits for the place asked for.
    let settle = |limit: u64| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(limit) {
            let _ = wakes.recv_timeout(Duration::from_millis(50));
            let shown = player.shown();
            if !shown.seeking && shown.frame.is_some() {
                break;
            }
        }
        start.elapsed()
    };
    settle(2000);
    println!("  first frame after {:?}", start.elapsed());
    player.mute(true);
    // As the app does, unless `ALONE` is set to see what that costs.
    if std::env::var_os("ALONE").is_none() {
        player.spread();
    }
    for speed in [1., 2.] {
        player.speed(speed);
        player.play();
        let (begun, used) = (Instant::now(), cpu());
        let mut seen: Vec<(Time, Instant)> = Vec::new();
        while begun.elapsed() < Duration::from_millis(2500) {
            let _ = wakes.recv_timeout(Duration::from_millis(50));
            if let Some(shown) = player.shown().frame
                && seen.last().is_none_or(|(at, _)| *at != shown.at)
            {
                seen.push((shown.at, Instant::now()));
            }
        }
        player.pause();
        let missed = seen
            .windows(2)
            .filter(|w| w[1].0 - w[0].0 > frame * 3 / 2)
            .count();
        for w in seen.windows(2).filter(|w| w[1].0 - w[0].0 > frame * 3 / 2) {
            println!("  skipped {:?} in", w[1].1 - begun);
        }
        // How far each was from when it was due, by the ones around it.
        let settled = &seen[seen.len().min(8)..];
        let mut off: Vec<f64> = settled
            .windows(2)
            .map(|w| {
                let due = (w[1].0 - w[0].0) as f64 / speed / 1e6;
                ((w[1].1 - w[0].1).as_secs_f64() * 1e3 - due).abs()
            })
            .collect();
        off.sort_by(f64::total_cmp);
        println!(
            "  {speed}x: {} frames, {missed} skipped, uneven by {:.2} ms, at worst {:.2}, {:.1}% of a core",
            seen.len(),
            off.get(off.len() / 2).unwrap_or(&0.),
            off.last().unwrap_or(&0.),
            (cpu() - used) / begun.elapsed().as_secs_f64() * 100.
        );
    }
    player.speed(1.);
    // A finger drags fast: how many frames it sees on the way.
    let mut seen = 0;
    let mut last = -1;
    for i in 0..60 {
        player.pass(player.about.length * i / 60);
        std::thread::sleep(Duration::from_millis(16));
        let at = player.shown().at;
        if at != last {
            (seen, last) = (seen + 1, at);
        }
    }
    println!("  dragged through all of it in a second: {seen} frames seen");
    // One frame at a time, on and back.
    for step in [1, -1] {
        let (mut took, mut wrong) = (Vec::new(), 0);
        let from = player.about.length / frame / 2;
        for i in 0..30 {
            let to = (from + i * step) * frame + frame / 2;
            player.go(to);
            std::thread::sleep(Duration::from_micros(200));
            took.push(settle(2000));
            let at = player.shown().at;
            if !(at..at + frame + 1_100_000).contains(&to) {
                wrong += 1;
                let shown = player.shown();
                println!("  wanted {to}, got {at}, seeking {}", shown.seeking);
            }
        }
        took.sort();
        println!(
            "  steps of {step}: middle {:?}, slowest {:?}, {wrong} wrong",
            took[15], took[29]
        );
    }
    Ok(())
}

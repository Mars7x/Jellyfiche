//! Clicks here and there on a video's seek bar while it plays, as a hand does,
//! and says where that left it, how long after it came down, and through how
//! many other pictures: `clicks VIDEO…`. `COUNT=200` clicks that many
//! times, `SEED=7` elsewhere, and `WITHIN=0.3` only in that share of it. One that's still not there, or doesn't go on
//! from it, after some seconds is stuck.
use jellyfiche_player::player::Player;
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

/// How wide the bar is, in points.
const WIDE: f64 = 500.;
const STUCK: Duration = Duration::from_secs(8);

fn main() -> io::Result<()> {
    let number = |name: &str, or: u64| {
        let said = std::env::var(name).ok();
        said.and_then(|said| said.parse().ok()).unwrap_or(or)
    };
    for path in std::env::args().skip(1) {
        println!("== {path}");
        one(&path, number("COUNT", 60), number("SEED", 1))?;
    }
    Ok(())
}
fn one(path: &str, count: u64, mut seed: u64) -> io::Result<()> {
    let player = Player::open(File::open(path)?, path.as_ref(), || ())?;
    if std::env::var_os("BARE").is_none() {
        player.spread();
    }
    player.play();
    let mut chance = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 40) as f64 / f64::from(1 << 24)
    };
    let rest = |seconds: f64| std::thread::sleep(Duration::from_secs_f64(seconds));
    let until = |done: &dyn Fn() -> bool| {
        let since = Instant::now();
        while !done() && since.elapsed() < STUCK {
            rest(0.001);
        }
        (since.elapsed().as_secs_f64() * 1e3, done())
    };
    rest(1.);
    let length = player.about.length as f64;
    let point = length / WIDE;
    let share = std::env::var("WITHIN").ok().and_then(|n| n.parse().ok());
    let share: f64 = share.unwrap_or(1.);
    let (mut took, mut off, mut stuck, mut wrong) = (vec![], vec![], 0, 0);
    for click in 0..count {
        let place = (chance() * share * WIDE).floor() / WIDE;
        let to = (place * length) as i64;
        if click % 3 == 0 {
            player.await_finger(true);
            rest(chance() * 0.2);
        }
        player.pause();
        let (since, was) = (Instant::now(), player.shown().at);
        player.pass_near(to, point as i64);
        let held = 0.02 + chance() * 0.12;
        let mut seen = vec![];
        let mut look = || {
            let at = player.shown().at;
            if at != was && seen.last() != Some(&at) {
                seen.push(at);
            }
        };
        while since.elapsed().as_secs_f64() < held {
            look();
            rest(0.001);
        }
        player.go_near(player.aimed().unwrap_or(to), point as i64);
        player.play();
        // Some don't wait for it.
        if click % 4 == 3 {
            rest(chance() * 0.25);
            continue;
        }
        while player.shown().seeking && !player.shown().failed && since.elapsed() < STUCK {
            look();
            rest(0.001);
        }
        let there = !player.shown().seeking;
        let at = player.shown().at;
        // Those that came before the one it ended at, and when that showed.
        let others = seen.iter().filter(|one| (*one - at).abs() > 1_000_000);
        wrong += others.count();
        let came = since.elapsed().as_secs_f64() * 1e3;
        let (went, goes) = until(&|| {
            let shown = player.shown();
            shown.at > at + 150_000_000 || shown.ended || shown.failed
        });
        let shown = player.shown();
        let by = (at - to) as f64 / 1e9;
        if !there || !goes || shown.failed {
            stuck += 1;
            println!(
                "  click {click} at {:.1} s: STUCK, there {there}, goes on {goes}, failed {}, at {:.1} s",
                to as f64 / 1e9,
                shown.failed,
                shown.at as f64 / 1e9
            );
            if shown.failed {
                break;
            }
        } else if went > 1000. || by.abs() > 2.5 * point / 1e9 {
            println!(
                "  click {click}: there after {came:.0} ms, {by:.1} s off, went on after {went:.0} ms"
            );
        }
        took.push(came);
        off.push(by.abs());
        rest(chance() * 0.8);
    }
    took.sort_by(f64::total_cmp);
    off.sort_by(f64::total_cmp);
    let of = |all: &[f64], share: f64| {
        all.get((all.len() as f64 * share) as usize)
            .copied()
            .unwrap_or(0.)
    };
    println!(
        "  {:.0} s long, a point is {:.1} s; there after {:.0} ms, 9 in 10 {:.0}, at most {:.0}; {:.2} s off, at most {:.2}; {wrong} others shown on the way; {stuck} stuck",
        length / 1e9,
        point / 1e9,
        of(&took, 0.5),
        of(&took, 0.9),
        took.last().unwrap_or(&0.),
        of(&off, 0.5),
        off.last().unwrap_or(&0.)
    );
    Ok(())
}

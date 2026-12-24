//! Saves part of a video: `cut IN OUT FROM UNTIL TURN`, in seconds.
use jellyfiche_player::trim::{Edit, save};
use std::fs::File;

fn main() -> std::io::Result<()> {
    let said: Vec<String> = std::env::args().skip(1).collect();
    let time = |at: usize| (said[at].parse::<f64>().unwrap_or(0.) * 1e9) as i64;
    let edit = Edit {
        from: time(2),
        until: time(3),
        turn: said[4].parse().unwrap_or(0),
    };
    let begun = std::time::Instant::now();
    save(
        &File::open(&said[0])?,
        &File::create(&said[1])?,
        &edit,
        |_| true,
    )?;
    println!("{:.1} ms", begun.elapsed().as_secs_f64() * 1e3);
    Ok(())
}

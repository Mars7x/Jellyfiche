//! Measures decoding and seeking on this computer: `measure VIDEO…`.
use jellyfiche_player::{Time, chip::Frame, decode::Decoder, source::Source};
use std::{
    fs::File,
    io,
    time::{Duration, Instant},
};

/// Decodes until the frame showing at `to`.
fn frame_at(source: &mut Source, chip: &mut Decoder, to: Time) -> io::Result<Option<Frame>> {
    source.seek(to)?;
    chip.flush()?;
    let half = source.picture.frame / 2;
    let mut last: Option<Frame> = None;
    let mut over = false;
    let start = Instant::now();
    loop {
        if start.elapsed() > Duration::from_secs(1) {
            return Err(io::Error::other("stuck"));
        }
        while !over && chip.hungry()? {
            match source.next()? {
                Some(packet) => {
                    let seen = packet.at + source.picture.frame + half > to;
                    chip.give(packet, seen)?
                }
                None => {
                    chip.finish()?;
                    over = true
                }
            }
        }
        while let Some(frame) = chip.frame()? {
            if frame.at > to && last.is_some() {
                return Ok(last);
            }
            let there = frame.at + half >= to;
            last = Some(frame);
            if there {
                return Ok(last);
            }
        }
        if chip.finished() {
            return Ok(last);
        }
        chip.wait(Duration::from_millis(500))?;
    }
}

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
    let began = Instant::now();
    let mut source = Source::open(std::sync::Arc::new(File::open(path)?))?;
    let picture = source.picture.clone();
    println!(
        "  {:?} {}x{} {:?} turn {} length {:.3} frame {} (read in {:?})",
        picture.codec,
        picture.width,
        picture.height,
        picture.colour,
        picture.turn,
        source.length as f64 / 1e9,
        picture.frame,
        began.elapsed()
    );
    let mut chip = Decoder::open(&picture)?;
    let first = frame_at(&mut source, &mut chip, 0)?.expect("a frame");
    println!(
        "  first frame at {} after {:?}: {:?}",
        first.at,
        began.elapsed(),
        first.shape
    );
    drop(first);
    // Straight through, as fast as it goes.
    source.seek(0)?;
    chip.flush()?;
    let (start, mut frames, mut before, mut over) = (Instant::now(), 0u32, -1, false);
    let mut uneven = 0;
    while !chip.finished() && start.elapsed() < Duration::from_secs(6) {
        while !over && chip.hungry()? {
            match source.next()? {
                Some(p) => chip.give(p, true)?,
                None => {
                    chip.finish()?;
                    over = true
                }
            }
        }
        while let Some(frame) = chip.frame()? {
            assert!(frame.at > before, "{} after {before}", frame.at);
            if before >= 0 && (frame.at - before - picture.frame).abs() > 1_100_000 {
                uneven += 1;
            }
            before = frame.at;
            frames += 1;
        }
        if !chip.finished() {
            chip.wait(Duration::from_millis(500))?;
        }
    }
    println!(
        "  {frames} frames, {:.0} a second, {uneven} uneven gaps, last at {:.3}",
        f64::from(frames) / start.elapsed().as_secs_f64(),
        before as f64 / 1e9
    );
    // Seeks all over it: how long, and whether each is the exact frame.
    let (mut took, mut wrong) = (Vec::new(), 0);
    let count = source.length / picture.frame;
    for i in 0..40 {
        let to = (i * 7919 % count) * picture.frame + picture.frame / 2;
        let start = Instant::now();
        let frame = frame_at(&mut source, &mut chip, to)?;
        took.push(start.elapsed());
        match frame {
            Some(frame) if (frame.at..frame.at + picture.frame + 1_100_000).contains(&to) => {}
            frame => {
                wrong += 1;
                println!("  wanted {to}, got {:?}", frame.map(|f| f.at));
            }
        }
    }
    took.sort();
    println!(
        "  seeks: middle {:?}, slowest {:?}, {wrong} wrong of {}",
        took[20],
        took[39],
        took.len()
    );
    Ok(())
}

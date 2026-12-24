//! Decodes a video in order, by the processor if `soft` comes first, and
//! compares its frames with another program's, which are eight-bit NV12 one
//! after another: `frames [soft] VIDEO FRAMES`.
use jellyfiche_player::{decode::Decoder, source::Source};
use std::{
    fs::File,
    sync::Arc,
    time::{Duration, Instant},
};

fn main() -> std::io::Result<()> {
    let mut said: Vec<String> = std::env::args().skip(1).collect();
    let soft = said[0] == "soft";
    if soft {
        said.remove(0);
    }
    let mut source = Source::open(Arc::new(File::open(&said[0])?))?;
    let mut decoder = match soft {
        true => Decoder::soft(&source.picture)?,
        false => Decoder::open(&source.picture)?,
    };
    let other = std::fs::read(&said[1])?;
    // How far off each frame's brightness and colour are, on the whole.
    let mut off = Vec::new();
    let (begun, mut spent) = (Instant::now(), Duration::ZERO);
    let (mut times, mut over) = (Vec::new(), false);
    while !decoder.finished() && begun.elapsed() < Duration::from_secs(100) {
        while !over && decoder.hungry()? {
            match source.next()? {
                Some(packet) => decoder.give(packet, true)?,
                None => {
                    over = true;
                    decoder.finish()?;
                }
            }
        }
        let Some(frame) = decoder.frame()? else {
            decoder.wait(Duration::from_millis(5))?;
            continue;
        };
        let writing = Instant::now();
        times.push(frame.at / 1_000_000);
        let plain = frame.plain()?;
        let light = (frame.shape.width * frame.shape.height) as usize;
        let far = |part: std::ops::Range<usize>| {
            let theirs = other
                .get((times.len() - 1) * plain.len()..)?
                .get(part.clone())?;
            let sum: u64 = theirs
                .iter()
                .zip(&plain[part.clone()])
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            Some(sum as f64 / part.len() as f64)
        };
        off.push((
            far(0..light).unwrap_or(999.),
            far(light..plain.len()).unwrap_or(999.),
        ));
        spent += writing.elapsed();
    }
    let took = begun.elapsed() - spent;
    let ordered = times.is_sorted();
    println!(
        "{} frames, {}x{}, by the {}, {:.1} ms each, in order {ordered}, {:?} to {:?}",
        times.len(),
        source.picture.width,
        source.picture.height,
        if decoder.is_soft() {
            "processor"
        } else {
            "chip"
        },
        took.as_secs_f64() * 1e3 / times.len().max(1) as f64,
        &times[..times.len().min(5)],
        times.last()
    );
    let worst = |of: fn(&(f64, f64)) -> f64| {
        let worst = off.iter().map(of).enumerate();
        worst.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default()
    };
    println!(
        "    off by at most {:.2?} in brightness, {:.2?} in colour (frame, levels of 255)",
        worst(|off| off.0),
        worst(|off| off.1)
    );
    Ok(())
}

//! Where a seek's time goes: finding the keyframe before places all over a film,
//! reading it, and decoding it alone: `seeks VIDEO…`.
use jellyfiche_player::{decode::Decoder, source::Source};
use std::{fs::File, io, time::Instant};

fn main() -> io::Result<()> {
    for path in std::env::args().skip(1) {
        let since = Instant::now();
        let mut source = Source::open(File::open(&path)?.into())?;
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
        println!(
            "== {path}: opened in {:.1} ms, {:?}",
            ms(since),
            source.picture.codec
        );
        let picture = source.picture.clone();
        let mut chip = Decoder::open(&picture)?;
        for share in [0.02, 0.31, 0.5, 0.77, 0.9, 0.95, 0.98, 0.999] {
            let to = (source.length as f64 * share) as i64;
            let since = Instant::now();
            let key = source.seek(to)?;
            let found = ms(since);
            let since = Instant::now();
            source.seek(to)?;
            let again = ms(since);
            let since = Instant::now();
            chip.flush()?;
            let (mut given, mut size) = (0, 0);
            let mut out = None;
            while since.elapsed().as_secs() < 3 {
                if given < 2 && chip.hungry()? {
                    match source.next()?.filter(|_| given == 0) {
                        Some(packet) => {
                            size = packet.bytes.len();
                            chip.give(packet, true)?;
                        }
                        None => chip.finish()?,
                    }
                    given += 1;
                }
                if let Some(frame) = chip.frame()? {
                    out = Some(frame.at);
                    break;
                }
                chip.wait(std::time::Duration::from_millis(2))?;
            }
            println!(
                "  {share:>5}: found in {found:>6.1} ms, again {again:>6.1}, {:>5.2} s before, {:>5} kB, decoded in {:>5.1} ms{}",
                (to - key) as f64 / 1e9,
                size / 1000,
                ms(since),
                if out.is_none() { ": NOTHING" } else { "" }
            );
        }
    }
    Ok(())
}

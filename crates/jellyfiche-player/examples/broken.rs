//! Breaks films and decodes what's left: `broken FILE…`. Each is tried many
//! times with bytes changed or its end missing, and none may panic or hang.
use jellyfiche_player::{decode::Decoder, sound::Reader, source::Source};
use std::{
    fs::File,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
    time::{Duration, Instant},
};

const TRIES: u64 = 24;

fn main() {
    let folder = std::env::temp_dir();
    for path in std::env::args().skip(1) {
        let whole = std::fs::read(&path).expect("a file");
        let (mut panics, mut slowest, mut opened) = (0, Duration::ZERO, 0);
        for seed in 1..=TRIES {
            let mut bytes = whole.clone();
            let mut next = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut chance = |most: usize| {
                next ^= next << 13;
                next ^= next >> 7;
                next ^= next << 17;
                (next % most as u64) as usize
            };
            // Half of them near the start, where the index and headers are.
            for i in 0..40 {
                let most = if i % 2 == 0 {
                    bytes.len().min(4096)
                } else {
                    bytes.len()
                };
                bytes[chance(most)] = chance(256) as u8;
            }
            if seed % 4 == 0 {
                bytes.truncate(chance(whole.len()).max(64));
            }
            let place = folder.join(format!("broken-{}-{seed}", std::process::id()));
            std::fs::write(&place, bytes).expect("room");
            let file = Arc::new(File::open(&place).expect("the file"));
            let _ = std::fs::remove_file(&place);
            let began = Instant::now();
            for sound in [false, true] {
                let file = file.clone();
                let tried = catch_unwind(AssertUnwindSafe(|| match sound {
                    true => heard(file),
                    false => seen(file),
                }));
                match tried {
                    Ok(Ok(())) => opened += 1,
                    Ok(Err(_)) => {}
                    Err(_) => {
                        panics += 1;
                        eprintln!("{path}: try {seed}, sound {sound}");
                    }
                }
            }
            slowest = slowest.max(began.elapsed());
        }
        println!(
            "{path}: {opened} of {} opened, {panics} panics, slowest {slowest:?}",
            TRIES * 2
        );
    }
}
fn heard(file: Arc<File>) -> io::Result<()> {
    let mut reader = Reader::open(file)?;
    let began = Instant::now();
    while reader.next(|_| {}) && began.elapsed() < Duration::from_secs(4) {}
    reader.seek(1_000_000_000);
    reader.next(|_| {});
    Ok(())
}
fn seen(file: Arc<File>) -> io::Result<()> {
    let mut source = Source::open(file)?;
    let mut decoder = Decoder::soft(&source.picture)?;
    let began = Instant::now();
    let mut over = false;
    while !decoder.finished() && began.elapsed() < Duration::from_secs(4) {
        while !over && decoder.hungry()? {
            match source.next()? {
                Some(packet) => decoder.give(packet, true)?,
                None => {
                    decoder.finish()?;
                    over = true;
                }
            }
        }
        while decoder.frame()?.is_some() {}
        if !decoder.finished() {
            decoder.wait(Duration::from_millis(50))?;
        }
    }
    source.seek(1_500_000_000)?;
    Ok(())
}

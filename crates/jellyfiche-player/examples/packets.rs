//! Lists a film's packets: `packets VIDEO [SECONDS]`, from the start or a seek.
use jellyfiche_player::source::Source;
use std::{fs::File, io, sync::Arc};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a video");
    let mut source = Source::open(Arc::new(File::open(path)?))?;
    if let Some(to) = args.next().and_then(|to| to.parse::<f64>().ok()) {
        println!("keyframe at {}", source.seek((to * 1e9) as i64)?);
    }
    while let Some(packet) = source.next()? {
        let start = &packet.bytes[..packet.bytes.len().min(12)];
        println!(
            "{:>6} {} {:>7} {start:02x?}",
            packet.at / 1_000_000,
            if packet.key { "key" } else { "   " },
            packet.bytes.len(),
        );
    }
    Ok(())
}

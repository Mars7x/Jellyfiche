//! Makes files' thumbnails, and says how long each took:
//! `cargo run -p jellyfiche-core --release --example thumb FILE...`
use jellyfiche_core::media::{Decoder, Rendition};
use std::{path::Path, time::Instant};

fn main() {
    // The worker is built beside it.
    let here = std::env::current_exe().unwrap();
    let folder = here.parent().and_then(Path::parent).unwrap();
    let decoder = Decoder::new(folder.join("jellyfiche-preview-worker"));
    for path in std::env::args().skip(1) {
        let since = Instant::now();
        // Large previews bypass the user's thumbnail cache.
        let made = decoder.decode(Path::new(&path), Rendition::LargePreview, || false);
        let took = since.elapsed().as_secs_f64() * 1e3;
        match made {
            Ok(frame) => println!("{path}: {:?} in {took:.0} ms", frame.dimensions()),
            Err(error) => println!("{path}: {error}, after {took:.0} ms"),
        }
    }
}

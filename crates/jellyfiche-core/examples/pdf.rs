//! How long PDFs take to open and draw, and what their worker takes in memory.
//! `pdf WIDTH FILE…`; the last page drawn is written to `page.ppm` if `OUT` is set.
use jellyfiche_core::{media, pdf::Pdf};
use std::{io::Write, time::Instant};

fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if let Some(code) = media::dispatch_worker(first.as_deref(), &mut args) {
        std::process::exit(code);
    }
    let width: u32 = first.unwrap().to_str().unwrap().parse().unwrap();
    for path in args {
        let start = Instant::now();
        let mut pdf = match Pdf::open(std::env::current_exe().unwrap(), path.as_ref(), "".into()) {
            Ok(pdf) => pdf,
            Err(why) => {
                println!("{path:?}: {why:?} after {:?}", start.elapsed());
                continue;
            }
        };
        let (count, opened) = (pdf.sizes().len(), start.elapsed());
        let (mut times, mut failed) = (Vec::new(), 0);
        for page in 0..count.min(40) {
            let start = Instant::now();
            match pdf.draw(page, width) {
                Ok(frame) => {
                    times.push(start.elapsed());
                    if let Some(out) = std::env::var_os("OUT") {
                        let (w, h) = frame.dimensions();
                        let mut file = std::fs::File::create(out).unwrap();
                        writeln!(file, "P6 {w} {h} 255").unwrap();
                        let rgb: Vec<u8> = frame
                            .bgra8()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .flat_map(|p| [p[2], p[1], p[0]])
                            .collect();
                        file.write_all(&rgb).unwrap();
                    }
                }
                Err(error) => {
                    failed += 1;
                    println!("  page {}: {error}", page + 1);
                }
            }
        }
        // The text in each page's picture, for scans.
        if std::env::var_os("SCAN").is_some() {
            for page in 0..count.min(40) {
                let start = Instant::now();
                match pdf.scanned(page) {
                    Ok(words) => println!("{}", words.text(0..words.len())),
                    Err(error) => println!("  page {}: {error}", page + 1),
                }
                eprintln!("  page {} read in {:?}", page + 1, start.elapsed());
            }
        }
        let first = times.first().copied().unwrap_or_default();
        times.sort();
        println!(
            "{path:?}: {count} pages, open {opened:?}, first page {first:?}, middle {:?}, slowest {:?}, {failed} failed",
            times.get(times.len() / 2),
            times.last(),
        );
        let children = std::fs::read_dir("/proc").unwrap().flatten();
        for child in children {
            let status = std::fs::read_to_string(child.path().join("status")).unwrap_or_default();
            if status.contains(&format!("PPid:\t{}\n", std::process::id())) {
                let line = |name| status.lines().find(|l| l.starts_with(name)).unwrap_or("");
                println!(
                    "  worker: {} {} {}",
                    line("RssAnon"),
                    line("RssFile"),
                    line("VmHWM")
                );
            }
        }
    }
}

//! Makes a video's small pictures: how long they take, a sheet of them, and
//! whether the exact ones are.
use jellyfiche_player::{
    source::Source,
    strip::{Strip, Want},
};
use std::{fs::File, io::Write, sync::mpsc::channel, time::Instant};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("a video");
    let file = File::open(&path)?;
    let (sent, woken) = channel();
    let since = Instant::now();
    let strip = Strip::open(file, Default::default(), move || {
        let _ = sent.send(());
    })?;
    let length = Source::open(File::open(&path)?.into())?.length;
    let wants: Vec<_> = (0..15)
        .map(|i| Want {
            at: length / 15 * i,
            exact: false,
            size: (48, 68),
        })
        .collect();
    strip.want(wants.clone());
    let mut count = 0;
    while woken
        .recv_timeout(std::time::Duration::from_secs(1))
        .is_ok()
    {
        count += 1;
        if count == 1 {
            println!("first after {:?}", since.elapsed());
        }
        if count == 9 {
            println!("nine after {:?}", since.elapsed());
        }
    }
    let made: Vec<_> = wants.iter().filter_map(|want| strip.wanted(want)).collect();
    println!("{count} asked for, {} made", made.len());
    if let Some(to) = args.next().filter(|_| !made.is_empty()) {
        let mut out = File::create(to)?;
        writeln!(out, "P6 {} 68 255", 48 * made.len())?;
        for y in 0..68 {
            for small in &made {
                let row = &small.pixels[y * 48 * 4..(y + 1) * 48 * 4];
                for pixel in row.chunks(4) {
                    out.write_all(&[pixel[2], pixel[1], pixel[0]])?;
                }
            }
        }
    }
    exactly(&strip, &woken, Source::open(File::open(path)?.into())?)
}

/// Asks for frames all over the video, in order and not, by their very times.
fn exactly(
    strip: &Strip,
    woken: &std::sync::mpsc::Receiver<()>,
    source: Source,
) -> std::io::Result<()> {
    let frame = source.picture.frame;
    let frames = source.length / frame;
    for (kind, step) in [("near each other", 7), ("all over", frames / 11 * 4 + 1)] {
        let wants: Vec<_> = (0..12)
            .map(|i| Want {
                at: (i * step + 3) % frames * frame + frame / 4,
                exact: true,
                size: (66, 48),
            })
            .collect();
        let since = Instant::now();
        strip.want(wants.clone());
        while wants.iter().any(|want| strip.wanted(want).is_none())
            && woken
                .recv_timeout(std::time::Duration::from_secs(3))
                .is_ok()
        {}
        let off = |want: &Want| {
            let got = strip.wanted(want).map(|small| small.at);
            let good = got.is_some_and(|at| (at - 1_000_000..at + frame).contains(&want.at));
            (!good).then_some((want.at, got))
        };
        let wrong: Vec<_> = wants.iter().filter_map(off).collect();
        println!(
            "12 exact ones {kind}: {:?}, wrong: {wrong:?}",
            since.elapsed()
        );
    }
    Ok(())
}

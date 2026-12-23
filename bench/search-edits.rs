// Compile with rustc --edition 2024 -O bench/search-edits.rs -o /tmp/jellyfiche-search-edits
#[path = "../crates/jellyfiche-core/src/names.rs"]
mod names;
use std::{ffi::OsString, hint::black_box, time::Instant};
fn baseline_match(name: &std::ffi::OsStr, lower_query: &str) -> bool {
    use std::os::unix::ffi::OsStrExt;
    if lower_query.is_empty() {
        return true;
    }
    let bytes = name.as_bytes();
    if bytes
        .iter()
        .all(|b| b.is_ascii_graphic() && *b != b'\\' || *b == b' ')
    {
        return bytes
            .windows(lower_query.len())
            .any(|w| w.eq_ignore_ascii_case(lower_query.as_bytes()));
    }
    names::label(name).to_lowercase().contains(lower_query)
}

fn main() {
    let edits = [
        "p",
        "pr",
        "pro",
        "proj",
        "proje",
        "project",
        "project-",
        "project-4",
        "project-42",
        "project-4",
        "other",
        "OTH",
        "",
    ];
    let files: Vec<_> = (0..100_000)
        .map(|i| {
            OsString::from(if i % 17 == 0 {
                format!("Project-{i:06}.png")
            } else if i % 29 == 0 {
                format!("Other-{i:06}.rs")
            } else {
                format!("capture-{i:06}.jpg")
            })
        })
        .collect();
    println!("trial,mode,edit,query,matches,elapsed_ns");
    // Compare exact index order outside the timed region.
    let mut reference = vec![Vec::<usize>::new(); edits.len()];
    for (i, q) in edits.iter().enumerate() {
        let lower = q.to_lowercase();
        reference[i] = (0..files.len())
            .filter(|&j| baseline_match(&files[j], &lower))
            .collect();
    }
    for trial in 0..32 {
        let modes = if trial % 2 == 0 {
            ["full", "incremental"]
        } else {
            ["incremental", "full"]
        };
        for mode in modes {
            let mut order: Vec<_> = (0..files.len()).collect();
            let mut previous = String::new();
            let mut cache = names::MatchCache::default();
            for (edit, q) in edits.iter().enumerate() {
                let query = q.to_lowercase();
                let start = Instant::now();
                if mode == "full" {
                    order.clear();
                    if query.is_empty() {
                        order.extend(0..files.len());
                    } else {
                        order.extend(
                            files
                                .iter()
                                .enumerate()
                                .filter(|(_, f)| baseline_match(f, &query))
                                .map(|(i, _)| i),
                        );
                    }
                } else {
                    names::update_matches(
                        &mut cache,
                        &mut order,
                        files.len(),
                        |i| &files[i],
                        Some(&previous),
                        &query,
                    );
                }
                let duration = start.elapsed().as_nanos();
                black_box(&order);
                assert_eq!(order, reference[edit]);
                println!("{trial},{mode},{edit},{q},{},{duration}", order.len());
                previous = query;
            }
        }
    }
}

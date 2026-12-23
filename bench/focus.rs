// Run with rustc --edition=2024 -O bench/focus.rs -o /tmp/jellyfiche-focus
#[allow(dead_code)]
#[path = "../crates/jellyfiche-core/src/names.rs"]
mod names;
use std::{hint::black_box, time::Instant};
fn main() {
    let names: Vec<_> = (0..100_000).map(|i| format!("photo-{i:06}")).collect();
    let order: Vec<_> = (0..names.len()).collect();
    let focused_names = names[99000..99128].to_vec();
    println!("trial,mode,steps,elapsed_ns");
    for trial in 0..24 {
        for mode in if trial % 2 == 0 {
            ["before", "after"]
        } else {
            ["after", "before"]
        } {
            let start = Instant::now();
            for (step, focus) in focused_names.iter().enumerate() {
                let position = 99000 + step;
                let target = black_box(focus);
                let matched = |i: usize| &names[i] == target;
                let result = if mode == "before" {
                    order.iter().position(|&i| matched(i))
                } else {
                    names::position_with_hint(&order, black_box(position), matched)
                };
                assert_eq!(black_box(result), Some(position));
            }
            println!("{trial},{mode},128,{}", start.elapsed().as_nanos());
        }
    }
}

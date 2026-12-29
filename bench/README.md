# Benchmarks

A program that times parts of Jellyfiche, to check that a change made something faster or
didn't slow it down. It makes its own temporary files.

It doesn't time what you see on screen: drawing, the graphics card and the
desktop are left out. Times depend on the machine, so compare builds on the same
one, with nothing else running.

Build Jellyfiche with `cargo build --release --locked` first. To compare two builds, keep a
copy of the old program, then build the new one. Give it one build or several:

```sh
cargo run --release --locked --example bench list target/release/jellyfiche
cargo run --release --locked --example bench list BEFORE AFTER > times.csv
```

It prints a table (CSV) of every trial, then the median for each build.

| Name | What it times |
| --- | --- |
| `list` | Listing folders of 0, 100, 10,000 and 100,000 files, to the first batch and to the sorted list |
| `search` | Searching subfolders, to the first match and to the end |
| `picture` | Decoding a picture in the sandboxed process |
| `tile` | Preparing a tile once its picture is decoded |
| `preview` | Making a video's and a photo's preview |
| `folder` | Choosing what a folder of 10,000 files shows on its picture |

## The window

These run the UI tests' own program, which has a hidden window. Build it for
each version with its own `--target-dir`:

```sh
cargo test --release --locked --features ui-tests --no-run
```

Cargo prints the path of the program it made. Give that in place of `jellyfiche`.

| Name | What it times |
| --- | --- |
| `open` | From opening a folder to its first file being laid out |
| `keys` | Moving up 32 rows with the arrow keys in a folder of 50,000 |

## Timing one function

These are small Rust programs that compare Jellyfiche's code with a simpler version
written in the same file.

| Program | What it times |
| --- | --- |
| `search-edits.rs` | Filtering 100,000 names as you type |
| `focus.rs` | Finding the file the keyboard is on among 100,000 |

```sh
rustc --edition 2024 -O bench/search-edits.rs -o /tmp/jellyfiche-search-edits
/tmp/jellyfiche-search-edits
```

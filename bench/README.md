# Benchmarks

Scripts that time parts of Jellyfiche, to check that a change made something faster or
didn't slow it down. They need Python 3, and make their own temporary files.

None of them times what you see on screen: drawing, the graphics card and the
desktop are left out. Times depend on the machine, so compare builds on the same
one, with nothing else running.

## Timing one build

Build Jellyfiche with `cargo build --release --locked` first.

| Script | What it times |
| --- | --- |
| `run.py` | Listing folders of 0, 100, 10,000 and 100,000 files, to the first batch and to the sorted list |

```sh
python3 bench/run.py target/release/jellyfiche
```

## Comparing two builds

Keep a copy of the old program, then build the new one. `BEFORE` and `AFTER`
are the paths to each `jellyfiche`.

| Script | What it times |
| --- | --- |
| `compare-navigation.py` | Listing folders, to the first batch and to the sorted list |
| `recursive-search.py` | Searching subfolders, to the first match and to the end |
| `density_probe.py` | Decoding a picture in the sandboxed process |
| `pill_prepare.py` | Preparing a tile once its picture is decoded |

```sh
python3 bench/compare-navigation.py BEFORE AFTER
python3 bench/recursive-search.py BEFORE AFTER
python3 bench/density_probe.py --before BEFORE --after AFTER --output out.json
python3 bench/pill_prepare.py --baseline BEFORE --current AFTER --output out.json
```

The first two print a table (CSV) of every trial. The last two print the median
and write the trials to the file named by `--output`.

## Comparing two builds of the window

These run the UI tests' own program, which has a hidden window. Build it for
each version with its own `--target-dir`:

```sh
cargo test --release --locked --features ui-tests --no-run
```

Cargo prints the path of the program it made.

| Script | What it times |
| --- | --- |
| `compare-startup-ui.py` | From opening a folder to its first file being laid out |
| `compare-focus-ui.py` | Moving 32 files with the arrow keys in a folder of 50,000 |

```sh
python3 bench/compare-startup-ui.py BEFORE_TEST AFTER_TEST
python3 bench/compare-focus-ui.py BEFORE_TEST AFTER_TEST
```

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

## Scripts that need repair

These no longer match the code and stop with an error:

| Script | Why |
| --- | --- |
| `previews.py` | Looks for previews in the cache's old folder |
| `compare-preparation.py` | Expects the old tile size, 256 by 208 |
| `hot-paths.py` | Reads archive code that has been removed |
| `search-cache.py` | Compares with a commit that isn't in this repository |

# Benchmarks

The scripts here measure how fast parts of Aera are. Below each section are the
results measured in November 2026.

Read these results with care:

- They were measured on earlier builds, when the toolkit was still a patched
  GPUI, before it became Skaera. "GPUI test platform" below is what's now
  Skaera's headless test platform.
- The baseline commits named below (such as d65c534 and a691ecc) are from
  history that isn't in this repository. So are the probe patches
  (`*-probe.patch`) and the raw trial CSVs the sections mention.
- Each figure covers one narrow step. None of them is the time from a key press
  or click to a picture on screen: drawing, the GPU and the compositor (the
  desktop's display server) are never timed.

The comparison scripts take two builds, "before" and "after". You can still
use them to compare any two builds of your own.

## Scripts

| Script | What it measures | How to run it |
| --- | --- | --- |
| `run.py` | Listing a folder | `python3 bench/run.py target/release/aera` |
| `previews.py` | Making a thumbnail, with and without the cache | `python3 bench/previews.py target/release/aera` |
| `compare-navigation.py` | Listing a folder, two builds | `python3 bench/compare-navigation.py BEFORE AFTER` |
| `compare-preparation.py` | Preparing tiles and folder pictures, two builds | `python3 bench/compare-preparation.py BEFORE AFTER` |
| `recursive-search.py` | Searching subfolders, two builds | `python3 bench/recursive-search.py BEFORE AFTER` |
| `compare-focus-ui.py` | Arrow keys in a folder of 50,000 files, two UI test binaries | `python3 bench/compare-focus-ui.py BEFORE_TEST AFTER_TEST` |
| `compare-startup-ui.py` | Time to the first files on screen, two UI test binaries | `python3 bench/compare-startup-ui.py BEFORE_TEST AFTER_TEST` |
| `density_probe.py` | Decoding thumbnails in the sandbox, two builds | `python3 bench/density_probe.py --before BEFORE --after AFTER` |
| `pill_prepare.py` | Preparing one tile, two builds | `python3 bench/pill_prepare.py --baseline BEFORE --output OUT.json` |
| `hot-paths.py` | Name normalising and archive lookups, against a baseline commit | `python bench/hot-paths.py [REVISION]` |
| `search-cache.py` | Filtering while typing, against a baseline commit | `python bench/search-cache.py > results.csv` |
| `search-edits.rs` | Filtering while typing, old and new code | `rustc --edition 2024 -O bench/search-edits.rs -o /tmp/aera-search-edits && /tmp/aera-search-edits` |
| `focus.rs` | Finding the focused file by name | Used by the keyboard section below |

`BEFORE` and `AFTER` are paths to `aera` release builds. A UI test binary is
built with `cargo test --release --locked --features ui-tests --no-run`; give
each build its own target directory. `hot-paths.py` and `search-cache.py`
compile code from a baseline commit, so they need that commit in your history.

## Listing a folder

`run.py` makes a private temporary folder of empty files named
`file-NNNNNN.txt`. It runs eight fresh processes for each size, interleaved,
with seed 416. Each process runs Aera's real listing code and sort. It times:

- **first batch**: from opening the folder to the first batch of entries;
- **sorted**: until the whole folder is listed and sorted.

Machine: x86-64 Intel Xeon Platinum 8573C, Debian 13, virtualised Linux
6.18.57, overlay filesystem, warm cache. Rust 1.95.0, default release flags.

| Files | First batch (median) | Sorted (median) |
| ---: | ---: | ---: |
| 0 | none | 0.015 ms |
| 100 | 0.0635 ms | 0.0725 ms |
| 10,000 | 0.2045 ms | 3.225 ms |
| 100,000 | 0.199 ms | 32.7975 ms |

The first batch then held 256 entries, so with 100 files it came only at the
end. (It's 64 entries now.) Eight trials per case are too few for a p99. These
runs came from the first browser build, before the Trash was written.

## Thumbnail worker turnaround

`previews.py` runs the real parent and its sandboxed worker with a throwaway
cache. For each format it opens 16 copies once with no cached thumbnail (cold)
and once with one (warm). The timer runs from opening the file to checking the
pixels and saving any new thumbnail. It leaves out launching Aera, layout, GPU
upload and display.

The change measured: the parent learnt that a worker had finished from an exit
notification, instead of checking every 5 ms. Median milliseconds:

| Fixture | Cache | Checking every 5 ms | Exit notification |
| --- | --- | ---: | ---: |
| H.264 MP4, 80 × 60 | Cold | 6.03 | 3.56 |
| H.264 MP4, 80 × 60 | Warm | 5.44 | 2.95 |
| HEIC, 16 × 16 | Cold | 5.91 | 3.17 |
| HEIC, 16 × 16 | Warm | 5.47 | 2.76 |

These small files mostly measure process, file and scheduling overhead, not
decoding large media.

## Listing a folder: two builds

`compare-navigation.py` runs 16 paired fresh processes per size against the
same warm folder. It times the first batch, the complete sorted list, and the
whole process. The "before" build (d65c534) published up to 256 entries first,
the "after" build 64. Medians in milliseconds:

| Files | First batch | Complete sort | Whole process |
| ---: | ---: | ---: | ---: |
| 0 | none | 0.032 → 0.032 | 2.524 → 2.471 |
| 100 | 0.079 → 0.060 | 0.083 → 0.078 | 2.429 → 2.428 |
| 10,000 | 0.161 → 0.132 | 2.761 → 2.708 | 5.281 → 5.458 |
| 100,000 | 0.207 → 0.165 | 30.694 → 29.171 | 35.167 → 33.449 |

Aera now starts listing the first folder before the toolkit starts up. It
publishes up to 1,088 entries early (64, then four batches of 256), then the
whole sorted folder. A refresh of a folder already shown skips the early
batches. The effect on the first picture on screen wasn't measured: the test
machine couldn't run a Wayland compositor.

## Buffered listing and preview preparation

Against a691ecc, Rust 1.95.0, release profile. The baseline needs
`baseline-probes.patch` applied, to add the two measuring entry points.
`compare-navigation.py` and `compare-preparation.py` make their own fixtures.

**Listing**, 16 shuffled pairs per size, warm local filesystem, both builds
publishing 64 entries first:

- 100,000 entries: first batch 160.5 → 56.5 µs; listing and sorting
  25.934 → 20.489 ms.
- 10,000 entries: sorting 2.579 → 2.031 ms.
- The whole process took 0.102 ms longer with an empty folder, and 0.186 ms
  longer with 100 entries.

The listing reads the folder with rustix's directory iterator: 4 KiB on the
first read, a larger buffer after. An entry of unknown type is checked with a
no-follow `stat` relative to the folder.

**Previews**, 24 shuffled pairs per fixture. Medians from request to prepared
pixels:

| Test | Before | After |
| --- | ---: | ---: |
| Choosing a folder's six pictures, 10,000 files | 11.497 ms | 6.693 ms |
| Tile from a cached H.264 poster (solid colour) | 6.476 ms | 4.786 ms |
| Tile from a cached HEIC (solid colour) | 5.558 ms | 4.374 ms |
| Tile from a cached PNG (textured, partly transparent) | 5.681 ms | 5.723 ms |

The solid-colour fixtures take a fast path for pictures of one colour. They
don't stand for real camera footage.

## Filtering while typing

`search-edits.rs` holds 100,000 file names in memory and replays 13 edits,
including a backspace, a replacement and clearing the field. It alternates the
old full-scan code (207806d) with the current search code over 32 paired
trials, and checks the results match. It times filtering only. Raw results
were in `search-edits.csv`.

## Searching subfolders and keyboard navigation

Baseline b765176, Rust 1.95.0, release profile. Debian 13, Linux 6.18.57, AMD
EPYC 9V74 guest, warm overlay filesystem.

**Search.** The baseline needs `search-probe.patch`. `recursive-search.py` runs
24 paired fresh processes per fixture and checks every path found. The timer
runs from starting the search worker to the first match, or to the end. Process
launch and drawing are left out.

| Files | Subfolders | First match | All matches |
| ---: | ---: | ---: | ---: |
| 256 | 16 | 196 → 157 µs | 0.300 → 0.210 ms |
| 8,192 | 264 | 211 → 189 µs | 2.704 → 1.499 ms |
| 32,768 | 40 | 291 → 240 µs | 6.549 → 4.465 ms |

**Keyboard.** The baseline needs `focus-ui-probe.patch`. Each session makes
50,000 real files, opens the folder, presses End, then sends 32 Left keys and
checks which file has the focus. Each key waits for the test window to finish
its work. The median for 32 keys was 97.319 ms before and 95.037 ms after. The
difference is small and depends on the machine's scheduling. `focus.rs` times
only the name lookup, and isn't an estimate of key-to-screen time.

**A sort that was dropped.** Skipping the common start of file names while
sorting made no real difference: 1.464 → 1.556 ms for 10,000 numbered files,
21.562 → 21.174 ms for 100,000. Aera kept the original sort.

## First files on screen, and thumbnail preparation

Baseline 42e8ed1, same machine as above. The baseline needs
`startup-ui-probe.patch`. `compare-startup-ui.py` runs 24 fresh processes per
build and fixture. It times:

- **enqueue**: until the first listing is scheduled;
- **first files**: until the test window has laid out the first file's name;
- **whole test**: the test process, including its checks and shutdown.

Medians in milliseconds:

| Files | Enqueue | First files | Whole test |
| ---: | ---: | ---: | ---: |
| 1 | 0.140 → 0.055 | 6.312 → 4.623 | 23.035 → 12.376 |
| 100 | 0.149 → 0.055 | 15.168 → 11.936 | 30.962 → 26.249 |
| 10,000 | 0.136 → 0.063 | 18.991 → 17.990 | 33.368 → 34.989 |

The test window leaves out loading fonts, starting the graphics driver and
showing the frame. The 10,000-file difference varied between runs, and the
whole test took longer there.

**Thumbnails**, with `compare-preparation.py`, 24 pairs, warm cache, from
request to prepared tile:

| Fixture | Before | After |
| --- | ---: | ---: |
| Solid H.264 poster | 3.274 ms | 1.997 ms |
| Solid HEIC | 3.067 ms | 2.015 ms |
| Textured, partly transparent PNG | 3.980 ms | 4.063 ms |
| Choosing a folder's pictures (control) | 8.036 ms | 8.102 ms |

The speed-up applies only to decoded pictures of a single colour.

## Repeated work (2026-11-14)

`hot-paths.py` compiles the baseline (26f6c66) and current versions of two
functions with `rustc -O`. It runs 30 paired trials in random order, after two
warm-ups, and checks both give the same results.

- **Normalising 100,000 JPEG names:** 3.892 → 1.609 ms (58.7% less).
- **Archive lookups** (50,000 entries in 100 folders, 120 lookups, changing
  folder every 40): 156.747 → 4.010 ms (97.4% less).

These time the functions alone, not starting Aera or drawing.

## Search normalisation and cancellation (2026-11-14)

`search-cache.py` compiles the baseline (f7b0ed2) and current matching code.
Each trial starts with an empty cache and makes 16 edits: narrowing,
backspaces, a replacement and clearing. There are 50,000 names per fixture, two
warm-ups and 30 paired trials. "Mixed" names are 20% non-ASCII.

| Names | All 16 edits, before | After | First edit, before | After |
| --- | ---: | ---: | ---: | ---: |
| ASCII | 8.894 ms | 9.090 ms | 0.388 ms | 0.412 ms |
| Unicode | 114.712 ms | 16.053 ms | 7.149 ms | 7.224 ms |
| Mixed | 28.383 ms | 10.500 ms | 1.736 ms | 1.804 ms |

The cache saves normalising the same names again. The first edit still pays
for it. ASCII names are about the same (2.2% slower over all edits). Unicode
and mixed names take 86.0% and 63.0% less time.

`recursive-search.py` was run again for this change. Median first match and
completion, in microseconds:

| Files | Before | After |
| ---: | ---: | ---: |
| 256 | 204.5 / 280.0 | 188.5 / 241.5 |
| 8,192 | 180.5 / 1,462.0 | 181.0 / 1,475.0 |
| 32,768 | 248.5 / 4,370.0 | 226.5 / 4,205.5 |

The gains vary, and the middle fixture is unchanged, so no general speed-up is
claimed. A test checks that a cancelled search stops making progress.

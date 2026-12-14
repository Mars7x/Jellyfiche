# Benchmarks

The scripts here reproduce the measurements summarized below. Raw trial CSVs and the
probe patches they mention were removed from the working tree to keep it small; they
are in baseline commit 24d249d (`git show 24d249d:bench/<file>`). The baseline commits
named below (d65c534, a691ecc and others) come from earlier history that is not part
of this repository.

## Directory enumeration

run.py creates a private temporary directory and interleaves eight fresh-process trials for each size using seed 416. Filenames are file-NNNNNN.txt and all entries are empty regular files. Each process runs the production enumerator, batching logic and final natural comparator. The first timing starts before opening the directory and ends at the first batch callback. The sorted timing ends when enumeration and sorting have returned. Outer process time also includes launch and teardown. These are monotonic elapsed times in microseconds. An empty directory has no first batch. All trials, outliers and exit statuses are retained.

Environment: x86-64 Intel Xeon Platinum 8573C, Debian 13, virtualized Linux 6.18.57, overlay filesystem, 10,206,468 KiB reported memory. Physical storage and host power profile unknown. Warm filesystem cache after fixture creation, no explicit cache flush. Rust 1.95.0, locked dependencies, portable default release flags, no target-cpu=native, PGO or LTO overrides. Debug trials used CARGO_PROFILE_DEV_DEBUG=0 and ran while compilation was also active. No display refresh rate or GPU was involved. Transfer, thumbnail, input and actual presentation timing remain unmeasured. Thunar 4.20.2 was present, but native compositor comparison could not run. No comparative GUI ranking is supported.

| Files | Release first batch median | Release sorted median |
| ---: | ---: | ---: |
| 0 | — | 0.015 ms |
| 100 | 0.0635 ms | 0.0725 ms |
| 10,000 | 0.2045 ms | 3.225 ms |
| 100,000 | 0.199 ms | 32.7975 ms |

These timings use the cheap-facts filename workload. During a real GUI session, separate costs include background transfer to the UI, model reconciliation, text shaping, presentation, folder scans and thumbnail generation. The initial batch size is 256, so the 100-file case publishes its first batch only at enumeration end. Eight trials per case do not justify a p99.

These raw trials are retained baseline measurements from the initial browser build, before the Aera rename and Trash implementation. They do not measure trashing or restoring files.

## Thumbnail worker turnaround

Run `python3 bench/previews.py target/release/aera`. This exercises the production parent and its contained subprocess in a disposable cache. Each of 16 source copies per format is opened once without a published PNG, then again with its valid shared PNG. Input is on the warm filesystem. The monotonic parent timer starts before source open and ends after pixel validation and any cache publication. It excludes launching the trusted parent, UI layout, GPU upload and display.

Median milliseconds from this x86-64 workstation container, with identical worker restrictions in both builds:

| Fixture | Cache | Previous 5 ms polling | Exit notification |
| --- | --- | ---: | ---: |
| H.264 MP4, 80 × 60 | Cold | 6.03 | 3.56 |
| H.264 MP4, 80 × 60 | Warm | 5.44 | 2.95 |
| HEIC, 16 × 16 | Cold | 5.91 | 3.17 |
| HEIC, 16 × 16 | Warm | 5.47 | 2.76 |

The previous build was measured first, then the updated build, with shuffled fixture order within each. These small fixtures primarily exercise process, I/O and scheduling overhead. Large-media throughput, thermal behavior and real scrolling remain unmeasured here. Raw trials are in preview-baseline.csv and preview-trials.csv.

## Navigation comparison with the extension-pill build

Run `python3 bench/compare-navigation.py /path/to/previous/aera target/release/aera`. The baseline is d65c534. The harness interleaves 16 paired fresh-process trials per size against the same warm temporary fixture. It measures the first provisional batch, the complete naturally sorted model, and process launch through exit. Results in navigation-comparison.csv include every trial. The before build published up to 256 entries in its first batch, and the revised build publishes 64. Complete-model timings include the same final entries and ordering. Each size below is a median in milliseconds.

| Files | First batch before → after | Complete sort before → after | Process through exit before → after |
| ---: | ---: | ---: | ---: |
| 0 | — | 0.032 → 0.032 | 2.524 → 2.471 |
| 100 | 0.079 → 0.060 | 0.083 → 0.078 | 2.429 → 2.428 |
| 10,000 | 0.161 → 0.132 | 2.761 → 2.708 | 5.281 → 5.458 |
| 100,000 | 0.207 → 0.165 | 30.694 → 29.171 | 35.167 → 33.449 |

The production browser now starts its bounded directory scan before GPUI platform initialization. It publishes up to 1,088 provisional entries and then the complete sorted directory. Refreshes with an existing model skip provisional copies. The first-presentation impact is unmeasured. This environment denies local socket creation, which prevents starting a native Wayland compositor. GPUI interaction tests use its test platform.

## Buffered navigation and preview preparation

Compared against a691ecc with Rust 1.95.0 and the locked release profile. Build that revision in a separate checkout with `git apply /absolute/path/to/bench/baseline-probes.patch` to add the two measurement entry points. Run `python3 bench/compare-navigation.py OLD_EXE NEW_EXE` and `python3 bench/compare-preparation.py OLD_EXE NEW_EXE`. Both programs create disposable fixtures. Raw results are in buffered-navigation.csv and preparation-trials.csv.

Directory trials use 16 shuffled before/after pairs per size on a warm local filesystem. Both builds publish 64 entries first. At 100,000 entries the median first batch took 160.5 → 56.5 µs and full enumeration plus sorting took 25.934 → 20.489 ms. At 10,000 entries full sorting took 2.579 → 2.031 ms. External process-through-exit time rose on the empty and 100-entry fixtures by 0.102 and 0.186 ms respectively. These timings exclude GPUI startup and presentation.

The preview harness runs 24 shuffled pairs per fixture. The folder test examines every child in a 10,000-file directory and checks all six returned names. The median was 11.497 → 6.693 ms. Tile trials read previously published PNG thumbnails through the contained worker, then prepare both the grid tile and folder miniature. Median parent request-to-prepared-pixels time was 6.476 → 4.786 ms for the solid H.264 fixture, 5.558 → 4.374 ms for solid HEIC, and 5.681 → 5.723 ms for the textured, partially transparent PNG. Source video decoding, GPU upload and first presentation are outside these timings. The solid fixtures exercise the uniform-backdrop fast path and do not represent general camera footage.

The Linux listing uses rustix's safe directory iterator with a 4 KiB first read and a larger buffer for subsequent reads or unusually long records. Unknown file types are checked with a directory-relative no-follow stat. Folder candidates still require metadata from every eligible entry. Only children capable of displacing one of six already-readable results need an additional readability check.

## Filename search while typing

Build the benchmark with `rustc --edition 2024 -O bench/search-edits.rs -o /tmp/aera-search-edits` and run `/tmp/aera-search-edits`. The input is a directory model of 100,000 deterministic filenames already in memory. The benchmark replays 13 realistic edits, including a backspace, a replacement and clearing the field. It alternates the previous release's full-scan algorithm (207806d) with the current search code over 32 paired trials, retaining the exact result indices for verification outside the timing interval. Timings cover filtering and result-index updates on this Linux x86-64 build machine. They exclude directory enumeration, editor event dispatch, shaping, drawing and compositor presentation. search-edits.csv contains the raw nanosecond measurements.

## Recursive search and keyboard navigation

Baseline b765176 and the revised binary were built with Rust 1.95.0 and the locked portable release profile. This run used Debian 13, Linux 6.18.57, an AMD EPYC 9V74 guest, and a warm overlay filesystem. Hardware storage and host power policy were unavailable. No caches were flushed.

For search, apply bench/search-probe.patch to the baseline and build both binaries. Run `python3 bench/recursive-search.py BEFORE AFTER`. The harness interleaves 24 paired fresh-process trials per fixture and checks every returned relative path. Timing starts before creating the search worker and ends when the caller receives the first batch or completion. The worker traverses real files and communicates through the production bounded channel. Process launch, GUI drawing and display are outside this interval. Raw samples are in recursive-trials.csv.

| Files | Subfolders | First match before → after | All matches before → after |
| ---: | ---: | ---: | ---: |
| 256 | 16 | 196 → 157 µs | 0.300 → 0.210 ms |
| 8,192 | 264 | 211 → 189 µs | 2.704 → 1.499 ms |
| 32,768 | 40 | 291 → 240 µs | 6.549 → 4.465 ms |

For keyboard navigation, apply bench/focus-ui-probe.patch to the baseline and build both test executables with `cargo test --release --locked --features ui-tests --no-run` using separate target directories. Run `python3 bench/compare-focus-ui.py BEFORE_TEST AFTER_TEST`. Each session creates 50,000 real files, opens the directory, presses End, dispatches 32 Left keys through GPUI and checks the focused filename. Each key is followed by draining the GPUI test executor. The timer excludes fixture creation and the End key. Results include GPUI test-platform event handling and drawing work, and exclude compositor presentation. There are two sessions per build in reversed order. The smaller focus.rs benchmark isolates the filename lookup, with independent owned focus names and the same visible ordering across both variants.

A sorting experiment that skipped common filename prefixes was dropped. With 10,000 numbered files, median enumeration plus sorting took 1.464 ms before and 1.556 ms after. At 100,000 files it took 21.562 ms before and 21.174 ms after. The shipped build retains the original sorter. rejected-prefix-trials.csv preserves the 16 paired trials per size.

The GPUI test-platform median for 32 keys across the 50,000-entry listing was 97.319 ms before and 95.037 ms after (focus-ui-verified.csv). This small difference is sensitive to host scheduling. The isolated lookup benchmark (focus-trials.csv) measures only the narrower operation and should not be used as an input-to-display latency estimate.

## First usable viewport and thumbnail preparation

Baseline 42e8ed1 versus this release, Debian 13 on an AMD EPYC 9V74 guest, Linux 6.18.57, warm overlay filesystem, locked Rust 1.95.0 release profile. Apply bench/startup-ui-probe.patch to the baseline. Build each GPUI test executable with cargo test --release --locked --features ui-tests --no-run in separate target directories. Run `python3 bench/compare-startup-ui.py BEFORE_TEST AFTER_TEST`. The harness interleaves 24 fresh processes per build per fixture and preserves all samples in startup-viewport-trials.csv. Each fixture contains real numbered files. The viewport interval starts before the production initial scan begins and ends when the GPUI test window has registered the first sorted filename's painted bounds. The probe sends navigation input immediately afterward. On the large fixture the target may only appear once sorting finishes. The enqueue interval ends when the initial scan has been scheduled. The outer process interval includes the test harness, interaction checks and shutdown.

Median milliseconds:

| Files | Enqueue before → after | Viewport before → after | Whole test process before → after |
| ---: | ---: | ---: | ---: |
| 1 | 0.140 → 0.055 | 6.312 → 4.623 | 23.035 → 12.376 |
| 100 | 0.149 → 0.055 | 15.168 → 11.936 | 30.962 → 26.249 |
| 10,000 | 0.136 → 0.063 | 18.991 → 17.990 | 33.368 → 34.989 |

The probe uses the GPUI test platform. The interval excludes native font registration, graphics-driver initialization and display presentation. Kernel policy prohibited creating a Wayland socket. The modest 10,000-file viewport difference varied across calibration runs and the overall process time increased in this fixture. Local launch-to-display latency remains unmeasured.

Reproduce the thumbnail trials with `python3 bench/compare-preparation.py BEFORE_EXE AFTER_EXE`. The 24 paired trials include contained cache decode and output validation. Median warm-cache request to prepared tile was 3.274 → 1.997 ms for the solid H.264 poster, 3.067 → 2.015 ms for solid HEIC and 3.980 → 4.063 ms for the partially transparent textured PNG. The folder-candidate control measured 8.036 → 8.102 ms. The optimization applies to opaque, single-colour decoded images. Raw samples are in startup-preview-trials.csv. These timings exclude GPU presentation.

## Repeated-work optimization (2026-11-14)

`python bench/hot-paths.py 26f6c66941dc651d6499eee91699c2206ec7d779` compiles the exact baseline/current base-name and archive-index implementation bodies with `rustc -O`. It alternates fresh subprocesses in seeded random order, discards two warmups and records 30 paired trials. Fixtures are constructed outside the timed interval; normalized lengths and archive row counts/checksums must match. The archive workload has 50,000 members in 100 folders and 120 repeated queries, changing folders every 40 queries. The filename workload normalizes 100,000 JPEG filenames.

Median filename-normalization time: 3.892 ms before, 1.609 ms after (58.7% reduction). Median archive-query time: 156.747 ms before, 4.010 ms after (97.4% reduction). These are isolated CPU/allocation measurements, not application startup, complete frame rendering or compositor presentation. Raw samples: hot-paths-2026-11-14.csv. Compilation was stopped during the recorded run.

Startup verification checks that a nonalphabetical initial model arrives in the requested order without advancing the scan generation. No end-to-end desktop startup speed percentage is claimed.

## Search normalization and cancellation (2026-11-14)

Baseline f7b0ed236e26798a8523abbd7a06b2f0fc437612 versus the search-cache update. `python bench/search-cache.py` compiles the exact production matching functions with rustc -O and alternates baseline/current edit sequences. Each trial starts with an empty cache and includes 16 edits, narrowing, backspaces, replacement and clearing. All ordered results are checked against complete display-string matching outside the timed region. There are 50,000 names per fixture, two discarded warmups and 30 measured paired sequences. Mixed names are 20% Unicode. Compilation was stopped during the recorded measurements.

| Fixture | Full edit sequence before | After | First edit before | After |
| --- | ---: | ---: | ---: | ---: |
| ASCII | 8.894 ms | 9.090 ms | 0.388 ms | 0.412 ms |
| Unicode | 114.712 ms | 16.053 ms | 7.149 ms | 7.224 ms |
| Mixed | 28.383 ms | 10.500 ms | 1.736 ms | 1.804 ms |

The cache reduces repeated normalization; the first edit still pays for normalization and cache admission. ASCII is approximately unchanged with a small measured overhead (2.2% over the full sequence). Unicode and mixed edit sequences use 86.0% and 63.0% less CPU filtering time. These are isolated filtering times, not total key-to-display latency. Raw results: search-cache-2026-11-14.csv.

`python bench/recursive-search.py BEFORE AFTER` runs the actual release search workers in fresh processes on disposable warm-cache trees, checking every returned path. This repeats the existing 24-pair harness. Median first-result/completion timings in microseconds:

| Files | Before first / complete | After first / complete |
| ---: | ---: | ---: |
| 256 | 204.5 / 280.0 | 188.5 / 241.5 |
| 8,192 | 180.5 / 1,462.0 | 181.0 / 1,475.0 |
| 32,768 | 248.5 / 4,370.0 | 226.5 / 4,205.5 |

Traversal gains vary and the middle fixture is effectively unchanged; no universal recursive-search speedup is claimed. Raw results: recursive-search-2026-11-14.csv. The cancellation regression test verifies progress with a retained full obsolete receiver, rather than deriving a latency percentage from a synthetic sleep. No GPU/compositor presentation or cold/network filesystem timing is claimed.

//! Times parts of Jellyfiche, in one build or several side by side. See `bench/README.md`.
//!
//! Every time goes to the standard output as a table (CSV), and the medians to the standard
//! error. All the files it needs are its own, in a temporary folder.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

/// The first trials of each, which warm the caches up and aren't counted.
const WARM_UP: usize = 2;

const USAGE: &str = "\
Usage: cargo run --release --example bench WHAT BUILD [BUILD…]

With jellyfiche programs as builds:
  list      listing folders, to the first batch and to the sorted list
  search    searching subfolders, to the first match and to the end
  picture   decoding a picture in the sandboxed process
  tile      preparing a tile once its picture is decoded
  preview   making a video's and a photo's preview
  folder    choosing what a folder of 10,000 files shows on its picture

With the UI tests' programs as builds:
  open      from opening a folder to its first file being laid out
  keys      moving up 32 rows with the arrow keys in a folder of 50,000";

/// What a trial timed, and how many microseconds it took.
type Times = Vec<(&'static str, u128)>;

fn main() {
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_default();
    let builds: Vec<PathBuf> = args
        .map(|build| fs::canonicalize(&build).unwrap_or_else(|e| panic!("{build}: {e}")))
        .collect();
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    match what.as_str() {
        _ if builds.is_empty() => usage(),
        "list" => list(&builds, root),
        "search" => search(&builds, root),
        "picture" => picture(&builds, root),
        "tile" => tile(&builds),
        "preview" => preview(&builds),
        "folder" => folder_picture(&builds, root),
        "open" => open(&builds, root),
        "keys" => keys(&builds),
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

/// Times each of `cases` in each build, `trials` times over, in a new order every time so
/// that nothing gains from its place. `time` is given the build and the case's place.
fn compare(
    builds: &[PathBuf],
    cases: &[String],
    trials: usize,
    mut time: impl FnMut(&Path, usize) -> Times,
) {
    let mut turns: Vec<_> = (0..cases.len())
        .flat_map(|case| (0..builds.len()).map(move |build| (case, build)))
        .collect();
    let mut all: BTreeMap<_, Vec<u128>> = BTreeMap::new();
    let mut seed = 416;
    println!("build,case,trial,measure,microseconds");
    for trial in 0..trials + WARM_UP {
        shuffle(&mut turns, &mut seed);
        for &(case, build) in &turns {
            let times = time(&builds[build], case);
            if trial < WARM_UP {
                continue;
            }
            for (measure, taken) in times {
                let trial = trial - WARM_UP;
                println!("{},{},{trial},{measure},{taken}", build + 1, cases[case]);
                all.entry((case, measure, build)).or_default().push(taken);
            }
        }
    }
    for ((case, measure, build), mut times) in all {
        times.sort_unstable();
        eprintln!(
            "{}, {measure}: build {} takes {} µs (from {} to {})",
            cases[case],
            build + 1,
            times[times.len() / 2],
            times[0],
            times[times.len() - 1]
        );
    }
}

/// Puts `items` in an order that `seed` decides, the same each time it's run.
fn shuffle<T>(items: &mut [T], seed: &mut u64) {
    for last in (1..items.len()).rev() {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        items.swap(last, (*seed % (last as u64 + 1)) as usize);
    }
}

/// What `command` says, once it's done without a fault.
fn said(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The numbers in `line`.
fn numbers(line: &str) -> Vec<u128> {
    line.split([' ', '\t', ','])
        .map(|n| n.trim().parse().unwrap_or_else(|_| panic!("{line}")))
        .collect()
}

/// Folders with so many empty files each, the nth called what `name` says.
fn folders(root: &Path, sizes: &[usize], name: impl Fn(usize) -> String) -> Vec<String> {
    sizes
        .iter()
        .map(|size| {
            let folder = root.join(size.to_string());
            fs::create_dir(&folder).unwrap();
            for nth in 0..*size {
                File::create(folder.join(name(nth))).unwrap();
            }
            format!("{size} files")
        })
        .collect()
}

fn list(builds: &[PathBuf], root: &Path) {
    let sizes = [0, 100, 10_000, 100_000];
    let cases = folders(root, &sizes, |nth| format!("file-{nth:06}.txt"));
    compare(builds, &cases, 16, |build, case| {
        let folder = root.join(sizes[case].to_string());
        let start = Instant::now();
        let line = said(Command::new(build).arg("--measure").arg(folder));
        let whole = start.elapsed().as_micros();
        let [count, first, sorted] = numbers(&line)[..] else {
            panic!("{line}")
        };
        assert_eq!(count, sizes[case] as u128);
        let mut times = vec![("sorted", sorted), ("process", whole)];
        // An empty folder has no first batch.
        if count > 0 {
            times.push(("first batch", first));
        }
        times
    });
}

fn search(builds: &[PathBuf], root: &Path) {
    let sizes = [(8, 32), (256, 32), (32, 1024)];
    let mut expected = Vec::new();
    for (folders, files) in sizes {
        let top = root.join(folders.to_string());
        let mut matches = Vec::new();
        for folder in 0..folders {
            let path = format!("group-{}/folder-{folder}", folder % 8);
            fs::create_dir_all(top.join(&path)).unwrap();
            for file in 0..files {
                let found = file % 97 == 0;
                let name = if found {
                    format!("{path}/report-{file}.txt")
                } else {
                    format!("{path}/capture-{file}.jpg")
                };
                File::create(top.join(&name)).unwrap();
                if found {
                    matches.push(name);
                }
            }
        }
        matches.sort();
        expected.push(matches);
    }
    let cases = sizes.map(|(folders, files)| format!("{} files", folders * files));
    compare(builds, &cases, 24, |build, case| {
        let output = said(
            Command::new(build)
                .arg("--measure-search")
                .arg(root.join(sizes[case].0.to_string()))
                .arg("REPORT"),
        );
        let mut lines = output.lines();
        let times = numbers(lines.next().unwrap());
        assert!(lines.eq(&expected[case]), "what's found has changed");
        vec![("first match", times[0]), ("all", times[1])]
    });
}

fn picture(builds: &[PathBuf], root: &Path) {
    let (width, height) = (1024, 768);
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, (x ^ y) as u8, 255]))
        .collect();
    let path = root.join("picture.png");
    let mut encoder = png::Encoder::new(File::create(&path).unwrap(), width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    compare(builds, &["1024 by 768 PNG".into()], 20, |build, _| {
        let start = Instant::now();
        let output = Command::new(build)
            .arg("--image-worker-v1")
            .stdin(File::open(&path).unwrap())
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        let taken = start.elapsed().as_micros();
        assert!(output.status.success() && output.stdout.starts_with(b"STL1"));
        vec![("process", taken)]
    });
}

fn fixture(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/fixtures", name]
        .iter()
        .collect()
}

fn tile(builds: &[PathBuf]) {
    compare(builds, &["red.png".into()], 20, |build, _| {
        let line = said(
            Command::new(build)
                .arg("--measure-tile")
                .arg(fixture("red.png"))
                .env("JELLYFICHE_PRIVATE", "1"),
        );
        let times = numbers(&line);
        vec![("decoded and prepared", times[0]), ("prepared", times[1])]
    });
}

fn preview(builds: &[PathBuf]) {
    let names = ["red-avc.mp4", "white.heic"];
    compare(builds, &names.map(String::from), 16, |build, case| {
        let line = said(
            Command::new(build)
                .arg("--measure-preview")
                .arg(fixture(names[case])),
        );
        vec![("made", numbers(&line)[0])]
    });
}

fn folder_picture(builds: &[PathBuf], root: &Path) {
    let cases = folders(root, &[10_000], |nth| format!("entry-{nth:05}"));
    compare(builds, &cases, 24, |build, _| {
        let line = said(
            Command::new(build)
                .arg("--measure-folder-preview")
                .arg(root.join("10000")),
        );
        vec![("chosen", numbers(line.split(' ').next().unwrap())[0])]
    });
}

/// What the UI test called `test` prints after `mark`, with `variable` set to have it time.
fn tested(build: &Path, test: &str, mark: &str, variable: (&str, &Path)) -> Vec<Vec<u128>> {
    let output = said(
        Command::new(build)
            .args([test, "--nocapture", "--test-threads=1"])
            .env(variable.0, variable.1),
    );
    let times: Vec<_> = output
        .lines()
        .filter_map(|line| Some(numbers(line.split_once(mark)?.1)))
        .collect();
    assert!(!times.is_empty(), "{test} timed nothing: {output}");
    times
}

fn open(builds: &[PathBuf], root: &Path) {
    let sizes = [1, 100, 10_000];
    let cases = folders(root, &sizes, |nth| format!("photo-{nth:04}.txt"));
    compare(builds, &cases, 24, |build, case| {
        let folder = root.join(sizes[case].to_string());
        let times = tested(
            build,
            "startup_viewport_probe",
            "startup-probe,",
            ("JELLYFICHE_STARTUP_FIXTURE", &folder),
        );
        vec![("listing begun", times[0][0]), ("laid out", times[0][1])]
    });
}

fn keys(builds: &[PathBuf]) {
    compare(builds, &["50000 files".into()], 2, |build, _| {
        tested(
            build,
            "navigate_large_directory_by_keyboard",
            "focus-trial,",
            ("JELLYFICHE_FOCUS_TRIALS", Path::new("1")),
        )
        .iter()
        .map(|times| ("32 rows", times[1]))
        .collect()
    });
}

//! Subtitles: those in a video's file, and those in files beside it.
//!
//! A video's own come between its pictures, so they're kept as the player
//! reads past them, and nothing is read for them alone. A file beside it is
//! small, and is read whole.
use crate::Time;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

/// The largest file of subtitles read. A film's are about a hundred kilobytes.
const LARGEST: u64 = 16 << 20;
/// The most said at one time, in bytes: more than fits on a screen.
const FULL: usize = 2000;
/// The most lines kept of one track.
const MOST: usize = 50_000;
/// How long one shows that doesn't say.
const SHOWS: Time = 4_000_000_000;

/// How a track's lines are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// SubRip and WebVTT: words with a few tags.
    Plain,
    /// SubStation Alpha: columns of styling, then words with codes.
    Styled,
}

struct Line {
    until: Time,
    /// It didn't say when, and goes once another comes.
    guessed: bool,
    words: String,
}
struct Track {
    name: String,
    lines: BTreeMap<Time, Line>,
}

/// The subtitles there are for a video, by track.
#[derive(Default)]
pub struct Subtitles(Mutex<Vec<Track>>);

impl Subtitles {
    fn tracks(&self) -> MutexGuard<'_, Vec<Track>> {
        self.0.lock().unwrap_or_else(|broken| broken.into_inner())
    }
    /// What each track is called.
    pub fn names(&self) -> Vec<String> {
        self.tracks()
            .iter()
            .map(|track| track.name.clone())
            .collect()
    }
    /// Another track, with nothing in it yet; its place.
    pub(crate) fn add(&self, name: &str) -> usize {
        let mut tracks = self.tracks();
        tracks.push(Track {
            name: name.to_owned(),
            lines: BTreeMap::new(),
        });
        tracks.len() - 1
    }
    /// A line of a track. One heard before, as after going back, is the same
    /// line again.
    pub(crate) fn line(&self, track: usize, at: Time, lasts: Option<Time>, words: String) {
        let mut tracks = self.tracks();
        let Some(track) = tracks.get_mut(track) else {
            return;
        };
        if words.is_empty() || track.lines.len() >= MOST {
            return;
        }
        let (until, guessed) = (at.saturating_add(lasts.unwrap_or(SHOWS)), lasts.is_none());
        // Two at one time are both said.
        match track.lines.get_mut(&at) {
            Some(line) if line.words.len() > FULL => {}
            Some(line) if !line.words.split('\n').any(|said| words.contains(said)) => {
                line.words = format!("{}\n{words}", line.words);
                line.until = line.until.max(until);
            }
            Some(_) => {}
            None => {
                track.lines.insert(
                    at,
                    Line {
                        until,
                        guessed,
                        words,
                    },
                );
            }
        }
    }
    /// What a track says at a time.
    pub fn at(&self, track: usize, at: Time) -> Option<String> {
        let tracks = self.tracks();
        // One that began before another did may still be up.
        let lines = tracks.get(track)?.lines.range(..=at).rev().take(16);
        // One that didn't say how long it is goes when the next comes.
        let mut said: Vec<&str> = lines
            .enumerate()
            .filter(|(after, (_, line))| at < line.until && (*after == 0 || !line.guessed))
            .map(|(_, (_, line))| &*line.words)
            .collect();
        said.reverse();
        (!said.is_empty()).then(|| said.join("\n"))
    }

    /// Reads the subtitles in files beside a video: `Film.srt`, or
    /// `Film.en.srt` for one of several.
    pub fn beside(&self, video: &Path) {
        for (path, name) in files_beside(video) {
            let Ok(text) = read(&path) else {
                continue;
            };
            let lines = parsed(&text);
            if lines.is_empty() {
                continue;
            }
            let track = self.add(&name);
            for (from, until, words) in lines {
                self.line(track, from, Some(until - from), words);
            }
        }
    }
}

/// The files of subtitles beside a video, each with what it's called.
fn files_beside(video: &Path) -> Vec<(PathBuf, String)> {
    let (Some(folder), Some(stem)) = (video.parent(), video.file_stem()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy();
    let mut found: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let kind = path.extension()?.to_str()?.to_ascii_lowercase();
            if !matches!(kind.as_str(), "srt" | "vtt" | "ass" | "ssa") {
                return None;
            }
            let own = path.file_stem()?.to_string_lossy().into_owned();
            let rest = own.strip_prefix(&*stem)?;
            // "Film 2.srt" is another film's.
            if !rest.is_empty() && !rest.starts_with(['.', '_', '-']) {
                return None;
            }
            let name = rest.trim_start_matches(['.', '_', '-']).to_owned();
            Some((path, name))
        })
        .collect();
    found.sort();
    found.truncate(32);
    found
}

fn read(path: &Path) -> io::Result<String> {
    use rustix::fs::{Mode, OFlags, open};
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
    let file = fs::File::from(open(path, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    file.take(LARGEST).read_to_end(&mut bytes)?;
    Ok(decoded(&bytes))
}
/// Old files are often in the encoding of Windows, not in UTF-8.
fn decoded(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| unit([two[0], two[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        bytes => match str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|byte| western(*byte)).collect(),
        },
    }
}
/// A byte of Windows's Western European encoding, which is Latin-1 but for
/// its quotes and dashes.
fn western(byte: u8) -> char {
    const OWN: [char; 32] = [
        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..0xa0 => OWN[usize::from(byte - 0x80)],
        byte => char::from(byte),
    }
}

/// The lines of a file: when each begins and ends, and its words.
fn parsed(text: &str) -> Vec<(Time, Time, String)> {
    let mut found = Vec::new();
    // Where the columns of SubStation Alpha are, as the file says.
    let mut columns = (1, 2, 9);
    let mut lines = text.lines().map(str::trim_end).peekable();
    while let Some(line) = lines.next() {
        if found.len() >= MOST {
            break;
        }
        if let Some(format) = line.strip_prefix("Format:") {
            let place = |name| format.split(',').position(|column| column.trim() == name);
            if let (Some(from), Some(until), Some(words)) =
                (place("Start"), place("End"), place("Text"))
            {
                columns = (from, until, words);
            }
        } else if let Some(said) = line.strip_prefix("Dialogue:") {
            let cells: Vec<_> = said.splitn(columns.2 + 1, ',').collect();
            let cell = |at: usize| cells.get(at).copied();
            let time = |at| cell(at).and_then(time);
            if let (Some(from), Some(until), Some(words)) =
                (time(columns.0), time(columns.1), cell(columns.2))
                && until > from
            {
                found.push((from, until, unstyled(words)));
            }
        } else if let Some((from, rest)) = line.split_once("-->") {
            // WebVTT has settings after the time.
            let until = rest.split_whitespace().next().and_then(time);
            let mut words = String::new();
            while let Some(line) = lines.next_if(|line| !line.is_empty()) {
                if !words.is_empty() {
                    words.push('\n');
                }
                words.push_str(line);
            }
            if let (Some(from), Some(until)) = (time(from), until)
                && until > from
            {
                found.push((from, until, untagged(&words)));
            }
        }
    }
    found
}

/// "01:02:03,456", "2:03.4" or "1:02:03.45".
fn time(text: &str) -> Option<Time> {
    let text = text.trim();
    let (whole, part) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let mut seconds: Time = 0;
    for piece in whole.split(':') {
        let piece: Time = piece
            .trim()
            .parse()
            .ok()
            .filter(|n| (0..100_000).contains(n))?;
        seconds = seconds.checked_mul(60)?.checked_add(piece)?;
    }
    let digits = part.len().min(9);
    let part: Time = part.get(..digits)?.parse().ok().filter(|n| *n >= 0)?;
    let part = part * 10_i64.pow(9 - digits as u32);
    seconds.checked_mul(1_000_000_000)?.checked_add(part)
}

/// The words of a line as its track has it.
pub(crate) fn words(written: Written, bytes: &[u8]) -> String {
    let text = decoded(bytes);
    let text = text.trim_end_matches('\0');
    match written {
        Written::Plain => untagged(text),
        // Its order, layer, style, name, three margins and effect come first.
        Written::Styled => unstyled(text.splitn(9, ',').nth(8).unwrap_or_default()),
    }
}
/// Without tags such as `<i>`, nor the codes some put in SubRip too.
fn untagged(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        plain.push_str(&rest[..at]);
        let tag = &rest[at + 1..];
        let named = tag.starts_with(|c: char| c == '/' || c.is_ascii_alphanumeric());
        if !named {
            plain.push('<');
            rest = tag;
            continue;
        }
        match tag.find('>') {
            Some(end) => rest = &tag[end + 1..],
            // Nor does any after it end.
            None => {
                rest = &rest[at..];
                break;
            }
        }
    }
    plain.push_str(rest);
    let plain = plain
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    unstyled(&plain)
}
/// Without SubStation Alpha's codes. One that draws shapes says nothing.
fn unstyled(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    let mut drawing = false;
    while let Some(at) = rest.find("{\\") {
        if !drawing {
            plain.push_str(&rest[..at]);
        }
        let Some(end) = rest[at..].find('}') else {
            rest = "";
            break;
        };
        for code in rest[at + 1..at + end].split('\\') {
            if let Some(size) = code.strip_prefix('p')
                && let Ok(size) = size.trim().parse::<u32>()
            {
                drawing = size > 0;
            }
        }
        rest = &rest[at + end + 1..];
    }
    if !drawing {
        plain.push_str(rest);
    }
    let plain = plain
        .replace("\\N", "\n")
        .replace("\\n", "\n")
        .replace("\\h", " ");
    let lines: Vec<_> = plain
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    const SECOND: Time = 1_000_000_000;

    #[test]
    fn literal_angles_and_tags_can_share_a_cue() {
        assert_eq!(untagged("1 < 2 << <i>hello</i>"), "1 < 2 << hello");
    }

    #[test]
    fn subrip_and_webvtt_are_read() {
        let text = "\u{feff}WEBVTT\n\n1\n00:00:01,500 --> 00:00:03,000\n<i>Hello</i> there\nI <3 you\n\n\
                    01:02.250 --> 01:04.000 align:start line:90%\nFish &amp; chips\n\n\
                    00:00:09,000 --> 00:00:08,000\nBackwards\n";
        let lines = parsed(text);
        assert_eq!(
            lines,
            [
                (SECOND * 3 / 2, 3 * SECOND, "Hello there\nI <3 you".into()),
                (62 * SECOND + SECOND / 4, 64 * SECOND, "Fish & chips".into()),
            ]
        );
    }
    #[test]
    fn substation_alpha_is_read_without_its_styling() {
        let text = "[Events]\n\
                    Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
                    Dialogue: 0,0:00:01.00,0:00:02.50,Main,,0,0,0,,{\\an8\\i1}Yes, well,\\Nno{\\i0}\n\
                    Dialogue: 0,0:00:03.00,0:00:04.00,Main,,0,0,0,,{\\p1}m 0 0 l 5 5{\\p0}\n";
        let lines = parsed(text);
        assert_eq!(lines[0], (SECOND, SECOND * 5 / 2, "Yes, well,\nno".into()));
        // What only draws has no words.
        assert_eq!(lines[1].2, "");
        let own = b"3,0,Main,,0,0,0,,Yes, {\\b1}well";
        assert_eq!(words(Written::Styled, own), "Yes, well");
    }
    #[test]
    fn a_line_shows_from_its_start_to_its_end() {
        let said = Subtitles::default();
        let track = said.add("English");
        said.line(track, SECOND, Some(SECOND), "One".into());
        // Read again after going back, it's still said once.
        said.line(track, SECOND, Some(SECOND), "One".into());
        said.line(track, SECOND, Some(2 * SECOND), "Two".into());
        assert_eq!(said.at(track, SECOND - 1), None);
        assert_eq!(said.at(track, SECOND).as_deref(), Some("One\nTwo"));
        assert_eq!(said.at(track, 3 * SECOND), None);
        assert_eq!(said.at(track + 1, SECOND), None);
        // One that comes while another's still up doesn't take it away.
        said.line(track, 4 * SECOND, Some(4 * SECOND), "Long".into());
        said.line(track, 5 * SECOND, Some(SECOND), "Short".into());
        assert_eq!(said.at(track, 5 * SECOND).as_deref(), Some("Long\nShort"));
        assert_eq!(said.at(track, 6 * SECOND).as_deref(), Some("Long"));
        // One that doesn't say how long it is goes as the next comes.
        said.line(track, 20 * SECOND, None, "First".into());
        said.line(track, 21 * SECOND, None, "Next".into());
        assert_eq!(said.at(track, 20 * SECOND).as_deref(), Some("First"));
        assert_eq!(said.at(track, 22 * SECOND).as_deref(), Some("Next"));
    }
    #[test]
    fn a_great_many_lines_at_once_take_no_time() {
        let since = std::time::Instant::now();
        let said = Subtitles::default();
        let track = said.add("");
        for n in 0..MOST {
            said.line(track, SECOND, Some(SECOND), format!("Sign number {n}"));
        }
        assert!(said.at(track, SECOND).unwrap().len() < 2 * FULL);
        let open = "<a".repeat(200_000);
        assert_eq!(untagged(&open), open);
        assert!(since.elapsed().as_secs() < 5);
    }
    #[test]
    fn old_files_from_windows_are_read() {
        assert_eq!(decoded(b"Caf\xe9 \x93no\x94"), "Café “no”");
        assert_eq!(decoded(b"\xff\xfeH\0i\0"), "Hi");
        assert_eq!(decoded("Café".as_bytes()), "Café");
    }
    #[test]
    fn only_a_videos_own_files_are_its_own() {
        let folder = std::env::temp_dir().join(format!("subtitles-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for name in [
            "Film.srt",
            "Film.en.srt",
            "Film 2.srt",
            "Film.txt",
            "Other.srt",
        ] {
            fs::write(folder.join(name), "1\n00:00:01,000 --> 00:00:02,000\nHi\n").unwrap();
        }
        let said = Subtitles::default();
        said.beside(&folder.join("Film.mkv"));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(said.names(), ["en", ""]);
        assert_eq!(said.at(0, SECOND).as_deref(), Some("Hi"));
    }
    #[test]
    fn nonsense_is_no_time() {
        for text in [
            "",
            "a",
            "1:b",
            "-1:00",
            "99999999999999999999",
            "1:2:3:4:5:6:7:8:9:9:9:9:9",
        ] {
            assert!(time(text).is_none_or(|time| time >= 0), "{text}");
        }
    }
}

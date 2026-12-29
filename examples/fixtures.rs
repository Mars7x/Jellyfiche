//! Makes the sample files the tests read, in `tests/fixtures`:
//!
//! ```sh
//! cargo run --example fixtures icons|containers|hdr|posters
//! ```
//!
//! `icons` needs nothing else. The rest are videos, which FFmpeg encodes; Jellyfiche itself
//! never uses it.

use std::{fs, path::Path, process::Command};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("icons") => icons(),
        Some("containers") => containers(),
        Some("hdr") => hdr(),
        Some("posters") => posters(),
        _ => {
            eprintln!("Usage: cargo run --example fixtures icons|containers|hdr|posters");
            std::process::exit(2);
        }
    }
}

fn read(name: &str) -> Vec<u8> {
    fs::read(Path::new(FIXTURES).join(name)).unwrap()
}

fn write(name: &str, data: &[u8]) {
    fs::write(Path::new(FIXTURES).join(name), data).unwrap();
}

/// Runs FFmpeg with `args`, given as they'd be typed, parted by spaces, then `more`, and
/// writes `name`.
fn ffmpeg(args: &str, more: &[&str], name: &str) {
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args.split_whitespace())
        .args(more)
        .arg(Path::new(FIXTURES).join(name))
        .status()
        .expect("FFmpeg makes these: install it first");
    assert!(status.success(), "FFmpeg couldn't make {name}");
}

/// Where `part` begins in `data`.
fn find(data: &[u8], part: &[u8]) -> usize {
    data.windows(part.len())
        .position(|w| w == part)
        .unwrap_or_else(|| panic!("no {}", part.escape_ascii()))
}

fn be32(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
}

// Videos

const RED: &str = "-f lavfi -i color=red:s=80x60:r=25";
const AVC: &str = "-c:v libx264 -pix_fmt yuv420p -tune stillimage";
const AV1: &str = "-c:v libaom-av1 -cpu-used 8 -row-mt 0 -still-picture 0 -frames:v 1";

/// How MP4, MOV, WebM and Matroska files can be laid out.
fn containers() {
    // QuickTime MOV as cameras and editors write it: the moov index after the media data,
    // and AAC in a version 1 QuickTime sound description.
    let name = "red-avc-qt-audio-moov-last.mov";
    ffmpeg(
        &format!(
            "{RED} -f lavfi -i sine=frequency=440:sample_rate=48000 -t 0.4 {AVC} -c:a aac -f mov"
        ),
        &[],
        name,
    );
    let data = read(name);
    assert!(
        find(&data, b"moov") > find(&data, b"mdat"),
        "moov must follow mdat"
    );
    let entry = find(&data, b"mp4a") + 4;
    assert_eq!(data[entry + 8..entry + 10], [0, 1], "sound description v1");

    // Fragmented MP4 with one fragment per frame: over a thousand moof/mdat pairs, more
    // than the poster's container inspection budget can walk.
    ffmpeg(
        &format!(
            "-f lavfi -i color=red:s=80x60:r=100 -t 11 {AVC} -g 1 \
             -movflags frag_every_frame+empty_moov+default_base_moof"
        ),
        &[],
        "red-avc-1100-fragments.mp4",
    );

    // WebM whose CodecID is NUL-padded, as GStreamer (GNOME's screen recorder) writes it.
    let name = "red-vp8-padded-codec-id.webm";
    ffmpeg(
        &format!("{RED} -t 0.4 -c:v libvpx -b:v 200k -metadata:s:v:0 title=XY"),
        &[],
        name,
    );
    write(name, &padded_codec_id(read(name)));

    // AV1 in each layout the poster converts: 8-bit 4:2:0 in MP4, full range as OBS and
    // screen recorders write it, 10-bit in WebM, and 4:4:4 in Matroska.
    let full = "-vf scale=out_range=full -pix_fmt yuv420p -color_range pc";
    for (name, format) in [
        ("red-av1.mp4", "-pix_fmt yuv420p"),
        ("red-av1-full-range.mp4", full),
        ("red-av1-10bit.webm", "-pix_fmt yuv420p10le"),
        ("red-av1-444.mkv", "-pix_fmt yuv444p"),
    ] {
        ffmpeg(&format!("{RED} {AV1} {format}"), &[], name);
    }
    // Dark grey (RGB 40) in full range: read as video range it would decode near 28, so
    // this separates the two where solid red can't.
    ffmpeg(
        &format!("-f lavfi -i color=0x282828:s=80x60:r=25 {AV1} {full}"),
        &[],
        "gray40-av1-full-range.mp4",
    );

    write(
        "red-hevc-qt-terminator.mov",
        &quicktime_terminator(read("red-hevc.mov")),
    );
}

/// A WebM whose CodecID ends with a NUL: "V_VP8\0". One byte moves from the track's Name
/// ("XY" to "X") to the CodecID in the same TrackEntry, so no offset outside it changes.
fn padded_codec_id(mut data: Vec<u8>) -> Vec<u8> {
    let length = data.len();
    for (from, to) in [
        (&b"\x86\x85V_VP8"[..], &b"\x86\x86V_VP8\x00"[..]),
        (b"\x53\x6e\x82XY", b"\x53\x6e\x81X"),
    ] {
        let at = find(&data, from);
        data.splice(at..at + from.len(), to.iter().copied());
    }
    assert_eq!(data.len(), length);
    data
}

/// HEVC whose sample description ends with QuickTime's 32-bit zero terminator, as iPhone
/// video does. It goes after the hvc1 entry's last box, and every enclosing box grows by
/// four bytes. The index follows the media data, so no chunk offset moves.
fn quicktime_terminator(mut data: Vec<u8>) -> Vec<u8> {
    let moov = find(&data, b"moov") - 4;
    assert!(moov > find(&data, b"mdat"), "moov must follow mdat");
    let mut boxes = vec![moov];
    // What a box has before the boxes in it, itself counted.
    let mut header = 8;
    for kind in [b"trak", b"mdia", b"minf", b"stbl", b"stsd", b"hvc1"] {
        if kind == b"hvc1" {
            header = 16;
        }
        let parent = *boxes.last().unwrap();
        let end = parent + be32(&data, parent) as usize;
        let mut at = parent + header;
        while at < end && data[at + 4..at + 8] != *kind {
            at += be32(&data, at) as usize;
        }
        assert!(at < end, "no {}", kind.escape_ascii());
        boxes.push(at);
    }
    let entry = *boxes.last().unwrap();
    let end = entry + be32(&data, entry) as usize;
    assert_ne!(data[end - 4..end], [0; 4]);
    for at in boxes {
        let size = be32(&data, at) + 4;
        data[at..at + 4].copy_from_slice(&size.to_be_bytes());
    }
    data.splice(end..end, [0; 4]);
    data
}

/// HDR video from dark to bright, and one that's shown turned.
fn hdr() {
    for (kind, transfer) in [("hlg", "arib-std-b67"), ("pq", "smpte2084")] {
        ffmpeg(
            &format!(
                "-f lavfi -i \
                 nullsrc=s=160x96:r=30,format=yuv420p10le,geq=lum=64+876*X/(W-1):cb=512:cr=512 \
                 -frames:v 1 -c:v libx265 \
                 -x265-params pools=none:frame-threads=1:lossless=1:log-level=error -tag:v hvc1 \
                 -color_primaries bt2020 -color_trc {transfer} -colorspace bt2020nc"
            ),
            &[],
            &format!("gray-hevc-main10-{kind}.mov"),
        );
    }
    write(
        "gray-hevc-main10-hlg-rotated.mov",
        &turned(read("gray-hevc-main10-hlg.mov")),
    );
}

/// A known clockwise quarter turn, without FFmpeg's own options for it, which differ
/// between its versions.
fn turned(mut data: Vec<u8>) -> Vec<u8> {
    const ONE: i32 = 1 << 16;
    let bytes = |matrix: [i32; 9]| matrix.map(i32::to_be_bytes).concat();
    let track = find(&data, b"tkhd") + 4;
    assert_eq!(data[track], 0);
    let matrix = track + 40..track + 76;
    assert_eq!(
        data[matrix.clone()],
        bytes([ONE, 0, 0, 0, ONE, 0, 0, 0, 1 << 30])
    );
    data[matrix].copy_from_slice(&bytes([0, ONE, 0, -ONE, 0, 0, 96 * ONE, 0, 1 << 30]));
    data
}

/// Videos that open on black, so that a poster of the first frame fails.
fn posters() {
    let grid = |colour: &str, seconds: u32| {
        format!(
            "color={colour}:s=80x60:r=25:d={seconds},\
             drawgrid=w=8:h=8:t=2:c=white,format=yuv420p"
        )
    };
    // 1 s of black, then a detailed blue grid; a keyframe every 6 frames (0.24 s).
    let black_first = format!(
        "color=black:s=80x60:r=25:d=1,format=yuv420p[a];{}[b];[a][b]concat=n=2:v=1[v]",
        grid("blue", 2)
    );
    let h264 = "-c:v libx264 -pix_fmt yuv420p -g 6 -keyint_min 6 -sc_threshold 0";
    let encode = |graph: &str, codec: &str, name: &str| {
        let codec: Vec<_> = codec.split_whitespace().collect();
        let more = [&["-filter_complex", graph, "-map", "[v]"], &codec[..]].concat();
        ffmpeg("", &more, name);
    };
    let fragments = "-movflags frag_keyframe+empty_moov+default_base_moof";
    for (codec, name) in [
        (
            format!("{h264} -movflags +faststart"),
            "poster-black-start.mp4",
        ),
        (
            format!("{h264} {fragments}"),
            "poster-black-start-fragmented.mp4",
        ),
        // Without the trailing mfra index, fragments are found by walking headers.
        (
            format!("{h264} {fragments}+skip_trailer"),
            "poster-black-start-fragmented-no-index.mp4",
        ),
        (h264.to_owned(), "poster-black-start.mkv"),
        (
            "-c:v libvpx-vp9 -g 6 -keyint_min 6 -deadline realtime".to_owned(),
            "poster-black-start.webm",
        ),
    ] {
        encode(&black_first, &codec, name);
    }

    // Cover art: a flat green image the author chose wins over every frame.
    let folder = tempfile::tempdir().unwrap();
    let cover = folder.path().join("cover.png");
    let cover = cover.to_str().unwrap();
    ffmpeg(
        "-f lavfi -i color=green:s=80x60:r=25 -frames:v 1",
        &[],
        cover,
    );
    let video = format!("{FIXTURES}/poster-black-start.mp4");
    let more = ["-i", &video, "-i", cover];
    let streams = "-map 0 -map 1 -c copy -disposition:v:1 attached_pic";
    let streams: Vec<_> = streams.split_whitespace().collect();
    ffmpeg("", &[&more[..], &streams].concat(), "poster-cover-art.mp4");

    // QuickTime poster time at 2.5 s: a red grid until 2 s, then a blue grid. A third of
    // the way in is red; the poster time must win and pick blue.
    let name = "poster-time.mov";
    let red_first = format!(
        "{}[a];{}[b];[a][b]concat=n=2:v=1[v]",
        grid("red", 2),
        grid("blue", 1)
    );
    encode(&red_first, &format!("{h264} -f mov"), name);
    let mut data = read(name);
    let movie = find(&data, b"mvhd") + 4;
    assert_eq!(data[movie], 0, "version 0 mvhd");
    let time = be32(&data, movie + 12) * 5 / 2;
    data[movie + 80..movie + 84].copy_from_slice(&time.to_be_bytes());
    write(name, &data);
}

// Windows programs that are only an icon

/// Windows programs with an icon and nothing else: no code to run, and nobody's artwork.
fn icons() {
    write(
        "icon-png-pe64.exe",
        &program(true, &[(16, bitmap(16)), (64, green(64))]),
    );
    write("icon-dib-pe32.exe", &program(false, &[(32, bitmap(32))]));
}

/// A green PNG, `size` across.
fn green(size: u32) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, size, size);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let pixels = [0, 255, 0, 255].repeat((size * size) as usize);
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    data
}

/// A red bitmap as icons hold them: 32-bit BGRA, then a mask with its rows padded to four
/// bytes, which the height counts too.
fn bitmap(size: u32) -> Vec<u8> {
    let mut data = [
        40,
        size,
        size * 2,
        1 | 32 << 16,
        0,
        size * size * 4,
        0,
        0,
        0,
        0,
    ]
    .map(u32::to_le_bytes)
    .concat();
    data.extend([0, 0, 255, 255].repeat((size * size) as usize));
    data.resize(data.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    data
}

/// Puts `values` at `at`, little-endian.
fn put(data: &mut [u8], at: usize, values: &[u32]) {
    for (nth, value) in values.iter().enumerate() {
        data[at + nth * 4..][..4].copy_from_slice(&value.to_le_bytes());
    }
}

/// A program whose one section is its resources, with an icon of these sizes.
fn program(wide: bool, icons: &[(u32, Vec<u8>)]) -> Vec<u8> {
    // Where the section is loaded.
    const LOADED: u32 = 0x1000;
    // Marks an entry that leads to another table.
    const TABLE: u32 = 1 << 31;
    const ENGLISH: u32 = 1033;
    /// Adds a table of `entries`, and says where it is.
    fn table(section: &mut Vec<u8>, entries: &[(u32, u32)]) -> u32 {
        let at = section.len();
        section.resize(at + 16 + 8 * entries.len(), 0);
        section[at + 14] = entries.len() as u8;
        for (nth, (key, target)) in entries.iter().enumerate() {
            put(section, at + 16 + 8 * nth, &[*key, *target]);
        }
        at as u32
    }
    /// Adds room for where an entry's data is and how long, and a table for its language.
    fn entry(section: &mut Vec<u8>) -> (usize, u32) {
        let at = section.len();
        section.resize(at + 16, 0);
        (at, table(section, &[(ENGLISH, at as u32)]))
    }

    // The root comes first, and is filled in once what it leads to is in place.
    let mut section = Vec::new();
    table(&mut section, &[(0, 0), (0, 0)]);
    let entries: Vec<_> = icons.iter().map(|_| entry(&mut section)).collect();
    let ids: Vec<_> = (1..).zip(entries.iter().map(|e| TABLE | e.1)).collect();
    let icon = table(&mut section, &ids);
    let (group_at, language) = entry(&mut section);
    let group = table(&mut section, &[(1, TABLE | language)]);
    put(&mut section, 16, &[3, TABLE | icon, 14, TABLE | group]);

    let mut list = [0, 0, 1, 0, icons.len() as u8, 0].to_vec();
    for (nth, ((size, data), (at, _))) in icons.iter().zip(&entries).enumerate() {
        let start = LOADED + section.len() as u32;
        put(&mut section, *at, &[start, data.len() as u32]);
        section.extend(data);
        list.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        list.extend((data.len() as u32).to_le_bytes());
        list.extend((nth as u16 + 1).to_le_bytes());
    }
    let start = LOADED + section.len() as u32;
    put(&mut section, group_at, &[start, list.len() as u32]);
    section.extend(list);

    let (machine, magic, options, folders) = if wide {
        (0x8664, 0x20b, 240, 112)
    } else {
        (0x14c, 0x10b, 224, 96)
    };
    let length = section.len() as u32;
    let mut headers = vec![0; 512];
    headers[..2].copy_from_slice(b"MZ");
    put(&mut headers, 60, &[128]);
    headers[128..132].copy_from_slice(b"PE\0\0");
    put(&mut headers, 132, &[machine | 1 << 16]);
    put(&mut headers, 148, &[options | 2 << 16]);
    // The options: how it's laid out in memory and in the file, and where its resources are.
    let at = 152;
    put(&mut headers, at, &[magic]);
    put(&mut headers, at + 32, &[4096, 512]);
    put(&mut headers, at + 56, &[8192, 512]);
    put(&mut headers, at + folders - 4, &[16]);
    put(&mut headers, at + folders + 16, &[LOADED, length]);
    let at = at + options as usize;
    headers[at..at + 5].copy_from_slice(b".rsrc");
    put(&mut headers, at + 8, &[length, LOADED, length, 512]);
    [headers, section].concat()
}

/// What's changed by hand in a video is as it is in the one kept with the tests.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changes_to_videos_make_the_ones_kept() {
        assert!(quicktime_terminator(read("red-hevc.mov")) == read("red-hevc-qt-terminator.mov"));
        assert!(
            turned(read("gray-hevc-main10-hlg.mov")) == read("gray-hevc-main10-hlg-rotated.mov")
        );
        let kept = read("red-vp8-padded-codec-id.webm");
        let mut plain = kept.clone();
        for (to, from) in [
            (&b"\x86\x86V_VP8\x00"[..], &b"\x86\x85V_VP8"[..]),
            (b"\x53\x6e\x81X", b"\x53\x6e\x82XY"),
        ] {
            let at = find(&plain, to);
            plain.splice(at..at + to.len(), from.iter().copied());
        }
        assert!(padded_codec_id(plain) == kept);
    }

    #[test]
    fn the_icon_is_the_one_kept() {
        assert!(program(false, &[(32, bitmap(32))]) == read("icon-dib-pe32.exe"));
    }
}

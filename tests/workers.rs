use jellyfiche_core::media::{Decoder, Rendition};
use std::{
    fs::File,
    path::Path,
    process::{Command, Stdio},
};
#[test]
fn fixtures_decode_in_real_containment() {
    for (name, mode) in [
        ("red.jpeg", "--image-worker-v1"),
        ("red.png", "--image-worker-v1"),
        ("red.gif", "--image-worker-v1"),
        ("red.webp", "--image-worker-v1"),
        ("red-avc.mp4", "--poster-worker-v1"),
        ("red-fragmented.mp4", "--poster-worker-v1"),
        ("red-avc-1100-fragments.mp4", "--poster-worker-v1"),
        ("red-avc-qt-audio-moov-last.mov", "--poster-worker-v1"),
        ("red-hevc.mov", "--poster-worker-v1"),
        ("red-hevc-qt-terminator.mov", "--poster-worker-v1"),
        ("red-hevc-main-1080p240.mov", "--poster-worker-v1"),
        ("red-mjpeg.mov", "--poster-worker-v1"),
        ("red-avc.mov", "--poster-worker-v1"),
        ("red-avc.mkv", "--poster-worker-v1"),
        ("red-avc.ts", "--poster-worker-v1"),
        ("red-vp9.webm", "--poster-worker-v1"),
        ("red-vp9-10bit.webm", "--poster-worker-v1"),
        ("red-hevc.mkv", "--poster-worker-v1"),
        ("white.heic", "--image-worker-v1"),
        ("red-vp8.webm", "--poster-worker-v1"),
        ("red-vp8-padded-codec-id.webm", "--poster-worker-v1"),
        ("red-av1.mp4", "--poster-worker-v1"),
        ("red-av1-full-range.mp4", "--poster-worker-v1"),
        ("red-av1-10bit.webm", "--poster-worker-v1"),
        ("red-av1-444.mkv", "--poster-worker-v1"),
    ] {
        let f = File::open(Path::new("tests/fixtures").join(name)).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg(mode)
            .stdin(f)
            .output()
            .unwrap();
        assert!(r.status.success(), "{name} {:?}", r.status);
        let pixels = r.stdout;
        assert_eq!(&pixels[..4], b"STL1");
        if name == "white.heic" {
            assert_eq!(&pixels[4..12], &[16, 0, 0, 0, 16, 0, 0, 0]);
            assert_eq!(pixels.len(), 12 + 16 * 16 * 4);
            assert!(pixels[12..].iter().all(|v| *v > 245));
            continue;
        }
        let (w, h): (u32, u32) = if name == "red-hevc-main-1080p240.mov" {
            (512, 288)
        } else {
            (80, 60)
        };
        assert_eq!(&pixels[4..8], &w.to_le_bytes());
        assert_eq!(&pixels[8..12], &h.to_le_bytes());
        assert_eq!(pixels.len(), 12 + (w * h * 4) as usize);
        assert!(
            pixels[12..]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[0] < 8 && p[1] < 8 && p[2] > 245 && p[3] == 255),
            "{name}"
        );
    }
}
#[test]
fn a_heic_decodes_at_every_size_asked_for() {
    // A tile, a large tile and quick look: a HEIC without a preview is
    // decoded whole for each, within each one's budget.
    for size in [None, Some("--sharp"), Some("--large")] {
        let f = File::open("tests/fixtures/white.heic").unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .args(size)
            .stdin(f)
            .output()
            .unwrap();
        assert!(r.status.success(), "{size:?} {:?}", r.status);
        assert_eq!(&r.stdout[..4], b"STL1");
        assert_eq!(&r.stdout[4..12], &[16, 0, 0, 0, 16, 0, 0, 0]);
    }
}
#[test]
fn malformed_input_returns_no_pixels() {
    for mode in ["--image-worker-v1", "--poster-worker-v1"] {
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg(mode)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(r.stdout.is_empty())
    }
}

#[test]
fn private_thumbnail_checks_identity_before_display() {
    let dir = tempfile::tempdir().unwrap();
    let cached = dir.path().join("shared.png");
    let mut enc = png::Encoder::new(File::create(&cached).unwrap(), 1, 1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    for (k, v) in [
        ("Thumb::URI", "file:///sample.heic"),
        ("Thumb::MTime", "2468"),
        ("Thumb::Size", "300"),
        ("Jellyfiche::Version", "version"),
    ] {
        enc.add_text_chunk(k.into(), v.into()).unwrap();
    }
    enc.write_header()
        .unwrap()
        .write_image_data(&[255, 0, 0, 255])
        .unwrap();
    for (mtime, valid) in [("2468", true), ("2469", false)] {
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .args([
                "--cache-worker-v1",
                "file:///sample.heic",
                mtime,
                "300",
                "version",
            ])
            .stdin(File::open(&cached).unwrap())
            .output()
            .unwrap();
        assert_eq!(r.status.success(), valid);
        if valid {
            assert_eq!(&r.stdout[12..], &[0, 0, 255, 255])
        } else {
            assert!(r.stdout.is_empty())
        }
    }
}

#[test]
fn hdr_hevc_posters_are_neutral_and_respect_rotation() {
    let decode = |name: &str| {
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--poster-worker-v1")
            .stdin(File::open(Path::new("tests/fixtures").join(name)).unwrap())
            .output()
            .unwrap();
        assert!(r.status.success(), "{name}: {:?}", r.status);
        assert_eq!(&r.stdout[..4], b"STL1");
        r.stdout
    };
    let hlg = decode("gray-hevc-main10-hlg.mov");
    let rotated = decode("gray-hevc-main10-hlg-rotated.mov");
    assert_eq!(&rotated[4..12], &[96, 0, 0, 0, 160, 0, 0, 0]);
    assert_eq!(rotated.len(), hlg.len());
    for y in 0..96 {
        for x in 0..160 {
            let source = 12 + (y * 160 + x) * 4;
            let destination = 12 + (x * 96 + (95 - y)) * 4;
            assert_eq!(
                &hlg[source..source + 4],
                &rotated[destination..destination + 4]
            );
        }
    }
    for data in [hlg, decode("gray-hevc-main10-pq.mov")] {
        assert_eq!(&data[4..12], &[160, 0, 0, 0, 96, 0, 0, 0]);
        let row = &data[12..12 + 160 * 4];
        let mut previous = 0;
        for p in row.as_chunks::<4>().0 {
            assert!(p[0] >= previous && p[3] == 255);
            assert!(p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1);
            previous = p[0];
        }
        assert_eq!(&row[..4], &[0, 0, 0, 255]);
        assert_eq!(&row[row.len() - 4..], &[255, 255, 255, 255]);
    }
}

#[test]
fn svg_vectors_decode_but_external_resources_fail_closed() {
    use std::io::Write;
    let decode = |svg: &str| {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(svg.as_bytes()).unwrap();
        use std::io::Seek;
        f.rewind().unwrap();
        Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .stdin(f)
            .output()
            .unwrap()
    };
    let r = decode(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16" fill="#ff0000" fill-opacity="0.5"/></svg>"##,
    );
    assert!(r.status.success());
    assert_eq!(&r.stdout[4..12], &[0, 2, 0, 0, 0, 1, 0, 0]);
    assert!(
        r.stdout[12..]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == 0 && p[1] == 0 && p[2] == 255 && p[3].abs_diff(128) <= 1)
    );
    let padded = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><!--{}--><rect width="32" height="32"/></svg>"#,
        " ".repeat(3 << 20)
    );
    assert!(decode(&padded).status.success());
    assert!(!decode(&" ".repeat((8 << 20) + 1)).status.success());
    for source in [
        "file:///etc/passwd",
        "https://example.invalid/picture.png",
        "data:image/png;base64,aA==",
    ] {
        let r = decode(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><image href="{source}" width="32" height="32"/></svg>"#
        ));
        assert!(!r.status.success(), "{source}");
        assert!(r.stdout.is_empty());
    }
    for source in [
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1000000" height="1000000"/>"#,
        "<svg><broken",
    ] {
        let r = decode(source);
        assert!(!r.status.success());
        assert!(r.stdout.is_empty());
    }
}

#[test]
fn high_density_image_retains_single_pixel_detail_in_containment() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("detail.png");
    let source = image::RgbaImage::from_fn(512, 512, |x, y| {
        let v = if (x + y) % 2 == 0 { 0 } else { 255 };
        image::Rgba([v, v, v, 255])
    });
    source.save(&path).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
        .arg("--image-worker-v1")
        .stdin(File::open(path).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(&output.stdout[..4], b"STL1");
    assert_eq!(
        u32::from_le_bytes(output.stdout[4..8].try_into().unwrap()),
        512
    );
    assert_eq!(
        u32::from_le_bytes(output.stdout[8..12].try_into().unwrap()),
        512
    );
    assert_eq!(&output.stdout[12..], source.as_raw());
}

#[test]
fn exe_resources_decode_png_and_dib_without_execution() {
    for (name, edge, expected) in [
        ("icon-png-pe64.exe", 64u32, [0, 255, 0, 255]),
        ("icon-dib-pe32.exe", 32u32, [0, 0, 255, 255]),
    ] {
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .stdin(File::open(Path::new("tests/fixtures").join(name)).unwrap())
            .output()
            .unwrap();
        assert!(r.status.success(), "{name}: {:?}", r.stderr);
        assert_eq!(&r.stdout[4..8], &edge.to_le_bytes());
        assert_eq!(&r.stdout[8..12], &edge.to_le_bytes());
        assert!(
            r.stdout[12..]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == expected)
        );
    }
}
#[test]
fn malformed_exe_resource_offsets_fail_closed() {
    use std::io::{Seek, Write};
    let original = std::fs::read("tests/fixtures/icon-png-pe64.exe").unwrap();
    for offset in [60usize, 152 + 112 + 16, 512 + 20] {
        let mut bytes = original.clone();
        bytes[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(&bytes).unwrap();
        f.rewind().unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .stdin(f)
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(r.stdout.is_empty());
    }
}

/// Average blue, green and red of a worker poster (BGRA output).
fn poster_average(name: &str) -> [f32; 3] {
    let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
        .arg("--poster-worker-v1")
        .stdin(File::open(Path::new("tests/fixtures").join(name)).unwrap())
        .output()
        .unwrap();
    assert!(r.status.success(), "{name}: {:?}", r.status);
    assert_eq!(&r.stdout[..4], b"STL1");
    let pixels = r.stdout[12..].as_chunks::<4>().0;
    let mut sum = [0f32; 3];
    for p in pixels {
        for c in 0..3 {
            sum[c] += f32::from(p[c]);
        }
    }
    sum.map(|s| s / pixels.len() as f32)
}

#[test]
fn posters_skip_a_black_opening_in_every_container() {
    // Black for 1 s, then a blue grid with white lines.
    for name in [
        "poster-black-start.mp4",
        "poster-black-start-fragmented.mp4",
        "poster-black-start-fragmented-no-index.mp4",
        "poster-black-start.mkv",
        "poster-black-start.webm",
    ] {
        let [b, g, r] = poster_average(name);
        assert!(
            b > 120. && g > 30. && r > 30.,
            "{name}: not the grid {b} {g} {r}"
        );
    }
}

#[test]
fn a_film_cut_short_still_has_a_poster() {
    // Its list of what's where names an index past where it ends.
    let whole = std::fs::read("tests/fixtures/poster-black-start.mkv").unwrap();
    let cut = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(cut.path(), &whole[..whole.len() * 3 / 4]).unwrap();
    let [b, g, r] = poster_average(cut.path().to_str().unwrap());
    assert!(b > 120. && g > 30. && r > 30., "{b} {g} {r}");
}

#[test]
fn hdr_vp9_has_a_poster() {
    let [b, g, r] = poster_average("red-vp9-pq.webm");
    assert!(r > 150. && g < 60. && b < 60., "{b} {g} {r}");
}

#[test]
fn a_recording_is_told_from_typescript() {
    let folder = tempfile::tempdir().unwrap();
    let decoder = Decoder::new(env!("CARGO_BIN_EXE_jellyfiche").into());
    // The larger sizes aren't kept in the thumbnail cache.
    let decode =
        |name: &str| decoder.decode(&folder.path().join(name), Rendition::LargePreview, || false);
    std::fs::copy("tests/fixtures/red-avc.ts", folder.path().join("film.ts")).unwrap();
    std::fs::write(folder.path().join("code.ts"), "export const a = 1;\n").unwrap();
    assert!(decode("film.ts").is_ok());
    let error = decode("code.ts").err().unwrap();
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn cover_art_and_poster_time_take_precedence() {
    let [b, g, r] = poster_average("poster-cover-art.mp4");
    assert!(g > 100. && b < 40. && r < 40., "cover art: {b} {g} {r}");
    // Red grid until 2 s, blue after; the QuickTime poster time is 2.5 s.
    let [b, _, r] = poster_average("poster-time.mov");
    assert!(b > r + 60., "poster time: blue {b} red {r}");
}

#[test]
fn full_range_av1_keeps_its_levels() {
    // RGB 40 encoded full range: video-range conversion would give about 28.
    let [b, g, r] = poster_average("gray40-av1-full-range.mp4");
    for (channel, value) in [("blue", b), ("green", g), ("red", r)] {
        assert!((value - 40.).abs() < 4., "{channel} {value}");
    }
}

#[test]
fn full_range_avc_keeps_its_levels() {
    // Phones record H.264 full range; it was refused outright, so their
    // videos had no poster.
    let [b, g, r] = poster_average("gray40-avc-full-range.mp4");
    for (channel, value) in [("blue", b), ("green", g), ("red", r)] {
        assert!((value - 40.).abs() < 4., "{channel} {value}");
    }
}

#[test]
fn large_mode_keeps_more_pixels_for_quick_look() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.png");
    image::RgbaImage::from_pixel(1500, 1000, image::Rgba([0, 0, 255, 255]))
        .save(&path)
        .unwrap();
    let size = |extra: &[&str]| {
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .args(extra)
            .stdin(File::open(&path).unwrap())
            .output()
            .unwrap();
        assert!(r.status.success(), "{:?}", r.status);
        let read = |at: usize| u32::from_le_bytes(r.stdout[at..at + 4].try_into().unwrap());
        (read(4), read(8))
    };
    assert_eq!(size(&[]), (512, 341));
    assert_eq!(size(&["--large"]), (1500, 1000));
}
#[test]
fn music_cover_art_decodes_in_real_containment() {
    let png = std::fs::read("tests/fixtures/red.png").unwrap();
    // FLAC: a PICTURE block, front cover.
    let mut block = 3u32.to_be_bytes().to_vec();
    block.extend(9u32.to_be_bytes());
    block.extend(b"image/png");
    block.extend(0u32.to_be_bytes());
    block.extend([0; 16]);
    block.extend((png.len() as u32).to_be_bytes());
    block.extend(&png);
    let mut flac = b"fLaC".to_vec();
    flac.push(0x86);
    flac.extend(&(block.len() as u32).to_be_bytes()[1..]);
    flac.extend(&block);
    // MP3: an ID3v2.3 APIC frame before the audio.
    let mut frame = vec![0];
    frame.extend(b"image/png\0\x03\0");
    frame.extend(&png);
    let mut tag = b"APIC".to_vec();
    tag.extend((frame.len() as u32).to_be_bytes());
    tag.extend([0, 0]);
    tag.extend(&frame);
    let n = tag.len();
    let mut mp3 = b"ID3\x03\x00\x00".to_vec();
    mp3.extend([
        (n >> 21) as u8 & 0x7f,
        (n >> 14) as u8 & 0x7f,
        (n >> 7) as u8 & 0x7f,
        n as u8 & 0x7f,
    ]);
    mp3.extend(tag);
    mp3.extend([0xff, 0xfb, 0x90, 0x00]);
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [("cover.flac", flac), ("cover.mp3", mp3)] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
            .arg("--image-worker-v1")
            .stdin(File::open(&path).unwrap())
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "{name}: {:?}",
            String::from_utf8_lossy(&r.stderr)
        );
        assert_eq!(&r.stdout[..4], b"STL1");
        // BGRA red.
        assert_eq!(&r.stdout[12..16], &[0, 0, 255, 255], "{name}");
    }
}

#[test]
fn the_frontend_dispatches_its_own_sandboxed_thumbnail_worker() {
    let cache = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
        .env("XDG_CACHE_HOME", cache.path())
        .args(["--measure-tile", "tests/fixtures/red.png"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .count(),
        4
    );
}

#[test]
fn jpeg_xl_decodes_in_real_containment() {
    // 64 × 48, lossless (Skaera's decoder fixture): red rising to the
    // right, green rising downwards, blue 64, the right half at half alpha.
    let r = Command::new(env!("CARGO_BIN_EXE_jellyfiche"))
        .arg("--image-worker-v1")
        .stdin(File::open("tests/fixtures/still.jxl").unwrap())
        .output()
        .unwrap();
    assert!(r.status.success(), "{:?}", r.status);
    assert_eq!(&r.stdout[..4], b"STL1");
    assert_eq!(&r.stdout[4..12], &[64, 0, 0, 0, 48, 0, 0, 0]);
    let pixels = &r.stdout[12..];
    assert_eq!(pixels.len(), 64 * 48 * 4);
    // BGRA: the top left is dark and opaque, the bottom right red and
    // green and half transparent.
    let at = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
    let [b, g, r, a] = at(0, 0).try_into().unwrap();
    assert!(
        r < 16 && g < 16 && b.abs_diff(64) < 8 && a == 255,
        "{:?}",
        at(0, 0)
    );
    let [b, g, r, a] = at(63, 47).try_into().unwrap();
    assert!(
        r > 230 && g > 230 && b.abs_diff(64) < 8 && a.abs_diff(128) < 4,
        "{:?}",
        at(63, 47)
    );
}
/// Zips of `parts`, as office files are.
fn zipped(path: &Path, parts: &[(&str, &str)]) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, text) in parts {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}
#[test]
fn documents_and_archives_are_read_in_real_containment() {
    use jellyfiche_core::reading::{Reading, read, read_here};
    let worker = Path::new(env!("CARGO_BIN_EXE_jellyfiche"));
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    zipped(
        &at("Tides.docx"),
        &[(
            "word/document.xml",
            r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>Salt and sea</w:t></w:r></w:p></w:body></w:document>"#,
        )],
    );
    let Reading::Words(words, false) = read(worker, &at("Tides.docx")).unwrap() else {
        panic!("not words");
    };
    assert_eq!(words.trim(), "Salt and sea");
    std::fs::write(
        at("Fin.stl"),
        "solid fin\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 10 0 0\nvertex 0 10 0\nendloop\nendfacet\nendsolid fin\n",
    )
    .unwrap();
    assert!(matches!(
        read(worker, &at("Fin.stl")).unwrap(),
        Reading::Model(_)
    ));
    // Every kind of archive says the same there as it does here.
    let mut read_some = 0;
    for archive in std::fs::read_dir("tests/fixtures/archives").unwrap() {
        let path = archive.unwrap().path();
        let (there, here) = (read(worker, &path), read_here(&path));
        assert_eq!(there.is_ok(), here.is_ok(), "{path:?} {there:?} {here:?}");
        if let (Ok(there), Ok(here)) = (there, here) {
            assert_eq!(there, here, "{path:?}");
            read_some += 1;
        }
    }
    assert!(read_some > 3);
    // Not one that's broken, nor what isn't a file at all.
    std::fs::write(at("Broken.docx"), "PK\x03\x04 and no more").unwrap();
    assert!(read(worker, &at("Broken.docx")).is_err());
    std::fs::create_dir(at("Folder.zip")).unwrap();
    assert!(read(worker, &at("Folder.zip")).is_err());
}

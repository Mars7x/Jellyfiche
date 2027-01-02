//! One extension policy for captions, pills, archive icons and type sorting.
use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

/// Folder names and symbols shared by the desktop and phone places lists.
/// Keep the order stable because desktop settings store a bit per entry.
pub const STANDARD_FOLDERS: [(&str, &str); 9] = [
    ("Desktop", "monitor"),
    ("Documents", "file-text"),
    ("Downloads", "download"),
    ("Pictures", "image"),
    ("Music", "music"),
    ("Videos", "video"),
    ("Public", "users"),
    ("Templates", "layout-template"),
    ("Projects", "code"),
];

const COMPOUND: &[&str] = &[
    "tar.gz", "tar.bz2", "tar.xz", "tar.zst", "tar.lz", "tar.lzma", "tar.lzo", "tar.z", "tar.br",
    "tar.lz4",
];
pub fn extension(name: &OsStr) -> Option<&OsStr> {
    let bytes = name.as_bytes();
    if let Some(i) = library_suffix(bytes) {
        return Some(OsStr::from_bytes(&bytes[i + 1..]));
    }
    for suffix in COMPOUND {
        if bytes.len() > suffix.len() + 1
            && bytes[bytes.len() - suffix.len() - 1] == b'.'
            && bytes[bytes.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
        {
            return Some(OsStr::from_bytes(&bytes[bytes.len() - suffix.len()..]));
        }
    }
    Path::new(name)
        .extension()
        .filter(|s| plausible(s.as_bytes()))
}
/// Whether a final suffix reads as a file type rather than a number or a
/// random token, as in `report.tmp.288024` or `cache.863d94833cdb`.
fn plausible(ext: &[u8]) -> bool {
    !ext.is_empty()
        && ext.len() <= 12
        && ext
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
        && ext.iter().any(u8::is_ascii_alphabetic)
        && !(ext.len() >= 6 && ext.iter().all(u8::is_ascii_hexdigit))
}
/// Whether `name` is a raw disk image that opening attaches and mounts, as
/// GNOME's Disk Image Mounter does.
pub fn disk_image(name: &std::ffi::OsStr) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("img"))
}
/// Whether a file is drawn as an archive, a closed folder with a zip: the
/// compressed archives, not the packages, disk images and comic books that
/// share their formats and keep their own type tiles.
pub fn archive_art(name: &OsStr) -> bool {
    const OWN_TILES: [&str; 18] = [
        "apk", "aab", "appx", "msix", "deb", "rpm", "jar", "war", "ear", "iso", "dmg", "cbz",
        "cbr", "cb7", "cbt", "cba", "a", "ar",
    ];
    extension(name).is_some_and(|ext| {
        is_archive_extension(ext)
            && !OWN_TILES
                .iter()
                .any(|own| ext.as_bytes().eq_ignore_ascii_case(own.as_bytes()))
    })
}
pub fn is_archive_extension(ext: &OsStr) -> bool {
    let ext = ext.as_bytes();
    COMPOUND
        .iter()
        .chain(
            [
                "zip", "zipx", "rar", "7z", "tar", "tgz", "tbz", "tbz2", "txz", "tzst", "tlz",
                "gz", "gzip", "bz", "bz2", "bzip2", "xz", "lz", "lzma", "lzo", "z", "zst", "zstd",
                "br", "jar", "war", "ear", "apk", "deb", "rpm", "cab", "cpio", "ar", "a", "iso",
                "dmg", "xar", "lz4", "arj", "ace", "lha", "lzh", "zpaq", "cbz", "cbr", "cb7",
                "cbt", "cba", "aab", "appx", "msix",
            ]
            .iter(),
        )
        .any(|s| ext.eq_ignore_ascii_case(s.as_bytes()))
}
pub fn stem(name: &OsStr) -> &OsStr {
    let base = crate::archive_names::base_name(name);
    if &*base != name && extension(&base).is_some_and(is_archive_extension) {
        return name;
    }
    if name == ".env" || name.as_bytes().starts_with(b".env.") {
        return name;
    }
    extension(name).map_or(name, |ext| {
        OsStr::from_bytes(&name.as_bytes()[..name.as_bytes().len() - ext.as_bytes().len() - 1])
    })
}

/// Whether a shared library name ends in a numeric ABI version.
pub fn is_versioned_library(name: &OsStr) -> bool {
    library_suffix(name.as_bytes()).is_some()
}

fn library_suffix(bytes: &[u8]) -> Option<usize> {
    let i = bytes.windows(4).rposition(|b| b == b".so.")?;
    let version = &bytes[i + 4..];
    (i > 0
        && !version.is_empty()
        && version
            .split(|b| *b == b'.')
            .all(|s| !s.is_empty() && s.iter().all(u8::is_ascii_digit)))
    .then_some(i)
}

/// Display identity without reading files during layout. Ambiguous formats keep
/// generic identities until a bounded content classifier can supply evidence.
pub fn type_key(name: &OsStr) -> String {
    let base = crate::archive_names::base_name(name);
    if &*base != name
        && let Some(ext) = extension(&base).filter(|ext| is_archive_extension(ext))
    {
        return crate::names::label(ext).to_ascii_uppercase();
    }
    if name == "Dockerfile" {
        return "DOCKERFILE".into();
    }
    if name == ".env" || name.as_bytes().starts_with(b".env.") {
        return "ENV".into();
    }
    if is_versioned_library(name) {
        return "SO".into();
    }
    extension(name)
        .map(|s| crate::names::label(s).to_ascii_uppercase())
        .unwrap_or_else(|| "FILE".into())
}
/// Files that carry a picture of their own: album art in music, or an
/// application's icon.
pub fn embedded_art(key: &str) -> bool {
    matches!(
        key,
        "MP3" | "FLAC" | "M4A" | "M4B" | "OGG" | "OGA" | "OPUS" | "APPIMAGE"
    )
}
/// The established Jellyfiche accent for a file type, given its canonical key.
pub fn type_color(key: &str) -> u32 {
    crate::type_accents::accent(key).unwrap_or_else(|| {
        if is_archive_extension(std::ffi::OsStr::new(key)) {
            0xd6a647
        } else {
            0x8592a3
        }
    })
}

/// Camera raw files built on TIFF, shown by the JPEG preview they carry.
pub fn camera_raw(key: &str) -> bool {
    matches!(
        key,
        "DNG" | "CR2" | "NEF" | "NRW" | "ARW" | "SR2" | "PEF" | "SRW" | "ERF" | "3FR"
    )
}
/// Files that get a generated thumbnail: the types Jellyfiche's decoders read.
/// Other images and videos (TIFF, PSD, BMP, AVI and the like) keep their type
/// tile, and a folder's preview doesn't pick them over files it can show.
pub fn has_thumbnail(key: &str) -> bool {
    matches!(
        key,
        "JPG" | "JPEG" | "PNG" | "WEBP" | "GIF" | "JXL" | "HEIC" | "HEIF" | "SVG" | "EXE" | "PDF"
    ) || camera_raw(key)
        || embedded_art(key)
        || is_video(std::path::Path::new(&format!("x.{key}")))
}
/// Files worth asking for a thumbnail of: those that have one, and a `.ts`,
/// which is a recording now and then.
pub fn may_have_thumbnail(key: &str) -> bool {
    has_thumbnail(key) || key == "TS"
}
/// Files whose picture is an application icon, drawn whole on the type tile
/// rather than filling it.
fn icon_art(key: &str) -> bool {
    matches!(key, "EXE" | "APPIMAGE")
}
/// Files whose thumbnail is drawn whole in the middle of the tile, over a
/// glow made from it, rather than filling the tile.
pub fn centred_art(key: &str) -> bool {
    icon_art(key) || key == "SVG"
}
/// Whether a file called this may be a program. One that looks like a picture,
/// a document or the like is never run, whatever is in it and however it's
/// marked: an archive can mark any file, and some drives mark them all.
pub fn may_run(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    // Nor does a space or a full stop at its end hide what it looks like.
    let name = name.trim_end_matches(|c: char| c.is_whitespace() || c == '.');
    let key = type_key(OsStr::new(name));
    let looks = icon(&key);
    let runs = matches!(looks, "file" | "file-code" | "application" | "package");
    runs && !matches!(
        key.as_str(),
        "HTML"
            | "HTM"
            | "XHTML"
            | "XML"
            | "JSON"
            | "AVIF"
            | "SVGZ"
            | "PS"
            | "DJVU"
            | "XPS"
            | "OXPS"
            | "EML"
            | "MSG"
            | "VCF"
            | "ICS"
            | "PAGES"
            | "NUMBERS"
            | "KEY"
            | "ODG"
            | "DOCM"
            | "XLSM"
            | "PPTM"
            | "XLSB"
            | "DOTX"
            | "WPS"
            | "FB2"
            | "CHM"
            | "AMR"
            | "JFIF"
            | "JP2"
            | "TGA"
            | "XCF"
            | "KRA"
            | "URL"
            | "WEBLOC"
            | "TORRENT"
    )
}
pub fn icon(key: &str) -> &'static str {
    match key {
        "FLATPAK" | "FLATPAKREF" | "FLATPAKREPO" => "flatpak",
        "DEB" | "RPM" | "APK" | "AAB" | "IPA" | "SNAP" | "PKG" | "OVA" => "package",
        "APPIMAGE" | "EXE" | "MSI" | "APP" => "application",
        "SRT" | "VTT" | "ASS" => "subtitles",
        "JPG" | "JPEG" | "PNG" | "WEBP" | "GIF" | "HEIC" | "HEIF" | "SVG" | "JXL" | "TIFF"
        | "TIF" | "BMP" | "ICO" | "RAW" | "PSD" | "AI" | "EPS" => "image",
        _ if camera_raw(key) => "image",
        // MPEG and MPG are often a transport stream as saved from the web;
        // TS stays TypeScript, which most .ts files are.
        "MP4" | "MOV" | "M4V" | "MKV" | "WEBM" | "AVI" | "MPEG" | "MPG" | "M2TS" | "MTS"
        | "M2T" | "MPE" | "M1V" | "M2V" | "VOB" | "FLV" | "F4V" | "3GP" | "3G2" | "OGV"
        | "DIVX" | "WMV" | "ASF" => "video",
        "WAV" | "FLAC" | "MP3" | "M4A" | "OGG" | "OPUS" | "AIFF" | "AAC" | "AU" | "MIDI"
        | "AIF" | "OGA" | "M4B" | "M4R" | "MKA" | "MP2" | "WEBA" | "CAF" | "WMA" | "MID"
        | "M3U" | "M3U8" | "FLP" | "ALS" | "LOGICX" => "music",
        "TXT" | "MD" | "PDF" | "DOC" | "DOCX" | "ODT" | "RTF" | "EPUB" | "MOBI" | "AZW3"
        | "TEX" | "BIB" | "LOG" => "file-text",
        "CSV" | "TSV" | "XLS" | "XLSX" | "ODS" | "PARQUET" | "ARROW" => "table",
        "SQL" | "SQLITE" | "SQLITE3" | "DB" | "MDB" | "H5" => "database",
        "PPT" | "PPTX" | "ODP" => "presentation",
        "TTF" | "OTF" | "WOFF" | "WOFF2" => "file-font",
        "ISO" | "DMG" | "CUE" | "CHD" | "CDI" | "GDI" | "VMDK" | "VDI" | "VHDX" => "disc",
        "BLEND" | "C4D" | "OBJ" | "STL" | "3MF" | "GLB" | "STEP" | "DWG" | "DXF" => "cube",
        "PEM" | "CRT" | "GPG" => "certificate",
        "CONF" | "CFG" | "INI" | "ENV" | "REG" | "SERVICE" | "DLL" | "SO" | "KO" => "sliders",
        "HTML" | "HTM" | "CSS" | "SCSS" | "JS" | "JSX" | "TS" | "TSX" | "VUE" | "SVELTE" | "PY"
        | "IPYNB" | "C" | "CPP" | "CC" | "CXX" | "H" | "HPP" | "RS" | "GO" | "JAVA" | "JSON"
        | "XML" | "YAML" | "YML" | "TOML" | "PATCH" | "DIFF" | "SH" | "BASH" | "ZSH" | "FISH"
        | "PS1" | "BAT" | "DOCKERFILE" => "file-code",
        "NES" | "SFC" | "SMC" | "N64" | "Z64" | "V64" | "GB" | "GBC" | "GBA" | "NDS" | "3DS"
        | "CIA" | "GCM" | "RVZ" | "WBFS" | "WUX" | "XCI" | "NSP" | "NSZ" | "GEN" | "XISO"
        | "XEX" | "SAV" | "SRM" | "MCR" | "STATE" => "gamepad",
        _ if is_archive_extension(OsStr::new(key)) => "file-archive",
        _ => "file",
    }
}

/// Containers whose previews come from the poster worker.
pub(crate) fn is_video(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        // Transport streams, under the names they're saved as (not .ts,
        // which is TypeScript as often as not); an .mpeg or .mpg that's an
        // older program stream simply makes no poster.
        [
            "webm", "mkv", "mov", "mp4", "m4v", "m2ts", "mts", "mpeg", "mpg",
        ]
        .iter()
        .any(|s| ext.eq_ignore_ascii_case(s))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn is_archive(name: &OsStr) -> bool {
        extension(name).is_some_and(is_archive_extension)
    }
    #[test]
    fn compounds_and_native_names() {
        for suffix in COMPOUND {
            let n = format!("backup.{suffix}");
            assert!(is_archive(OsStr::new(&n)));
            assert_eq!(extension(OsStr::new(&n)), Some(OsStr::new(suffix)));
            assert_eq!(stem(OsStr::new(&n)), "backup");
        }
        assert!(is_archive(OsStr::new("BACKUP.TAR.GZ")));
        assert_eq!(
            stem(OsStr::from_bytes(b"bad\xff.tar.xz")).as_bytes(),
            b"bad\xff"
        );
        assert_eq!(stem(OsStr::new(".profile")), ".profile");
        assert!(!is_archive(OsStr::new("photo.jpeg")));
        assert_eq!(stem(OsStr::new(".env.local")), ".env.local");
        assert_eq!(stem(OsStr::new("libfoo.so.1.2")), "libfoo");
    }
}

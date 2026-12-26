//! File type labels and artwork for the current frontend.
pub use jellyfiche_core::file_types::{
    archive_art, centred_art, disk_image, extension, has_thumbnail, icon, may_have_thumbnail, stem,
    type_key,
};

#[cfg(test)]
mod tests {
    #[test]
    fn raw_disk_images_are_mounted() {
        use std::ffi::OsStr;
        assert!(super::disk_image(OsStr::new("Fedora.img")));
        assert!(super::disk_image(OsStr::new("BACKUP.IMG")));
        assert!(!super::disk_image(OsStr::new("image.png")));
        assert!(!super::disk_image(OsStr::new("img")));
    }
    use super::*;
    use std::ffi::OsStr;
    #[test]
    fn names_aliases_and_distinct_categories() {
        for (name, key, glyph) in [
            ("app.flatpak", "FLATPAK", "flatpak"),
            ("app.flatpakref", "FLATPAKREF", "flatpak"),
            ("Dockerfile", "DOCKERFILE", "file-code"),
            (".env.local", "ENV", "sliders"),
            ("libsample.so.1.2", "SO", "sliders"),
            ("table.csv", "CSV", "table"),
            ("font.woff2", "WOFF2", "file-font"),
            ("image.iso", "ISO", "disc"),
            ("movie.srt", "SRT", "subtitles"),
            ("unknown.key", "KEY", "file"),
            // Numbers and random tokens aren't types.
            (".settings.json.tmp.288024.863d94833cdb", "FILE", "file"),
            ("backup.20241103", "FILE", "file"),
            ("notes.tmp.a1b2c3d4", "FILE", "file"),
            ("photo.jpeg", "JPEG", "image"),
            // A web video saved as .mpeg is a transport stream with a poster;
            // .ts is TypeScript.
            ("clip.mpeg", "MPEG", "video"),
            ("clip.m2ts", "M2TS", "video"),
            ("app.ts", "TS", "file-code"),
        ] {
            assert_eq!(type_key(OsStr::new(name)), key);
            assert_eq!(icon(key), glyph);
            assert_eq!(has_thumbnail(key), matches!(glyph, "image" | "video"));
        }
    }
    #[test]
    fn only_types_jellyfiche_decodes_count_as_having_a_thumbnail() {
        for key in [
            "JPG", "PNG", "JXL", "HEIC", "SVG", "DNG", "MP4", "MKV", "MPG", "EXE", "MP3", "PDF",
        ] {
            assert!(has_thumbnail(key), "{key}");
        }
        for key in [
            "TIFF", "TIF", "PSD", "BMP", "ICO", "AI", "EPS", "RAW", "AVI",
        ] {
            assert!(!has_thumbnail(key), "{key}");
        }
    }
    #[test]
    fn invalid_library_suffix_keeps_its_ordinary_type() {
        assert_eq!(type_key(OsStr::new("libfoo.so.nope")), "NOPE");
    }
    #[test]
    fn archive_parts_keep_distinct_names_and_archive_icons() {
        for (name, key) in [
            ("bundle.7z.001", "7Z"),
            ("bundle.zip.002", "ZIP"),
            ("bundle.part2.rar", "RAR"),
            ("bundle.z01", "ZIP"),
            ("bundle.r00", "RAR"),
        ] {
            assert_eq!(type_key(OsStr::new(name)), key);
            assert_eq!(stem(OsStr::new(name)), OsStr::new(name));
        }
    }
}

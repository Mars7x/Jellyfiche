//! Visual treatment for a type key. Keep filename detection and preview
//! eligibility in jellyfiche-core, independent of the artwork.

use jellyfiche_core::file_types::{camera_raw, icon, type_color};

/// Base sRGB tint and optional Skaera outline. Files without an outline
/// rely on the extension itself. FILE is the core's unknown-type sentinel.
pub fn paper_kind(ext: &str) -> (u32, Option<&'static str>) {
    let ext = ext.trim_start_matches('.');
    // The usual caller already has the uppercase key.
    let uppercase;
    let key = if ext.bytes().any(|b| b.is_ascii_lowercase()) {
        uppercase = ext.to_ascii_uppercase();
        &uppercase[..]
    } else {
        ext
    };
    if matches!(key, "" | "FILE") {
        return (0x8592a3, None);
    }
    if let Some(tint) = game_tint(key) {
        return (tint, None);
    }
    // Only paper-specific colours and formats missing from the core
    // catalogue belong here. Preserve Jellyfiche's existing per-type accents.
    let (colour, symbol) = match key {
        "LOG" | "CFG" | "INI" | "CONF" | "BAK" | "BIN" | "TMP" => return (generic_tint(key), None),
        "ICS" => (0xe05757, "calendars"),
        "VCF" => (0x418d86, "system-users"),
        "EML" => (0x4584cb, "file-text"),
        "URL" => (0x438cb5, "globe"),
        "TORRENT" => (0x649944, "download"),
        "DESKTOP" => (0x5582ad, "application"),
        "PAGES" => (0xe99534, "file-text"),
        "NUMBERS" => (0x47a65b, "table"),
        "IPYNB" => (0xe08432, "notes"),
        "PO" => (0x3a9b9d, "globe"),
        "KRA" => (0xb96d9f, "image"),
        "FXP" => (0x8d6dc5, "music"),
        "MSCZ" => (0x6583bf, "music"),
        "GLSL" => (0x548bc2, "code"),
        "ICC" => (0x5e94a3, "image"),
        "ASE" => (0xae708f, "image"),
        "STEP" => (0x36a6a0, "cube"),
        "UF2" => (0x7a8797, "sliders"),
        "WASM" => (0x7063d2, "code"),
        "CONTAINER" => (0x388fc3, "package"),
        "OVPN" => (0x43959a, "lock"),
        "PCAP" => (0x418ab5, "server"),
        "GPX" => (0x449c78, "location"),
        "FITS" => (0x6587bd, "image"),
        "LINK" => (0x529cb5, "link"),
        _ => {
            let symbol = match key {
                "EPUB" | "MOBI" | "AZW3" | "CBZ" | "CBR" => "library",
                "HTM" | "HTML" => "globe",
                "SH" | "BASH" | "ZSH" | "FISH" | "PS1" | "BAT" => "terminal",
                "INDD" | "DWG" | "DXF" => "layout-template",
                "SWF" | "AEP" | "PRPROJ" => "video",
                "VST3" => "music",
                "GCODE" => "cube",
                "MSI" => "download",
                "APK" | "AAB" | "IPA" => "phone",
                "JAR" => "package",
                "QCOW2" | "VMDK" | "VHD" | "VDI" | "VHDX" => "drive",
                "PUB" | "SIG" => "certificate",
                "GPG" => "lock",
                "SAFETENSORS" | "GGUF" => "database",
                _ if camera_raw(key) => "camera",
                _ => match icon(key) {
                    "flatpak" => "cube",
                    "file-code" => "code",
                    "file" | "gamepad" => return (generic_tint(key), None),
                    symbol => symbol,
                },
            };
            (type_color(key), symbol)
        }
    };
    (colour, Some(symbol))
}

fn game_tint(key: &str) -> Option<u32> {
    Some(match key {
        "GB" => 0x879e26,
        "GBC" => 0x9a6bc9,
        "GBA" => 0x5044aa,
        "NDS" => 0x98a2b0,
        "3DS" | "CIA" => 0x00a4b8,
        "XCI" | "NSP" | "NSZ" => 0xe60012,
        "NES" => 0xc94a50,
        "FDS" => 0xf2bc10,
        "SFC" | "SMC" => 0x8b7bb5,
        "N64" | "Z64" | "V64" => 0x32964f,
        "GEN" => 0x1757ae,
        "32X" => 0x374ca3,
        "GCM" => 0x514595,
        "WBFS" => 0x48bbee,
        "WUD" | "WUX" => 0x009ac7,
        "RVZ" | "WIA" | "GCZ" => 0x4d9fc7,
        "GDI" => 0xea7a35,
        "XISO" | "XEX" => 0x60a617,
        "CDI" | "CUE" | "CHD" => 0x8898b1,
        "CSO" => 0x6585ac,
        "SAV" | "SRM" | "MCR" | "STATE" => 0x389889,
        "IPS" | "BPS" | "XDELTA" => 0xdf8534,
        "MCWORLD" => 0x5e9d34,
        "PAK" | "BSA" => 0xb48a54,
        "MCADDON" => 0x42986c,
        "MRPACK" => 0x25a579,
        "NBT" => 0x769654,
        "MCPACK" => 0x559e63,
        "REPLAY" => 0x9c6ec4,
        "SDL" => 0x657fb5,
        _ => return None,
    })
}

/// Same FNV-1a and palette as the extension artwork. The input is an
/// uppercase ASCII type key, independent of file name, theme and process.
fn generic_tint(key: &str) -> u32 {
    const PALETTE: [u32; 12] = [
        0xad6599, 0x458cba, 0xbd734c, 0x5e9e74, 0xdf9845, 0x8d78c1, 0x419fa1, 0xd16573, 0x798ab3,
        0xb0983a, 0x5e76d1, 0x918094,
    ];
    let seed = key.bytes().fold(2166136261u32, |seed, byte| {
        (seed ^ u32::from(byte)).wrapping_mul(16777619)
    });
    PALETTE[(seed ^ (seed >> 16)) as usize % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::paper_kind;

    #[test]
    fn extension_only_uses_the_final_game_and_generic_palettes() {
        for (ext, tint) in [
            ("GB", 0x879e26),
            ("GBA", 0x5044aa),
            ("FDS", 0xf2bc10),
            ("XCI", 0xe60012),
            ("CHD", 0x8898b1),
            ("srm", 0x389889),
            ("BPS", 0xdf8534),
            ("MCWORLD", 0x5e9d34),
            ("MRPACK", 0x25a579),
            ("log", 0xbd734c),
            (".cFg", 0x458cba),
            ("DAT", 0x5e9e74),
            ("XYZ", 0xdf9845),
        ] {
            assert_eq!(paper_kind(ext), (tint, None), "{ext}");
        }
        for ext in ["", "FILE"] {
            assert_eq!(paper_kind(ext), (0x8592a3, None));
        }
    }

    #[test]
    fn bundles_and_media_use_type_keys_without_affecting_previews() {
        for ext in ["flatpak", ".FlatpakRef", "FLATPAKREPO"] {
            assert_eq!(paper_kind(ext), (0x4a90d9, Some("cube")));
        }
        assert_eq!(paper_kind("iso"), (0x9ca8b8, Some("disc")));
        assert_eq!(paper_kind("MP4"), (0x8b5cf6, Some("video")));
        assert_eq!(paper_kind("DNG"), (0x697586, Some("camera")));
        assert_eq!(paper_kind("PDF"), (0xe53935, Some("file-text")));
    }
}

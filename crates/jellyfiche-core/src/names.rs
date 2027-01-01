use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
/// A folder's name to show: its path, if that's the computer's root.
pub fn folder(path: &std::path::Path) -> String {
    #[cfg(not(target_os = "ios"))]
    let path = crate::outside::shown(path);
    label(path.file_name().unwrap_or(path.as_os_str()))
}

pub fn label(s: &OsStr) -> String {
    let mut out = String::with_capacity(s.len());
    for chunk in s.as_bytes().utf8_chunks() {
        for c in chunk.valid().chars() {
            if c.is_control()
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}')
            {
                out.extend(c.escape_unicode());
            } else if c == '\\' {
                out.push_str("\\\\")
            } else {
                out.push(c)
            }
        }
        for b in chunk.invalid() {
            use std::fmt::Write;
            write!(out, "\\x{b:02x}").unwrap();
        }
    }
    out
}
/// What typed `text` looks for: nothing of the spaces around it, one of which
/// is there each time the next word's about to be typed.
pub fn wanted(text: &str) -> String {
    text.trim().to_lowercase()
}
pub fn matches_query(name: &OsStr, lower_query: &str) -> bool {
    match_with_fallback(name, lower_query, || {
        label(name).to_lowercase().contains(lower_query)
    })
}

/// Lazy display-normalization cache for the current, immutable directory model.
/// ASCII names retain the allocation-free path. Both slots and text are bounded.
#[derive(Default)]
pub struct MatchCache {
    normalized: Vec<Option<String>>,
    bytes: usize,
}
impl MatchCache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    fn matches(&mut self, index: usize, name: &OsStr, query: &str) -> bool {
        if let Some(Some(text)) = self.normalized.get(index) {
            return text.contains(query);
        }
        match_with_fallback(name, query, || {
            let text = label(name).to_lowercase();
            let matched = text.contains(query);
            if index < 200_000 && self.bytes + text.len() <= 8 << 20 {
                self.bytes += text.len();
                self.normalized
                    .resize_with(self.normalized.len().max(index + 1), || None);
                self.normalized[index] = Some(text);
            }
            matched
        })
    }
}
fn match_with_fallback(name: &OsStr, lower_query: &str, fallback: impl FnOnce() -> bool) -> bool {
    if lower_query.is_empty() {
        return true;
    }
    let bytes = name.as_bytes();
    let pattern = lower_query.as_bytes();
    // Raw ASCII comparisons are valid until a byte needs display escaping
    // or Unicode case folding. Restart on the display string in that case.
    for (i, &b) in bytes.iter().enumerate() {
        if !(b' '..=b'~').contains(&b) || b == b'\\' {
            return fallback();
        }
        if b.to_ascii_lowercase() != pattern[0] {
            continue;
        }
        if let Some(part) = bytes.get(i..i + pattern.len())
            && part.eq_ignore_ascii_case(pattern)
            && part
                .iter()
                .all(|c| (b' '..=b'~').contains(c) && *c != b'\\')
        {
            return true;
        }
    }
    false
}

/// A narrower literal substring can only remove results. Any other edit
/// needs the whole current model, as does replacement of the directory listing.
pub fn update_matches<'a>(
    cache: &mut MatchCache,
    order: &mut Vec<usize>,
    len: usize,
    name: impl Fn(usize) -> &'a OsStr,
    previous: Option<&str>,
    query: &str,
) {
    if previous == Some(query) {
        return;
    }
    if query.is_empty() {
        order.clear();
        order.extend(0..len);
        return;
    }
    if order.len() < len && previous.is_some_and(|old| query.contains(old)) {
        order.retain(|&i| cache.matches(i, name(i), query));
    } else {
        order.clear();
        order.extend((0..len).filter(|&i| cache.matches(i, name(i), query)));
    }
}

/// A sort or filter can move the focused name. Validate the cached position
/// against the visible model before using it for an action.
pub fn position_with_hint(
    order: &[usize],
    hint: usize,
    matches: impl Fn(usize) -> bool,
) -> Option<usize> {
    if order.get(hint).is_some_and(|&i| matches(i)) {
        Some(hint)
    } else {
        order.iter().position(|&i| matches(i))
    }
}

/// "item" or "items", for a count of `n`.
pub fn items_word(n: usize) -> &'static str {
    if n == 1 { "item" } else { "items" }
}

/// Whether `name` is one path component: not empty, `.`, `..` or containing
/// a slash, so it names an item in a folder and nothing else.
pub fn single_name(name: &std::ffi::OsStr) -> bool {
    matches!(
        std::path::Path::new(name).components().next(),
        Some(std::path::Component::Normal(n)) if n == name
    )
}
/// Bytes as lowercase hex, two digits each: how Jellyfiche's own files store
/// paths, which may be any bytes.
pub fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
/// The bytes `to_hex` wrote, or None if `text` isn't hex in pairs.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_position_cannot_redirect_focus() {
        let visible = [9, 2, 5];
        for hint in [0, 1, 2, 100] {
            assert_eq!(position_with_hint(&visible, hint, |i| i == 2), Some(1));
            assert_eq!(position_with_hint(&visible, hint, |i| i == 6), None);
        }
        assert_eq!(position_with_hint(&[], 0, |_| true), None);
    }
    #[test]
    fn fast_matches_agree_with_display_text() {
        let names = &[
            b"abcXYZ".as_slice(),
            b"before\x01after",
            b"ab\\cd",
            b"log\xff.txt",
            "AΣ".as_bytes(),
            "Aİstraße".as_bytes(),
            b"\x7f",
            b"a\xef\xbc\xbfb",
        ];
        for raw in names {
            let name = OsStr::from_bytes(raw);
            let canonical = label(name).to_lowercase();
            for query in [
                "abc", "xyz", "re", "after", "\\", "\\x", "xff", "σ", "ς", "straße", "i",
                "i\u{307}", "zzz", "",
            ] {
                assert_eq!(
                    matches_query(name, query),
                    canonical.contains(query),
                    "{raw:?} {query:?}"
                );
            }
        }
    }
    #[test]
    fn cached_unicode_and_escaped_names_match_display_text_after_every_edit() {
        let mut names: Vec<_> = (0..=255u8)
            .map(|b| {
                let mut bytes = b"Prefix-".to_vec();
                bytes.push(b);
                bytes.extend_from_slice(b"-Suffix");
                std::ffi::OsString::from(OsStr::from_bytes(&bytes))
            })
            .collect();
        names.extend(
            ["ΟΣ", "İstanbul", "Straße", "日本語", "a\u{202e}b", "éclair"]
                .map(std::ffi::OsString::from),
        );
        let mut cache = MatchCache::default();
        for query in [
            "suffix", "σ", "ς", "i", "i\u{307}", "\\", "xff", "u{", "日", "é", "prefix", "",
            "absent",
        ] {
            for (i, name) in names.iter().enumerate() {
                assert_eq!(
                    cache.matches(i, name, query),
                    label(name).to_lowercase().contains(query),
                    "{name:?} {query:?}"
                );
            }
        }
        cache.clear();
        assert!(!cache.matches(0, OsStr::new("renamed"), "prefix"));
        assert!(cache.matches(0, OsStr::new("renamed"), "renamed"));
    }
    #[test]
    fn edits_streaming_and_resort_match_a_full_search() {
        let mut files = vec![
            OsStr::new("Report.TXT"),
            OsStr::new("réport"),
            OsStr::new("İmage"),
            OsStr::from_bytes(b"log\xff"),
            OsStr::new("Notes"),
        ];
        let mut order: Vec<_> = (0..files.len()).collect();
        let mut prev = String::new();
        let mut cache = MatchCache::default();
        for raw in [
            "r", "re", "report", "REPORT", "", "i", "İ", "log", "\\xff", "z", "zx", "",
        ] {
            let query = raw.to_lowercase();
            update_matches(
                &mut cache,
                &mut order,
                files.len(),
                |i| files[i],
                Some(&prev),
                &query,
            );
            let expected: Vec<_> = (0..files.len())
                .filter(|&i| matches_query(files[i], &query))
                .collect();
            assert_eq!(order, expected);
            if raw == "re" {
                files.push(OsStr::new("new report"));
                order.push(files.len() - 1);
            }
            if raw == "report" {
                files.reverse();
                cache.clear();
                update_matches(
                    &mut cache,
                    &mut order,
                    files.len(),
                    |i| files[i],
                    None,
                    &query,
                );
            }
            prev = query;
        }
    }
}

pub fn volume_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "bytes";
    for next in ["kB", "MB", "GB", "TB", "PB"] {
        if value < 1000. {
            break;
        }
        value /= 1000.;
        unit = next;
    }
    if unit == "bytes" || value >= 10. {
        format!("{} {unit}", value.round())
    } else {
        format!("{value:.1} {unit}")
    }
}

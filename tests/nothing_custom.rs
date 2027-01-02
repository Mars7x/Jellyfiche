//! Fails when Jellyfiche's views draw a control of their own rather than composing
//! Skaera's widgets (`skaera::widgets`), which carry the look, the keyboard and what
//! screen readers hear.
//!
//! What it looks for in `src/` (tests aside):
//! - Skaera's fill internals used directly: `press_fill`, `hover_fill`, `rimmed_*`. A fill
//!   is a widget's, never an app's.
//! - Painting by hand: `paint_quad`, `paint_path`, `paint_svg` and the rest, as a `canvas`
//!   draws. A `canvas` that only measures where something was laid out, or hooks the
//!   window's input, paints nothing and passes.
//! - A pill or button made of a `div`: `.rounded(…)` or `.rounded_full()` with a `.bg(…)`
//!   in the same builder, a few lines either side. A page rounded at some corners only
//!   (`rounded_bl`, to fit the window's) is a page, not a control, and passes.
//! - A header's or footer's shadow placed by hand: `header_shadow(`, `footer_shadow(` or
//!   `scroll_shadow(`, or a gradient of its own (`linear_gradient(`). Every page, pane and
//!   dialog casts its shadows from Skaera's `ToolbarView` (`view::toolbar_view`).

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

/// Drawing that is Jellyfiche's own content, not a control: the file, the function it's in,
/// and why. Keep it short: anything that's a control belongs in Skaera.
#[rustfmt::skip]
const ALLOWED: &[(&str, &str, &str)] = &[
    ("src/view/common.rs", "attach", "An explicit viewport shared by virtual lists and preview panes with custom scrollbar gutters"),
    ("src/paper.rs", "paint_sheet", "The folded sheet and glyph in a file thumbnail"),
    ("src/design.rs", "paint_folder_shape", "A folder picture with its emblem: file content, drawn as a picture"),
    ("src/design/archive.rs", "archive_art", "An amber archive and its moving lid and handle"),
    ("src/design.rs", "icon_drawn", "A file-type glyph on a file picture, scaled with it as a press sinks it"),
    ("src/design.rs", "video_marker", "The play mark on a video thumbnail: part of the picture"),
    ("src/design.rs", "play_glyph", "The play mark on a video thumbnail: part of the picture"),
    ("src/view/directory.rs", "loading_frame", "An empty picture frame where the first tiles of a loading folder will be"),
    ("src/view/drag.rs", "drag_frame_from", "A dragged file picture on the backing its thumbnail sits on"),
    ("src/view/tabs.rs", "tab_drop", "The wash over the side a dragged tab would land on: a place, not a control"),
    ("src/view/tabs.rs", "panel", "The room made for a dragged tab, where split view opens: a place, not a control"),
    ("src/quick/plate.rs", "seen", "Quick Look fades the control backing between picture and text pages"),
    ("src/quick/mod.rs", "sheet", "The page of a PDF, painted strip by strip: file content"),
    ("src/quick/mod.rs", "whole", "A picture, painted as large as the view: file content"),
    ("src/quick/mod.rs", "render", "The subtitles of a video on their backing, and the plain black behind it all"),
    ("src/quick/mod.rs", "leaf_pill", "Which page of a PDF shows, on a backing over its pages: words, not a control"),
    ("src/quick/foot.rs", "foot_shown", "The large time over a video on its backing, and the shade its bar is read on"),
    ("src/quick/seek.rs", "framed", "The picture over an end of the trimming bar, in its rim"),
    ("src/quick/edit.rs", "paint_strip", "The trimming bar: small pictures, and the part kept"),
    ("src/quick/crop.rs", "cropper", "The corners of the frame a picture is cropped by"),
    ("src/quick/edit.rs", "trim_bar", "The trimming bar, over a plate"),
];

/// How many lines either side of a rounding its fill is looked for.
const NEAR: usize = 8;

/// A word of code: whether a dot comes before it, and an opening bracket after it.
struct Word<'a> {
    text: &'a str,
    dot: bool,
    call: bool,
}

/// The words of a line, without its comment.
fn words(line: &str) -> Vec<Word<'_>> {
    let code = line.split("//").next().unwrap_or_default();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = code[at..].find(is_word).map(|n| at + n) {
        let end = code[start..]
            .find(|c| !is_word(c))
            .map_or(code.len(), |n| start + n);
        found.push(Word {
            text: &code[start..end],
            dot: code[..start].ends_with('.'),
            call: code[end..].trim_start().starts_with('('),
        });
        at = end;
    }
    found
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What a line does that only a widget should, its neighbours being `near`.
fn drawn(line: &str, near: &[&str]) -> Option<&'static str> {
    let words = words(line);
    let method = |names: &[&str]| {
        words
            .iter()
            .any(|w| w.dot && w.call && names.contains(&w.text))
    };
    if words.iter().any(|w| {
        matches!(w.text, "press_fill" | "hover_fill")
            || w.text
                .strip_prefix("rimmed_")
                .is_some_and(|rest| !rest.is_empty())
    }) {
        Some("a fill of Skaera's own, used directly")
    } else if method(&["overflow_y_scroll"]) {
        Some("manual scrolling outside the shared viewport adapter")
    } else if method(&["control"]) && method(&["build"]) {
        Some("use the button's build_with_ring to keep its focus geometry")
    } else if line.split("//").next().unwrap_or("").contains(".accent = ") {
        Some("overwriting the active accent")
    } else if method(&[
        "paint_quad",
        "paint_path",
        "paint_svg",
        "paint_image",
        "paint_shadows",
        "paint_underline",
        "paint_strikethrough",
        "paint_glyph",
        "paint_emoji",
        "paint_surface",
        "paint_backdrop",
    ]) {
        Some("painted by hand")
    } else if words.iter().any(|w| {
        w.call
            && matches!(
                w.text,
                "header_shadow" | "footer_shadow" | "scroll_shadow" | "linear_gradient"
            )
    }) {
        Some("a shadow placed by hand: cast it from Skaera's ToolbarView")
    } else if method(&["rounded", "rounded_full"])
        && near.iter().any(|line| {
            crate::words(line)
                .iter()
                .any(|w| w.dot && w.call && w.text == "bg")
        })
    {
        Some("a rounded fill made of a div (a pill or button)")
    } else {
        None
    }
}

/// Everything drawn by hand in `source`: the line, the function it's in, and why it matters.
fn look(source: &str) -> Vec<(usize, String, &'static str)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    let mut function = String::new();
    let mut at = 0;
    while at < lines.len() {
        // A module of tests is passed over, by its braces.
        if lines[at].trim() == "#[cfg(test)]"
            && lines
                .get(at + 1)
                .is_some_and(|next| next.trim().starts_with("mod ") && next.ends_with('{'))
        {
            let mut depth = 0;
            at += 1;
            while let Some(line) = lines.get(at) {
                depth += line.matches('{').count();
                depth = depth.saturating_sub(line.matches('}').count());
                at += 1;
                if depth == 0 {
                    break;
                }
            }
            continue;
        }
        let words = words(lines[at]);
        if let Some(name) = words.windows(2).find(|w| w[0].text == "fn") {
            function = name[1].text.to_owned();
        }
        let near = &lines[at.saturating_sub(NEAR)..(at + NEAR + 1).min(lines.len())];
        if let Some(why) = drawn(lines[at], near) {
            found.push((at + 1, function.clone(), why));
        }
        at += 1;
    }
    found
}

/// The app's sources, tests aside, in order.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if !path.ends_with("ui_tests") {
                sources(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
    found.sort();
}

#[test]
fn every_control_is_skaeras() {
    let mut files = Vec::new();
    sources(Path::new("src"), &mut files);
    let mut unused: BTreeSet<_> = ALLOWED
        .iter()
        .map(|(file, name, _)| (*file, *name))
        .collect();
    let mut problems = Vec::new();
    for path in &files {
        let file = path.to_str().unwrap();
        for (line, function, why) in look(&fs::read_to_string(path).unwrap()) {
            match ALLOWED.iter().find(|a| (a.0, a.1) == (file, &function)) {
                Some(allowed) => {
                    unused.remove(&(allowed.0, allowed.1));
                }
                None => problems.push(format!("{file}:{line}: in {function}(): {why}")),
            }
        }
    }
    for (file, function) in unused {
        problems.push(format!(
            "{file}: {function}() is allowed but no longer needs to be: take it off the list"
        ));
    }
    assert!(
        problems.is_empty(),
        "Hand-built controls in app code; compose Skaera's widgets instead:\n{}",
        problems.join("\n")
    );
}

#[test]
fn what_is_drawn_by_hand_is_found() {
    let found = |source: &str| look(source).into_iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(found("fn a() {\n    style.press_fill(x)\n}"), [2]);
    assert_eq!(found("fn a() {\n    window.paint_quad (q)\n}"), [2]);
    assert_eq!(found("fn a() {\n    linear_gradient(0., a, b)\n}"), [2]);
    assert_eq!(found("div().overflow_y_scroll()"), [1]);
    assert_eq!(found("ring.control(btn.build(style), id, radius, cx)"), [1]);
    assert_eq!(found("style.accent = rgb(BLUE);"), [1]);
    assert_eq!(found("div()\n    .rounded(px(9.))\n    .bg(red)"), [2]);
    // A page's corners, a comment, a rounding with no fill, and tests all pass.
    assert_eq!(
        found("div()\n    .rounded_bl(px(9.))\n    .bg(red)"),
        [0; 0]
    );
    assert_eq!(found("// window.paint_quad(q)"), [0; 0]);
    assert_eq!(found("div().rounded(px(9.))"), [0; 0]);
    assert_eq!(
        found("#[cfg(test)]\nmod tests {\n    fn a() { w.paint_quad(q) }\n}\nw.paint_path(p)"),
        [5]
    );
}

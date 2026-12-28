#!/usr/bin/env bash
# Fails when Jellyfiche's views draw a control of their own rather than composing
# Skaera's widgets (`skaera::widgets`), which carry the look, the keyboard
# and what screen readers hear. Run it beside clippy:
#
#     scripts/check-nothing-custom.sh
#
# What it looks for in `src/` (tests aside):
#   - Skaera's fill internals used directly: `press_fill`, `hover_fill`,
#     `rimmed_*`: a fill is a widget's, never an app's;
#   - painting by hand: `paint_quad`, `paint_path`, `paint_svg` and the
#     rest, as a `canvas` draws. A `canvas` that only measures where
#     something was laid out, or hooks the window's input, paints nothing
#     and passes;
#   - a pill or button made of a `div`: `.rounded(…)` or `.rounded_full()`
#     with a `.bg(…)` in the same builder, a few lines either side. A page
#     rounded at some corners only (`rounded_bl`, to fit the window's) is
#     a page, not a control, and passes;
#   - a header's or footer's shadow placed by hand: `header_shadow(`,
#     `footer_shadow(` or `scroll_shadow(` (Skaera's low-level helpers, or
#     one of Jellyfiche's own by those names), or a gradient of its own
#     (`linear_gradient(`). Every page, pane and dialog casts its shadows
#     from Skaera's `ToolbarView` (`view::toolbar_view`).
#
# Drawing that is Jellyfiche's own content, not a control, is allowed where it's
# listed below, by file and the function it's in, each with its reason.
# Keep the list short: anything that's a control belongs in Skaera.
set -euo pipefail
cd "$(dirname "$0")/.."

# file:function  reason
ALLOW='
src/design.rs:paint_folder_shape	A folder picture with its emblem: file content, drawn as a picture
src/design.rs:archive_drawing	An archive picture, its zip opening as it extracts: file content
src/design.rs:icon_drawn	A file-type glyph on a file picture, scaled with it as a press sinks it
src/design.rs:video_marker	The play mark on a video thumbnail: part of the picture
src/design.rs:play_glyph	The play mark on a video thumbnail: part of the picture
src/view/directory.rs:loading_frame	An empty picture frame where the first tiles of a loading folder will be
src/view/drag.rs:drag_frame_from	A dragged file picture on the backing its thumbnail sits on
src/view/tabs.rs:tab_drop	The wash over the side a dragged tab would land on: a place, not a control
src/view/tabs.rs:panel	The room made for a dragged tab, where split view opens: a place, not a control
src/quick/glass.rs:seen	Quick look: controls are blurred glass over the picture: no widget is, and nothing else here
src/quick/mod.rs:sheet	The page of a PDF, painted strip by strip: file content
src/quick/mod.rs:whole	A picture, painted as large as the view: file content
src/quick/mod.rs:render	The subtitles of a video on their backing, and the plain black behind it all
src/quick/mod.rs:leaf_pill	Which page of a PDF shows, on a backing over its pages: words, not a control
src/quick/foot.rs:foot_shown	The large time over a video on its backing, and the shade its bar is read on
src/quick/seek.rs:paint	The seek bar: a line and its handle, or the shape of a sound
src/quick/seek.rs:paint_pull	The marks and dots over the seek bar while pulled up
src/quick/seek.rs:framed	The picture over an end of the trimming bar, in its rim
src/quick/edit.rs:paint_strip	The trimming bar: small pictures, and the part kept
src/quick/crop.rs:cropper	The corners of the frame a picture is cropped by
src/quick/edit.rs:trim_bar	The trimming bar, over glass
'

python3 - "$ALLOW" <<'PY'
import os, re, sys

allow = {}
for line in sys.argv[1].strip().splitlines():
    key, reason = line.split("\t", 1)
    allow[key] = reason

fill = re.compile(r"\b(press_fill|hover_fill|rimmed_\w+)\b")
paint = re.compile(
    r"\.paint_(quad|path|svg|image|shadows|underline|strikethrough|glyph|emoji|surface|backdrop)\s*\("
)
rounded = re.compile(r"\.rounded(_full)?\(")
shadow = re.compile(r"\b(header_shadow|footer_shadow|scroll_shadow|linear_gradient)\s*\(")
bg = re.compile(r"\.bg\(")
fn = re.compile(r"\bfn\s+([a-z_][a-z0-9_]*)")
WINDOW = 8

def sources():
    for root, dirs, files in os.walk("src"):
        dirs[:] = [d for d in dirs if d != "ui_tests"]
        for name in sorted(files):
            if name.endswith(".rs"):
                yield os.path.join(root, name)

used = set()
problems = []
for path in sorted(sources()):
    with open(path, encoding="utf-8") as f:
        lines = f.read().split("\n")
    # Test modules (`#[cfg(test)] mod … { … }`) are skipped by their braces.
    skip_until = -1
    depth = 0
    current = None
    for i, line in enumerate(lines):
        code = line.split("//", 1)[0]
        if i <= skip_until:
            continue
        if line.strip() == "#[cfg(test)]" and i + 1 < len(lines) and re.match(r"\s*mod \w+ \{", lines[i + 1]):
            d = 0
            for j in range(i + 1, len(lines)):
                d += lines[j].count("{") - lines[j].count("}")
                if d == 0 and "{" in "".join(lines[i + 1 : j + 1]):
                    skip_until = j
                    break
            continue
        m = fn.search(code)
        if m:
            current = m.group(1)
        why = None
        if fill.search(code):
            why = "a fill of Skaera's own, used directly"
        elif paint.search(code):
            why = "painted by hand"
        elif shadow.search(code):
            why = "a shadow placed by hand: cast it from Skaera's ToolbarView"
        elif rounded.search(code):
            near = lines[max(0, i - WINDOW) : i + WINDOW + 1]
            if any(bg.search(n.split("//", 1)[0]) for n in near):
                why = "a rounded fill made of a div (a pill or button)"
        if why is None:
            continue
        key = f"{path}:{current}"
        if key in allow:
            used.add(key)
            continue
        problems.append(f"{path}:{i + 1}: in {current}(): {why}\n    {line.strip()}")

for key in sorted(set(allow) - used):
    problems.append(f"{key}: allowed but no longer needed: take it off the list")

if problems:
    print("Hand-built controls in app code; compose Skaera's widgets instead:\n")
    print("\n".join(problems))
    sys.exit(1)
print("Nothing custom: every control is Skaera's.")
PY

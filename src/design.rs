/// Registers Inter, the interface's typeface, and returns the family to
/// use: the shared widgets'.
pub use skaera::widgets::icons::register_fonts;
use skaera::{prelude::*, *};
use std::{collections::VecDeque, sync::Arc};
/// Whether Aera draws its light theme, following the desktop's colour
/// scheme: the shared palette's (`skaera::widgets::Style::current`, the
/// `Style` global as views' helpers with no `cx` read it).
pub fn light() -> bool {
    skaera::widgets::Style::with_current(|style| style.light)
}
/// The desktop's accent colour, from the XDG appearance portal, as the
/// shared palette carries it; GNOME's blue until (or unless) the desktop
/// provides one.
pub fn accent() -> u32 {
    skaera::widgets::Style::with_current(skaera::widgets::Style::accent_rgb)
}
pub use skaera::widgets::style::DEFAULT_ACCENT;
/// `a` moved `t` of the way to `b`, per channel.
pub use skaera::widgets::style::blend;
/// Sets the shared palette (the `skaera::widgets::Style` global, which the
/// shared widgets and Aera's own colours draw in) to the light or dark
/// scheme and the desktop's `accent`, with the text fields' colours; true
/// if either changed.
pub fn set_scheme(light: bool, accent: u32, cx: &mut App) -> bool {
    let style = cx.try_global::<skaera::widgets::Style>();
    let font = style.map_or_else(
        || skaera::widgets::FONT_FAMILY.into(),
        |style| style.font.clone(),
    );
    if style.is_some_and(|style| style.light == light && style.accent_rgb() == accent) {
        return false;
    }
    skaera::widgets::Style::for_scheme(font, light, accent).install(cx);
    crate::fields::sync_style(cx);
    true
}
/// Makes sure the shared palette is installed as a window opens: as it is,
/// or Aera's dark one with the default accent if nothing set it yet.
pub fn sync_style(cx: &mut App) {
    let style = cx
        .try_global::<skaera::widgets::Style>()
        .cloned()
        .unwrap_or_else(|| {
            skaera::widgets::Style::for_scheme("Inter".into(), false, DEFAULT_ACCENT)
        });
    style.install(cx);
    crate::fields::sync_style(cx);
}
/// The shared colours for the current scheme.
fn colours() -> &'static skaera::widgets::style::Colours {
    skaera::widgets::style::Colours::of(light())
}
/// How dark the shadows under headers get, where content scrolls beneath.
fn edge_shadow() -> f32 {
    if light() { 0.11 } else { 0.42 }
}
/// The colour of those shadows at their darkest, which Aera's toolbar
/// views cast (`view::toolbar_view`).
pub fn edge_shadow_colour() -> Hsla {
    Hsla::black().opacity(edge_shadow())
}
/// A colour with a dark and a light value, read for the current theme.
macro_rules! themed {
    ($(#[$doc:meta])* $name:ident, $dark:expr, $light:expr) => {
        $(#[$doc])*
        #[allow(non_snake_case)]
        #[inline]
        pub fn $name() -> u32 {
            if light() { $light } else { $dark }
        }
    };
}
/// A colour both apps share, read from the widgets' tables for the current
/// theme.
macro_rules! shared {
    ($(#[$doc:meta])* $name:ident, $field:ident) => {
        $(#[$doc])*
        #[allow(non_snake_case)]
        #[inline]
        pub fn $name() -> u32 {
            colours().$field
        }
    };
}
shared!(MAIN, main);
shared!(SIDEBAR, sidebar);
shared!(SURFACE, surface);
shared!(INSET, inset);
// File highlights follow the preview curvature.
pub const CUT_PREVIEW_OPACITY: f32 = 0.5;
// A file's fill is Skaera's grid and list's (`style.fill` under the pointer,
// `style.selected` chosen, the same chosen or not under the pointer).
shared!(FILE_HOVER, fill);
shared!(FILE_SELECTED, selected);
shared!(BORDER, border);
shared!(TEXT, text);
/// A long press's ring, as strong as `strength` (0 to 1): the keyboard's
/// focus ring's accent (Skaera's ring, option C), so the two read as one.
pub fn focus_ring_colour(strength: f32) -> Rgba {
    let accent = Rgba::from(skaera::widgets::Style::with_current(|style| style.accent));
    Rgba {
        a: accent.a * strength.clamp(0., 1.),
        ..accent
    }
}

shared!(MUTED, muted);
themed!(
    /// The pill naming how many items a drag carries, under its stack, in
    /// the picture the compositor shows outside the window (which the test
    /// platform doesn't draw).
    #[cfg(not(test))]
    DRAG_LABEL,
    0x2a2a2a,
    0xffffff
);
shared!(ERROR, error);
themed!(PLAY_SURFACE, 0x000000a6, 0x000000a6);
themed!(PLAY_INK, 0xffffff, 0xffffff);
pub const WINDOW_RADIUS: f32 = skaera::widgets::style::radius::SURFACE;
/// The window's outline: a faint edge (7% white, or 12% black in the light
/// theme), enough to separate the window from what's behind it without
/// drawing a frame around it.
#[allow(non_snake_case)]
pub fn WINDOW_EDGE() -> (u32, f32) {
    skaera::widgets::style::Colours::edge(light())
}
/// The outline every floating surface shares with the window
/// (`skaera::widgets::window::frame`): dialogs, menus and Settings, as
/// `WINDOW_EDGE`.
pub fn edge_colour() -> Hsla {
    let (colour, alpha) = WINDOW_EDGE();
    Hsla::from(rgb(colour)).opacity(alpha)
}

// The type, shape and spacing scale every surface draws from, the shared
// widgets' (`skaera::widgets::style`), by Aera's names. Anything not on these scales
// is a bug, not a variant.
use skaera::widgets::style::{radius, space, text};
// Text sizes are Skaera's scale (`text::BODY.px()` and so on), which
// follows the desktop's large-text setting.
/// Rows, menu items, buttons, fields and body copy: its line height.
pub const BODY_LINE: f32 = text::BODY.line;
/// Group headings, values, shortcuts and supporting copy: its line height.
pub const SECONDARY_LINE: f32 = text::SECONDARY.line;
/// Footnotes and descriptions.
pub const CAPTION_LINE: f32 = text::CAPTION.line;
/// Every button, field and bar: Skaera's rounded rectangle.
pub const RADIUS_BUTTON: f32 = radius::BUTTON;
/// Small rounded rectangles that aren't controls: Settings rows, list rows,
/// a picture's box.
pub const RADIUS_CONTROL: f32 = radius::CONTROL;
/// A file's highlight in the grid, following its picture's curve.
pub const RADIUS_FILE: f32 = 20.;
/// A file's highlight: the grid's, following its picture's curve, or a
/// list row's.
pub fn file_radius(list: bool) -> f32 {
    if list { RADIUS_CONTROL } else { RADIUS_FILE }
}
pub const SPACE_XS: f32 = space::XS;
pub const SPACE_S: f32 = space::S;
pub const SPACE_M: f32 = space::M;
pub const SPACE_L: f32 = space::L;
pub const SPACE_XL: f32 = space::XL;
/// Buttons, menu rows and fields.
pub fn control_height(touch: bool) -> f32 {
    skaera::widgets::style::size::control_height(touch)
}
pub fn header_height(touch: bool) -> f32 {
    skaera::widgets::style::size::header_height(touch)
}
pub const SIDEBAR_W: f32 = 200.;
pub const TILE: f32 = 176.;
/// Every dragged item's size, in points: two thirds of the grid's frame, so
/// it lifts away from its tile a little smaller.
pub const DRAG_SIZE: (f32, f32) = (96., 78.);
/// Pixels per point of the picture a drag shows outside the window, made
/// from the 144 x 117 frame at twice the drag size.
pub const DRAG_PICTURE_SCALE: f32 = 2. * DRAG_SIZE.0 / 144.;
pub const GAP: f32 = 8.;
pub const MARGIN: f32 = 12.;
/// The narrowest window that shows the sidebar beside the folder; narrower,
/// it becomes an overlay.
pub const SIDEBAR_WINDOW: f32 = 600.;

/// Columns for a window of this width showing one folder. Narrower than
/// [`SIDEBAR_WINDOW`], the sidebar's room goes to the grid, which would gain
/// a column as the window narrowed, then lose it again; it keeps at most the
/// columns it had beside the sidebar, so narrowing never adds one.
pub fn window_cols(width: f32, tile: f32) -> usize {
    if width >= SIDEBAR_WINDOW {
        cols(width, true, tile)
    } else {
        cols(width, false, tile).min(cols(SIDEBAR_WINDOW, true, tile))
    }
}

/// The width each column takes in a grid `width` wide: the columns share
/// it out, each tile centred in its lane, as Files' grid does.
pub fn lane_width(width: f32, cols: usize) -> f32 {
    (width - GAP * (cols.max(1) - 1) as f32) / cols.max(1) as f32
}

pub fn cols(width: f32, sidebar: bool, tile: f32) -> usize {
    ((width - if sidebar { SIDEBAR_W } else { 0. } - 2. * MARGIN + GAP) / (tile + GAP))
        .floor()
        .max(1.) as usize
}
// Match placeholder and pill hues without painting over decoded media.
pub fn fallback_colours(ext: &str) -> (Rgba, Rgba) {
    let hue = rgb(aera_core::file_types::type_color(ext));
    let mix = |base: Rgba, weight: f32| Rgba {
        r: base.r + (hue.r - base.r) * weight,
        g: base.g + (hue.g - base.g) * weight,
        b: base.b + (hue.b - base.b) * weight,
        a: 1.,
    };
    (mix(rgb(INSET()), 0.28), mix(rgb(TEXT()), 0.43))
}
/// How much of the tile behind shows through a file's placeholder fill.
const FALLBACK_SHOW_THROUGH: f32 = 0.6;
/// A file's placeholder fill as a tint over its tile: the same colour as
/// `fallback_colours` on the window's background, but following the tile's
/// own highlight, lighter than a dark theme's selection and darker than a
/// light one's. Opaque, it matched the dark selection's grey and vanished.
pub fn fallback_tint(ext: &str) -> Rgba {
    tint_over(fallback_colours(ext).0, rgb(MAIN()))
}
/// The tint that, laid over `under`, gives `fill`.
fn tint_over(fill: Rgba, under: Rgba) -> Rgba {
    let through = FALLBACK_SHOW_THROUGH;
    let channel = |want: f32, under: f32| ((want - under * through) / (1. - through)).clamp(0., 1.);
    Rgba {
        r: channel(fill.r, under.r),
        g: channel(fill.g, under.g),
        b: channel(fill.b, under.b),
        a: 1. - through,
    }
}
pub const PILL_INSET: f32 = 8.;
pub const FOLDER_GLYPH_EDGE: f32 = 16.;
/// The widest a type tag is drawn, and in a list's type column: a longer
/// type (a made-up extension) ends in an ellipsis.
pub const TAG_MOST: f32 = 110.;
pub const COLUMN_TAG_MOST: f32 = 70.;
/// A file's type (its `label`, "PDF") as Skaera's tag beside its name, tinted
/// by its extension, at most `most` points wide.
pub fn type_tag(label: &str, most: f32) -> skaera::widgets::Tag {
    skaera::widgets::Tag::new(label.to_owned())
        .tone(skaera::widgets::TagTone::for_extension(label))
        .max_width(most)
}
/// The type tag on a file's frame, over its picture, which a press moves:
/// Skaera's tag drawn to read over a picture, tinted by the type's own
/// colour.
pub fn frame_tag(label: String) -> Div {
    let tint = rgb(aera_core::file_types::type_color(&label));
    div().relative().flex_none().flex().child(
        type_tag(&label, TAG_MOST)
            .over_picture(tint)
            .build(&skaera::widgets::Style::current()),
    )
}
/// A menu row as Aera describes it, turned into Skaera's `MenuItem`s by
/// `Browser::menu_of`.
#[derive(Clone)]
pub struct ChoiceLabel {
    pub name: String,
    pub symbol: &'static str,
    pub shortcut: &'static str,
    pub separator: bool,
    /// Where you are, such as the current folder or place: highlighted and checked.
    pub selected: bool,
    /// A choice that is on, such as the sort order: checked only.
    pub checked: bool,
}
pub fn sidebar_heading(title: &'static str) -> Stateful<Div> {
    div()
        .id(title)
        // A heading for screen readers too, to jump between the groups by.
        .role(skaera::Role::Heading)
        .aria_level(2)
        .aria_label(title)
        .flex_none()
        .px(px(12.))
        .pt(px(12.))
        .pb(px(4.))
        .text_size(skaera::widgets::text::SECONDARY.px())
        .line_height(px(SECONDARY_LINE))
        .text_color(rgb(MUTED()))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}
/// An icon snapped to whole device pixels, for crisp strokes: the shared
/// widgets', muted unless given another colour.
pub fn icon(name: &'static str, edge: f32) -> Div {
    skaera::widgets::icon(name, edge)
        .text_color(rgb(MUTED()))
        .font_weight(FontWeight::NORMAL)
}
/// An icon on a file's frame, `edge` wide as the frame is now, while a press
/// scales the frame by `press`. Skaera draws an icon a whole number of pixels
/// wide, on whole pixels, so one resized with the frame stepped a pixel at a
/// time against it. It's drawn instead at its resting size, crisp, and
/// scaled smoothly with the frame.
pub fn frame_icon(name: &'static str, edge: f32, press: f32, frame: FrameCentre) -> Div {
    icon_drawn(name, edge, press, Some(frame))
}
#[cfg(test)]
thread_local! {
    /// How many icons on a frame were drawn without the frame's centre to
    /// scale about, for tests: each would scale about its own and jump.
    pub static UNANCHORED_ICONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// Where a file's frame has its centre, which a press scales it about: set
/// as it's laid out, for the icons on it.
pub type FrameCentre = std::rc::Rc<std::cell::Cell<Option<Point<Pixels>>>>;
/// The transform that draws an icon `rest` device pixels wide, centred at
/// `centre` now, scaled by `press` about its frame's centre `frame`, all in
/// device pixels. Skaera places the icon on whole pixels around `centre`,
/// which moves as the frame shrinks; scaled from there it stepped as the
/// placement did. Instead the icon keeps its resting place, on whole pixels
/// as at rest, and scales with the frame from it. None at rest.
fn press_transform(
    centre: Point<f32>,
    frame: Point<f32>,
    rest: f32,
    press: f32,
) -> TransformationMatrix {
    if press == 1. {
        return TransformationMatrix::unit();
    }
    let on_pixels = |v: f32| (v - rest / 2.).round() + rest / 2.;
    // Where it is at rest: undo the press about the frame's centre. Worked
    // back, a place exactly halfway between pixels comes out a hair either
    // side of halfway; Skaera rounds the exact halfway up, and so does this,
    // or the icon sat a whole pixel out for the press and jumped as it
    // began and ended.
    let rested = |v: f32| (v - rest / 2. + 1e-3).round() + rest / 2.;
    let resting = point(
        frame.x + (centre.x - frame.x) / press,
        frame.y + (centre.y - frame.y) / press,
    );
    let resting = point(rested(resting.x), rested(resting.y));
    // Where the press takes that place, and where Skaera puts it now.
    let target = point(
        frame.x + press * (resting.x - frame.x),
        frame.y + press * (resting.y - frame.y),
    );
    let placed = point(on_pixels(centre.x), on_pixels(centre.y));
    TransformationMatrix {
        rotation_scale: [[press, 0.], [0., press]],
        translation: [target.x - press * placed.x, target.y - press * placed.y],
    }
}
fn icon_drawn(name: &'static str, edge: f32, press: f32, frame: Option<FrameCentre>) -> Div {
    div()
        .size(px(edge))
        .flex_none()
        .text_color(rgb(MUTED()))
        .font_weight(FontWeight::NORMAL)
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, w, cx| {
                    // Rasterize at an integral device-pixel extent, the
                    // resting one, around the centre the icon has now.
                    let scale = w.scale_factor();
                    let press = if press > 0. { press } else { 1. };
                    let rest = (f32::from(bounds.size.width) / press * scale)
                        .round()
                        .max(1.);
                    let centre = bounds.center();
                    let drawn = Bounds::new(
                        point(
                            centre.x - px(rest / scale / 2.),
                            centre.y - px(rest / scale / 2.),
                        ),
                        skaera::size(px(rest / scale), px(rest / scale)),
                    );
                    // Skaera places it on whole pixels; the transform scales it
                    // by the press around that placement and moves it to the
                    // exact centre, so it moves and shrinks smoothly. At rest
                    // the frame is on whole pixels and nothing moves.
                    let device =
                        |p: Point<Pixels>| point(f32::from(p.x) * scale, f32::from(p.y) * scale);
                    let c = device(centre);
                    #[cfg(test)]
                    if frame.as_ref().is_some_and(|f| f.get().is_none()) {
                        UNANCHORED_ICONS.with(|n| n.set(n.get() + 1));
                    }
                    let pivot = frame.as_ref().and_then(|f| f.get()).map_or(c, device);
                    let transformation = press_transform(c, pivot, rest, press);
                    let _ =
                        w.paint_svg(drawn, name.into(), transformation, w.text_style().color, cx);
                },
            )
            .size_full(),
        )
}
pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "aera.svg" => include_bytes!("../data/icons/hicolor/scalable/apps/aera.svg"),
            "arrow-left" => include_bytes!("../assets/arrow-left.svg"),
            "arrow-right" => include_bytes!("../assets/arrow-right.svg"),
            "arrow-down-up" => include_bytes!("../assets/arrow-down-up.svg"),
            "minus" => include_bytes!("../assets/minus.svg"),
            "terminal" => include_bytes!("../assets/terminal.svg"),
            "trash-2" => include_bytes!("../assets/trash-2.svg"),
            "clock" => include_bytes!("../assets/clock.svg"),
            "eye-off" => include_bytes!("../assets/eye-off.svg"),
            "server" => include_bytes!("../assets/server.svg"),
            "smartphone" => include_bytes!("../assets/smartphone.svg"),
            "camera" => include_bytes!("../assets/camera.svg"),
            "copy" => include_bytes!("../assets/copy.svg"),
            "scissors" => include_bytes!("../assets/scissors.svg"),
            "chevron-left" => include_bytes!("../assets/chevron-left.svg"),
            "check" => include_bytes!("../assets/check.svg"),
            "circle-check" => include_bytes!("../assets/circle-check.svg"),
            "eject" => include_bytes!("../assets/eject.svg"),
            "ellipsis" => include_bytes!("../assets/ellipsis.svg"),
            "eye" => include_bytes!("../assets/eye.svg"),
            "file-text" => include_bytes!("../assets/file-text.svg"),
            "flatpak" => include_bytes!("../assets/flatpak.svg"),
            "package" => include_bytes!("../assets/package.svg"),
            "file-code" => include_bytes!("../assets/file-code.svg"),
            "file-font" => include_bytes!("../assets/file-font.svg"),
            "table" => include_bytes!("../assets/table.svg"),
            "database" => include_bytes!("../assets/database.svg"),
            "disc" => include_bytes!("../assets/disc.svg"),
            "disk-image" => include_bytes!("../assets/disk-image.svg"),
            "apple" => include_bytes!("../assets/apple.svg"),
            "freebsd" => include_bytes!("../assets/freebsd.svg"),
            "linux" => include_bytes!("../assets/linux.svg"),
            "archlinux" => include_bytes!("../assets/archlinux.svg"),
            "bsd" => include_bytes!("../assets/bsd.svg"),
            "debian" => include_bytes!("../assets/debian.svg"),
            "fedora" => include_bytes!("../assets/fedora.svg"),
            "opensuse" => include_bytes!("../assets/opensuse.svg"),
            "redhat" => include_bytes!("../assets/redhat.svg"),
            "ubuntu" => include_bytes!("../assets/ubuntu.svg"),
            "sd-card" => include_bytes!("../assets/sd-card.svg"),
            "windows" => include_bytes!("../assets/windows.svg"),
            "ssd" => include_bytes!("../assets/ssd.svg"),
            "usb-stick" => include_bytes!("../assets/usb-stick.svg"),
            "application" => include_bytes!("../assets/application.svg"),
            "cube" => include_bytes!("../assets/cube.svg"),
            "gamepad" => include_bytes!("../assets/gamepad.svg"),
            "presentation" => include_bytes!("../assets/presentation.svg"),
            "certificate" => include_bytes!("../assets/certificate.svg"),
            "subtitles" => include_bytes!("../assets/subtitles.svg"),
            "sliders" => include_bytes!("../assets/sliders.svg"),
            "file-archive" => include_bytes!("../assets/file-archive.svg"),
            "file" => include_bytes!("../assets/file.svg"),
            "monitor" => include_bytes!("../assets/monitor.svg"),
            "users" => include_bytes!("../assets/users.svg"),
            "layout-template" => include_bytes!("../assets/layout-template.svg"),
            "download" => include_bytes!("../assets/download.svg"),
            "code" => include_bytes!("../assets/code.svg"),
            "bookmark" => include_bytes!("../assets/bookmark.svg"),
            "pencil" => include_bytes!("../assets/pencil.svg"),
            "info" => include_bytes!("../assets/info.svg"),
            "circle-alert" => include_bytes!("../assets/circle-alert.svg"),
            "folder" => include_bytes!("../assets/folder.svg"),
            "grid-2x2" => include_bytes!("../assets/grid-2x2.svg"),
            "hard-drive" => include_bytes!("../assets/hard-drive.svg"),
            "house" => include_bytes!("../assets/house.svg"),
            "image" => include_bytes!("../assets/image.svg"),
            "link" => include_bytes!("../assets/link.svg"),
            "list" => include_bytes!("../assets/list.svg"),
            "lock" => include_bytes!("../assets/lock.svg"),
            "menu" => include_bytes!("../assets/menu.svg"),
            "panel-left" => include_bytes!("../assets/panel-left.svg"),
            "video" => include_bytes!("../assets/video.svg"),
            "music" => include_bytes!("../assets/music.svg"),
            "plus" => include_bytes!("../assets/plus.svg"),
            "refresh-cw" => include_bytes!("../assets/refresh-cw.svg"),
            "search" => include_bytes!("../assets/search.svg"),
            "settings" => include_bytes!("../assets/settings.svg"),
            "x" => include_bytes!("../assets/x.svg"),
            // The icons both apps have, by freedesktop's names.
            _ => return skaera::widgets::icons::Assets.load(path),
        };
        Ok(Some(bytes.into()))
    }
    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}
// One elevation for every floating surface, the window's frame included.
pub fn floating_shadow() -> BoxShadow {
    BoxShadow {
        color: Hsla::black().opacity(if light() { 0.12 } else { 0.18 }),
        offset: point(px(0.), px(2.)),
        blur_radius: px(8.),
        spread_radius: px(0.),
    }
}

// Captions share a definite text width so shaping can place an ellipsis before
// the preview edge, including names with no whitespace.
pub fn caption_overflow(name: &str, suffix: Option<&str>) -> SharedString {
    suffix
        .filter(|suffix| name.ends_with(suffix))
        .map(|suffix| format!("…{suffix}").into())
        .unwrap_or_else(|| "…".into())
}
/// A file name under its frame in the grid (`width` wide: the frame's
/// width at the current zoom) or beside it in the list.
pub fn filename_caption(name: String, list: bool, suffix: Option<String>, width: f32) -> Div {
    let overflow = caption_overflow(&name, suffix.as_deref());
    // One shaped text run with a custom truncation suffix. Splitting the stem
    // into a shrinking flex child lets layout clip it before shaping can ellipsize.
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .when(list, |el| el.flex_1())
        .when(!list, |el| el.w(px(width)).flex_none().text_center())
        // List names read at body size, like the rows they fill.
        .text_size(if list {
            skaera::widgets::text::BODY.px()
        } else {
            skaera::widgets::text::SECONDARY.px()
        })
        .line_height(px(if list { BODY_LINE } else { SECONDARY_LINE }))
        .text_overflow(TextOverflow::Truncate(overflow))
        .child(name)
}

/// How far a header's edge stays in from the sides of what it lies over:
/// the window's outline, and a dialog's, is a faint see-through line drawn
/// over everything, so an edge running under it darkened it there.
pub const EDGE_CLEAR: f32 = 1.;
/// How strong the edge under a header is with its content scrolled `depth`
/// points: rising smoothly over the first 24, and gone exactly at the top.
/// The file view, Recent, Browse and the sidebar share it, as their
/// toolbar views' shadow strength (`EdgeShadow::Strength`).
pub fn header_edge(depth: f32) -> f32 {
    let t = (depth / 24.).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Decorative media marker: the file tile remains the only activation target.
pub fn video_marker(size: f32) -> Div {
    div()
        .size(px(size))
        .rounded_full()
        .bg(rgba(PLAY_SURFACE()))
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(size * 0.5)).child(play_glyph()))
}

/// The play triangle, drawn as a shape from Lucide's play icon's outline. An
/// SVG icon is drawn a whole number of pixels wide, on whole pixels: as a
/// press scaled the tile, the round backing shrank smoothly while the icon
/// stepped a pixel at a time inside it, a jitter that showed most on small
/// tiles. A shape scales with its circle.
fn play_glyph() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, w, _| {
            let unit = f32::from(bounds.size.width) / 24.;
            let at = |x: f32, y: f32| bounds.origin + point(px(x * unit), px(y * unit));
            let r = point(px(1.3 * unit), px(1.3 * unit));
            let mut play = PathBuilder::fill();
            play.move_to(at(7., 4.8));
            play.cubic_bezier_to(at(9.1, 3.7), at(7., 3.7), at(8.2, 3.1));
            play.line_to(at(20.1, 10.9));
            play.arc_to(r, px(0.), false, true, at(20.1, 13.1));
            play.line_to(at(9.1, 20.3));
            play.arc_to(r, px(0.), false, true, at(7., 19.2));
            play.close();
            if let Ok(path) = play.build() {
                w.paint_path(path, rgb(PLAY_INK()));
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::cols;
    #[test]
    fn a_pressed_icon_scales_smoothly_with_its_frame() {
        // Where the transform puts a device point.
        let apply = |m: &skaera::TransformationMatrix, x: f32| {
            m.rotation_scale[0][0] * x + m.translation[0]
        };
        let rest = 80.;
        let frame = skaera::point(200.3f32, 120.);
        // Laid out at rest, the icon's centre falls between pixels, as at a
        // fractional scale; Skaera draws it on whole pixels there.
        let laid: f32 = 160.4;
        let resting = (laid - rest / 2.).round() + rest / 2.;
        let mut last: Option<f32> = None;
        // A press, in small steps: the icon's centre moves with the frame.
        for step in 0..=300 {
            let press = 1. - step as f32 * 0.0003;
            let centre = frame.x + press * (laid - frame.x);
            let m = super::press_transform(skaera::point(centre, 50.), frame, rest, press);
            let left = (centre - rest / 2.).round();
            let (l, r) = (apply(&m, left), apply(&m, left + rest));
            // At exactly the press's size, around its resting place scaled.
            assert!((r - l - rest * press).abs() < 1e-3);
            let drawn = (l + r) / 2.;
            assert!((drawn - (frame.x + press * (resting - frame.x))).abs() < 1e-3);
            // Never a jump between one step and the next.
            if let Some(last) = last {
                assert!((drawn - last).abs() < 0.05, "{press}: {last} to {drawn}");
            }
            last = Some(drawn);
        }
        // At rest, untouched: crisp, on whole pixels.
        assert!(
            super::press_transform(skaera::point(100., 50.), frame, rest, 1.)
                == skaera::TransformationMatrix::unit()
        );
    }
    #[test]
    fn an_icon_resting_halfway_between_pixels_never_jumps_when_pressed() {
        let apply = |m: &skaera::TransformationMatrix, y: f32| {
            m.rotation_scale[1][1] * y + m.translation[1]
        };
        // An odd-sized icon whose top edge, at rest, lies exactly halfway
        // between pixels: Skaera rounds it up. Worked back from a press, the
        // same place came out a hair below halfway and rounded down, a
        // whole pixel out, so the icon jumped as a press began and ended.
        for (rest, laid, frame) in [(37f32, 81f32, 90.5f32), (37., 81., 61.25), (33., 70.5, 99.)] {
            let place = |centre: f32, press: f32| {
                let m = super::press_transform(
                    skaera::point(50., centre),
                    skaera::point(50., frame),
                    rest,
                    press,
                );
                let top = (centre - rest / 2.).round();
                (apply(&m, top) + apply(&m, top + rest)) / 2.
            };
            let mut last = place(laid, 1.);
            for step in 1..=400 {
                let press = 1. - step as f32 * 0.0001;
                let now = place(frame + press * (laid - frame), press);
                assert!(
                    (now - last).abs() < 0.05,
                    "{rest} {laid}: {press}: {last} to {now}"
                );
                last = now;
            }
        }
    }
    #[test]
    fn narrowing_the_window_never_adds_a_column() {
        for tile in [
            super::TILE * 0.5,
            super::TILE,
            super::TILE * 1.5,
            super::TILE * 2.,
        ] {
            let mut last = usize::MAX;
            for width in (240..1600).rev() {
                let n = super::window_cols(width as f32, tile);
                assert!(n <= last, "{tile}: {n} columns at {width}, {last} wider");
                last = n;
            }
        }
    }
    #[test]
    fn compact_columns() {
        for (w, side, expected) in [
            (320., false, 1),
            (390., false, 2),
            (600., true, 2),
            (768., true, 3),
            (1024., true, 4),
            (1440., true, 6),
        ] {
            assert_eq!(cols(w, side, super::TILE), expected)
        }
    }
}

#[cfg(test)]
mod archive_tests {
    use std::ffi::OsStr;
    #[test]
    fn archives_are_drawn_as_archives_and_their_drag_image_parses() {
        use crate::file_types::archive_art;
        for name in [
            "photos.zip",
            "backup.tar.zst",
            "src.tar.gz",
            "a.7z",
            "b.RAR",
        ] {
            assert!(archive_art(OsStr::new(name)), "{name}");
        }
        // Packages, disk images and comic books keep their own tiles.
        for name in [
            "app.apk",
            "pkg.deb",
            "disk.iso",
            "comic.cbz",
            "notes.txt",
            "Folder",
        ] {
            assert!(!archive_art(OsStr::new(name)), "{name}");
        }
        // Zipping, the pull closes left to right; unzipping, it opens right
        // to left. Teeth to its left are closed either way, as on a real zip.
        // A closed archive parks the pull where zipping ends and unzipping
        // starts, so it never jumps as a job begins or finishes.
        assert_eq!(super::pull_at(None), 113.);
        assert_eq!(super::pull_at(None) + 5., super::ZIP_END - 2.);
        assert_eq!(super::pull_at(Some((0., false))), 16.);
        assert_eq!(super::pull_at(Some((1., false))), super::pull_at(None));
        assert_eq!(super::pull_at(Some((0., true))), super::pull_at(None));
        assert_eq!(super::pull_at(Some((1., true))), 16.);
        assert_eq!(super::pull_at(Some((0.5, true))), 64.5);
        // In the folders' colours, whichever they are.
        for family in &super::ACCENT_FOLDERS {
            for palette in [&family.dark, &family.light] {
                let svg = super::archive_svg(palette);
                assert!(svg.contains(&format!("#{:06x}", palette.front)));
                assert!(resvg::usvg::Tree::from_data(svg.as_bytes(), &Default::default()).is_ok());
            }
        }
    }
}
#[cfg(test)]
mod icon_tests {
    /// Outline icons share one stroke weight, so the toolbar, sidebar, menus
    /// and folders read alike; the window buttons follow GNOME's own on their
    /// 16-point grid.
    #[test]
    fn outline_icons_share_one_stroke_weight() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".svg") {
                continue;
            }
            let svg = std::fs::read_to_string(&path).unwrap();
            for width in svg.split("stroke-width=\"").skip(1) {
                assert!(
                    width.starts_with("2.25\""),
                    "{name}: stroke-width={width:.8}"
                );
                checked += 1;
            }
        }
        assert!(checked > 50, "{checked} strokes");
    }
}
#[cfg(test)]
mod accent_tests {
    fn luminance(c: u32) -> f32 {
        let lin = |v: u32| {
            let c = v as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c >> 16 & 255) + 0.7152 * lin(c >> 8 & 255) + 0.0722 * lin(c & 255)
    }
    fn contrast(a: u32, b: u32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// GNOME's accents: blue, teal, green, yellow, orange, red, pink, purple, slate.
    const ACCENTS: [u32; 9] = [
        0x3584e4, 0x2190a4, 0x3a944a, 0xc88800, 0xed5b00, 0xe62d42, 0xd56199, 0x9141ac, 0x6f8396,
    ];
    #[test]
    fn a_faded_folder_stays_solid_and_is_made_once() {
        let palette = &super::ACCENT_FOLDERS[0].dark;
        let faded = super::faded_palette(palette, 0x3a3a3a, 0.5);
        // Each colour halfway into the backdrop, opaque, so no layer of the
        // folder shows through the next.
        assert_eq!(faded.front, super::blend(0x3a3a3a, palette.front, 0.5));
        assert_eq!(faded.back, super::blend(0x3a3a3a, palette.back, 0.5));
        assert_eq!(faded.band, super::blend(0x3a3a3a, palette.band, 0.5));
        // Only its pictures fade by opacity, on the solid tray.
        assert_eq!(faded.pictures, 0.5);
        assert!(std::ptr::eq(
            faded,
            super::faded_palette(palette, 0x3a3a3a, 0.5)
        ));
        assert!(!std::ptr::eq(
            faded,
            super::faded_palette(palette, 0x101010, 0.5)
        ));
    }
    // Skaera's test harness exists only with its test support.
    #[cfg(feature = "ui-tests")]
    #[skaera::test]
    fn folder_tab_lines_up_with_the_body_and_shows_behind_its_round_corner(
        cx: &mut skaera::TestAppContext,
    ) {
        use super::*;
        let palette = &ACCENT_FOLDERS[0].dark;
        let art = folder_silhouette_svg(palette);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117">{art}</svg>"#
        );
        let pixels = cx.update(|cx| raster_svg_bgra(&svg, 1., cx)).unwrap();
        let opaque = |colour: u32| {
            let [b, g, r, _] = colour.to_le_bytes();
            [b, g, r, 255]
        };
        assert_eq!(pixels.get_pixel(0, 15).0, opaque(palette.back));
        assert_eq!(pixels.get_pixel(2, 17).0, opaque(palette.back));
        assert_eq!(pixels.get_pixel(20, 17).0, opaque(palette.front));
        assert_eq!(pixels.get_pixel(2, 30).0, opaque(palette.front));
        assert_eq!(pixels.get_pixel(58, 15).0[3], 0);
    }
    #[test]
    fn file_placeholders_stand_apart_from_the_selection() {
        use skaera::rgb;
        let over = |tint: skaera::Rgba, under: u32| {
            let under = rgb(under);
            let mix = |t: f32, u: f32| ((t * tint.a + u * (1. - tint.a)) * 255.).round() as u32;
            mix(tint.r, under.r) << 16 | mix(tint.g, under.g) << 8 | mix(tint.b, under.b)
        };
        // An unknown file's placeholder, in the dark and the light theme.
        for (inset, main, selected) in [
            (0x1c1c1c, 0x101010, 0x3a3a3a),
            (0xf0f0f0, 0xfafafa, 0xdadada),
        ] {
            let fill = rgb(inset);
            let hue = rgb(0x8592a3);
            let fill = skaera::Rgba {
                r: fill.r + (hue.r - fill.r) * 0.28,
                g: fill.g + (hue.g - fill.g) * 0.28,
                b: fill.b + (hue.b - fill.b) * 0.28,
                a: 1.,
            };
            let tint = super::tint_over(fill, rgb(main));
            let plain = over(tint, main);
            let opaque = over(fill, main);
            // Unchanged on the window's background...
            for shift in [16, 8, 0] {
                assert!((plain >> shift & 255).abs_diff(opaque >> shift & 255) <= 1);
            }
            // ...and clear of the selection, which the opaque fill matched.
            assert!(contrast(opaque, selected) < 1.1);
            assert!(
                contrast(over(tint, selected), selected) >= 1.25,
                "{:06x}",
                over(tint, selected)
            );
        }
    }
    #[test]
    fn accent_families_match_desktop_and_custom_hues_with_contrast_in_both_themes() {
        for (index, accent) in ACCENTS.into_iter().enumerate() {
            assert_eq!(
                skaera::widgets::style::accent_family(accent),
                index,
                "{accent:06x}"
            );
        }
        for (accent, family) in [(0x2828a0, 0), (0x42c3b6, 1), (0xc58fbe, 7), (0x999999, 8)] {
            assert_eq!(
                skaera::widgets::style::accent_family(accent),
                family,
                "{accent:06x}"
            );
        }
        for family in &super::ACCENT_FOLDERS {
            assert_eq!(family.light.emblem, family.light.band_emblem);
            assert!(contrast(family.light.cell, family.light.emblem) >= 3.);
            for (palette, background, selected) in [
                (&family.dark, 0x101010, 0x3a3a3a),
                (&family.light, 0xfafafa, 0xdadada),
            ] {
                assert!(contrast(palette.front, background) >= 3.);
                assert!(contrast(palette.front, selected) >= 3.);
                assert_ne!(palette.band_emblem, 0xffffff);
                assert!(contrast(palette.band, palette.band_emblem) >= 3.);
                assert!(luminance(palette.front) > luminance(palette.back));
                assert!(luminance(palette.cell) > luminance(palette.front));
            }
        }
    }

    #[skaera::test]
    fn highlights_stay_neutral_across_desktop_accents(cx: &mut skaera::TestAppContext) {
        for accent in ACCENTS {
            cx.update(|cx| super::set_scheme(false, accent, cx));
            // Highlights stay neutral whatever the accent.
            assert_eq!(super::FILE_SELECTED(), 0x2b2b2b);
            // A drag resting on a folder fills it in Skaera's grey, and
            // blinks a lighter grey.
            let style = skaera::widgets::Style::current();
            let spring =
                |lit| skaera::Rgba::from(skaera::widgets::collections::spring_colour(lit, &style));
            assert_eq!(spring(false), skaera::rgb(super::FILE_SELECTED()));
            let blink = spring(true);
            assert!((blink.r - blink.g).abs() < 1e-3 && (blink.g - blink.b).abs() < 1e-3);
            assert_ne!(blink, spring(false));
            // A long press's ring is the focus ring's accent.
            let ring = super::focus_ring_colour(1.);
            assert_eq!(ring, skaera::Rgba::from(style.accent));
            assert_eq!(super::focus_ring_colour(0.).a, 0.);

            // The knob of a switch that's on is a pale tint of the accent
            // controls are drawn in (the desktop's, muted).
            let control_accent = skaera::widgets::style::muted_accent(accent, super::light());
            let style = skaera::widgets::Style::for_scheme("Inter".into(), super::light(), accent);
            assert_eq!(
                style.knob_on,
                skaera::Hsla::from(skaera::rgb(super::blend(0xffffff, control_accent, 0.14)))
            );
            let knob = super::blend(0xffffff, control_accent, 0.14);
            assert!(knob != 0xffffff && luminance(knob) > 0.75, "{knob:06x}");
            // White text on an accent button, as in GNOME, stays readable.
            let button = control_accent;
            assert!(contrast(button, 0xffffff) >= 2.8, "{button:06x}");
        }
    }
}
#[cfg(test)]
mod pill_tests {
    #[test]
    fn every_category_has_a_valid_vector_asset() {
        use skaera::AssetSource;
        for (key, _) in aera_core::type_accents::ACCENTS {
            let glyph = crate::file_types::icon(key);
            let bytes = super::Assets.load(glyph).unwrap().unwrap();
            assert!(
                resvg::usvg::Tree::from_data(&bytes, &Default::default()).is_ok(),
                "{key}: {glyph}"
            );
        }
    }
    #[test]
    fn text_contrast_survives_the_lightest_possible_backdrop() {
        fn linear(c: f32) -> f32 {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        fn luminance(c: skaera::Rgba) -> f32 {
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
        }
        use skaera::widgets::feedback::badge::{PICTURE_TEXT, picture_fill};
        // The type tag over a picture is Skaera's; its tint is each type's
        // own colour.
        for (label, _) in aera_core::type_accents::ACCENTS {
            let c = skaera::Rgba::from(picture_fill(skaera::rgb(
                aera_core::file_types::type_color(label),
            )));
            let bg = skaera::Rgba {
                r: c.r * c.a + 1. - c.a,
                g: c.g * c.a + 1. - c.a,
                b: c.b * c.a + 1. - c.a,
                a: 1.,
            };
            assert!(
                (luminance(skaera::rgb(PICTURE_TEXT)) + 0.05) / (luminance(bg) + 0.05) >= 4.5,
                "{label}"
            );
        }
    }
}

/// A folder's colours, all flat: the back with its tab, the front flap, and
/// its icon band.
pub struct FolderPalette {
    /// The tab, a shade darker than the body it rises from.
    pub back: u32,
    /// The body.
    pub front: u32,
    /// The cells of files and folders without a picture among the folder's
    /// contents.
    pub cell: u32,
    pub band: u32,
    /// The standard-folder icon on an empty folder, and the cells' icons.
    pub emblem: u32,
    pub band_emblem: u32,
    /// How much of the pictures in its tray shows: less than all of it for a
    /// folder faded as a whole, as a cut one is.
    pub pictures: f32,
}
struct FolderAccent {
    dark: FolderPalette,
    light: FolderPalette,
}

impl FolderAccent {
    const fn new(dark: u32, light: u32) -> Self {
        Self {
            dark: Self::palette(dark, false),
            light: Self::palette(light, true),
        }
    }

    const fn palette(front: u32, light: bool) -> FolderPalette {
        let emblem = folder_tone(front, 0, if light { 75 } else { 53 });
        // Light mode shares one ink between its preview glyphs and emblem.
        // Lift the band a little so the darker ink still reads at small sizes.
        let (band, band_emblem) = if light {
            (folder_tone(front, 255, 7), emblem)
        } else {
            (folder_tone(front, 0, 7), folder_tone(front, 0, 72))
        };
        FolderPalette {
            back: folder_tone(front, 0, 14),
            front,
            cell: folder_tone(front, 255, 12),
            band,
            emblem,
            band_emblem,
            pictures: 1.,
        }
    }
}

const fn folder_tone(colour: u32, endpoint: u32, amount: u32) -> u32 {
    let mut result = 0;
    let mut shift = 0;
    while shift < 24 {
        let channel = (colour >> shift) & 255;
        let mixed = (channel * (100 - amount) + endpoint * amount + 50) / 100;
        result |= mixed << shift;
        shift += 8;
    }
    result
}

// Desktop hue anchors and the dark/light folder bodies they select.
// The first is the default accent and the last is the low-saturation match.
// They are the shared muted accents (`skaera::widgets::style::ACCENTS`).
static ACCENT_FOLDERS: [FolderAccent; 9] = {
    let mut folders = [const { FolderAccent::new(0, 0) }; 9];
    let mut i = 0;
    while i < folders.len() {
        let family = skaera::widgets::style::ACCENTS[i];
        folders[i] = FolderAccent::new(family.dark, family.light);
        i += 1;
    }
    folders
};

/// The nearest accent family, in the shade tuned for the current theme.
pub fn accent_palette() -> &'static FolderPalette {
    let family = &ACCENT_FOLDERS[skaera::widgets::style::accent_family(accent())];
    if light() { &family.light } else { &family.dark }
}
/// A palette faded into `backdrop`, `shown` of each colour left: a folder
/// drawn with it looks faded as a whole while staying solid. Faded with
/// opacity, each layer showed through the next, the back and papers through
/// the flap.
pub fn faded_palette(
    palette: &'static FolderPalette,
    backdrop: u32,
    shown: f32,
) -> &'static FolderPalette {
    // In 64 steps: a fade that's animating (a dragged tile dimming) asks
    // for a handful, not a new palette every frame.
    let shown = (shown * 64.).round() / 64.;
    type Key = (usize, u32, u32);
    static MADE: std::sync::Mutex<Vec<(Key, &'static FolderPalette)>> =
        std::sync::Mutex::new(Vec::new());
    let key = (
        palette as *const FolderPalette as usize,
        backdrop,
        shown.to_bits(),
    );
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, faded)) = made.iter().find(|(k, _)| *k == key) {
        return faded;
    }
    // A handful at a time: the folder colours by two backdrops and themes.
    if made.len() >= 64 {
        made.clear();
    }
    let fade = |colour: u32| blend(backdrop, colour, shown);
    let faded: &'static FolderPalette = Box::leak(Box::new(FolderPalette {
        back: fade(palette.back),
        front: fade(palette.front),
        cell: fade(palette.cell),
        band: fade(palette.band),
        emblem: fade(palette.emblem),
        band_emblem: fade(palette.band_emblem),
        pictures: palette.pictures * shown,
    }));
    made.push((key, faded));
    faded
}
/// The body's top edge, where the tab rises from it, in the 144 x 117
/// folder's units.
pub const FOLDER_BODY_TOP: f32 = 16.;
/// The folder's shape, its tab and its body, as a drag card's
/// ([`skaera::widgets::CardPart`]), at `scale` times the 144 x 117 folder:
/// its shadow follows them, not the box around them. Matches
/// [`folder_silhouette_svg`].
pub fn folder_parts(scale: f32) -> [skaera::widgets::CardPart; 2] {
    let part = |x: f32, y: f32, width: f32, height: f32, radius: f32| skaera::widgets::CardPart {
        x: x * scale,
        y: y * scale,
        width: width * scale,
        height: height * scale,
        radius: radius * scale,
    };
    [
        part(0., 2., 58., 31., 10.),
        part(0., FOLDER_BODY_TOP, 144., 117. - FOLDER_BODY_TOP, 16.),
    ]
}
/// The tab shares the body's left edge and extends behind its upper-left
/// curve. The grid and native drag image use the same artwork.
pub fn folder_silhouette_svg(palette: &FolderPalette) -> String {
    let FolderPalette { back, front, .. } = palette;
    format!(
        r##"<path d="M0 33V12A10 10 0 0 1 10 2H48A10 10 0 0 1 58 12V33Z" fill="#{back:06x}"/><rect y="{FOLDER_BODY_TOP}" width="144" height="101" rx="16" fill="#{front:06x}"/>"##
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FolderArtKey {
    back: u32,
    front: u32,
    scale: u8,
}

#[derive(Default)]
struct FolderArtCache(VecDeque<(FolderArtKey, Arc<RenderImage>)>);
impl Global for FolderArtCache {}

/// Render the tab and flap before applying the tile's opacity. Otherwise,
/// the flap goes translucent separately and the tab shows through it.
fn paint_folder_shape(
    palette: &FolderPalette,
    bounds: Bounds<Pixels>,
    w: &mut Window,
    cx: &mut App,
) {
    let width = f32::from(bounds.size.width) * w.scale_factor();
    let key = FolderArtKey {
        back: palette.back,
        front: palette.front,
        scale: if width <= 288. { 2 } else { 4 },
    };
    let cached = cx.try_global::<FolderArtCache>().and_then(|cache| {
        cache
            .0
            .iter()
            .find(|(cached_key, _)| *cached_key == key)
            .map(|(_, image)| image.clone())
    });
    let image = if let Some(image) = cached {
        image
    } else {
        let silhouette = folder_silhouette_svg(palette);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117">{silhouette}</svg>"#
        );
        let Some(pixels) = raster_svg_bgra(&svg, f32::from(key.scale), cx) else {
            return;
        };
        let image = Arc::new(RenderImage::new([image::Frame::new(pixels)]));
        let cache = &mut cx.default_global::<FolderArtCache>().0;
        let evicted = if cache.len() >= 16 {
            cache.pop_front()
        } else {
            None
        };
        cache.push_back((key, image.clone()));
        // A sprite already used by this frame must survive until after paint.
        if let Some((_, evicted)) = evicted {
            cx.defer(move |cx| cx.drop_image(evicted, None));
        }
        image
    };
    let _ = w.paint_image(bounds, Corners::default(), image, 0, false);
}

/// Rasterize SVG artwork into the straight BGRA pixels Skaera expects.
pub fn raster_svg_bgra(svg: &str, scale: f32, cx: &App) -> Option<image::RgbaImage> {
    let pixmap = cx
        .svg_renderer()
        .render_pixmap(svg.as_bytes(), SvgSize::ScaleFactor(scale))
        .ok()?;
    let mut bytes = pixmap.data().to_vec();
    for p in bytes.as_chunks_mut::<4>().0 {
        if p[3] != 0 {
            for i in 0..3 {
                p[i] = ((u32::from(p[i]) * 255) / u32::from(p[3])).min(255) as u8;
            }
        }
        p.swap(0, 2);
    }
    image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), bytes)
}
/// The band along a populated standard folder's bottom and its emblem size.
pub const FOLDER_BAND_HEIGHT: f32 = 18.;
pub const FOLDER_BAND_EDGE: f32 = 14.;
/// The folder, drawn in the 144 x 117 frame it fills.
pub fn folder_art(palette: &'static FolderPalette) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| paint_folder_shape(palette, bounds, w, cx),
    )
    .absolute()
    .inset_0()
}

/// A file's frame at `zoom`: width, height and corner radius, in whole
/// points. The grid's is 144 x 117 at 100%; at 75%, 125% and 150% its height
/// fell between pixels and shifted everything under it by half a pixel.
pub fn frame_size(list: bool, zoom: f32) -> (f32, f32, f32) {
    let (w, h, r) = if list {
        (36., 29.25, 4.5)
    } else {
        (144., 117., 18.)
    };
    ((w * zoom).round(), (h * zoom).round(), r * zoom)
}

/// The zip's track, teeth, pull and the pull's hole: shades of the front.
fn archive_zip(front: u32) -> (u32, u32, u32, u32) {
    // On a dark folder (the dark theme's grey), a pull darker still all but
    // disappeared: there it is lighter than the body, its hole darker.
    let level = ((front >> 16 & 255) + (front >> 8 & 255) + (front & 255)) / 3;
    let (pull, hole) = if level < 0x50 {
        (blend(front, 0xffffff, 0.2), blend(front, 0, 0.35))
    } else {
        (blend(front, 0, 0.32), blend(front, 0xffffff, 0.3))
    };
    (
        blend(front, 0, 0.22),
        blend(front, 0xffffff, 0.25),
        pull,
        hole,
    )
}
/// An archive, drawn in the 144 x 117 frame it fills, in the folders'
/// colours and shape, with a fine zip across the top of its body and its pull
/// hanging down. Laid out on whole points at the resting scale, as folders
/// are.
pub fn archive_art(palette: &'static FolderPalette, rest: Option<f32>) -> impl IntoElement {
    archive_drawing(palette, rest, None)
}
/// An archive being made or extracted, its zip at `progress` (0 to 1): the
/// pull travels left to right closing the teeth behind it, or right to left
/// opening them. Teeth left of the pull are always closed, as on a real zip.
pub fn zipping_art(
    palette: &'static FolderPalette,
    rest: Option<f32>,
    progress: f32,
    opening: bool,
) -> impl IntoElement {
    archive_drawing(palette, rest, Some((progress.clamp(0., 1.), opening)))
}
/// The zip runs from 14 to here, a little in from the folder's right edge.
const ZIP_END: f32 = 120.;
/// Where the pull sits along the zip, from 16 to 113, its right edge then at
/// the zip's end. A closed archive rests it there, where zipping ends and
/// unzipping starts: at rest and in motion the zip looks the same, and the
/// pull never jumps as a job begins or finishes.
fn pull_at(zip: Option<(f32, bool)>) -> f32 {
    const REST: f32 = ZIP_END - 7.;
    match zip {
        None => REST,
        Some((progress, false)) => 16. + progress * (REST - 16.),
        Some((progress, true)) => REST - progress * (REST - 16.),
    }
}
fn archive_drawing(
    palette: &'static FolderPalette,
    rest: Option<f32>,
    zip: Option<(f32, bool)>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, cx| {
            let scale = f32::from(bounds.size.width) / 144.;
            let q = move |v: f32| folder_point(v, scale, rest);
            let at = |x: f32, y: f32| bounds.origin + point(px(q(x)), px(q(y)));
            let rect = |x: f32, y: f32, width: f32, height: f32| {
                Bounds::new(
                    at(x, y),
                    size(px(q(x + width) - q(x)), px(q(y + height) - q(y))),
                )
            };
            let fill = |w: &mut Window, b: Bounds<Pixels>, radius: f32, colour: u32| {
                w.paint_quad(quad(
                    b,
                    px(radius * scale),
                    rgb(colour),
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ))
            };
            paint_folder_shape(palette, bounds, w, cx);
            // The zip: a thin track with fine teeth, and its pull.
            let (track, teeth, pull, hole) = archive_zip(palette.front);
            fill(w, rect(14., 27., ZIP_END - 14., 6.), 3., track);
            // Closed, the teeth are one interlocked strip down the middle of
            // the track; open, two thin rails along its edges. Clean at any
            // size, where single teeth came out as uneven dots.
            let at_pull = pull_at(zip);
            // The pull glides exactly with the work, one rigid shape: each
            // part's width is fixed to whole device pixels and centred on
            // the same point, so the parts never shift against each other.
            // Heights stay on whole points.
            let device = w.scale_factor();
            let snap = |v: f32| (v * device).round() / device;
            let centre = at_pull * scale;
            let exact = |width: f32, y: f32, height: f32| {
                let width = snap(width * scale);
                Bounds::new(
                    bounds.origin + point(px(centre - width / 2.), px(q(y))),
                    size(px(width), px(q(y + height) - q(y))),
                )
            };
            // The teeth, each on whole points: interlocked behind the pull,
            // parted to the track's edges ahead of it.
            let mut x = 16.;
            while x + 4. <= ZIP_END - 2. {
                if x + 4. <= at_pull {
                    fill(w, rect(x, 28., 2., 2.), 0.6, teeth);
                    fill(w, rect(x + 2., 30., 2., 2.), 0.6, teeth);
                } else {
                    fill(w, rect(x, 27., 2., 1.5), 0.6, teeth);
                    fill(w, rect(x + 2., 31.5, 2., 1.5), 0.6, teeth);
                }
                x += 4.;
            }
            fill(w, exact(10., 26., 8.), 2.5, pull);
            fill(w, exact(7., 32., 13.), 3.5, pull);
            fill(w, exact(3., 38., 4.), 1.5, hole);
        },
    )
    .absolute()
    .inset_0()
}
/// The archive as an SVG, for its drag image.
pub fn archive_svg(palette: &FolderPalette) -> String {
    let front = palette.front;
    let silhouette = folder_silhouette_svg(palette);
    let (track, teeth, pull, hole) = archive_zip(front);
    let mut teeth_svg = String::new();
    let mut x = 16.;
    while x + 4. <= ZIP_END - 2. {
        teeth_svg += &format!(
            r##"<rect x="{x}" y="28" width="2" height="2" rx="0.6" fill="#{teeth:06x}"/><rect x="{}" y="30" width="2" height="2" rx="0.6" fill="#{teeth:06x}"/>"##,
            x + 2.
        );
        x += 4.;
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117">{silhouette}<rect x="14" y="27" width="106" height="6" rx="3" fill="#{track:06x}"/>{teeth_svg}<rect x="108" y="26" width="10" height="8" rx="2.5" fill="#{pull:06x}"/><rect x="109.5" y="32" width="7" height="13" rx="3.5" fill="#{pull:06x}"/><rect x="111.5" y="38" width="3" height="4" rx="1.5" fill="#{hole:06x}"/></svg>"##
    )
}

/// A point `v` of the 144 x 117 folder drawn at `scale`: on a whole point at
/// the resting scale, when there is one, and scaled from there with a press.
pub fn folder_point(v: f32, scale: f32, rest: Option<f32>) -> f32 {
    match rest {
        Some(rest) => (v * rest).round() * scale / rest,
        None => v * scale,
    }
}

/// Paints its child moved onto whole device pixels. Layout puts things at
/// fractional positions (shared column widths, smooth scrolling), where
/// edges falling across a pixel soften into faint lines. For something whose
/// own position stays put while what is inside it animates.
pub struct Snapped(AnyElement);
pub fn snapped(child: impl IntoElement) -> Snapped {
    Snapped(child.into_any_element())
}
impl IntoElement for Snapped {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Snapped {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let scale = window.scale_factor();
        let snap = |v: Pixels| {
            let v = f32::from(v);
            px((v * scale).round() / scale - v)
        };
        let offset = point(snap(bounds.origin.x), snap(bounds.origin.y));
        window.with_element_offset(offset, |window| self.0.prepaint(window, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx)
    }
}
#[cfg(test)]
mod icon_name_tests {
    use super::Assets;
    use skaera::AssetSource;
    /// Every icon drawn by name is one Aera ships: one it doesn't is drawn
    /// as nothing, as the back button's chevron was.
    #[test]
    fn every_icon_named_in_the_source_ships() {
        let mut missing = Vec::new();
        for path in super::source_files() {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for call in ["icon(\"", "frame_icon(\""] {
                for (at, _) in text.match_indices(call) {
                    let rest = &text[at + call.len()..];
                    let name = &rest[..rest.find('"').unwrap()];
                    if Assets.load(name).unwrap().is_none() {
                        missing.push(format!("{}: {name}", path.display()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "icons not shipped: {missing:?}");
    }
}
/// Every file under `src`, for the tests that read Aera's own source.
#[cfg(test)]
fn source_files() -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}
#[cfg(test)]
mod text_tests {
    /// Every glyph starts on a whole pixel, its advance rounded: one at a
    /// fraction of a pixel drew softer and lighter than its neighbours, so a
    /// word came out half bold.
    #[test]
    fn glyphs_start_on_whole_pixels() {
        // Inter Medium at 13 px: "Doc".
        let advances = [9.38, 7.85, 7.5];
        let shifts = skaera::whole_pixel_shifts(advances.into_iter());
        let mut exact = 0.;
        let mut starts = Vec::new();
        for (advance, shift) in advances.iter().zip(&shifts) {
            starts.push(exact + shift);
            exact += advance;
        }
        assert_eq!(starts, [0., 9., 17.]);
        // The line's end moves with them.
        assert!((exact + shifts[3] - 25.).abs() < 1e-4);
        // And it takes room for its glyphs' rounding, so a box clipped to
        // it never cuts the last letter, which can be drawn up to half a
        // pixel later than laid out.
        let width = skaera::laid_out_width(exact, shifts[3]);
        assert!(width >= exact + shifts[3] + 0.5, "{width}");
        assert_eq!(width, width.round());
    }
    #[test]
    fn a_family_face_is_chosen_by_the_css_rules() {
        use skaera::{FaceTraits, FontStyle, best_font_match};
        let face = |style, weight, stretch| FaceTraits {
            style,
            weight,
            stretch,
        };
        // Inter as Skaera bundles it: Regular, Medium and SemiBold, upright.
        let inter = [
            face(FontStyle::Normal, 400., 1.),
            face(FontStyle::Normal, 500., 1.),
            face(FontStyle::Normal, 600., 1.),
        ];
        let want = |weight| best_font_match(&inter, face(FontStyle::Normal, weight, 1.));
        assert_eq!(want(500.), Some(1));
        // 450: heavier up to 500 first.
        assert_eq!(want(450.), Some(1));
        // 700: heavier first; none, so the nearest lighter.
        assert_eq!(want(700.), Some(2));
        // 300: lighter first; none, so the nearest heavier.
        assert_eq!(want(300.), Some(0));
        // Italic wanted: oblique before upright; a closer stretch wins first.
        let faces = [
            face(FontStyle::Normal, 400., 1.),
            face(FontStyle::Oblique, 400., 1.),
            face(FontStyle::Italic, 400., 1.25),
        ];
        assert_eq!(
            best_font_match(&faces, face(FontStyle::Italic, 400., 1.)),
            Some(1)
        );
        assert_eq!(
            best_font_match(&[], face(FontStyle::Normal, 400., 1.)),
            None
        );
    }
    #[test]
    fn a_label_that_fits_as_laid_out_is_never_cut() {
        use skaera::px;
        // Eighteen letters ("Keyboard shortcuts"), each 7.4 wide.
        let advances = [7.4f32; 18];
        let shifts = skaera::whole_pixel_shifts(advances.into_iter());
        let exact: f32 = advances.iter().sum();
        let line = skaera::laid_out_width(exact, shifts[18]);
        // Laid out alone, each letter takes a whole pixel more than it
        // sits apart on the line: summed, the label seemed 18 px wider.
        let alone: f32 = advances
            .iter()
            .map(|&a| skaera::laid_out_width(a, skaera::whole_pixel_shifts([a].into_iter())[1]))
            .sum();
        assert!(alone >= line + 17., "{alone} {line}");
        let starts = (0..18).map(|i| (i, px(i as f32 * 7.)));
        // Room for the line as laid out: whole.
        assert_eq!(
            skaera::truncation_point(px(line), starts.clone(), px(line), px(10.)),
            None
        );
        // Less: cut where the letters and the ellipsis fit.
        let cut = skaera::truncation_point(px(line), starts, px(line - 8.), px(10.)).unwrap();
        assert!(cut as f32 * 7. + 10. < line - 8.);
        assert!((cut + 1) as f32 * 7. + 10. >= line - 8.);
    }
}
#[cfg(test)]
mod shadow_tests {
    /// A floating window's shadow fades out within the room around it: cut
    /// off while still showing, it drew a rectangle with square corners.
    #[test]
    fn the_window_shadow_fits_in_its_room() {
        let shadow = super::floating_shadow();
        // A Gaussian is gone to the eye within two blur radii.
        let reach = 2. * f32::from(shadow.blur_radius)
            + f32::from(shadow.offset.y.abs().max(shadow.offset.x.abs()))
            + f32::from(shadow.spread_radius);
        assert!(skaera::widgets::window::RESIZE_INSET >= reach, "{reach}");
    }
}
#[cfg(test)]
mod scale_tests {
    /// The views keep to the design's scales (docs/design.md): spacing on
    /// 2, 4, 8, 12, 16 and 20, colours from the themed tokens, and no dot
    /// separators in what they say.
    #[test]
    fn the_views_keep_to_the_design_scales() {
        let mut found = Vec::new();
        for path in super::source_files() {
            if path.components().any(|c| c.as_os_str() == "ui_tests") {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == "design.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            for (n, line) in text.lines().enumerate() {
                let at = format!("{name}:{}", n + 1);
                for call in [
                    ".gap(px(", ".p(px(", ".px(px(", ".py(px(", ".pt(px(", ".pb(px(", ".pl(px(",
                    ".pr(px(", ".m(px(", ".mx(px(", ".my(px(", ".mt(px(", ".mb(px(", ".ml(px(",
                    ".mr(px(",
                ] {
                    for (i, _) in line.match_indices(call) {
                        let rest = &line[i + call.len()..];
                        let value = rest.split(')').next().unwrap_or("");
                        if let Ok(v) = value.trim_end_matches('.').parse::<f32>()
                            && ![0., 1., 2., 4., 8., 12., 16., 20.].contains(&v)
                        {
                            found.push(format!("{at}: spacing {value}"));
                        }
                    }
                }
                if line.contains(" · ") {
                    found.push(format!("{at}: a dot separator"));
                }
                if name != "type_accents.rs" && line.contains("rgb(0x") {
                    found.push(format!("{at}: a colour outside the tokens"));
                }
            }
        }
        assert!(found.is_empty(), "off the design's scales: {found:#?}");
    }
}
#[cfg(test)]
mod window_edge_tests {
    /// The window's outline (the widgets' frame draws it, outside the
    /// window's clip) is the edge every floating surface has: translucent,
    /// so over a colour it's a shade of that colour.
    #[test]
    fn the_window_outline_is_the_floating_edge() {
        let style =
            skaera::widgets::Style::for_scheme("Inter".into(), super::light(), super::accent());
        let (colour, alpha) = super::WINDOW_EDGE();
        assert_eq!(
            style.edge,
            skaera::Hsla::from(skaera::rgb(colour)).opacity(alpha)
        );
        assert_eq!(style.edge, super::edge_colour());
        assert!(style.edge.a < 1.);
    }
}

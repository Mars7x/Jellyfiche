/// How far the pointer may move between press and release for it to still
/// be a click, in points: one limit for controls and files alike.
const CLICK_SLOP: f64 = 4.;
/// Whether a pointer click moved too far to count as one.
fn moved_click(e: &skaera::ClickEvent) -> bool {
    matches!(e, skaera::ClickEvent::Mouse(m) if (m.up.position - m.down.position).magnitude() >= CLICK_SLOP)
}
mod about;
pub(crate) use about::{AboutPage, page_id as about_page_id};
mod animation;
mod batch_rename;
mod compact;
mod controls;
mod directory;
mod drag;
mod header;
mod keys;
mod list;
mod menus;
mod network;
mod overlay;
mod pointed;
mod pointer;
mod recent;
mod root;
mod scroll;
mod settings;
mod tabs;
mod tiles;
mod transition;
use compact::PhoneHead;
pub(crate) use compact::{OldPage, PageSlide, RestSearch};
pub(crate) use drag::DropTarget;
#[cfg(all(test, feature = "ui-tests"))]
pub(crate) use drag::SPRING_DELAY;
pub(crate) use drag::SpringTarget;
pub(crate) use recent::RecentMotion;
pub(crate) use scroll::Scroll;
pub(crate) use settings::{FolderKind, FolderList, SettingsPage};
#[cfg(all(test, feature = "ui-tests"))]
pub(crate) use skaera::widgets::dialog::SHEET_GAP;
#[cfg(all(test, feature = "ui-tests"))]
pub(crate) use skaera::widgets::preferences::sheet_height as settings_sheet_height;
pub(crate) use tabs::{FolderTabs, TabRoom};
pub(crate) use tiles::Replacing;
pub(crate) mod item;
pub(crate) use directory::subject_picture;
pub(crate) mod select_mode;
mod sidebar;
mod split;

use header::HeaderRoom;
use transition::page_layer;

use super::*;
use design::*;
use skaera::widgets::navigation::floating_room;
use skaera::widgets::{
    EdgeShadow, NavigationPage, OverlaySplitView, PasswordEntry, RadioRow, SearchBar, SearchEntry,
    StatusPage, ToolbarView,
};

/// Skaera's toolbar view in Jellyfiche's look: its shadows Jellyfiche's header edge
/// (`edge_shadow_colour`), stopping `EDGE_CLEAR` short of the sides so they
/// never darken an outline.
fn toolbar_view(id: &'static str) -> ToolbarView {
    ToolbarView::new(id)
        .shadow_colour(edge_shadow_colour())
        .shadow_inset(EDGE_CLEAR)
}
impl Browser {
    /// The page under the header as every page is: Skaera's toolbar view,
    /// what's over the page (`over`, which keeps the page's margins) on
    /// top, and the page (which runs out over them itself) below, with the
    /// edge every header has once it has scrolled under them. A folder (or
    /// its search `results`) runs on past the window's foot, with an edge
    /// there while there's more below, and its list's column titles stay
    /// put over it. Laid in the page's margins, it runs out over them.
    fn page_view(&mut self, over: Div, page: Div, results: bool, w: &mut Window) -> Stateful<Div> {
        let folder = !self.here().recent && !(self.phone && self.browse_root);
        let edge = self.page_edge(w);
        page_frame(
            over,
            page,
            &self.tab_room,
            edge,
            folder && self.here().list && !results,
        )
    }
}

/// A page's frame (`Browser::page_view`): `edge`, how strong the header's
/// edge is, the `room` it makes at its end for a tab, and whether column
/// `titles` stay put over the page.
fn page_frame(over: Div, page: Div, room: &TabRoom, edge: f32, titles: bool) -> Stateful<Div> {
    let mut view = toolbar_view("page-view")
        .top_bar(over.px(px(MARGIN)))
        .content(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .pl(px(MARGIN))
                .pr(px(MARGIN + room.taken))
                .relative()
                .child(page)
                .children(room.panel()),
        )
        .top_shadow(EdgeShadow::Strength(edge));
    if titles {
        view = view.content_top(LIST_HEADER_H);
    }
    out_over_margins(view)
}

/// A toolbar view laid in the page's margins, running out over them as the
/// pages always ran: its width the room it's stretched to (its own is its
/// parent's, inside them).
fn out_over_margins(view: ToolbarView) -> Stateful<Div> {
    view.build(&skaera::widgets::Style::current())
        .flex_1()
        .min_h_0()
        .w_auto()
        .mx(px(-MARGIN))
}

/// What a file with a picture drags as: its frame, built from the tile the
/// grid shows (and for an icon, the icon on its glow), the same size and
/// shape as every other file's.
#[cfg(not(test))]
fn thumbnail_drag(p: &Thumbnail, entry: &Entry) -> Option<Arc<RenderImage>> {
    // RenderImage holds BGRA; the picture is built in RGBA.
    let rgba = |image: &RenderImage| {
        let size = image.size(0);
        let mut bytes = image.as_bytes(0)?.to_vec();
        for px in bytes.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        image::RgbaImage::from_raw(u32::from(size.width), u32::from(size.height), bytes)
    };
    let tile = rgba(&p.tile)?;
    let key = crate::file_types::type_key(&entry.name);
    let icon = crate::file_types::centred_art(&key)
        .then(|| rgba(&p.original))
        .flatten();
    let mut picture = jobs::drag_picture(&tile, icon.as_ref(), kind(entry) == "video");
    for px in picture.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(picture)])))
}
/// The picture a file drags as outside the window: a folder as the grid
/// draws it, with its standard-folder band and its contents' cells, their
/// pictures set in; a file as its type tile.
#[cfg(not(test))]
fn native_drag_icon(
    entry: &Entry,
    palette: &FolderPalette,
    emblem: Option<&'static str>,
    previews: &HashMap<OsString, Preview>,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    let asset = |name: &str| -> Option<String> {
        let bytes = design::Assets.load(name).ok()??;
        Some(std::str::from_utf8(&bytes).ok()?.to_owned())
    };
    let hex = |c: Rgba| {
        format!(
            "#{:02x}{:02x}{:02x}",
            (c.r * 255.).round() as u8,
            (c.g * 255.).round() as u8,
            (c.b * 255.).round() as u8
        )
    };
    // A 24-point symbol drawn `edge` points wide, centred on (x, y).
    let glyph = |name: &str, colour: u32, x: f32, y: f32, edge: f32| -> String {
        asset(name).map_or(String::new(), |symbol| {
            format!(
                r##"<g transform="translate({} {}) scale({})">{}</g>"##,
                x - edge / 2.,
                y - edge / 2.,
                edge / 24.,
                symbol.replace("currentColor", &format!("#{colour:06x}"))
            )
        })
    };
    // Pictures set into the tray after rendering: cell origin, edge, radius.
    let mut pictures = Vec::new();
    let svg = if entry.directory {
        let children: &[Entry] = match previews.get(&entry.name) {
            Some(Preview::Folder(v, ..)) => &v[..v.len().min(6)],
            _ => &[],
        };
        let full = !children.is_empty();
        let mut body = folder_silhouette_svg(palette);
        if !full {
            if let Some(symbol) = emblem {
                body += &glyph(
                    symbol,
                    palette.emblem,
                    72.,
                    (FOLDER_BODY_TOP + 117.) / 2.,
                    40.,
                );
            }
        } else {
            if let Some(symbol) = emblem {
                let band_top = 117. - FOLDER_BAND_HEIGHT;
                body += &format!(
                    r##"<path d="M0 {band_top}H144V101A16 16 0 0 1 128 117H16A16 16 0 0 1 0 101Z" fill="#{:06x}"/>"##,
                    palette.band
                );
                body += &glyph(
                    symbol,
                    palette.band_emblem,
                    72.,
                    band_top + FOLDER_BAND_HEIGHT / 2.,
                    FOLDER_BAND_EDGE,
                );
            }
            let t = Tray::fit(children.len(), emblem.is_some(), 1., Some(1.));
            for (i, child) in children.iter().enumerate() {
                let x = t.left + t.pad + (i % 3) as f32 * (t.cell + t.gap);
                let y = t.top + t.pad + (i / 3) as f32 * (t.cell + t.gap);
                let key = Path::new(&entry.name).join(&child.name);
                if let Some(Preview::Image(p)) = previews.get(key.as_os_str()) {
                    let icon =
                        crate::file_types::centred_art(&crate::file_types::type_key(&child.name));
                    pictures.push((x, y, t.cell, t.radius, p.clone(), icon));
                    continue;
                }
                body += &format!(
                    r##"<rect x="{x}" y="{y}" width="{0}" height="{0}" rx="{1}" fill="#{2:06x}"/>"##,
                    t.cell, t.radius, palette.cell
                );
                body += &glyph(
                    kind(child),
                    palette.emblem,
                    x + t.cell / 2.,
                    y + t.cell / 2.,
                    FOLDER_GLYPH_EDGE,
                );
            }
        }
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117">{body}</svg>"##
        )
    } else if crate::file_types::archive_art(&entry.name) {
        archive_svg(palette)
    } else {
        let (fill, ink) = fallback_colours(&type_label(entry));
        let symbol = asset(kind(entry))?.replace("currentColor", &hex(ink));
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117"><rect width="144" height="117" rx="18" fill="{}"/><g transform="translate(56 42.5) scale(1.333333)">{symbol}</g></svg>"##,
            hex(fill)
        )
    };
    let mut image = raster_svg_bgra(&svg, DRAG_PICTURE_SCALE, cx)?;
    // Thumbnails are stored in the same channel order as `image` now is.
    let raw = |r: &Arc<RenderImage>| {
        let size = r.size(0);
        image::RgbaImage::from_raw(
            u32::from(size.width),
            u32::from(size.height),
            r.as_bytes(0)?.to_vec(),
        )
    };
    for (x, y, edge, radius, picture, icon) in pictures {
        let k = DRAG_PICTURE_SCALE;
        let (x, y, edge, radius) = (x * k, y * k, edge * k, radius * k);
        if let Some(miniature) = raw(&picture.miniature) {
            set_rounded(&mut image, &miniature, x, y, edge, edge, radius);
        }
        // An icon's own picture over its glow, as the grid draws it.
        if icon && let Some(drawn) = raw(&picture.original) {
            // Fitted in three quarters of the cell, keeping its shape.
            let inner = edge * 0.75;
            let (w, h) = (drawn.width().max(1) as f32, drawn.height().max(1) as f32);
            let k = (inner / w).min(inner / h);
            let (fw, fh) = (w * k, h * k);
            set_rounded(
                &mut image,
                &drawn,
                x + (edge - fw) / 2.,
                y + (edge - fh) / 2.,
                fw,
                fh,
                0.,
            );
        }
    }
    Some(Arc::new(RenderImage::new([image::Frame::new(image)])))
}
/// The picture a drag of several items shows outside the window, as the
/// window draws it: the dragged item's, up to two more behind it dimmed and
/// up and to the right, and how many go as a pill on its corner. Padded the
/// same on every side, so the dragged one stays centred on the pointer.
#[cfg(not(test))]
fn stacked_drag_image(
    front: &RenderImage,
    behind: &[Arc<RenderImage>],
    count: usize,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    let raw = |r: &RenderImage| {
        let size = r.size(0);
        image::RgbaImage::from_raw(
            u32::from(size.width),
            u32::from(size.height),
            r.as_bytes(0)?.to_vec(),
        )
    };
    let front = raw(front)?;
    let behind: Vec<_> = behind.iter().filter_map(|r| raw(r)).collect();
    // Points to the picture's pixels, as it's made at the drag's size.
    let scale = front.width() as f32 / DRAG_SIZE.0;
    let label = format!(
        "{} {}",
        skaera::widgets::collections::dnd::count_text(count),
        crate::names::items_word(count)
    );
    let width = 20. + 6.9 * label.len() as f32;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="24"><rect width="{width}" height="24" rx="12" fill="#{:06x}"/><text x="{}" y="16.3" text-anchor="middle" font-family="Inter, Cantarell, sans-serif" font-weight="500" font-size="12" fill="#{:06x}">{label}</text></svg>"##,
        DRAG_LABEL(),
        width / 2.,
        TEXT(),
    );
    let badge = raster_svg_bgra(&svg, scale, cx)?;
    let stacked = jobs::stack_drag_picture(&front, &behind, Some(&badge), MAIN(), scale);
    Some(Arc::new(RenderImage::new([image::Frame::new(stacked)])))
}
/// Draws `source`, scaled to `width` x `height`, over `target` at (`x`,
/// `y`), its corners rounded to `radius` with an antialiased edge.
fn set_rounded(
    target: &mut image::RgbaImage,
    source: &image::RgbaImage,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) {
    use image::imageops::{FilterType, resize};
    let (w, h) = (width.round().max(1.) as u32, height.round().max(1.) as u32);
    let scaled = resize(source, w, h, FilterType::Triangle);
    let (x0, y0) = (x.round() as i64, y.round() as i64);
    for (sx, sy, pixel) in scaled.enumerate_pixels() {
        let (tx, ty) = (x0 + sx as i64, y0 + sy as i64);
        if tx < 0 || ty < 0 || tx >= target.width() as i64 || ty >= target.height() as i64 {
            continue;
        }
        // Distance outside the rounded rectangle, from the pixel's centre.
        let (px, py) = (sx as f32 + 0.5, sy as f32 + 0.5);
        let dx = (radius - px).max(px - (w as f32 - radius)).max(0.);
        let dy = (radius - py).max(py - (h as f32 - radius)).max(0.);
        let cover = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.);
        let alpha = pixel[3] as f32 / 255. * if radius > 0. { cover } else { 1. };
        if alpha <= 0. {
            continue;
        }
        let under = target.get_pixel_mut(tx as u32, ty as u32);
        let base = under[3] as f32 / 255.;
        let out = alpha + base * (1. - alpha);
        for c in 0..3 {
            let mixed = pixel[c] as f32 * alpha + under[c] as f32 * base * (1. - alpha);
            under[c] = (mixed / out.max(1e-6)).round() as u8;
        }
        under[3] = (out * 255.).round() as u8;
    }
}
/// Where a folder's tray of miniatures goes on a 144 x 117 folder drawn at
/// `scale`, holding `count` of them above a standard folder's band or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tray {
    pub cell: f32,
    pub gap: f32,
    pub pad: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}
impl Tray {
    /// This layout moved `p` of the way to `to`, every length eased alike.
    pub fn towards(self, to: Tray, p: f32) -> Tray {
        let mix = |a: f32, b: f32| a + (b - a) * p;
        Tray {
            cell: mix(self.cell, to.cell),
            gap: mix(self.gap, to.gap),
            pad: mix(self.pad, to.pad),
            left: mix(self.left, to.left),
            top: mix(self.top, to.top),
            width: mix(self.width, to.width),
            height: mix(self.height, to.height),
            radius: mix(self.radius, to.radius),
        }
    }
    /// Only the contents there are, in a tray pressed into the flap that
    /// fits them: one or two show larger. Laid out in whole points at the
    /// tile's resting scale (`rest`), so its edges stay sharp, then scaled
    /// with a press as one piece: rounded per frame, the tray stepped a
    /// point at a time against the smoothly scaling folder and jumped.
    pub fn fit(count: usize, band: bool, scale: f32, rest: Option<f32>) -> Self {
        // Laid out at the resting scale, in the folder art's whole points.
        let unit = rest.unwrap_or(scale);
        let whole = |v: f32| folder_point(v, unit, rest);
        let floor = |v: f32| if rest.is_some() { v.floor() } else { v };
        let (cell, gap) = match (count <= 2, band) {
            (true, false) => (whole(36.), whole(6.)),
            (true, true) => (whole(30.), whole(5.)),
            (false, false) => (whole(26.), whole(5.)),
            (false, true) => (whole(24.), whole(4.)),
        };
        let pad = whole(if band { 5. } else { 6. });
        let (cols, rows) = (count.min(3) as f32, count.div_ceil(3) as f32);
        let width = cols * cell + (cols - 1.) * gap + 2. * pad;
        let height = rows * cell + (rows - 1.) * gap + 2. * pad;
        let flap_top = whole(FOLDER_BODY_TOP);
        let flap_bottom = whole(117. - if band { FOLDER_BAND_HEIGHT } else { 0. });
        let press = scale / unit;
        Self {
            cell: cell * press,
            gap: gap * press,
            pad: pad * press,
            left: floor((144. * unit - width) / 2.) * press,
            top: floor(flap_top + (flap_bottom - flap_top - height) / 2.) * press,
            width: width * press,
            height: height * press,
            radius: whole(if count <= 2 { 8. } else { 6. }) * press,
        }
    }
}
#[cfg(test)]
mod tray_tests {
    use super::Tray;
    #[test]
    fn pictures_set_into_the_drag_image_round_their_corners() {
        let mut target = image::RgbaImage::from_pixel(40, 40, image::Rgba([10, 20, 30, 255]));
        let source = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 100, 50, 255]));
        super::set_rounded(&mut target, &source, 10., 10., 20., 20., 6.);
        // Inside, the picture; its corner is cut away to the folder below,
        // and its straight edges are whole.
        assert_eq!(target.get_pixel(20, 20).0, [200, 100, 50, 255]);
        assert_eq!(target.get_pixel(10, 10).0, [10, 20, 30, 255]);
        assert_eq!(target.get_pixel(20, 10).0, [200, 100, 50, 255]);
        assert_eq!(target.get_pixel(9, 20).0, [10, 20, 30, 255]);
        // The rounded edge blends between the two.
        let edge = target.get_pixel(11, 12).0;
        assert!(edge[0] > 10 && edge[0] < 200, "{edge:?}");
    }
    use crate::design::folder_point;
    #[test]
    fn folder_corners_fall_on_whole_points_and_scale_with_a_press() {
        // Every coordinate the folder art uses, at every zoom.
        let points = [
            0., 2., 4., 7., 9., 12., 14., 24., 27., 36., 52., 58., 63., 93., 104., 105.,
        ];
        for zoom in [0.75, 1., 1.25, 1.5, 2.] {
            for v in points
                .into_iter()
                .chain([114., 117., 132., 135., 142., 144.])
            {
                let rest = folder_point(v, zoom, Some(zoom));
                assert_eq!(rest.fract(), 0., "{v} at {zoom}");
                let pressed = folder_point(v, zoom * 0.95, Some(zoom));
                assert!((pressed - rest * 0.95).abs() < 1e-3);
            }
        }
    }
    #[test]
    fn a_changing_tray_eases_between_layouts() {
        let (two, six) = (
            Tray::fit(2, false, 1., Some(1.)),
            Tray::fit(6, false, 1., Some(1.)),
        );
        assert_eq!(two.towards(six, 0.), two);
        assert_eq!(two.towards(six, 1.), six);
        let half = two.towards(six, 0.5);
        assert_eq!(half.width, (two.width + six.width) / 2.);
        assert_eq!(half.cell, (two.cell + six.cell) / 2.);
    }
    #[test]
    fn a_pressed_tray_is_the_resting_one_scaled() {
        for zoom in [0.75, 1., 1.25, 1.5, 2.] {
            for count in 1..=6 {
                for band in [false, true] {
                    let rest = Tray::fit(count, band, zoom, Some(zoom));
                    // Whole points at rest.
                    for v in [rest.cell, rest.gap, rest.pad, rest.left, rest.top] {
                        assert_eq!(v.fract(), 0., "{rest:?}");
                    }
                    // Pressed, every length scales with the folder: nothing
                    // is rounded again, so nothing steps or jumps.
                    for press in [0.999, 0.97, 0.94] {
                        let pressed = Tray::fit(count, band, zoom * press, Some(zoom));
                        for (a, b) in [
                            (pressed.cell, rest.cell),
                            (pressed.left, rest.left),
                            (pressed.top, rest.top),
                            (pressed.width, rest.width),
                        ] {
                            assert!((a - b * press).abs() < 1e-3, "{pressed:?} {rest:?}");
                        }
                    }
                }
            }
        }
    }
}
pub(crate) fn kind(e: &Entry) -> &'static str {
    if e.directory {
        "folder"
    } else if e.link {
        "link"
    } else {
        crate::file_types::icon(&crate::file_types::type_key(&e.name))
    }
}
/// The name Properties shows: a sidebar folder, named by its full path,
/// shows its own name (or "/" for the root).
pub(crate) fn properties_title(e: &Entry) -> String {
    let path = Path::new(&e.name);
    if path.is_absolute() {
        crate::names::folder(path)
    } else {
        label(&e.name)
    }
}
pub(crate) fn type_label(entry: &Entry) -> String {
    let key = crate::file_types::type_key(&entry.name);
    if key == "FILE" && entry.link {
        "LINK".into()
    } else {
        key
    }
}

pub(crate) fn caption(entry: &Entry, show_extensions: bool) -> String {
    if !show_extensions && !entry.directory {
        return label(crate::file_types::stem(&entry.name));
    }
    label(&entry.name)
}
fn caption_suffix(entry: &Entry, show_extensions: bool) -> Option<String> {
    if !show_extensions || entry.directory {
        return None;
    }
    crate::file_types::extension(&entry.name).map(|ext| format!(".{}", label(ext)))
}
impl Render for DragBadge {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if w.native_file_drag_active() {
            return div();
        }
        // Skaera draws this view at the pointer less the grab offset; the card
        // is placed in the window's coordinates from there.
        let view_origin = w.mouse_position() - self.offset;
        let mut card = div().relative();
        if let Some(owner) = self.owner.upgrade() {
            let s = owner.read(cx);
            // Its drag still under way, though a folder it rested on may have
            // opened since.
            if s.drag_visual.is_some() {
                let rect = s.drag_card_rect(w);
                if rect.1 {
                    w.request_animation_frame();
                }
                let rect = rect.0;
                card = card
                    .left(rect.origin.x - view_origin.x)
                    .top(rect.origin.y - view_origin.y)
                    .w(rect.size.width)
                    .h(rect.size.height)
                    .debug_selector(|| "drag-thumbnail".into())
                    // On whole device pixels: following the pointer, it sat
                    // between them, and its picture and backing rounded to
                    // different ones, a sliver of one showing past the other.
                    .child(snapped(s.live_stack(&self.entry, rect)));
            }
        }
        card
    }
}

/// List view column widths.
const LIST_SIZE_W: f32 = 76.;
const LIST_DATE_W: f32 = 104.;
const LIST_TYPE_W: f32 = 72.;
/// The list's column titles, above its rows: Skaera's column view header.
const LIST_HEADER_H: f32 = skaera::widgets::collections::column_view::HEADER_HEIGHT;

/// Longer than the sidebar takes to slide out: it's drawn until then.
const CROSSING: std::time::Duration = std::time::Duration::from_secs(1);

impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.drawn += 1;
        }
        let is_pane = self.is_pane();
        if !is_pane {
            self.window_drag(w, cx);
            self.watch_jobs(w, cx);
        }
        let searched = self.quick_search.is_some();
        // Once a dialog over a search has closed, the search comes back,
        // unless something it opened has moved to another folder.
        if self.surface.is_none()
            && self.dialog.shown().is_none()
            && let Some(saved) = self.quick_search.take()
            && saved.path == self.here().path
        {
            cx.defer_in(w, move |s, w, cx| s.restore_search(saved, w, cx));
        }
        if self.surface.as_ref().is_none_or(|s| !s.is_dialog())
            && let Some(trouble) = self.trouble.take()
        {
            cx.defer_in(w, |s, w, cx| s.open(Surface::Notice(trouble), w, cx));
        }
        if !self.clashes.is_empty() && self.surface.as_ref().is_none_or(|s| !s.is_dialog()) {
            cx.defer_in(w, |s, w, cx| s.ask_about_clashes(w, cx));
        }
        if std::mem::take(&mut self.refocus) {
            self.focus.focus(w);
        }
        if self.relisted {
            cx.defer_in(w, |s, _, cx| s.renew_beside(cx));
        }
        self.ask_about_problems(w, cx);
        self.advance_motion(w, cx);
        let floating = skaera::widgets::window::floating(w);
        let csd =
            matches!(w.window_decorations(), Decorations::Client { .. }) && !w.is_fullscreen();
        let inset = if floating {
            skaera::widgets::window::RESIZE_INSET
        } else {
            0.
        };
        if !is_pane {
            skaera::widgets::window::set_inset(floating, w);
        }
        let window_corner = px(if floating { WINDOW_RADIUS } else { 0. });
        let full = f32::from(w.viewport_size().width) - 2. * inset;
        // Split, the window's width beside the sidebar is shared evenly; the
        // second pane takes the right half and the window's corner.
        // The sidebar shows where the window has room for it, and slides out
        // and in at its edge as the window crosses that width.
        let side_target = !is_pane && full >= SIDEBAR_WINDOW;
        let side_w = if side_target { SIDEBAR_W } else { 0. };
        let side = side_w > 0.;
        // Without a sidebar wide enough to hold the window's bottom-left
        // corner, the folder view rounds it, or its square showed past it.
        self.page_corner_left = if !is_pane && side_w < f32::from(window_corner) {
            window_corner
        } else {
            px(0.)
        };
        // There's no split view at phone width: narrowed to it, the window
        // closes its second pane at once; any file operation running there
        // carries on here.
        if !is_pane && full < SIDEBAR_WINDOW && self.pane.is_some() {
            self.close_pane(w, cx);
        }
        // The second pane opens out from the window's end, where its buttons
        // stay, the first giving up the room; closed, it goes back there.
        let half = ((full - side_w) / 2.).floor();
        self.opened |= w.is_window_active();
        let glides = self.animations && self.opened && full >= SIDEBAR_WINDOW;
        self.split.head_for(f32::from(self.pane.is_some()), glides);
        let (split, moving) = self.split.sample(motion::now());
        if moving {
            skaera::widgets::motion::next_frame(w);
        } else if self.pane.is_none() {
            self.leaving_pane = None;
        }
        let leaving = self.pane.is_none();
        self.pane_header = self.pane.as_ref().filter(|_| self.pane_active).map(|pane| {
            let pane = pane.read(cx);
            (pane.toolbar_shortcuts, pane.here().list)
        });
        let shown_pane = self.pane.clone().or_else(|| self.leaving_pane.clone());
        let pane_w = shown_pane
            .as_ref()
            .map(|_| (half * split.clamp(0., 1.)).floor());
        let width = match (self.assigned_width.filter(|_| is_pane), pane_w) {
            (Some(own), _) => own,
            (None, Some(pane)) => full - pane,
            (None, None) => full,
        };
        // The second pane takes the window's right-hand corners.
        let corner = if pane_w.is_some() {
            px(0.)
        } else {
            window_corner
        };
        let compact = if is_pane { width < 420. } else { width < 600. };
        // What's under the header is narrower while it makes room for a tab.
        self.make_tab_room(half, pane_w.unwrap_or(0.), moving, w, cx);
        let page_width = width - self.tab_room.taken;
        self.pane_width = page_width - side_w - 2. * MARGIN;
        let quick_shown = matches!(self.surface, Some(Surface::QuickLook(_)));
        if !quick_shown && let Some(quick) = self.quick.clone() {
            // Closed, it goes back into its file.
            if !quick.read(cx).is_closing() {
                let into = self.quick_origin(&quick.read(cx).entry().name, searched);
                quick.update(cx, |quick, cx| quick.close(into, cx));
                self.quick_noted = None;
            } else if quick.read(cx).is_gone() {
                self.quick = None;
                if self.recent_stale {
                    self.load_recent(cx);
                }
                quick.update(cx, |quick, cx| quick.drop_pictures(cx));
                // Once they've gone, and what it was reading has stopped.
                let executor = cx.background_executor().clone();
                cx.background_spawn(async move {
                    executor.timer(std::time::Duration::from_secs(1)).await;
                    jellyfiche_core::linux::give_memory_back();
                })
                .detach();
            }
        }
        let list = self.here().list;
        if self.display_scale != w.scale_factor() {
            self.display_scale = w.scale_factor();
            // An iPhone's app icons are shrunk to the display's pixels.
            self.app_folders_kept.clear();
            if !self.app_folders.is_empty() {
                self.load_app_folders(cx);
            }
        }
        self.tile_fit = tile_fit(page_width - side_w, TILE * self.chosen_zoom());
        self.cols = if list {
            1
        } else {
            match shown_pane {
                None if !is_pane && self.tab_room.taken == 0. => {
                    window_cols(width, self.tile_size())
                }
                _ => cols(page_width, side_target, self.tile_size()),
            }
        };
        self.settle_zoom_anchor();
        self.follow_sorted_selection();
        // Folder trays easing to new contents draw again until they settle.
        if self
            .previews
            .values()
            .any(|p| matches!(p, Preview::Folder(_, _, _, Some(change)) if change.progress().1))
        {
            w.request_animation_frame();
        }
        let cols = self.cols;
        let lane = lane_width(page_width - side_w - 2. * MARGIN, cols);
        // Browse's places are stops themselves; what holds them isn't one.
        self.focus = self.focus.clone().tab_stop(!self.on_places());
        self.place_keyboard(w);
        self.frame_bounds.borrow_mut().clear();
        self.ring.begin();
        // The items' own focus is ringed at the keyboard's item.
        self.ring
            .follow_focus(self.pane_in_use(cx) && !self.focus.is_focused(w));
        let directory_focused = self.directory_has_focus(w);
        let mut root = self.window_root(cx);
        // The second pane meets the window's right-hand corners: its own
        // background follows their curve.
        if is_pane {
            root = root.rounded_tr(window_corner).rounded_br(window_corner);
        }
        // The sidebar against the window's left edge, its corners on the
        // window's: the shared split view's, beside the panes.
        // Before the desktop has given the window its size, it's only opening.
        if std::mem::replace(&mut self.beside, side) != side && self.opened {
            self.crossed = Some(motion::now());
        }
        let crossing = self
            .crossed
            .is_some_and(|since| motion::elapsed(since) < CROSSING);
        let sidebar = (side || crossing && !is_pane).then(|| {
            div()
                .debug_selector(|| "sidebar-slot".into())
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(self.sidebar(window_corner, w, cx))
        });
        let caps = w.window_controls();
        let layout = controls::window_buttons(cx);
        let button_count = layout
            .start
            .iter()
            .chain(&layout.end)
            .filter(|b| b.allowed(&caps))
            .count();
        // At phone width, a stack of pages with tabs along the bottom.
        let phone = self.phone_layout(full);
        self.phone = phone;
        // The tabs at its foot rise into it, and sink as the window is widened.
        // It opens with them there.
        let rises = self.animations && self.crossed.is_some();
        self.foot.head_for(f32::from(phone), rises);
        let (foot, moving) = self.foot.sample(motion::now());
        if moving {
            skaera::widgets::motion::next_frame(w);
        }
        let room_for_tabs = floating_room(w);
        self.foot_room = if phone {
            room_for_tabs * foot.clamp(0., 1.)
        } else {
            0.
        };
        // How far down they are on their way.
        let sunk = px(room_for_tabs * (1. - foot));
        // At phone width before anything has been opened, the window starts
        // on Browse's list of places, where a phone's file app starts. Once it
        // has shown a folder wider, narrowing it stays in that folder.
        if self.at_start && (phone || self.opened) {
            self.at_start = false;
            if phone && !self.here().recent {
                self.browse_root = true;
                self.browse_free_for.clear();
            }
        }
        // Going in or back, the whole page slides; changing tabs, what's under
        // the header turns, and the header's own buttons fade in.
        let (slide, fade) = match self.page_transition(w) {
            Some(moving) if moving.side == 0. => (None, Some(moving)),
            moving => (moving, None),
        };
        let split_chrome = !phone
            && csd
            && !is_pane
            && compact
            && width < 140. + (2 + button_count) as f32 * if self.touch { 52. } else { 40. };
        let pane_width = width - side_w - 2. * MARGIN;
        let control = control_height(self.touch) + SPACE_XS;
        // The window's buttons stay in its corner as the second pane opens over
        // them: they're this one's until there's room for them there.
        let over = pane_w.unwrap_or(0.);
        let ends_window = pane_w.is_none() || over < button_count as f32 * control;
        let halved = is_pane || pane_w.is_some();
        // Whether the header keeps Search, or the menu has it: with Back, Sort
        // and the room that moves the window, it leaves the location its least.
        let ends = if csd && ends_window && !split_chrome {
            button_count
        } else {
            0
        };
        let location_least = if halved {
            LOCATION_LEAST
        } else {
            LOCATION_LEAST_WHOLE
        };
        let row = pane_width + 2. * (MARGIN - skaera::widgets::header_bar::padding(self.touch))
            - ends as f32 * control;
        self.toolbar_shortcuts =
            !halved || row >= 3. * control + HEADER_DRAG + SPACE_XS + location_least;
        // Back and Sort have no other place, so the location gives way to them.
        let beside = row - 2. * control - HEADER_DRAG - SPACE_XS;
        let location_least = beside.clamp(0., location_least);
        let room = HeaderRoom {
            csd,
            location_least,
            split_chrome,
            ends_window,
            over,
        };
        let editing_location = matches!(self.surface, Some(Surface::Location));
        // At phone width the location shows only while it's being typed, in
        // place of the page's title.
        let mut path = phone.then(|| self.location_stack(w, cx));
        let header = self.header(room, fade.map_or(1., |fade| fade.progress), w, cx);
        let shell = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(MARGIN))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, ev: &MouseDownEvent, _, cx| {
                    if s.surface.is_none() || matches!(s.surface, Some(Surface::Search)) {
                        cx.stop_propagation();
                        s.context(None, ev.position, cx);
                    }
                }),
            )
            .flex()
            .flex_col()
            // Pressed in, the first pane is the one the sidebar acts on.
            .when(pane_w.is_some(), |el| {
                el.capture_any_mouse_down(
                    cx.listener(|s, _: &MouseDownEvent, _, cx| s.set_pane_active(false, cx)),
                )
                .capture_key_down(
                    cx.listener(|s, _: &KeyDownEvent, _, cx| s.set_pane_active(false, cx)),
                )
                .capture_key_up(
                    cx.listener(|s, _: &KeyUpEvent, _, cx| s.set_pane_active(false, cx)),
                )
            });
        // What's over the page: the header, and under it the location, the
        // search field and what the folder says (`page_view`).
        let mut main = header;
        // At phone width, what's under the header is a page, which comes
        // and goes as a whole.
        let phone_outer =
            phone.then(|| std::mem::replace(&mut main, div().flex_none().flex().flex_col()));
        if phone {
            main = if editing_location && let Some(path) = path.take() {
                main.child(
                    div()
                        .flex_none()
                        .h(px(header_height(self.touch)))
                        .flex()
                        .items_center()
                        .child(path),
                )
            } else {
                main
            };
            if !self.browse_root && !self.here().recent {
                // In selection mode the search field folds away with the
                // title, leaving the files the room.
                let (shown, _) = self.select_shown();
                let fold = shown.clamp(0., 1.);
                let field = self.page_search_field(w, cx);
                main = main.child(
                    div()
                        .debug_selector(|| "page-search-fold".into())
                        .flex_none()
                        .when(fold > 0., |el| {
                            el.h(px((control_height(self.touch) + SPACE_S) * (1. - fold)))
                                .overflow_hidden()
                                .opacity(1. - fold)
                        })
                        .child(field),
                );
            }
        }
        // At phone width the page's own field is the search field.
        if !phone && let Some(row) = self.search_row(w, cx) {
            main = main.child(row);
        }
        let results = self.showing_results();
        if results && !self.search_status.is_empty() {
            // With nothing found, the page itself says so.
            let none = self.search_status == jellyfiche_core::search::matches(0);
            main = main.child(
                div()
                    .id("search-status")
                    .role(skaera::Role::Status)
                    .aria_live(skaera::Live::Polite)
                    .aria_label(self.search_status.clone())
                    .px(px(MARGIN))
                    .text_size(skaera::widgets::text::SECONDARY.px())
                    .text_color(rgb(MUTED()))
                    .font_weight(FontWeight::NORMAL)
                    .when(!none, |line| {
                        line.pb(px(8.)).child(self.search_status.clone())
                    }),
            );
        }
        let content = self.directory_content(results, lane, directory_focused, w, cx);
        let n = if results {
            self.search_hits.len()
        } else {
            self.order.len()
        };
        if n > 0 && self.status.starts_with("Listing incomplete") {
            main = main.child(div().text_color(rgb(ERROR())).child(self.status.clone()))
        }
        if phone && self.browse_root && !self.here().recent {
            self.measure_free_space(cx);
        }
        let pages = if phone && self.browse_root && !self.here().recent {
            // It holds the keyboard as the file view and Recent do, so
            // window keys such as Ctrl+W and Ctrl+Q reach it.
            div()
                .track_focus(&self.focus)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, _, w, _| s.focus.focus(w)),
                )
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(self.browse_page(cx))
        } else if self.here().recent {
            self.recent_page(false, corner, cx)
        } else {
            self.directory_pages(content, corner)
        };
        main = main.children(self.empty_trash_row(cx));
        let status = self.item_status(w, cx);
        let out = px(if phone { SPACE_L - SPACE_S } else { 0. });
        let left = self.pointer_left(cx);
        let view = self
            .page_view(main, pages, results, w)
            .child(left)
            .child(
                // Over the tabs, where they float, as far as a toast is, and
                // no further out than they are.
                div()
                    .absolute()
                    .top_0()
                    .left(out)
                    .right(out)
                    .bottom(px((self.foot_room - SPACE_L).max(0.)))
                    .child(status),
            )
            .children(self.tab_drop(cx));
        // At phone width, the page view goes under a header of its own.
        let (mut main, shell) = match &phone_outer {
            Some(_) => (
                div().flex_1().min_h_0().flex().flex_col().child(view),
                Some(shell),
            ),
            // Wider, the header goes with its folder.
            None => {
                let page = page_layer().child(view);
                (
                    shell.child(self.swiped(page, None, room, corner, w, cx)),
                    None,
                )
            }
        };
        // What's picked in selection mode can be acted on from a bar rising
        // from the bottom.
        if let Some(bar) = self.selection_bar(cx) {
            main = main.relative().child(bar);
        }
        if self.select_moving() {
            w.request_animation_frame();
        }
        if let Some((outer, shell)) = phone_outer.zip(shell) {
            // At phone width, the page, its header and all, which comes and
            // goes as a whole, and the tabs floating over its foot.
            let page = page_layer().child(outer).child(self.page_stack(main));
            let page = self.swiped(page, slide, room, window_corner, w, cx);
            let tabs = self.tab_bar(cx).relative().top(sunk);
            main = shell.child(out_over_margins(
                toolbar_view("phone-view")
                    .content(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .px(px(MARGIN))
                            .child(page),
                    )
                    .floating_bar(tabs),
            ));
        } else if foot > 0. {
            // Widened past a phone's width, they sink out of it.
            let tabs = skaera::widgets::motion::layer(self.tab_bar(cx)).inert(true);
            main = main.relative().child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(room_for_tabs))
                    .overflow_hidden()
                    .child(div().relative().top(sunk).child(tabs)),
            );
        }
        let pane_slot = shown_pane
            .zip(pane_w)
            .map(|(pane, pane_w)| self.pane_slot(pane, pane_w, half, leaving, cx));
        root = if is_pane {
            root.child(main).children(pane_slot)
        } else {
            // The sidebar full height beside the folders; at phone width it's
            // Browse's page instead.
            let style = cx.global::<skaera::widgets::Style>().clone();
            root.child(
                OverlaySplitView::new("browser-split")
                    .when_some(sidebar, |view, sidebar| {
                        view.sidebar(
                            NavigationPage::new("places", "Places")
                                .no_header()
                                .content(sidebar),
                        )
                    })
                    .content(
                        NavigationPage::new("folders", "Folders")
                            .no_header()
                            .content(div().size_full().flex().child(main).children(pane_slot)),
                    )
                    .show_sidebar(side)
                    .sidebar_width(SIDEBAR_W)
                    .sidebar_background(skaera::transparent_black())
                    .palette(&style),
            )
        };
        if !is_pane {
            for card in self.drag_cards(inset, w, cx) {
                root = root.child(card);
            }
        }

        // The quick view has a menu of its own, over it.
        let menu = self.menu_popover(cx);
        let (under, over) = match quick_shown {
            true => (None, menu),
            false => (menu, None),
        };
        root = root.children(under);
        if let Some(quick) = self.quick_view(cx) {
            root = root.child(self.ring.raise()).child(quick);
        }
        if let Some(dialog) = self.dialogs(w, cx) {
            root = root.child(self.ring.raise()).child(dialog);
        }
        root = root.children(over);
        // Toasts are over everything, a dialog too, which may be what they're
        // about: a folder pinned in Settings. They stay over the page's foot,
        // clear of selection mode's bar and the quick view's controls. Over a
        // phone's floating tabs Skaera raises them itself. A section of their
        // own, for Tab to reach their buttons.
        let raised = match phone {
            true => floating_room(w) - SPACE_L + SPACE_S - skaera::widgets::toast::BOTTOM,
            false => 0.,
        };
        let above = match &self.quick {
            // The tabs are under it, and don't count.
            Some(quick) if quick_shown => quick.read(cx).foot_room() - raised,
            _ if phone => 0.,
            _ => self.selection_bar_room(),
        };
        root = root.child(
            div()
                .id("toasts")
                .focus_section()
                .absolute()
                .top_0()
                .left(px(side_w))
                .right(px(pane_w.unwrap_or(0.)))
                .bottom(px(above))
                .child(self.operation_feedback(cx)),
        );
        // Skaera hides it once the keys have rested a while.
        self.ring_drawn = self.keyboard && w.focus_visible();
        // What the quick view comes out of loses it at once: it'd be on top.
        let opening = |quick: &Entity<crate::quick::QuickView>| quick.read(cx).is_opening();
        let eases = self.animations && !self.quick.as_ref().is_some_and(opening);
        let root = root.child(self.ring.overlay(self.ring_drawn, eases));
        if is_pane {
            return root.into_any_element();
        }
        let style = cx.global::<skaera::widgets::Style>();
        skaera::widgets::window::frame(
            skaera::widgets::window::surface(root, floating, style),
            floating,
            style,
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod type_tests {
    use super::{Entry, caption, type_label};
    #[test]
    fn hiding_the_suffix_changes_only_the_caption() {
        use std::os::unix::ffi::OsStrExt;
        for (raw, hidden) in [
            (b"trip.2026.JPEG".as_slice(), "trip.2026"),
            (b"backup.tar.gz", "backup"),
            (b".env", ".env"),
            (b"plain", "plain"),
            (b"trailing.", "trailing."),
            (b"raw\xff.mp4", "raw\\xff"),
        ] {
            let name = std::ffi::OsStr::from_bytes(raw);
            let mut e = Entry {
                name: name.into(),
                version: None,
                inode: 1,
                directory: false,
                link: false,
            };
            assert_eq!(caption(&e, false), hidden);
            assert_eq!(caption(&e, true), super::label(name));
            e.directory = true;
            assert_eq!(caption(&e, false), super::label(name));
        }
    }
    #[test]
    fn archive_tiles_share_the_archive_svg() {
        for name in [
            "a.zip", "a.tar.gz", "a.TAR.XZ", "a.rar", "a.7z", "a.tgz", "a.cbz",
        ] {
            let mut e = Entry {
                name: name.into(),
                version: None,
                inode: 1,
                directory: false,
                link: false,
            };
            assert_eq!(super::kind(&e), "file-archive");
            e.directory = true;
            assert_eq!(super::kind(&e), "folder");
        }
    }
    #[test]
    fn every_file_has_a_label_including_extensionless_files() {
        for (name, expected) in [
            ("poster.mp4", "MP4"),
            ("backup.TAR.GZ", "TAR.GZ"),
            ("photo.HeIc", "HEIC"),
            ("record.flac", "FLAC"),
            (".profile", "FILE"),
            ("README", "FILE"),
            ("a.unknownlong", "UNKNOWNLONG"),
            // Past 12 characters a suffix reads as part of the name.
            ("a.verylongunknownextension", "FILE"),
        ] {
            let entry = Entry {
                name: name.into(),
                version: None,
                inode: 1,
                directory: false,
                link: false,
            };
            assert_eq!(type_label(&entry), expected);
        }
    }
}

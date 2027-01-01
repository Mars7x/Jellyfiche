use jellyfiche_core::{catalog::Entry, names::label};
use skaera::{
    App, Div, ScrollHandle, ScrollWheelEvent, Stateful, Window, point,
    prelude::*,
    px,
    widgets::{ScrollBar, collections::Scrolled},
};
use std::path::Path;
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
/// A vertical scroll area and its overlay scrollbar, kept by the view so
/// the area holds its place and the bar its fade between frames. Every
/// scrolling panel, menu and dialog has one, so they share one feel.
#[derive(Clone, Default)]
pub(crate) struct Scroll {
    pub handle: ScrollHandle,
    pub bar: ScrollBar,
}

impl Scroll {
    /// Makes `area` scroll vertically through this handle.
    pub fn attach<E: 'static>(&self, area: Stateful<E>) -> Stateful<E>
    where
        Stateful<E>: StatefulInteractiveElement + Styled,
    {
        area.overflow_y_scroll().track_scroll(&self.handle)
    }

    /// The area's overlay scrollbar, to lay over the right edge of a
    /// relative container holding it; `None` when everything fits.
    /// `outset` moves it right of the area's edge, into a gutter, so it
    /// never covers the area's controls.
    pub fn scrollbar(&self, outset: f32, selector: &'static str) -> Option<Stateful<Div>> {
        self.bar
            .overlay(
                self.handle.clone(),
                selector,
                &skaera::widgets::Style::current(),
            )
            .map(|bar| bar.right(px(-outset)))
    }

    /// Scrolls by `delta` to bring something into view, eased as a wheel
    /// step is (at once with animations off). Taken as the area is next
    /// drawn: the caller redraws.
    pub fn reveal_by(&self, delta: f32) {
        self.handle.glide_by(point(px(0.), px(delta)));
    }

    /// Scrolled to its start, at once.
    pub fn to_top(&self) {
        self.handle.set_offset(point(px(0.), px(0.)));
    }

    /// Scrolls the area by a wheel event, as over the area itself: for parts
    /// of a panel beside it, such as a dialog's margins.
    pub fn wheel(&self, e: &ScrollWheelEvent, w: &mut Window, cx: &mut App) {
        let delta = f32::from(e.delta.pixel_delta(w.line_height()).y);
        // Over the area, it has scrolled itself.
        if delta == 0. || self.handle.bounds().contains(&e.position) {
            return;
        }
        // Scrolling here never also scrolls whatever is behind the area.
        cx.stop_propagation();
        if e.delta.precise() {
            // A touchpad moves at once, as over the area.
            let range = Scrolled::range(&self.handle);
            let to = (Scrolled::offset(&self.handle) + delta).clamp(-range, 0.);
            Scrolled::set_offset(&self.handle, to);
        } else {
            self.reveal_by(delta);
        }
        w.refresh();
    }
}

use crate::design::{FrameCentre, PILL_INSET, fallback_colours, frame_icon, frame_tag};
pub(crate) fn file_icon(e: &Entry, list: bool, width: f32, centre: FrameCentre) -> Div {
    let (_, ink) = fallback_colours(&type_label(e));
    let edge = if list || width < 72. { 16. } else { 32. };
    frame_icon(kind(e), edge, 1., centre)
        .debug_selector(|| "file-icon".into())
        .text_color(ink)
}
pub(crate) fn badge(extension: String) -> Div {
    frame_tag(extension)
        .absolute()
        .bottom(px(PILL_INSET))
        .left(px(PILL_INSET))
}

pub(crate) fn caption_suffix(entry: &Entry, show_extensions: bool) -> Option<String> {
    if !show_extensions || entry.directory {
        return None;
    }
    crate::file_types::extension(&entry.name).map(|ext| format!(".{}", label(ext)))
}

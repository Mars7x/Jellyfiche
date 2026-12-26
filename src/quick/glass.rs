//! The glass the quick view's controls are made of: the picture behind them,
//! blurred. With the panels opened from them, which are Skaera's, it's the only blur in
//! Jellyfiche (docs/design.md).
use skaera::{Div, Rgba, div, prelude::*, px, rgba};

pub(super) const RIM: u32 = 0xffffff1c;
/// Dark enough that it's never the colour of what's behind it.
const TINT: u32 = 0x101010c4;

/// A pane with corners of `radius`, to put controls on.
pub(super) fn glass(radius: f32) -> Div {
    seen(radius, 1.)
}
/// The same, only so much of it there.
pub(super) fn seen(radius: f32, seen: f32) -> Div {
    let colour = |hex: u32| -> Rgba {
        let whole: Rgba = rgba(hex);
        Rgba {
            a: whole.a * seen,
            ..whole
        }
    };
    div()
        // What's pressed on it isn't a press on the picture.
        .occlude()
        .rounded(px(radius))
        .when(seen > 0., |pane| pane.backdrop_blur(px(22. * seen)))
        .bg(colour(TINT))
        .border_1()
        .border_color(colour(RIM))
}

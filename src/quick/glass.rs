//! The glass the quick view's controls are made of: the picture behind them,
//! blurred by the same amount as floating tabs and the panels opened from here.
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
    let solid = skaera::widgets::Style::with_current(|style| style.high_contrast);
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
        .when(!solid && seen > 0., |pane| skaera::widgets::style::frost(pane, seen))
        .bg(colour(if solid { TINT | 0xff } else { TINT }))
        .border_1()
        .border_color(colour(RIM))
}

//! The glass the quick view's controls are made of: the picture behind them,
//! blurred. It's the only blur in Jellyfiche (docs/design.md).
use skaera::{Div, InteractiveElement, Rgba, Styled, div, px, rgba};

pub(super) const RIM: u32 = 0xffffff24;

/// A pane with corners of `radius`, to put controls on.
pub(super) fn glass(radius: f32) -> Div {
    over(radius, 0.)
}
/// The same, `paper` of the way to what it is over white paper: dark enough
/// for white words on it.
pub(super) fn over(radius: f32, paper: f32) -> Div {
    let (picture, page) = (0x73 as f32, 0xc7 as f32);
    let tint = picture + (page - picture) * paper;
    tinted(radius, 0x1c1c1e00 | tint.round() as u32)
}
fn tinted(radius: f32, tint: u32) -> Div {
    let colour = |hex: u32| -> Rgba { rgba(hex) };
    div()
        // What's pressed on it isn't a press on the picture.
        .occlude()
        .rounded(px(radius))
        .backdrop_blur(px(22.))
        .bg(colour(tint))
        .border_1()
        .border_color(colour(RIM))
}

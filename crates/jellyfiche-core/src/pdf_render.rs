//! Shared page geometry and rendering, independent of the worker transport.
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::page::Page,
    vello_cpu::{Pixmap, color::palette::css::WHITE},
};
use std::io;
/// The most pixels a page is drawn with: a page of a very odd shape is drawn
/// smaller.
const PIXELS: f32 = 24e6;
pub(super) const WIDEST: u32 = 4096;
/// Why a PDF can't be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// It opens only with a password, and not with the one given.
    Locked,
    Unreadable,
}
impl From<io::Error> for Closed {
    fn from(_: io::Error) -> Self {
        Closed::Unreadable
    }
}

/// How large a page `(width, height)` in points is drawn when it's wanted
/// `width` pixels wide.
pub(super) fn drawn(page: (f32, f32), width: u32) -> (u16, u16) {
    let width = width.clamp(1, WIDEST) as f32;
    let shape = page.1 / page.0;
    let width = width.min((PIXELS / shape).sqrt()).min(16_000. / shape);
    let side = |edge: f32| (edge.round() as u16).max(1);
    (side(width), side(width * shape))
}
/// A page's size that can be laid out and drawn, whatever the file says.
pub(super) fn sane((width, height): (f32, f32)) -> (f32, f32) {
    let right = |edge: f32| edge.is_finite() && (1. ..=1e6).contains(&edge);
    match right(width) && right(height) {
        true => (width, height),
        false => (612., 792.),
    }
}

pub(super) fn render<'a>(
    page: &'a Page<'a>,
    size: (f32, f32),
    wide: u32,
    cache: &RenderCache<'a>,
    reading: &InterpreterSettings,
) -> io::Result<Pixmap> {
    let (width, height) = drawn(size, wide);
    let real = page.render_dimensions();
    // A little over, so rounding down gives the size said.
    let scale = |to: u16, from: f32| (f32::from(to) + 0.01) / from;
    let settings = PixmapSettings {
        x_scale: scale(width, real.0),
        y_scale: scale(height, real.1),
        bg_color: WHITE,
    };
    let mut drawn = hayro::render(page, cache, reading, &RenderSettings::default(), &settings);
    if (drawn.width(), drawn.height()) != (width, height) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let pixels = drawn.data_as_u8_slice_mut();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(drawn)
}

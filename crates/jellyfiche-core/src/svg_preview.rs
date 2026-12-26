//! Static SVG rasterization inside the existing descriptor-only media worker.
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
/// Every letter of a font, and a line in it at a few sizes, white on nothing.
pub fn font(data: Vec<u8>) -> io::Result<image::DynamicImage> {
    const LINE: &str = "Jackdaws love my big sphinx of quartz";
    let mut lines = String::new();
    let mut top = 150;
    let rows = [
        (150, "Aa"),
        (52, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        (52, "abcdefghijklmnopqrstuvwxyz"),
        (52, "0123456789 &amp;?!@$%"),
        (28, LINE),
        (40, LINE),
        (56, LINE),
        (80, LINE),
    ];
    for (size, words) in rows {
        lines += &format!("<text x=\"40\" y=\"{top}\" font-size=\"{size}\">{words}</text>");
        top += 40 + size * 6 / 5;
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1600\" height=\"{top}\" fill=\"#fff\">{lines}</svg>"
    );
    drawn(svg.as_bytes(), Some(data), crate::media::LARGE_EDGE)
}
pub fn decode(data: &[u8]) -> io::Result<image::DynamicImage> {
    drawn(data, None, crate::media::EDGE)
}
/// Drawn with a font of its own, or else Inter.
fn drawn(data: &[u8], font: Option<Vec<u8>>, edge: u32) -> io::Result<image::DynamicImage> {
    use resvg::{tiny_skia, usvg};
    if data.len() > 8 << 20 {
        return Err(io::Error::other("SVG input exceeds preview budget"));
    }
    let denied = Arc::new(AtomicBool::new(false));
    let external = denied.clone();
    let embedded = denied.clone();
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(move |_, _, _| {
                embedded.store(true, Ordering::Relaxed);
                None
            }),
            resolve_string: Box::new(move |_, _| {
                external.store(true, Ordering::Relaxed);
                None
            }),
        },
        ..Default::default()
    };
    // No system font discovery or source-relative resource resolution.
    let font =
        font.unwrap_or_else(|| include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec());
    options.fontdb_mut().load_font_data(font);
    let named = options.fontdb.faces().next();
    let named = named.and_then(|face| Some(face.families.first()?.0.clone()));
    options.font_family = named.ok_or_else(|| io::Error::other("The font can't be read"))?;
    let tree = usvg::Tree::from_data(data, &options).map_err(io::Error::other)?;
    if denied.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "SVG linked or embedded images are not enabled",
        ));
    }
    let size = tree.size();
    if size.width() > 16384. || size.height() > 16384. || size.width() * size.height() > 16_777_216.
    {
        return Err(io::Error::other("SVG dimensions exceed preview budget"));
    }
    let scale = (edge as f32 / size.width()).min(edge as f32 / size.height());
    let width = (size.width() * scale).round().max(1.) as u32;
    let height = (size.height() * scale).round().max(1.) as u32;
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or(io::ErrorKind::OutOfMemory)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    let mut bytes = pixels.take();
    for p in bytes.as_chunks_mut::<4>().0 {
        if p[3] != 0 {
            for c in 0..3 {
                p[c] = ((u32::from(p[c]) * 255 + u32::from(p[3]) / 2) / u32::from(p[3])).min(255)
                    as u8;
            }
        }
    }
    image::RgbaImage::from_raw(width, height, bytes)
        .map(image::DynamicImage::ImageRgba8)
        .ok_or(io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_font_is_drawn_in_its_own_letters() {
        let inter = include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec();
        let drawn = super::font(inter).unwrap().into_rgba8();
        assert!(drawn.pixels().filter(|pixel| pixel[3] > 200).count() > 1000);
        assert!(super::font(b"nothing".to_vec()).is_err());
    }
}

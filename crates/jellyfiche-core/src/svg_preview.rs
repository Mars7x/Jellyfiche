//! Static SVG rasterization inside the existing descriptor-only media worker.
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
pub fn decode(data: &[u8]) -> io::Result<image::DynamicImage> {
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
    options
        .fontdb_mut()
        .load_font_data(include_bytes!("../../../assets/fonts/Inter-Regular.ttf").to_vec());
    options.font_family = "Inter".into();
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
    let scale =
        (crate::media::EDGE as f32 / size.width()).min(crate::media::EDGE as f32 / size.height());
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

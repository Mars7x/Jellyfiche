//! Adapts shared preview frames to the image buffers used by Skaera.
use image::RgbaImage;
use jellyfiche_core::media::{Decoder, Rendition};
use std::{io, path::Path};

pub use jellyfiche_core::media::EDGE;
pub(crate) use jellyfiche_core::media::{cover_thumbnail, thumbnail_glow};

pub fn decode(path: &Path, cancelled: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, Rendition::Thumbnail, cancelled)
}

pub fn decode_sharp(path: &Path, cancelled: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, Rendition::SharpThumbnail, cancelled)
}

pub fn decode_large(path: &Path, cancelled: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, Rendition::LargePreview, cancelled)
}

/// All the detail there is, to zoom into.
pub fn decode_full(path: &Path, cancelled: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, Rendition::FullPreview, cancelled)
}

/// A moving picture's frames, with their times; an error for a still one.
pub fn decode_moving(path: &Path) -> io::Result<Vec<image::Frame>> {
    let frames = Decoder::new("/proc/self/exe".into()).decode_moving(path)?;
    frames
        .into_iter()
        .map(|(frame, lasts)| {
            let (width, height) = frame.dimensions();
            let pixels = RgbaImage::from_raw(width, height, frame.into_bgra8())
                .ok_or_else(|| io::Error::other("Invalid preview frame"))?;
            let lasts = image::Delay::from_saturating_duration(lasts);
            Ok(image::Frame::from_parts(pixels, 0, 0, lasts))
        })
        .collect()
}

fn decode_at(
    path: &Path,
    rendition: Rendition,
    cancelled: impl Fn() -> bool,
) -> io::Result<RgbaImage> {
    // Open the running image, not the pathname returned by current_exe():
    // the installer can atomically replace that pathname while Jellyfiche is open.
    // The child still refers to our executable until exec replaces it.
    let frame = Decoder::new("/proc/self/exe".into()).decode(path, rendition, cancelled)?;
    let (width, height) = frame.dimensions();
    // Skaera expects BGRA bytes in the image crate's four-channel buffer.
    RgbaImage::from_raw(width, height, frame.into_bgra8())
        .ok_or_else(|| io::Error::other("Invalid preview frame"))
}

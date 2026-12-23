//! Which video frame becomes the poster. Opening frames are often black,
//! faded in or a title card, so posters prefer embedded art, then frames
//! part-way in, and skip frames with too little detail.
use std::io;

/// Positions tried, as fractions of the duration, in order of preference.
/// The first keyframe remains the final fallback.
pub const POSITIONS: [f64; 3] = [1. / 3., 0.1, 2. / 3.];

/// A frame is boring when this share of its pixels falls in one narrow
/// brightness band: black, white or flat colour, or a card with little text.
const BORING_SHARE: f32 = 0.75;

/// Share of pixels in the most populated 16-level luma band, sampled on a
/// 64 x 64 grid (no resize, so 4K frames cost the same as small ones). 1.0
/// is a perfectly flat frame.
pub fn flatness(image: &image::DynamicImage) -> f32 {
    use image::GenericImageView;
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return 1.;
    }
    const GRID: u32 = 64;
    let mut bins = [0usize; 32];
    for gy in 0..GRID {
        for gx in 0..GRID {
            let x = ((2 * gx + 1) * w / (2 * GRID)).min(w - 1);
            let y = ((2 * gy + 1) * h / (2 * GRID)).min(h - 1);
            let [r, g, b, _] = image.get_pixel(x, y).0;
            let luma = (77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b)) >> 8;
            bins[(luma / 8) as usize] += 1;
        }
    }
    let dominant = bins.windows(2).map(|w| w[0] + w[1]).max().unwrap_or(0);
    dominant as f32 / (GRID * GRID) as f32
}

/// Decodes candidates lazily in order and returns the first with enough
/// detail. If every decodable candidate is boring, the least flat one wins;
/// if none decodes, the last error is returned.
pub fn pick(
    candidates: impl IntoIterator<Item = io::Result<image::DynamicImage>>,
) -> io::Result<image::DynamicImage> {
    let mut best: Option<(f32, image::DynamicImage)> = None;
    let mut error = None;
    for candidate in candidates {
        match candidate {
            Ok(image) => {
                let flat = flatness(&image);
                if flat <= BORING_SHARE {
                    return Ok(image);
                }
                if best.as_ref().is_none_or(|(f, _)| flat < *f) {
                    best = Some((flat, image));
                }
            }
            Err(e) => error = Some(e),
        }
    }
    best.map(|(_, image)| image)
        .ok_or_else(|| error.unwrap_or_else(|| io::ErrorKind::Unsupported.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn solid(value: u8) -> image::DynamicImage {
        image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(32, 24, image::Luma([value])))
    }
    fn detailed() -> image::DynamicImage {
        image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(32, 24, |x, y| {
            image::Luma([((x * 8 + y * 5) % 256) as u8])
        }))
    }
    #[test]
    fn flat_and_mostly_flat_frames_are_boring() {
        assert_eq!(flatness(&solid(0)), 1.);
        assert_eq!(flatness(&solid(250)), 1.);
        assert!(flatness(&detailed()) < BORING_SHARE);
        // A title card: dark with a few bright lines of text.
        let card = image::GrayImage::from_fn(64, 48, |_, y| {
            image::Luma([if y % 12 == 0 { 230 } else { 4 }])
        });
        assert!(flatness(&image::DynamicImage::ImageLuma8(card)) > BORING_SHARE);
    }
    #[test]
    fn pick_prefers_the_first_detailed_frame_then_the_least_flat() {
        let order = |items: Vec<io::Result<image::DynamicImage>>| pick(items).unwrap();
        let chosen = order(vec![Ok(solid(0)), Ok(detailed()), Ok(solid(128))]);
        assert!(flatness(&chosen) < BORING_SHARE);
        // All boring: keep the least flat rather than failing.
        let mut half = image::GrayImage::from_pixel(32, 24, image::Luma([0]));
        for x in 0..10 {
            for y in 0..24 {
                half.put_pixel(x, y, image::Luma([200]));
            }
        }
        let chosen = order(vec![
            Ok(solid(0)),
            Ok(image::DynamicImage::ImageLuma8(half)),
        ]);
        assert!(flatness(&chosen) < 1.);
        // Decode failures fall through to later candidates.
        let chosen = order(vec![Err(io::ErrorKind::InvalidData.into()), Ok(detailed())]);
        assert!(flatness(&chosen) < BORING_SHARE);
        assert!(
            pick(vec![Err::<image::DynamicImage, _>(
                io::ErrorKind::InvalidData.into()
            )])
            .is_err()
        );
    }
}

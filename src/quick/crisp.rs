//! Pixel art, kept sharp: a small picture drawn dot by dot has each of its
//! dots made a square of many, so that enlarging it doesn't smooth it.
use image::{RgbaImage, imageops};
use std::collections::HashSet;

/// How large one is made. Past this, what smoothing there is can't be seen.
const LARGE: u32 = 2048;
/// The largest a picture drawn dot by dot is taken to be.
const SMALL: u32 = 512;
/// The most a moving one's frames take in all.
const MEMORY: u64 = 96 << 20;

/// Whether each dot was placed by hand. A photograph has nearly as many
/// colours as dots; a drawing goes over the same few.
fn by_dots(picture: &RgbaImage) -> bool {
    let (width, height) = picture.dimensions();
    let long = width.max(height);
    let most = match long {
        0 => return false,
        1..=64 => return true,
        65..=128 => width * height / 8,
        129..=SMALL => 256,
        _ => return false,
    } as usize;
    let mut colours = HashSet::new();
    picture.pixels().all(|dot| {
        colours.insert(dot.0);
        colours.len() <= most
    })
}

/// How many times larger to make a picture of `frames` like it, if it's to be.
pub(super) fn times(picture: &RgbaImage, frames: usize) -> Option<u32> {
    if !by_dots(picture) {
        return None;
    }
    let (width, height) = picture.dimensions();
    let bytes = u64::from(width) * u64::from(height) * 4 * frames.max(1) as u64;
    let room = (MEMORY / bytes).isqrt() as u32;
    let times = (LARGE / width.max(height)).min(room);
    (times > 1).then_some(times)
}

pub(super) fn enlarge(picture: &RgbaImage, times: u32) -> RgbaImage {
    let (width, height) = picture.dimensions();
    let nearest = imageops::FilterType::Nearest;
    imageops::resize(picture, width * times, height * times, nearest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn a_small_drawing_is_enlarged_dot_by_dot() {
        let skin = RgbaImage::from_fn(64, 32, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let times = times(&skin, 1).unwrap();
        assert_eq!(times, 32);
        let large = enlarge(&skin, times);
        assert_eq!(large.dimensions(), (2048, 1024));
        for (x, y) in [(0, 0), (31, 31), (32, 0), (2047, 1023)] {
            assert_eq!(large.get_pixel(x, y), skin.get_pixel(x / 32, y / 32));
        }
    }
    #[test]
    fn a_photograph_or_a_large_picture_stays_as_it_is() {
        // Hardly two dots alike, as in a photograph.
        let photo = RgbaImage::from_fn(128, 128, |x, y| Rgba([x as u8, y as u8, 9, 255]));
        assert_eq!(times(&photo, 1), None);
        assert_eq!(times(&RgbaImage::new(1200, 40), 1), None);
        assert_eq!(times(&RgbaImage::new(0, 0), 1), None);
        // A sprite sheet of few colours is a drawing still.
        assert_eq!(times(&RgbaImage::new(500, 300), 1), Some(4));
    }
    #[test]
    fn a_moving_one_keeps_within_its_memory() {
        let frame = RgbaImage::new(64, 64);
        let times = u64::from(times(&frame, 100).unwrap());
        assert!(times > 1 && 64 * 64 * 4 * 100 * times * times <= MEMORY);
    }
}

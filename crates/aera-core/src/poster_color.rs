//! Bounded SDR approximation of BT.2100 HLG/PQ posters. This does not apply
//! Dolby Vision dynamic metadata. Transfer equations: ITU-R BT.2100-3 tables 4/5.
//! BT.2020 -> linear sRGB D65 matrix; extended Reinhard luminance shoulder.
use std::io;
fn linear(v: f32, transfer: u16) -> f32 {
    if transfer == 18 {
        if v <= 0.5 {
            v * v / 3.
        } else {
            (((v - 0.559_910_7) / 0.178_832_77).exp() + 0.284_668_92) / 12.
        }
    } else {
        let p = v.powf(32. / 2523.);
        ((p - 3424. / 4096.).max(0.) / (2413. / 128. - 2392. / 128. * p)).powf(16384. / 2610.)
            * 10000.
    }
}
fn srgb(v: f32) -> u8 {
    let v = v.clamp(0., 1.);
    let encoded = if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    };
    (encoded * 255.).round() as u8
}
fn pixel(encoded: [f32; 3], transfer: u16) -> [u8; 4] {
    let mut c = encoded.map(|v| linear(v, transfer));
    if transfer == 18 {
        // Reference HLG display: 1000 nit peak, system gamma 1.2.
        let luminance = 0.2627 * c[0] + 0.6780 * c[1] + 0.0593 * c[2];
        let gain = 1000. * luminance.max(0.).powf(0.2);
        c = c.map(|v| v * gain);
    }
    let rgb = [
        1.660491 * c[0] - 0.587641 * c[1] - 0.072850 * c[2],
        -0.124550 * c[0] + 1.132_9 * c[1] - 0.008349 * c[2],
        -0.018151 * c[0] - 0.100579 * c[1] + 1.118_73 * c[2],
    ];
    let y = (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).max(0.) / 203.;
    let peak: f32 = if transfer == 18 {
        1000. / 203.
    } else {
        10000. / 203.
    };
    let gain = (1. + y / (peak * peak)) / (1. + y) / 203.;
    [
        srgb(rgb[0] * gain),
        srgb(rgb[1] * gain),
        srgb(rgb[2] * gain),
        255,
    ]
}
pub fn hdr_poster(w: u32, h: u32, data: &[u8], transfer: u16) -> io::Result<image::DynamicImage> {
    if !matches!(transfer, 16 | 18)
        || u64::from(w) * u64::from(h) > 12_000_000
        || data.len() as u64 != u64::from(w) * u64::from(h) * 8
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let samples: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| u16::from_ne_bytes([v[0], v[1]]))
        .collect();
    let input = image::ImageBuffer::<image::Rgba<u16>, _>::from_raw(w, h, samples)
        .ok_or(io::ErrorKind::InvalidData)?;
    // Expensive transfer functions run only on the bounded poster. Filtering
    // encoded samples is a thumbnail approximation, not a mastering pipeline.
    let small = image::DynamicImage::ImageRgba16(input)
        .thumbnail(crate::media::EDGE, crate::media::EDGE)
        .into_rgba16();
    let output = image::RgbaImage::from_fn(small.width(), small.height(), |x, y| {
        let p = small.get_pixel(x, y).0;
        image::Rgba(pixel(
            [
                p[0] as f32 / 65535.,
                p[1] as f32 / 65535.,
                p[2] as f32 / 65535.,
            ],
            transfer,
        ))
    });
    Ok(image::DynamicImage::ImageRgba8(output))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_reference_points_and_neutral_ramp() {
        assert!(linear(0., 16).abs() < 1e-6);
        assert!((linear(1., 16) - 10000.).abs() < 1.);
        assert!((linear(0.5080784, 16) - 100.).abs() < 0.1);
        assert!((linear(0.5, 18) - 1. / 12.).abs() < 1e-6);
        assert!((linear(1., 18) - 1.).abs() < 1e-5);
        for transfer in [16, 18] {
            let mut previous = 0;
            for i in 0..=100 {
                let p = pixel([i as f32 / 100.; 3], transfer);
                assert!(p[0] >= previous);
                assert!(p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1);
                previous = p[0];
            }
            assert_eq!(pixel([0.; 3], transfer), [0, 0, 0, 255]);
            assert_eq!(pixel([1.; 3], transfer), [255, 255, 255, 255]);
        }
    }
}

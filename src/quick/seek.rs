//! Cells and frame previews specific to trimming video.
use skaera::{
    Bounds, Corners, Pixels, Window, fill, linear_color_stop, linear_gradient, outline, point, px,
    white,
};

/// How tall the bar a video is trimmed on is.
pub(super) const HEIGHT: f32 = 56.;
/// A small picture's width in a strip, in points, and its size in pixels.
pub(super) const CELL: f32 = 34.;
pub(super) const CELL_SIZE: (u32, u32) = (68, 84);

/// A small picture in a strip: from where to where, in points, and its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cell {
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) at: f64,
}
/// The small pictures there's room for, side by side, in a strip this wide
/// that shows `span` seconds from `start`.
pub(super) fn cells((start, span): (f64, f64), length: f64, width: f32) -> Vec<Cell> {
    let count = (width / CELL).round().max(1.) as i64;
    let step = span / count as f64;
    // Each stays with its frame as they come along.
    let first = (start / step).floor() as i64;
    (first..=first + count)
        .map(|cell| Cell {
            left: ((cell as f64 * step - start) / span) as f32 * width,
            width: width / count as f32,
            at: (cell as f64 + 0.5) * step,
        })
        .filter(|cell| cell.left < width - 0.01 && cell.at < length)
        .collect()
}

/// A frame of the video in a white rim, with room for its time at its foot.
pub(super) fn framed(
    frame: Bounds<Pixels>,
    radius: f32,
    w: &mut Window,
    paint: impl FnOnce(Corners<Pixels>, &mut Window),
) {
    let corners = Corners::all(px(radius));
    w.paint_quad(fill(frame, skaera::black()).corner_radii(corners));
    paint(corners, w);
    // The time reads over any frame.
    let shade = linear_gradient(
        180.,
        linear_color_stop(skaera::black().opacity(0.), 0.),
        linear_color_stop(skaera::black().opacity(0.75), 1.),
    );
    let foot = Bounds::from_corners(
        point(frame.left(), frame.bottom() - px(28.)),
        frame.bottom_right(),
    );
    w.paint_quad(fill(foot, shade).corner_radii(Corners {
        top_left: px(0.),
        top_right: px(0.),
        ..corners
    }));
    w.paint_quad(
        outline(frame.dilate(px(1.)), white(), Default::default())
            .corner_radii(Corners::all(px(radius + 1.)))
            .border_widths(px(2.5)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_fill_the_strip_and_stay_with_their_frames() {
        let whole = cells((0., 60.), 60., 300.);
        assert_eq!(whole.len(), 9);
        assert_eq!(whole[0].left, 0.);
        let end = whole[8].left + whole[8].width;
        assert!((end - 300.).abs() < 0.01, "{end}");
        let open = cells((10.1, 4.), 60., 300.);
        assert_eq!(open.len(), 10);
        assert!(open[0].left < 0.);
        assert_eq!(cells((10.15, 4.), 60., 300.)[3].at, open[3].at);
    }
}

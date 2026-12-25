//! The seek bar: a strip of the video's own frames, all of it or, opened by a
//! finger held still, the part round it, with the playhead over it. Moved by
//! [`super::scrub::Scrub`]. A sound has marks for its times instead.
use super::playing::Playing;
use skaera::{
    App, Bounds, ContentMask, Corners, Float, Pixels, Window, fill, linear_color_stop,
    linear_gradient, outline, point, px, size, white,
};
use std::rc::Rc;

pub(super) const HEIGHT: f32 = 56.;
/// Where the strip begins and how far from the bar's end it ends.
pub(super) const BEGINS: f32 = 56.;
pub(super) const ENDS: f32 = 12.;
/// The time over the playhead: its height, and how far it's over the bar.
pub(super) const TIME: f32 = 26.;
pub(super) const OVER: f32 = 8.;
const STRIP: f32 = 40.;
const RADIUS: f32 = 8.;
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

/// The times that have a mark in a strip of `width` points for `span`
/// seconds, `apart` at the least: how far apart, and how many to a longer one.
fn marks(frame: f64, span: f64, width: f32, apart: f64) -> (f64, i64) {
    let scale = f64::from(width) / span;
    let second = (1. / frame).round().max(1.) as i64;
    let steps = [
        (frame, second),
        (1., 5),
        (5., 6),
        (15., 4),
        (60., 5),
        (300., 6),
    ];
    let fits = steps.into_iter().find(|(step, _)| step * scale >= apart);
    fits.unwrap_or((1800., 2))
}

pub(super) fn paint(bounds: Bounds<Pixels>, playing: &Playing, w: &mut Window, cx: &mut App) {
    let scrub = &playing.scrub;
    let (open, window) = (scrub.open() as f32, scrub.window());
    let (left, right) = (bounds.left() + px(BEGINS), bounds.right() - px(ENDS));
    let width = f32::from(right - left);
    let middle = bounds.center().y;
    // Open, there's a line under it for where in the video it is.
    let (tall, top) = (STRIP - 4. * open, middle - px(STRIP / 2. + 3. * open));
    let area = Bounds::new(point(left, top), size(px(width), px(tall)));
    let mask = ContentMask {
        bounds: area,
        corner_radii: Corners::all(px(RADIUS)),
        corner_bounds: area,
    };
    let scale = f64::from(width) / window.1;
    let frame = playing.frame();
    let has_picture = playing.picture().is_some();
    w.with_content_mask(Some(mask), |w| {
        w.paint_quad(fill(area, white().opacity(0.08)));
        if has_picture {
            for cell in cells(window, playing.length, width) {
                let at = Bounds::new(
                    point(left + px(cell.left), top),
                    size(px(cell.width), px(tall)),
                );
                for (image, seen) in playing.nearest(cell.at) {
                    w.with_element_opacity(Some(seen), |w| {
                        let _ = w.paint_image(at, Corners::default(), image, 0, false);
                    });
                }
            }
        }
        // A video has them once its frames are apart; a sound always.
        let shown = match has_picture {
            true => ((scale * frame - 4.) / 4.).clamp(0., 1.) as f32,
            false => 1.,
        };
        if shown > 0. {
            let (step, longer) = match has_picture {
                true => (frame, (1. / frame).round().max(1.) as i64),
                false => marks(frame, window.1, width, 8.),
            };
            let first = (window.0 / step).ceil() as i64;
            let last = ((window.0 + window.1).min(playing.length) / step).floor() as i64;
            for mark in first..=last {
                let long = mark % longer == 0;
                let high = match (has_picture, long) {
                    (true, true) => 12.,
                    (true, false) => 5.,
                    (false, true) => 20.,
                    (false, false) => 10.,
                };
                let x = left + px(((mark as f64 * step - window.0) * scale) as f32);
                let y = match has_picture {
                    true => area.bottom() - px(high),
                    false => area.center().y - px(high / 2.),
                };
                let mark = Bounds::new(point(x - px(0.75), y), size(px(1.5), px(high)));
                let seen = if long { 1. } else { 0.6 } * shown;
                w.paint_quad(fill(mark, white().opacity(seen)));
            }
        }
    });
    if open > 0.01 {
        let line = |from: f32, wide: f32, seen: f32, w: &mut Window| {
            let at = point(left + px(from), middle + px(STRIP / 2.));
            let line = Bounds::new(at, size(px(wide), px(3.)));
            w.paint_quad(fill(line, white().opacity(seen)).corner_radii(px(1.5)));
        };
        line(0., width, 0.28 * open, w);
        let share = |at: f64| (at / playing.length) as f32 * width;
        let wide = share(window.1).clamp(6., width);
        line(share(window.0).min(width - wide), wide, open, w);
    }
    // The playhead goes on by itself as the video plays.
    let past = if scrub.held() { 4. } else { 3. };
    let place = scrub.place() as f32;
    let at = point(left + px(place), area.center().y);
    let head = Bounds::centered_at(at, size(px(4.), px(tall + 2. * past)));
    let (bar, length, still) = (playing.bar.clone(), playing.length, !scrub.settled());
    let still = still || scrub.held();
    let now = Rc::new(move || {
        let on = (bar.now().min(length) / length) as f32 * width - place;
        Float {
            offset: point(px(if still { 0. } else { on }), px(0.)),
            moving: !still && bar.moving(),
            ..Float::REST
        }
    });
    w.paint_floating(head.center(), now, cx, move |w, _| {
        let shade = fill(head.dilate(px(1.)), skaera::black().opacity(0.45));
        w.paint_quad(shade.corner_radii(px(3.)));
        w.paint_quad(fill(head, white()).corner_radii(px(2.)));
    });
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
    #[test]
    fn a_sounds_marks_are_never_too_close() {
        assert_eq!(marks(0.1, 5., 500., 8.), (0.1, 10));
        assert_eq!(marks(0.1, 60., 500., 8.), (1., 5));
        assert_eq!(marks(0.1, 240., 500., 8.), (5., 6));
        assert_eq!(marks(0.1, 7200., 500., 8.), (300., 6));
    }
}

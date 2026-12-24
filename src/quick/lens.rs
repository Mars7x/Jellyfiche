//! The seek bar: the frame that shows is large in the middle, and small ones
//! slide past on either side, one for each second. Drawn here, and moved by
//! [`super::scrub::Scrub`]; a sound has a mark for each second instead. Nothing of the window is drawn again as they slide.
use super::{playing::Playing, scrub};
use skaera::{
    App, Bounds, Corners, Float, Pixels, Window, fill, linear_color_stop, linear_gradient, outline,
    point, px, size, white,
};
use std::rc::Rc;

pub(super) const HEIGHT: f32 = 56.;
/// The middle frame's size, a little taller than the bar.
pub(super) const FRAME: (f32, f32) = (92., 62.);
/// A small one's, and where they begin on either side of the middle.
pub(super) const SMALL: (f32, f32) = (24., 34.);
const BESIDE: f32 = 51.;
/// The middle of a sound's bar, which holds only its time.
const TIME: (f32, f32) = (92., 36.);
/// Over how much of each end they fade.
const FADE: f32 = 64.;

/// The seconds in sight either side of `at` in a bar this wide.
pub(super) fn in_sight(at: f64, length: f64, width: f32) -> std::ops::RangeInclusive<i64> {
    let side = ((width / 2. - BESIDE) / scrub::SECOND as f32).ceil() as i64;
    let last = (length.ceil() as i64 - 1).max(0);
    let at = at.floor() as i64;
    (at - side).max(0)..=(at + side).min(last)
}

/// Where the small one of a `second` is, from the bar's middle to its left
/// edge, and which side it's on, with the bar at `at`. It goes under the
/// middle frame on the one side, and comes out on the other.
fn place(second: i64, at: f64, right: bool) -> f32 {
    let off = ((second as f64 - at) * scrub::SECOND) as f32;
    match right {
        true => BESIDE + off,
        false => off + scrub::SECOND as f32 - BESIDE - SMALL.0,
    }
}

pub(super) fn paint(bounds: Bounds<Pixels>, playing: &Playing, w: &mut Window, cx: &mut App) {
    let middle = bounds.center();
    // Clear of the play button.
    let (left, right) = (bounds.left() + px(50.), bounds.right() - px(12.));
    let top = middle.y - px(SMALL.1 / 2.);
    let bar = playing.bar.clone();
    let at = bar.now();
    let has_picture = playing.picture().is_some();
    for second in in_sight(at, playing.length, bounds.size.width.into()) {
        let image = playing.small.get(&second).cloned();
        if image.is_none() && has_picture {
            continue;
        }
        for on_right in [false, true] {
            let side = match on_right {
                false => Bounds::from_corners(
                    point(left, bounds.top()),
                    point(middle.x - px(BESIDE - 3.), bounds.bottom()),
                ),
                true => Bounds::from_corners(
                    point(middle.x + px(BESIDE - 3.), bounds.top()),
                    point(right, bounds.bottom()),
                ),
            };
            let rest = Bounds::new(
                point(middle.x + px(place(second, at, on_right)), top),
                size(px(SMALL.0), px(SMALL.1)),
            );
            // Out of sight now, and until it's next drawn.
            if rest.right() + px(30.) < side.left() || rest.left() - px(30.) > side.right() {
                continue;
            }
            let bar = bar.clone();
            let now = Rc::new(move || {
                let by = px(place(second, bar.now(), on_right) - place(second, at, on_right));
                let edge = match on_right {
                    true => side.right() - rest.right() - by,
                    false => rest.left() + by - side.left(),
                };
                Float {
                    offset: point(by, px(0.)),
                    opacity: (f32::from(edge) / FADE + 0.2).clamp(0., 0.85),
                    clip: Some(side),
                    moving: bar.moving(),
                    ..Float::REST
                }
            });
            let image = image.clone();
            w.paint_floating(rest.center(), now, cx, move |w, _| match image {
                Some(image) => {
                    let _ = w.paint_image(rest, Corners::all(px(6.)), image, 0, false);
                }
                None => {
                    let tall = if second % 5 == 0 { 20. } else { 10. };
                    let mark = Bounds::centered_at(rest.center(), size(px(2.), px(tall)));
                    w.paint_quad(fill(mark, white()).corner_radii(px(1.)));
                }
            });
        }
    }
    if !has_picture {
        let time = Bounds::centered_at(middle, size(px(TIME.0), px(TIME.1)));
        let radius = px(TIME.1 / 2.);
        w.paint_quad(fill(time, white().opacity(0.16)).corner_radii(radius));
        return;
    }
    let frame = Bounds::centered_at(middle, size(px(FRAME.0), px(FRAME.1)));
    framed(frame, 14., w, |corners, w| {
        playing.paint(frame, corners, true, w);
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
    fn small_frames_go_under_the_middle_one_and_come_out_past_it() {
        // At the start of second 5, it's about to come out on the left, and
        // 6 is the first on the right.
        let left = |second, at| place(second, at, false);
        assert_eq!(left(4, 5.), -BESIDE - SMALL.0);
        assert_eq!(place(5, 5., true), BESIDE);
        // As time goes on each goes left, a second's length a second.
        assert!((left(4, 5.5) - (left(4, 5.) - 13.5)).abs() < 1e-3);
        assert!((place(9, 6., true) - (place(9, 5., true) - 27.)).abs() < 1e-3);
    }
    #[test]
    fn only_seconds_there_are_are_in_sight() {
        assert_eq!(in_sight(0.5, 4.2, 500.), 0..=4);
        assert_eq!(in_sight(100.2, 7000., 500.), 92..=108);
        assert_eq!(in_sight(0., 0.4, 500.), 0..=0);
    }
}

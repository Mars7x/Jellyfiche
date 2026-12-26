//! The seek bar: a line for a video, a sound's own shape for a sound. And the
//! small pictures a video is trimmed on.
use super::playing::Playing;
use skaera::{
    App, Bounds, ContentMask, Corners, Float, Hsla, Pixels, Window, fill, linear_color_stop,
    linear_gradient, outline, point, px, size, white,
};
use std::{rc::Rc, time::Instant};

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

/// The line's height, and once it's used.
const LINE: (f32, f32) = (6., 14.);
/// A sound's bars: their width and how far apart they are.
const BARS: (f32, f32) = (3., 5.);

/// The bar: how much of it there's been, in `accent`. A line, `thick` of the
/// way to how it is once it's used; a sound's own shape, once that's known.
pub(super) fn paint(
    bounds: Bounds<Pixels>,
    playing: &Playing,
    thick: f32,
    accent: Hsla,
    w: &mut Window,
    cx: &mut App,
) {
    let width = f32::from(bounds.size.width);
    let middle = bounds.center().y;
    let place = playing.scrub.place() as f32;
    let handle = playing.head(width)().0;
    let (wave, seen) = playing.wave();
    // What's been and the handle go on by themselves as it plays, both by
    // this, so they never come apart.
    let on = playing.head(width);
    let now: Rc<dyn Fn() -> Float> = Rc::new(move || {
        let (on, moving) = on();
        Float {
            offset: point(px(on - place), px(0.)),
            moving,
            ..Float::REST
        }
    });
    if seen < 1. {
        let tall = LINE.0 + (LINE.1 - LINE.0) * thick;
        let area = Bounds::centered_at(bounds.center(), size(px(width), px(tall)));
        let round = Corners::all(px(tall / 2.));
        let mask = ContentMask {
            bounds: area,
            corner_radii: round,
            corner_bounds: area,
        };
        // All of what's been slides in from the left, and is cut to the bar.
        let slid = Bounds::new(
            point(area.left() + px(place - width), area.top()),
            area.size,
        );
        // What's there already stays under that, or it would come away from the
        // left. On its way back to its place, all of it is drawn anew.
        let back = playing.scrub.astray(Instant::now()).1;
        let there = if back { handle } else { place.min(handle) };
        let there = Bounds::new(area.origin, size(px(there), px(tall)));
        w.with_element_opacity(Some(1. - seen), |w| {
            w.with_content_mask(Some(mask), |w| {
                w.paint_quad(fill(area, white().opacity(0.24)));
                w.paint_quad(fill(there, accent));
                if !back {
                    w.paint_floating(slid.center(), now.clone(), cx, move |w, _| {
                        w.paint_quad(fill(slid, accent));
                    });
                }
            });
        });
    }
    let pull = |over: f32, w: &mut Window| {
        w.with_element_opacity(Some(thick), |w| {
            paint_pull(bounds, playing, handle, over, w)
        });
    };
    let Some(wave) = wave else {
        pull(LINE.1 / 2., w);
        if thick > 0. {
            let at = point(bounds.left() + px(place), middle);
            let round = move |across: f32, colour: Hsla| {
                let at = Bounds::centered_at(at, size(px(across), px(across)));
                fill(at, colour).corner_radii(px(across / 2.))
            };
            w.with_element_opacity(Some(thick), |w| {
                w.paint_floating(at, now, cx, move |w, _| {
                    w.paint_quad(round(HANDLE + 2., skaera::black().opacity(0.4)));
                    w.paint_quad(round(HANDLE * (0.6 + 0.4 * thick), white()));
                });
            });
        }
        return;
    };
    pull(most_of(bounds) / 2., w);
    let most = most_of(bounds);
    let count = (width / BARS.1).floor().max(1.);
    w.with_element_opacity(Some(seen), |w| {
        for bar in 0..count as usize {
            let of = |bar: usize| (bar as f32 / count * wave.len() as f32) as usize;
            let part = &wave[of(bar).min(wave.len() - 1)..of(bar + 1).clamp(1, wave.len())];
            let loud = part.iter().copied().fold(0., f32::max);
            // They grow out of the line.
            let tall = LINE.0 + (loud * most - LINE.0).max(0.) * seen;
            let at = point(
                bounds.left() + px((bar as f32 + 0.5) * width / count),
                middle,
            );
            let at = Bounds::centered_at(at, size(px(BARS.0), px(tall)));
            // The one it's in the middle of is some of each.
            let share = (place / (width / count) - bar as f32).clamp(0., 1.);
            let left = white().opacity(0.28);
            w.paint_quad(fill(at, left.blend(accent.opacity(share))).corner_radii(px(BARS.0 / 2.)));
        }
    });
}

/// How tall the loudest of a sound is.
fn most_of(bounds: Bounds<Pixels>) -> f32 {
    f32::from(bounds.size.height) - 8.
}

/// The handle, across.
const HANDLE: f32 = 22.;
/// Dots go this far up from the bar, one for each step of the way.
const DOTS: (usize, f32) = (8, 190.);
/// How far to each side of the handle the marks go.
const MARKS: f32 = 170.;

/// What pulling up from the bar does: dots for how far up it is, and marks
/// that spread as it goes finer. It's `over` the middle of the bar.
fn paint_pull(bounds: Bounds<Pixels>, playing: &Playing, handle: f32, over: f32, w: &mut Window) {
    let Some((up, fine)) = playing.scrub.pulled() else {
        return;
    };
    let (up, fine) = (up as f32, fine as f32);
    let (width, middle) = (f32::from(bounds.size.width), bounds.center().y);
    let x = bounds.left() + px(handle);
    if fine > 0.01 {
        let (at, rate) = (playing.scrub.at(), playing.scrub.within());
        let (step, large) = marks(playing.frame(), rate);
        let first = ((at - f64::from(MARKS) * rate) / step).ceil().max(0.) as i64;
        for mark in first.. {
            let time = mark as f64 * step;
            let off = ((time - at) / rate) as f32;
            if off > MARKS || time > playing.length {
                break;
            }
            if !(0. ..=width).contains(&(handle + off)) {
                continue;
            }
            let tall = if mark % large == 0 { 16. } else { 8. };
            let seen = fine.sqrt() * (1. - off.abs() / MARKS);
            let mark = Bounds::new(
                point(x + px(off - 0.75), middle - px(over + 4. + tall)),
                size(px(1.5), px(tall)),
            );
            w.paint_quad(fill(mark, white().opacity(seen)));
        }
    }
    let foot = over + 16.;
    for dot in 1..=DOTS.0 {
        let share = dot as f32 / DOTS.0 as f32;
        let high = foot + (DOTS.1 - foot) * share;
        let there = up >= high - 6.;
        let seen = if there {
            0.95
        } else {
            0.34 * (1. - 0.55 * share)
        };
        let across = if there { 5. } else { 3.5 };
        // They clear the marks.
        let at = point(x, middle - px(high + 12. * fine));
        let at = Bounds::centered_at(at, size(px(across), px(across)));
        w.paint_quad(fill(at, white().opacity(seen)).corner_radii(px(across / 2.)));
    }
}
/// How much time is between two marks, at so many seconds a point, and which
/// ones are larger.
fn marks(frame: f64, rate: f64) -> (f64, i64) {
    let second = (1. / frame).round().max(1.);
    let steps = [
        (frame, 5),
        (5. * frame, (second / 5.).round().max(1.) as i64),
        (1., 5),
        (5., 3),
        (15., 4),
        (60., 5),
        (300., 3),
        (900., 4),
    ];
    let fits = steps.into_iter().find(|(step, _)| step / rate >= 9.9);
    fits.unwrap_or((3600., 4))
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
    fn marks_are_never_crowded_and_come_down_to_frames() {
        let frame = 1. / 30.;
        assert_eq!(marks(frame, frame / 10.), (frame, 5));
        for rate in [0.001, 0.05, 0.4, 2., 20., 90.] {
            assert!(marks(frame, rate).0 / rate >= 9.9, "{rate}");
        }
    }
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

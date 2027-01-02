//! Warm archive boxes. Both the drag image and the live tile use the same
//! 216 × 184 drawing. Only the lid and the recessed handle move.
use super::blend;
use crate::progress::{Item, Zip};
use skaera::widgets::motion;
use skaera::{prelude::*, *};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const AMBER: u32 = 0xe2a134;
const CREAM: u32 = 0xfff9e6;
const RIM: u32 = 0x70380b;
const ENTER: f32 = 290.;
const HOLD: f32 = 76.;
const FINISH: Duration = Duration::from_millis((ENTER + HOLD) as u64);
fn ink() -> u32 {
    blend(0x211309, AMBER, 0.29)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    width: f32,
    level: f32,
    lift: f32,
    open: f32,
}
impl Pose {
    pub(crate) const REST: Self = Self {
        width: 58.,
        level: 1.,
        lift: 0.,
        open: 0.,
    };
    fn at(age: f32, level: f32, animate: bool) -> Self {
        let smooth = |x: f32| {
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let open = smooth(age / ENTER);
        if open == 0. {
            return Self::REST;
        }
        let lift = if animate {
            8. * smooth((age - 34.) / 270.) * (1. - 0.55 * level)
        } else {
            0.
        };
        Self {
            width: if animate { 58. + 78. * open } else { 58. },
            lift,
            level,
            open,
        }
    }
}

struct Flight {
    since: Instant,
    level: f32,
    end: Option<(Instant, Item)>,
}
/// Only a tile that actually appeared has a closing transition. Its last
/// frame is independent of the operation, which can be retired immediately.
#[derive(Default)]
pub(crate) struct Flights(HashMap<PathBuf, Flight>);
impl Flights {
    pub(crate) fn releasing(&self) -> impl Iterator<Item = &Item> {
        self.0
            .values()
            .filter_map(|f| f.end.as_ref().map(|(_, i)| i))
    }
    pub(crate) fn release_at(&self, path: &Path) -> Option<&Item> {
        self.0
            .get(path)?
            .end
            .as_ref()
            .map(|(_, item)| item)
            .filter(|i| matches!(i.zip, Some(Zip::Opening(_))))
    }
    pub(crate) fn sample(
        &mut self,
        item: &Item,
        progress: f32,
        animate: bool,
        w: &mut Window,
    ) -> Pose {
        let now = motion::now();
        let opening = matches!(item.zip, Some(Zip::Opening(_)));
        let level = if opening { 1. - progress } else { progress };
        if !animate {
            return Pose::at(ENTER, level, false);
        }
        let flight = self
            .0
            .entry(item.dir.join(&item.name))
            .or_insert_with(|| Flight {
                since: now,
                level,
                end: None,
            });
        if flight.end.is_none() {
            flight.level = level;
            if motion::elapsed(flight.since) < Duration::from_millis(304) {
                w.request_animation_frame();
            }
        }
        flight.pose(now)
    }
    pub(crate) fn finish(&mut self, item: &Item, success: bool) {
        let key = item.dir.join(&item.name);
        if !success {
            self.0.remove(&key);
        } else if let Some(flight) = self.0.get_mut(&key) {
            let mut item = item.clone();
            item.finished = true;
            flight.end = Some((motion::now(), item));
        }
    }
    pub(crate) fn advance(&mut self, w: &Window, animate: bool, busy: bool) {
        let mut finishing = false;
        self.0.retain(|_, flight| {
            if !animate {
                return false;
            }
            let Some((since, _)) = &flight.end else {
                return busy;
            };
            let live = motion::elapsed(*since) < FINISH;
            finishing |= live;
            live
        });
        if finishing {
            w.request_animation_frame();
        }
    }
}
impl Flight {
    fn pose(&self, now: Instant) -> Pose {
        let ms = |since| now.saturating_duration_since(since).as_secs_f32() * 1000.;
        let age = ms(self.since);
        let Some((since, item)) = &self.end else {
            return Pose::at(age, self.level, true);
        };
        // Finish from the last visible level, even for jobs that ended
        // while the handle was still widening.
        let elapsed = ms(*since);
        let target = if matches!(item.zip, Some(Zip::Opening(_))) {
            0.
        } else {
            1.
        };
        let level = self.level + (target - self.level) * (elapsed / HOLD).min(1.);
        Pose::at(age.min(ENTER + HOLD - elapsed), level, true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    color: u32,
}
fn parts(p: Pose) -> [Part; 8] {
    let rect = |x, y, width, height, radius, color| Part {
        x,
        y,
        width,
        height,
        radius,
        color,
    };
    let left = 108. - p.width * 0.5;
    let trough = blend(
        blend(0x211309, 0x7b4519, p.open),
        AMBER,
        0.29 + 0.56 * p.open,
    );
    [
        rect(10., 43., 196., 137., 20., blend(RIM, AMBER, 0.78)),
        rect(10., 40., 196., 135., 20., blend(CREAM, AMBER, 0.70)),
        rect(10., 63. - p.lift, 196., 10., 0., 0x84440a),
        rect(2., 17. - p.lift, 212., 47., 14., blend(RIM, AMBER, 0.87)),
        rect(2., 14. - p.lift, 212., 47., 14., blend(CREAM, AMBER, 0.56)),
        rect(left, 84., p.width, 14., 7., blend(CREAM, AMBER, 0.42)),
        rect(left, 82., p.width, 13., 6.5, trough),
        rect(left, 82., p.width * p.level, 13., 6.5, ink()),
    ]
}
fn font_size(label: &str) -> f32 {
    (202. / label.len().max(1) as f32).floor().min(34.)
}
pub(crate) fn archive_art(label: String, width: f32, height: f32, pose: Pose) -> Div {
    let font = font_size(&label) * width / 216.;
    let paint = canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let sx = f32::from(bounds.size.width) / 216.;
            let sy = f32::from(bounds.size.height) / 184.;
            for part in parts(pose) {
                if part.width <= 0. {
                    continue;
                }
                let area = Bounds::new(
                    bounds.origin + point(px(part.x * sx), px(part.y * sy)),
                    size(px(part.width * sx), px(part.height * sy)),
                );
                if part.radius == 0. {
                    let shade = Hsla::from(rgb(part.color));
                    w.paint_quad(fill(
                        area,
                        linear_gradient(
                            180.,
                            linear_color_stop(shade.opacity(0.34 * (1. - pose.lift * 0.083)), 0.),
                            linear_color_stop(shade.opacity(0.), 1.),
                        ),
                    ));
                } else {
                    w.paint_quad(
                        fill(area, rgb(part.color))
                            .corner_radii(Corners::all(px(part.radius.min(part.width * 0.5) * sy))),
                    );
                }
            }
        },
    )
    .absolute()
    .inset_0();
    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .child(paint)
        .child(
            div()
                .absolute()
                .left_0()
                .debug_selector(|| "archive-type".into())
                .top(px(height * 134. / 184. - font * 0.6))
                .w_full()
                .text_center()
                .font_weight(FontWeight::BOLD)
                .text_size(px(font))
                .line_height(px(font * 1.2))
                .text_color(rgb(ink()))
                .whitespace_nowrap()
                .child(label),
        )
}
pub(crate) fn archive_svg(label: &str) -> String {
    use std::fmt::Write;
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117" viewBox="0 0 216 184" preserveAspectRatio="none"><defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="#84440a" stop-opacity=".34"/><stop offset="1" stop-color="#84440a" stop-opacity="0"/></linearGradient></defs>"##,
    );
    for Part {
        x,
        y,
        width,
        height,
        radius,
        color,
    } in parts(Pose::REST)
    {
        let fill = if radius == 0. {
            "url(#shade)".into()
        } else {
            format!("#{color:06x}")
        };
        write!(svg,r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="{radius}" fill="{fill}"/>"#).unwrap();
    }
    if label
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'.')
    {
        let size = font_size(label);
        write!(svg,r##"<text x="108" y="{}" text-anchor="middle" font-size="{size}" font-weight="750" fill="#{:06x}">{label}</text>"##,134.+size*0.35,ink()).unwrap();
    }
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
mod tests {
    use super::{Duration, FINISH, Flight, Flights, Item, Pose, Zip, font_size, motion, parts};
    fn job(opening: bool) -> Item {
        Item {
            dir: "/here".into(),
            name: "backup".into(),
            directory: opening,
            total: 100,
            done: 47,
            finished: false,
            zip: Some(if opening {
                Zip::Opening("TAR.GZ".into())
            } else {
                Zip::Closing
            }),
        }
    }
    #[test]
    fn handle_reports_work_without_moving_body_or_label() {
        let rest = parts(Pose::REST);
        for level in [0., 0.2, 0.8, 1.] {
            let active = Pose::at(400., level, true);
            let moving = parts(active);
            assert_eq!(moving[..2], rest[..2]);
            assert_eq!(moving[7].width, 136. * level);
            assert!(active.lift <= 8.);
            let reduced = Pose::at(400., level, false);
            assert_eq!(reduced.lift, 0.);
            assert_eq!(reduced.width, 58.);
            assert_eq!(parts(reduced)[7].width, 58. * level);
        }
        assert_eq!(font_size("ZIP"), 34.);
        assert_eq!(font_size("TAR.ZST"), 28.);
    }
    #[test]
    fn finish_is_continuous_and_returns_to_exact_rest() {
        for opening in [false, true] {
            for age in [65, 500] {
                let since = motion::now();
                let now = since + Duration::from_millis(age);
                let mut flight = Flight {
                    since,
                    level: 0.47,
                    end: None,
                };
                let active = flight.pose(now);
                flight.end = Some((now, job(opening)));
                assert_eq!(active, flight.pose(now));
                assert_eq!(
                    flight.pose(now + Duration::from_millis(76)).level,
                    if opening { 0. } else { 1. }
                );
                assert_eq!(flight.pose(now + FINISH), Pose::REST);
            }
        }
    }
    #[test]
    fn cancellation_does_not_claim_success_or_keep_an_incoming_item() {
        let mut flights = Flights::default();
        let item = job(true);
        let key = item.dir.join(&item.name);
        flights.0.insert(
            key,
            Flight {
                since: motion::now(),
                level: 0.47,
                end: None,
            },
        );
        flights.finish(&item, false);
        assert!(flights.0.is_empty());
        flights.finish(&item, true);
        assert_eq!(flights.releasing().count(), 0);
    }
}

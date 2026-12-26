//! The part of a picture that's kept: a frame with a handle at each corner,
//! over the picture as it's turned.
use super::{Content, QuickView, dark, edit::BLUE};
use skaera::widgets::{Toggle, ToggleGroup};
use skaera::{
    AnyElement, Bounds, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, canvas, div, point, prelude::*, px, white,
};

/// The smallest a part may be on screen, so its handles are apart.
const LEAST: f32 = 60.;
/// How near a corner or an edge a press takes it.
const NEAR: f32 = 22.;
/// How large a corner's handle is.
const DOT: f32 = 16.;
/// How far a key takes a corner.
const STEP: f32 = 0.01;

/// The left, top, right and bottom of a part, as shares of the picture.
pub(super) type Part = [f32; 4];
pub(super) const WHOLE: Part = [0., 0., 1., 1.];

/// What's held: a left (0) or right (2), a top (1) or bottom (3), both at a
/// corner, or neither: all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grip(Option<usize>, Option<usize>);
const CORNERS: [(Grip, &str, &str); 4] = [
    (
        Grip(Some(0), Some(1)),
        "quick-crop-top-left",
        "Top left corner",
    ),
    (
        Grip(Some(2), Some(1)),
        "quick-crop-top-right",
        "Top right corner",
    ),
    (
        Grip(Some(0), Some(3)),
        "quick-crop-bottom-left",
        "Bottom left corner",
    ),
    (
        Grip(Some(2), Some(3)),
        "quick-crop-bottom-right",
        "Bottom right corner",
    ),
];

pub(super) struct Crop {
    pub(super) part: Part,
    /// Its width by its height in points, if that's to stay.
    ratio: Option<f32>,
    /// What's held, and the part and pointer as it was taken.
    held: Option<(Grip, Part, (f32, f32))>,
    /// Where the frame was as the picture was last turned.
    pub(super) turned_from: Option<Bounds<Pixels>>,
}
impl Crop {
    pub(super) fn new() -> Self {
        Crop {
            part: WHOLE,
            ratio: None,
            held: None,
            turned_from: None,
        }
    }
    pub(super) fn changed(&self) -> bool {
        let off = self.part.iter().zip(WHOLE);
        off.fold(0., |most: f32, (at, whole)| most.max((at - whole).abs())) > 0.0005
    }
    pub(super) fn reset(&mut self) {
        (self.part, self.ratio, self.held) = (WHOLE, None, None);
    }
    /// The picture turns a quarter anticlockwise, and the part with it.
    pub(super) fn turn(&mut self) {
        let [left, top, right, bottom] = self.part;
        self.part = [top, 1. - right, bottom, 1. - left];
        self.ratio = self.ratio.map(|ratio| 1. / ratio);
        self.held = None;
    }
    /// The largest of a shape, in the middle of a picture `of` this size; or
    /// any shape from now on.
    fn choose(&mut self, ratio: Option<f32>, of: (f32, f32)) {
        self.ratio = ratio;
        let Some(ratio) = ratio else {
            return;
        };
        let share = ratio * of.1 / of.0;
        let (wide, tall) = (share.min(1.), (1. / share).min(1.));
        self.part = [
            (1. - wide) / 2.,
            (1. - tall) / 2.,
            (1. + wide) / 2.,
            (1. + tall) / 2.,
        ];
    }
    /// What a press at `at`, in points on a picture `of` this size, takes.
    fn grip(&self, at: (f32, f32), of: (f32, f32)) -> Option<Grip> {
        let side = |at: f32, low: usize, long: f32| {
            let (near, far) = (self.part[low] * long, self.part[low + 2] * long);
            let off = [(at - near).abs(), (at - far).abs()];
            let nearest = if off[0] <= off[1] { low } else { low + 2 };
            let within = (near - NEAR..=far + NEAR).contains(&at);
            within.then_some((off[0].min(off[1]) <= NEAR).then_some(nearest))
        };
        let grip = Grip(side(at.0, 0, of.0)?, side(at.1, 1, of.1)?);
        // A shape that's kept is only sized by its corners.
        Some(match (self.ratio, grip) {
            (Some(_), Grip(None, _) | Grip(_, None)) => Grip(None, None),
            _ => grip,
        })
    }
    fn press(&mut self, at: (f32, f32), of: (f32, f32)) -> bool {
        let grip = self.grip(at, of);
        self.held = grip.map(|grip| (grip, self.part, at));
        grip.is_some()
    }
    fn drag(&mut self, to: (f32, f32), of: (f32, f32)) {
        if let Some((grip, part, from)) = self.held {
            let by = ((to.0 - from.0) / of.0, (to.1 - from.1) / of.1);
            self.part = self.moved(grip, part, by, of);
        }
    }
    /// A part whose grip has gone `by` shares of the picture.
    fn moved(&self, grip: Grip, part: Part, by: (f32, f32), of: (f32, f32)) -> Part {
        let mut made = part;
        if grip == Grip(None, None) {
            for (low, by) in [(0, by.0), (1, by.1)] {
                let by = by.clamp(-part[low], (1. - part[low + 2]).max(-part[low]));
                (made[low], made[low + 2]) = (part[low] + by, part[low + 2] + by);
            }
            return made;
        }
        for (side, by, long) in [(grip.0, by.0, of.0), (grip.1, by.1, of.1)] {
            let Some(side) = side else {
                continue;
            };
            let least = (LEAST / long).min(1.);
            made[side] = match side {
                0 | 1 => (part[side] + by).min(part[side + 2] - least).max(0.),
                _ => (part[side] + by).max(part[side - 2] + least).min(1.),
            };
        }
        if let (Some(ratio), Grip(Some(x), Some(y))) = (self.ratio, grip) {
            // About the corner across from it, as large as it's been pulled
            // and as there's room for.
            let share = ratio * of.1 / of.0;
            let (across, down) = (part[2 - x], part[4 - y]);
            let room = |side: usize, other: f32| if side < 2 { other } else { 1. - other };
            // Whichever way it went further says how large.
            let was = part[2] - part[0];
            let ways = [made[2] - made[0], (made[3] - made[1]) * share];
            let further = (ways[0] - was).abs() >= (ways[1] - was).abs();
            let wide = if further { ways[0] } else { ways[1] };
            let least = (LEAST / of.0).max(LEAST / of.1 * share);
            let wide = wide.max(least.min(was));
            let wide = wide.min(room(x, across)).min(room(y, down) * share);
            let tall = wide / share;
            made[x] = if x == 0 { across - wide } else { across + wide };
            made[y] = if y == 1 { down - tall } else { down + tall };
        }
        made
    }
    fn step(&mut self, grip: Grip, by: (f32, f32), of: (f32, f32)) {
        self.part = self.moved(grip, self.part, by, of);
    }
}

impl QuickView {
    fn crop(&mut self) -> Option<&mut Crop> {
        let edit = self.edit.as_mut().filter(|edit| edit.saving.is_none())?;
        edit.crop.as_mut()
    }
    /// How large the picture is in points, as it's turned.
    fn cropped_size(&self) -> Option<(f32, f32)> {
        let at = self.picture_at(1.)?;
        Some((f32::from(at.size.width), f32::from(at.size.height)))
    }
    /// Takes what's at a place in the picture. Whether there's anything.
    pub(super) fn press_crop(&mut self, at: Point<Pixels>) -> bool {
        let Some(of) = self.cropped_size() else {
            return false;
        };
        let at = (f32::from(at.x), f32::from(at.y));
        self.crop().is_some_and(|crop| crop.press(at, of))
    }
    /// Whether it's being dragged.
    pub(super) fn drag_crop(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(of) = self.cropped_size() else {
            return false;
        };
        let Some(crop) = self.crop().filter(|crop| crop.held.is_some()) else {
            return false;
        };
        crop.drag((f32::from(to.x), f32::from(to.y)), of);
        cx.notify();
        true
    }
    pub(super) fn let_crop_go(&mut self, cx: &mut Context<Self>) {
        if self.crop().is_some_and(|crop| crop.held.take().is_some()) {
            cx.notify();
        }
    }
    /// Where the frame is, on its way there as the picture turns.
    pub(super) fn crop_frame(&self) -> Option<Bounds<Pixels>> {
        let edit = self.edit.as_ref()?;
        let crop = edit.crop.as_ref()?;
        let at = self.picture_at(1.)?;
        let place = |x: f32, y: f32| at.origin + point(at.size.width * x, at.size.height * y);
        let [left, top, right, bottom] = crop.part;
        let to = Bounds::from_corners(place(left, top), place(right, bottom));
        let Some(from) = crop.turned_from.filter(|_| edit.turning.sample().1) else {
            return Some(to);
        };
        let gone = edit.turning.gone();
        let between = |from: Point<Pixels>, to: Point<Pixels>| {
            point(
                from.x + (to.x - from.x) * gone,
                from.y + (to.y - from.y) * gone,
            )
        };
        Some(Bounds::from_corners(
            between(from.origin, to.origin),
            between(from.bottom_right(), to.bottom_right()),
        ))
    }

    /// The frame over the picture, what's outside it darker.
    pub(super) fn cropper(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.edit.as_ref()?;
        let crop = edit.crop.as_ref()?;
        let (frame, whole) = (self.crop_frame()?, self.picture_at(1.)?);
        let size = self.cropped_size()?;
        let held = crop.held.is_some();
        let open = edit.opening.sample().0;
        let turning = edit.turning.sample().1;
        let shade = [
            (whole.origin, point(whole.right(), frame.top())),
            (point(whole.left(), frame.bottom()), whole.bottom_right()),
            (
                point(whole.left(), frame.top()),
                point(frame.left(), frame.bottom()),
            ),
            (
                point(frame.right(), frame.top()),
                point(whole.right(), frame.bottom()),
            ),
        ];
        let shade = shade.into_iter().filter(|_| !turning).map(|(from, to)| {
            div()
                .absolute()
                .left(from.x)
                .top(from.y)
                .w((to.x - from.x).max(px(0.)))
                .h((to.y - from.y).max(px(0.)))
                .bg(skaera::black().opacity(if held { 0.45 } else { 0.65 }))
        });
        let line = || div().absolute().bg(white().opacity(0.4));
        let thirds = [1. / 3., 2. / 3.].into_iter().flat_map(|share| {
            [
                line()
                    .left(frame.size.width * share)
                    .top_0()
                    .bottom_0()
                    .w(px(1.)),
                line()
                    .top(frame.size.height * share)
                    .left_0()
                    .right_0()
                    .h(px(1.)),
            ]
        });
        let corners = CORNERS.map(|(grip, id, label)| {
            let x = if grip.0 == Some(0) {
                frame.left()
            } else {
                frame.right()
            };
            let y = if grip.1 == Some(1) {
                frame.top()
            } else {
                frame.bottom()
            };
            let share = |side: Option<usize>| (crop.part[side.unwrap_or(0)] * 100.).round();
            let said = format!("{}% across, {}% down", share(grip.0), share(grip.1));
            let handle = div()
                .id(id)
                .debug_selector(move || id.into())
                .role(skaera::Role::Slider)
                .aria_label(label)
                .aria_value(said)
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(100.)
                .aria_numeric_value(f64::from(share(grip.0)))
                .size_full()
                .rounded_full()
                .bg(white())
                .on_key_down(
                    cx.listener(move |view, event: &skaera::KeyDownEvent, w, cx| {
                        let far = if event.keystroke.modifiers.shift {
                            10.
                        } else {
                            1.
                        } * STEP;
                        let by = match event.keystroke.key.as_str() {
                            "left" => (-far, 0.),
                            "right" => (far, 0.),
                            "up" => (0., -far),
                            "down" => (0., far),
                            _ => return,
                        };
                        if let Some(crop) = view.crop() {
                            crop.step(grip, by, size);
                        }
                        view.wake(w, cx);
                        cx.notify();
                        cx.stop_propagation();
                    }),
                );
            div()
                .absolute()
                .left(x - px(DOT / 2.))
                .top(y - px(DOT / 2.))
                .size(px(DOT))
                .child(self.ring.control(handle, id.into(), DOT / 2., cx))
        });
        let view = cx.entity().downgrade();
        let presses = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
            move |bounds, hitbox, w, cx| {
                let from = bounds.origin + whole.origin;
                let _ = view.update(cx, |view, _| {
                    if let Some(edit) = &mut view.edit {
                        edit.place = Bounds::new(from, whole.size);
                    }
                });
                let (down, moved, up) = (view.clone(), view.clone(), view);
                w.on_mouse_event(move |event: &MouseDownEvent, phase, w, cx| {
                    if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(w) {
                        let pressed = down.update(cx, |view, cx| {
                            cx.notify();
                            view.edits() && view.press_crop(event.position - from)
                        });
                        if pressed.unwrap_or(false) {
                            cx.stop_propagation();
                        }
                    }
                });
                w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() {
                        let dragged =
                            moved.update(cx, |view, cx| view.drag_crop(event.position - from, cx));
                        if dragged.unwrap_or(false) {
                            // A finger that was held goes on with it.
                            w.prevent_default();
                        }
                    }
                });
                w.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = up.update(cx, |view, cx| view.let_crop_go(cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(open)
                .child(presses)
                .children(shade)
                .child(
                    div()
                        .absolute()
                        .left(frame.left())
                        .top(frame.top())
                        .w(frame.size.width)
                        .h(frame.size.height)
                        .debug_selector(|| "quick-crop".into())
                        .border_1()
                        .border_color(white())
                        .children(thirds),
                )
                .children(corners)
                .into_any_element(),
        )
    }
    /// The shapes a part may be kept to.
    pub(super) fn crop_shapes(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let crop = self.edit.as_ref()?.crop.as_ref()?;
        let size = self.cropped_size()?;
        // Lying or standing as the picture does.
        let (wide, named) = match size.0 >= size.1 {
            true => (16. / 9., "16:9"),
            false => (9. / 16., "9:16"),
        };
        let shapes = [(None, "Free"), (Some(1.), "Square"), (Some(wide), named)];
        let active = match crop.ratio {
            None => 0,
            Some(1.) => 1,
            Some(_) => 2,
        };
        let mut style = dark(cx);
        style.accent = skaera::rgb(BLUE).into();
        let group = shapes.iter().enumerate();
        let group = group.fold(
            ToggleGroup::new("quick-shape").round(),
            |group, (at, (_, words))| {
                group.toggle(Toggle::new(format!("quick-shape-{at}"), *words))
            },
        );
        let ring = self.ring.clone();
        let group = group
            .label("Shape")
            .active(active)
            .on_activate(cx.listener(move |view, at: &usize, _, cx| {
                if let Some(crop) = view.crop() {
                    crop.choose(shapes[*at].0, size);
                }
                cx.notify();
            }))
            .build_with(&style, |at, toggle| {
                let id = format!("quick-shape-{at}");
                let named = id.clone();
                let toggle = toggle.debug_selector(move || named.clone());
                ring.control(toggle, skaera::SharedString::from(id).into(), 14., cx)
            });
        Some(group.into_any_element())
    }
    /// Where the picture that's edited is, once it's turned.
    fn picture_at(&self, open: f32) -> Option<Bounds<Pixels>> {
        let edit = self.edit.as_ref()?;
        let Content::Picture(image) = &self.page.content else {
            return None;
        };
        let whole = image.size(self.page.frame);
        let of = (whole.width.0 as f32, whole.height.0 as f32);
        let all = Bounds::new(
            Point::default(),
            skaera::size(px(self.room.width), px(self.room.height)),
        );
        let area = edit.area(all, open);
        let quarters = edit.turning.to;
        let at = super::edit::fitted(area, of, quarters);
        let sideways = quarters.round() as i32 % 2 != 0;
        Some(match sideways {
            true => Bounds::centered_at(at.center(), skaera::size(at.size.height, at.size.width)),
            false => at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OF: (f32, f32) = (800., 400.);

    fn near(part: Part, to: Part) -> bool {
        part.iter().zip(to).all(|(a, b)| (a - b).abs() < 0.001)
    }
    #[test]
    fn a_corner_is_pulled_in_and_never_out_of_the_picture() {
        let mut crop = Crop::new();
        assert!(!crop.changed());
        assert!(crop.press((790., 395.), OF));
        crop.drag((390., 295.), OF);
        assert!(near(crop.part, [0., 0., 0.5, 0.75]), "{:?}", crop.part);
        crop.drag((2000., 2000.), OF);
        assert!(!crop.changed());
        // Past the other side, it's as small as it gets.
        crop.drag((-900., -900.), OF);
        assert!(near(crop.part, [0., 0., 0.075, 0.15]), "{:?}", crop.part);
    }
    #[test]
    fn its_middle_moves_it_and_an_edge_only_itself() {
        let mut crop = Crop::new();
        crop.part = [0.25, 0.25, 0.75, 0.75];
        assert!(crop.press((400., 200.), OF));
        crop.drag((2000., 240.), OF);
        assert!(near(crop.part, [0.5, 0.35, 1., 0.85]), "{:?}", crop.part);
        assert!(crop.press((400., 240.), OF));
        crop.drag((200., 0.), OF);
        assert!(near(crop.part, [0.25, 0.35, 1., 0.85]), "{:?}", crop.part);
        assert!(!crop.press((10., 200.), OF));
    }
    #[test]
    fn a_shape_is_kept_as_its_corners_are_pulled_and_as_it_turns() {
        let mut crop = Crop::new();
        crop.choose(Some(1.), OF);
        assert!(near(crop.part, [0.25, 0., 0.75, 1.]), "{:?}", crop.part);
        assert!(crop.press((600., 400.), OF));
        crop.drag((500., 300.), OF);
        assert!(near(crop.part, [0.25, 0., 0.625, 0.75]), "{:?}", crop.part);
        // Pulled in one way only, it still shrinks.
        crop.drag((500., 400.), OF);
        assert!(near(crop.part, [0.25, 0., 0.625, 0.75]), "{:?}", crop.part);
        crop.drag((5000., 5000.), OF);
        assert!(near(crop.part, [0.25, 0., 0.75, 1.]), "{:?}", crop.part);

        let mut crop = Crop::new();
        crop.part = [0.1, 0.2, 0.5, 0.9];
        crop.turn();
        assert!(near(crop.part, [0.2, 0.5, 0.9, 0.9]), "{:?}", crop.part);
        (0..3).for_each(|_| crop.turn());
        assert!(near(crop.part, [0.1, 0.2, 0.5, 0.9]), "{:?}", crop.part);
    }
}

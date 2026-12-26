//! Editing in the quick view: a video's ends trimmed on the bar, a picture
//! cropped, and either turned.
use super::{
    Content, HEADER, INSIDE, QuickView,
    crop::{Crop, Part},
    dark,
    glass::glass,
    playing::Playing,
    scrub, seek,
    trim::End,
    trim::RESTED,
    trim::Trim,
};
use jellyfiche_player::trim::Edit;
use skaera::widgets::{
    Button, ButtonSize,
    motion::{self, Fade},
};
use skaera::{
    AnyElement, Bounds, ContentMask, Context, Corners, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent, Size, TouchPhase,
    Window, canvas, div, fill, point, prelude::*, px, size, white,
};
use std::{
    f32::consts::FRAC_PI_2,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

/// How long a turn takes, springing a little past and back.
const TURN: f32 = 0.55;
/// Where the small pictures begin on the bar, past the play button, and how
/// far they end from its other end.
const BEGINS: f32 = 52.;
const ENDS: f32 = 14.;
const STRIP: f32 = 42.;
/// The frame round the part that's kept, and its two handles.
const RIM: f32 = 3.5;
const HANDLE: f32 = 11.5;
/// The picture over an end, held and not: its width, and height by it.
const LENS: (f32, f32) = (66., 84.);
const LENS_TALL: f32 = 0.72;
/// How far over the bar they are.
const OVER: f32 = 11.;
/// The foot below the bar.
pub(super) const FOOT: f32 = 84.;

/// What's to be saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Change {
    /// Quarter turns clockwise.
    pub(crate) turn: u8,
    /// The part of a video.
    pub(crate) part: Option<Edit>,
    /// The part of a picture, once it's turned.
    pub(crate) crop: Option<Part>,
}

/// A turn as it's seen, in quarters.
pub(super) struct Turning {
    from: f32,
    pub(super) to: f32,
    start: Instant,
}
impl Turning {
    fn head_for(&mut self, to: f32, animate: bool) {
        self.from = if animate { self.sample().0 } else { to };
        (self.to, self.start) = (to, motion::now());
    }
    /// How much of the way it has gone.
    pub(super) fn gone(&self) -> f32 {
        match self.sample() {
            (now, true) => (now - self.from) / (self.to - self.from),
            _ => 1.,
        }
    }
    pub(super) fn sample(&self) -> (f32, bool) {
        let share = motion::elapsed(self.start).as_secs_f32() / TURN;
        if share >= 1. || self.from == self.to {
            return (self.to, false);
        }
        let turned = motion::spring(share);
        (self.from + (self.to - self.from) * turned, true)
    }
}

pub(super) struct Editing {
    /// From the view of the file to this.
    pub(super) opening: Fade,
    /// Quarter turns anticlockwise asked for.
    taps: i32,
    pub(super) turning: Turning,
    pub(super) trim: Option<Trim>,
    pub(super) crop: Option<Crop>,
    /// Where in the window what's dragged is: the picture, or the bar.
    pub(super) place: Bounds<Pixels>,
    /// Where a finger that drags it has got to.
    finger: Option<Point<Pixels>>,
    pub(super) saving: Option<Arc<AtomicBool>>,
}
impl Editing {
    fn new(playing: Option<&Playing>, animate: bool) -> Self {
        let mut opening = Fade::new(motion::MOVE, 0.);
        opening.head_for(1., animate);
        Editing {
            opening,
            taps: 0,
            turning: Turning {
                from: 0.,
                to: 0.,
                start: motion::now(),
            },
            trim: playing.map(|playing| Trim::new(playing.length, playing.frame())),
            crop: playing.is_none().then(Crop::new),
            place: Bounds::default(),
            finger: None,
            saving: None,
        }
    }
    pub(super) fn change(&self) -> Option<Change> {
        let turn = (-self.taps).rem_euclid(4) as u8;
        let trim = self.trim.as_ref();
        let crop = self.crop.as_ref().filter(|crop| crop.changed());
        let crop = crop.map(|crop| crop.part);
        if turn == 0 && crop.is_none() && !trim.is_some_and(Trim::changed) {
            return None;
        }
        let part = trim.map(|trim| {
            let (from, until) = trim.part();
            Edit {
                from: (from * 1e9) as i64,
                // Sound that goes on after the last frame stays with it.
                until: match trim.to_the_end() {
                    true => i64::MAX / 4,
                    false => (until * 1e9) as i64,
                },
                turn,
            }
        });
        Some(Change { turn, part, crop })
    }
    /// Where what's edited goes, in all of the view.
    pub(super) fn area(&self, all: Bounds<Pixels>, open: f32) -> Bounds<Pixels> {
        let foot = match &self.trim {
            Some(_) => FOOT + seek::HEIGHT + OVER + LENS.0 * LENS_TALL + 16.,
            None => FOOT + 4.,
        };
        Bounds::from_corners(
            point(
                all.left() + px(12. * open),
                all.top() + px((HEADER + 8.) * open),
            ),
            point(all.right() - px(12. * open), all.bottom() - px(foot * open)),
        )
    }
    fn is_over(&self) -> bool {
        self.opening.to() == 0. && !self.opening.sample().1
    }
}

/// Where something of a size goes in an area, turned by so many quarters
/// anticlockwise: its place before it's turned, all of it in sight.
pub(super) fn fitted(area: Bounds<Pixels>, of: (f32, f32), quarters: f32) -> Bounds<Pixels> {
    let (across, down) = (f32::from(area.size.width), f32::from(area.size.height));
    let upright = (across / of.0).min(down / of.1);
    let sideways = (across / of.1).min(down / of.0);
    let share = (quarters * FRAC_PI_2).sin().powi(2);
    let scale = upright + (sideways - upright) * share;
    let fitted: Size<Pixels> = size(px(of.0 * scale), px(of.1 * scale));
    Bounds::centered_at(area.center(), fitted)
}

impl QuickView {
    /// In the middle of editing, rather than on the way in or out of it.
    pub(super) fn edits(&self) -> bool {
        self.edit
            .as_ref()
            .is_some_and(|edit| edit.opening.to() > 0.)
    }
    pub(crate) fn change(&self) -> Option<Change> {
        self.edit.as_ref()?.change()
    }
    /// What's being saved isn't changed meanwhile.
    pub(super) fn is_saving(&self) -> bool {
        self.edit.as_ref().is_some_and(|edit| edit.saving.is_some())
    }
    /// It's being saved, until `saving` is set or it's done.
    pub(crate) fn saving(&mut self, saving: Option<Arc<AtomicBool>>, cx: &mut Context<Self>) {
        if let Some(edit) = &mut self.edit {
            edit.saving = saving;
            cx.notify();
        }
    }
    pub(super) fn start_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let playing = match &self.page.content {
            Content::Playing(playing) => Some(&**playing),
            _ => None,
        };
        let animate = motion::animate(cx);
        self.edit = Some(Editing::new(playing, animate));
        self.zoom = Default::default();
        self.bare.head_for(0., animate);
        self.settings = false;
        self.focus.focus(w);
        self.wake(w, cx);
        cx.notify();
    }
    /// Leaves it as it was; what's being saved is stopped, and can be changed
    /// again.
    pub(super) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        match self.edit.as_ref().and_then(|edit| edit.saving.as_ref()) {
            Some(stop) => stop.store(true, Ordering::Release),
            None => self.stop_edit(cx),
        }
    }
    pub(crate) fn stop_edit(&mut self, cx: &mut Context<Self>) {
        let animate = motion::animate(cx);
        if let Some(edit) = &mut self.edit {
            edit.opening.head_for(0., animate);
            // It turns back as it leaves, the short way.
            let turned = (edit.taps % 4) as f32;
            edit.turning.head_for(turned, false);
            edit.taps = if turned > 2. { 4 } else { 0 };
            edit.turning.head_for(edit.taps as f32, animate);
        }
        cx.notify();
    }
    /// Lets go of what it had, once it's out of sight.
    pub(super) fn end_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        if let Some(trim) = edit.trim {
            let ends = trim.ends.into_iter().flatten().map(|end| end.1);
            for image in trim.small.into_values().chain(ends) {
                crate::design::let_go_of(image, cx);
            }
        }
        if let Some(playing) = self.playing()
            && let Some(strip) = &playing.strip
        {
            strip.want(Vec::new());
        }
    }
    /// Before it's drawn: what moves by itself goes on.
    pub(super) fn step_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else {
            return;
        };
        if edit.is_over() {
            self.end_edit(cx);
            return;
        }
        let mut moving = edit.opening.sample().1 || edit.turning.sample().1;
        if let Some(trim) = &mut edit.trim {
            moving |= trim.spread.sample().1 || trim.grown.iter().any(|grown| grown.sample().1);
            if trim.along(self.strip_width, Instant::now()) {
                moving = true;
                if let Some(x) = self.finger {
                    self.drag_end(x, cx);
                }
            }
        }
        if moving {
            w.request_animation_frame();
        }
        self.gather_edit(cx);
    }
    /// Takes the small pictures made since; whether there were any.
    pub(super) fn gather_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let width = self.strip_width;
        let Content::Playing(playing) = &self.page.content else {
            return false;
        };
        let (Some(strip), Some(trim)) = (
            &playing.strip,
            self.edit.as_mut().and_then(|edit| edit.trim.as_mut()),
        ) else {
            return false;
        };
        let (gone, new) = trim.gather(strip, width);
        for image in gone {
            crate::design::let_go_of(image, cx);
        }
        new
    }
    /// Played to the end of the part, it starts again from its beginning.
    pub(super) fn loop_part(&mut self) {
        let Some(trim) = self.edit.as_ref().and_then(|edit| edit.trim.as_ref()) else {
            return;
        };
        let ((from, until), held) = (trim.part(), trim.held.is_some());
        let Some(playing) = self.playing() else {
            return;
        };
        let half = playing.frame() / 2.;
        let past = playing.last.at as f64 / 1e9 > until - half;
        let ended = playing.last.ended && until > playing.length - 2. * half;
        if !held && !playing.last.seeking && (playing.last.playing && past || ended) {
            playing.look(from, true);
            playing.player.play();
        }
    }
    /// The play button, while a part is chosen: from its start, if the video
    /// is anywhere else.
    pub(super) fn play_part(&mut self) -> bool {
        let Some(trim) = self.edit.as_ref().and_then(|edit| edit.trim.as_ref()) else {
            return false;
        };
        let (from, until) = trim.part();
        let Some(playing) = self.playing() else {
            return false;
        };
        let (at, half) = (playing.bar.now(), playing.frame() / 2.);
        if !playing.last.playing && !(from - half..until - 3. * half).contains(&at) {
            playing.look(from, true);
        }
        playing.toggle();
        true
    }
    fn turn(&mut self, cx: &mut Context<Self>) {
        if self.is_saving() {
            return;
        }
        let frame = self.crop_frame();
        if let Some(edit) = &mut self.edit {
            if let Some(crop) = &mut edit.crop {
                crop.turned_from = frame;
                crop.turn();
            }
            edit.taps += 1;
            let to = edit.taps as f32;
            edit.turning.head_for(to, motion::animate(cx));
        }
        cx.notify();
    }
    fn reset_edit(&mut self, cx: &mut Context<Self>) {
        if self.is_saving() {
            return;
        }
        let frame = self.crop_frame();
        if let Some(edit) = &mut self.edit {
            if let Some(crop) = &mut edit.crop {
                crop.turned_from = frame;
                crop.reset();
            }
            // The short way round, to upright.
            edit.taps = (edit.taps as f32 / 4.).round() as i32 * 4;
            let to = edit.taps as f32;
            edit.turning.head_for(to, motion::animate(cx));
            if let Some(trim) = &mut edit.trim {
                trim.reset();
            }
        }
        cx.notify();
    }

    /// A finger moves what's under it. It comes as scrolling, from where it
    /// went down. Whether it's this that has it.
    pub(super) fn finger_edits(
        &mut self,
        event: &ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (true, Some(touch)) = (self.edits(), self.finger_at) else {
            return false;
        };
        let Some(edit) = &mut self.edit else {
            return false;
        };
        let ScrollDelta::Pixels(by) = event.delta else {
            return false;
        };
        let (place, held) = (edit.place, edit.finger);
        if event.touch_phase != TouchPhase::Moved {
            if edit.finger.take().is_some() {
                self.let_crop_go(cx);
                self.let_end_go(cx);
            }
            return false;
        }
        let from = held.unwrap_or(touch.at);
        let to = from + by;
        edit.finger = Some(to);
        let along = |at: Point<Pixels>| f32::from(at.x - place.left()) - BEGINS;
        if edit.trim.is_some() {
            if held.is_none() && place.contains(&from) && along(from) > -HANDLE - 4. {
                self.press_end(along(from), w, cx);
            }
            if self.finger.is_some() {
                self.drag_end(along(to), cx);
            }
        } else {
            if held.is_none() {
                self.press_crop(from - place.origin);
            }
            self.drag_crop(to - place.origin, cx);
        }
        true
    }
    fn press_end(&mut self, x: f32, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_saving() {
            return;
        }
        let animate = motion::animate(cx);
        let width = self.strip_width;
        let Some(trim) = self.edit.as_mut().and_then(|edit| edit.trim.as_mut()) else {
            return;
        };
        let end = trim.press(x, width, Instant::now());
        match end {
            End::From => trim.grown[0].head_for(1., animate),
            End::Until => trim.grown[1].head_for(1., animate),
            End::Head => {}
        }
        if let Some(playing) = self.playing()
            && playing.last.playing
        {
            playing.player.pause();
        }
        self.finger = Some(x);
        self.drag_end(x, cx);
        if end == End::Head {
            return;
        }
        // Once it has rested, its frames are spread out.
        self.resting = Some(cx.spawn_in(w, async move |this, cx| {
            let mut wait = RESTED;
            loop {
                cx.background_executor().timer(wait).await;
                let left = this.update(cx, |view, cx| {
                    let animate = motion::animate(cx);
                    let trim = view.edit.as_mut()?.trim.as_mut()?;
                    let left = trim.rest(width, Instant::now(), animate);
                    if left.is_none() {
                        cx.notify();
                    }
                    left
                });
                match left {
                    Ok(Some(left)) => wait = left,
                    _ => break,
                }
            }
        }));
    }
    fn drag_end(&mut self, x: f32, cx: &mut Context<Self>) {
        let width = self.strip_width;
        let Some(trim) = self.edit.as_mut().and_then(|edit| edit.trim.as_mut()) else {
            return;
        };
        let was = (trim.from, trim.until);
        let to = trim.drag(x, width, Instant::now());
        let exactly = trim.spread.to() > 0.;
        let changed = was != (trim.from, trim.until);
        self.finger = Some(x);
        if let Some(to) = to
            && let Some(playing) = self.playing()
            && (changed || (playing.bar.now() - to).abs() > playing.frame() / 2.)
        {
            playing.look(to, exactly);
        }
        self.moved = motion::now();
        cx.notify();
    }
    fn let_end_go(&mut self, cx: &mut Context<Self>) {
        let animate = motion::animate(cx);
        let trim = self.edit.as_mut().and_then(|edit| edit.trim.as_mut());
        let Some(trim) = trim.filter(|trim| trim.held.is_some()) else {
            return;
        };
        let end = trim.release(animate);
        for grown in &mut trim.grown {
            grown.head_for(0., animate);
        }
        let to = end.filter(|end| *end != End::Head);
        let to = to.map(|end| trim.time_of(end));
        (self.finger, self.resting) = (None, None);
        if let Some(playing) = self.playing() {
            let to = to.unwrap_or(playing.bar.now());
            playing.look(to, true);
        }
        cx.notify();
    }
    /// An end goes by `frames`, by a key or a screen reader.
    fn step_end(&mut self, end: End, frames: i64, cx: &mut Context<Self>) {
        if self.is_saving() {
            return;
        }
        let Some(trim) = self.edit.as_mut().and_then(|edit| edit.trim.as_mut()) else {
            return;
        };
        let to = trim.step(end, frames);
        if let Some(playing) = self.playing() {
            if playing.last.playing {
                playing.player.pause();
            }
            playing.look(to, true);
        }
        cx.notify();
    }

    /// The picture or video being edited, drawn by itself in the middle.
    pub(super) fn edited(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.edit.as_ref()?;
        let (open, _) = edit.opening.sample();
        let (quarters, _) = edit.turning.sample();
        let whole = Bounds::new(
            Default::default(),
            size(px(self.room.width), px(self.room.height)),
        );
        let area = edit.area(whole, open);
        let round = if edit.crop.is_some() { 0. } else { 18. };
        let frame = self.page.frame;
        let picture = match &self.page.content {
            Content::Picture(image) => Some(image.clone()),
            _ => None,
        };
        let view = cx.entity().downgrade();
        let shown = canvas(
            |_, _, _| {},
            move |bounds, (), w, cx| {
                let room = area + bounds.origin;
                let (corners, angle) = (Corners::all(px(round * open)), -quarters * FRAC_PI_2);
                if let Some(image) = picture {
                    let whole = image.size(frame);
                    let of = (whole.width.0 as f32, whole.height.0 as f32);
                    let at = fitted(room, of, quarters);
                    let _ = w.paint_turned_image(at, angle, corners, image, frame, false);
                    return;
                }
                let _ = view.update(cx, |view, _| {
                    if let Some(playing) = view.playing()
                        && let Some(of) = playing.upright()
                    {
                        let at = fitted(room, of, quarters);
                        playing.paint_at(at, corners, angle, None, w);
                    }
                });
            },
        )
        .size_full();
        Some(
            div()
                .relative()
                .size_full()
                .child(shown)
                .children(self.cropper(cx))
                .into_any_element(),
        )
    }

    pub(super) fn edit_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut style = dark(cx);
        let saving = self.is_saving();
        let nothing = self.change().is_none();
        let cancel = Button::new("quick-cancel")
            .flat()
            .pill()
            .size(ButtonSize::Large)
            .label("Cancel")
            .on_click(cx.listener(|view, _, w, cx| {
                view.cancel_edit(cx);
                view.focus.focus(w);
            }))
            .build(&style)
            .h(px(INSIDE))
            .debug_selector(|| "quick-cancel".into());
        let browser = self.browser.clone();
        style.accent = skaera::rgb(BLUE).into();
        let save = Button::new("quick-save")
            .primary()
            .pill()
            .size(ButtonSize::Large)
            .label(if saving { "Saving" } else { "Save" })
            .chevron(!saving)
            .busy(saving)
            .disabled(nothing || saving)
            .on_click(cx.listener(|view, _, w, cx| {
                let browser = view.browser.clone();
                w.defer(cx, move |_, cx| {
                    let _ = browser.update(cx, |browser, cx| browser.quick_save_menu(cx));
                });
            }))
            .build(&style)
            .h(px(44.))
            .debug_selector(|| "quick-save".into());
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEADER))
            .px(px(16.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white())
                    .child("Edit"),
            )
            .child(self.holds(
                glass(22.).h(px(44.)).flex().items_center(),
                cancel,
                "quick-cancel",
                cx,
            ))
            .child(
                div()
                    .relative()
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let _ = browser.update(cx, |browser, _| {
                                    let mut buttons = browser.menu_buttons.borrow_mut();
                                    buttons.insert("quick-save", bounds);
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(self.ring.control(save, "quick-save".into(), 22., cx)),
            )
            .into_any_element()
    }

    pub(super) fn edit_foot(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let style = dark(cx);
        let across = match self.phone {
            true => width - 24.,
            false => (width - 48.).min(600.),
        };
        self.strip_width = across - BEGINS - ENDS;
        let bar = self.trim_bar(across, cx);
        let long = self.edit.as_ref().and_then(|edit| {
            let trim = edit.trim.as_ref()?;
            let (from, until) = trim.part();
            // Shorter than a few seconds, its frames count.
            let fine = until - from < 10.;
            let frame = (until - from) / (trim.until - trim.from) as f64;
            Some(format!("{} long", scrub::clock(until - from, frame, fine)))
        });
        let reset = Button::new("quick-reset")
            .flat()
            .pill()
            .size(ButtonSize::Large)
            .label("Reset")
            .disabled(self.change().is_none() || self.is_saving())
            .on_click(cx.listener(|view, _, _, cx| view.reset_edit(cx)))
            .build(&style)
            .h(px(INSIDE))
            .debug_selector(|| "quick-reset".into());
        let shapes = self.crop_shapes(cx);
        let turn = self.round("quick-turn", "rotate", "Rotate", cx, |view, _, cx| {
            view.turn(cx);
        });
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .pb(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(20.))
            .children(bar)
            .child(
                div()
                    .relative()
                    .w(px(across))
                    .h(px(44.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(white())
                            .children(long)
                            .children(shapes),
                    )
                    .child(self.ring.control(reset, "quick-reset".into(), 22., cx))
                    .child(turn),
            )
            .into_any_element()
    }

    /// The bar a video is trimmed on, and over its two ends the first and
    /// the last frame.
    fn trim_bar(&mut self, across: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let play = self.play_button(cx);
        let width = self.strip_width;
        let trim = self.edit.as_ref()?.trim.as_ref()?;
        let (from, until) = trim.part();
        let (left, right) = (trim.place(from, width), trim.place(until, width));
        let gone = trim.spread.sample().0;
        let held = trim.held.as_ref().map(|held| held.end);
        let view = cx.entity().downgrade();
        // Where the two pictures are, over their ends but clear of each other.
        let wide = trim.grown.map(|grown| {
            let (rest, held) = LENS;
            rest + (held - rest) * grown.sample().0
        });
        let apart = (wide[0] + wide[1]) / 2. + 8.;
        let edges = (wide[0] / 2., across - wide[1] / 2.);
        let mut at = [BEGINS + left, BEGINS + right].map(|at| at.clamp(edges.0, across - 33.));
        let short = (apart - (at[1] - at[0])).max(0.);
        // The one that's held stays, and the other makes room.
        let share = match held {
            Some(End::From) => 0.,
            Some(End::Until) => 1.,
            _ => 0.5,
        };
        at = [at[0] - short * share, at[1] + short * (1. - share)];
        let over = (at[1] - edges.1).max(0.);
        at = [at[0] - over, at[1] - over];
        let under = (edges.0 - at[0]).max(0.);
        at = [at[0] + under, at[1] + under];
        let ends = [End::From, End::Until].map(|end| {
            let side = usize::from(end == End::Until);
            let live = held == Some(end)
                || trim.ends[side]
                    .as_ref()
                    .is_none_or(|(frame, _)| *frame != trim.frame_of(end));
            let still = trim.ends[side].as_ref().map(|(_, image)| image.clone());
            // Only the player's own frame is ever ahead of it.
            let live = live && (held == Some(end) || self.shows_end(end));
            let (wide, tall) = (wide[side], wide[side] * LENS_TALL);
            let view = view.clone();
            let shown = match held {
                Some(held) if held != End::Head && held != end => 1. - gone,
                _ => 1.,
            };
            div()
                .absolute()
                .left(px(at[side] - wide / 2.))
                .bottom(px(seek::HEIGHT + OVER))
                .w(px(wide))
                .h(px(tall))
                .opacity(shown)
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), w, cx| {
                            seek::framed(bounds, 11., w, |corners, w| {
                                let _ = view.update(cx, |view, _| match (live, still) {
                                    (true, _) => {
                                        if let Some(playing) = view.playing() {
                                            playing.paint(bounds, corners, true, w);
                                        }
                                    }
                                    (false, Some(image)) => {
                                        let _ = w.paint_image(bounds, corners, image, 0, false);
                                    }
                                    _ => {}
                                });
                            });
                        },
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .pb(px(2.))
                        .flex()
                        .items_end()
                        .justify_center()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(white())
                        .child(trim.said(end)),
                )
        });
        let handles = [(End::From, left), (End::Until, right)].map(|(end, at)| {
            let (id, label) = match end {
                End::Until => ("quick-until", "End"),
                _ => ("quick-from", "Start"),
            };
            let second = (1. / ((until - from) / (trim.until - trim.from) as f64)).round() as i64;
            let handle = div()
                .id(id)
                .debug_selector(move || id.into())
                .role(skaera::Role::Slider)
                .aria_label(label)
                .aria_value(trim.said(end))
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(trim.time_of(End::Until))
                .aria_numeric_value(trim.time_of(end))
                .size_full()
                .on_key_down(
                    cx.listener(move |view, event: &skaera::KeyDownEvent, w, cx| {
                        let by = match event.keystroke.key.as_str() {
                            "left" => -1,
                            "right" => 1,
                            "pagedown" | "down" => -second,
                            "pageup" | "up" => second,
                            "home" => i64::MIN / 4,
                            "end" => i64::MAX / 4,
                            "space" if event.is_held => return cx.stop_propagation(),
                            "space" => {
                                view.play_part();
                                cx.stop_propagation();
                                return cx.notify();
                            }
                            _ => return,
                        };
                        view.step_end(end, by, cx);
                        view.wake(w, cx);
                        cx.stop_propagation();
                    }),
                );
            div()
                .absolute()
                .left(px(BEGINS + at - 8.))
                .top(px((seek::HEIGHT - 46.) / 2.))
                .w(px(16.))
                .h(px(46.))
                .when(!(-1.0..=width + 1.).contains(&at), |hidden| {
                    hidden.invisible()
                })
                .child(self.ring.control(handle, id.into(), 8., cx))
        });
        let strip = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
            move |bounds, hitbox, w, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.paint_strip(bounds, w, cx);
                    if let Some(edit) = &mut view.edit {
                        edit.place = bounds;
                    }
                });
                let (down, moved, up) = (view.clone(), view.clone(), view);
                let left = bounds.left() + px(BEGINS);
                w.on_mouse_event(move |event: &MouseDownEvent, phase, w, cx| {
                    let on_play = event.position.x < left - px(HANDLE + 4.);
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(w)
                        && !on_play
                    {
                        let x = f32::from(event.position.x - left);
                        let _ = down.update(cx, |view, cx| view.press_end(x, w, cx));
                        cx.stop_propagation();
                    }
                });
                w.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        let x = f32::from(event.position.x - left);
                        let _ = moved.update(cx, |view, cx| {
                            if view.finger.is_some() {
                                view.drag_end(x, cx);
                            }
                        });
                    }
                });
                w.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = up.update(cx, |view, cx| view.let_end_go(cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        Some(
            glass(22.)
                .relative()
                .w(px(across))
                .h(px(seek::HEIGHT))
                .child(strip)
                .children(handles)
                .children(ends)
                .child(
                    div()
                        .absolute()
                        .left(px(4.))
                        .top(px((seek::HEIGHT - 44.) / 2. - 1.))
                        .child(play),
                )
                .into_any_element(),
        )
    }
    /// The player's frame is this end's.
    fn shows_end(&self, end: End) -> bool {
        let trim = self.edit.as_ref().and_then(|edit| edit.trim.as_ref());
        match (&self.page.content, trim) {
            (Content::Playing(playing), Some(trim)) => {
                let off = playing.bar.now() - trim.time_of(end);
                !playing.last.playing && off.abs() < playing.frame() / 2.
            }
            _ => false,
        }
    }

    /// The small pictures, the part that's kept framed in white, and where
    /// the video is.
    fn paint_strip(&self, bounds: Bounds<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(trim) = self.edit.as_ref().and_then(|edit| edit.trim.as_ref()) else {
            return;
        };
        let width = self.strip_width;
        let (left, middle) = (bounds.left() + px(BEGINS), bounds.center().y);
        let area = Bounds::new(
            point(left, middle - px(STRIP / 2.)),
            size(px(width), px(STRIP)),
        );
        let radius = Corners::all(px(10.));
        let place = |from: f32, until: f32| {
            Bounds::from_corners(
                point(left + px(from), area.top()),
                point(left + px(until), area.bottom()),
            )
        };
        let (from, until) = trim.part();
        let (from, until) = (trim.place(from, width), trim.place(until, width));
        let mask = ContentMask {
            bounds: area,
            corner_radii: radius,
            corner_bounds: area,
        };
        w.with_content_mask(Some(mask), |w| {
            w.paint_quad(fill(area, white().opacity(0.08)));
            for cell in trim.cells(width) {
                if let Some(image) = trim.nearest(cell.at) {
                    let at = place(cell.left, cell.left + cell.width);
                    let _ = w.paint_image(at, Corners::default(), image, 0, false);
                }
            }
            let shade = skaera::black().opacity(0.73);
            for (from, until) in [(0., from.min(width)), (until.max(0.), width)] {
                if until > from {
                    w.paint_quad(fill(place(from, until), shade));
                }
            }
        });
        // The frame runs off the bar with what it's round.
        let past = |inside: bool| px(if inside { HANDLE } else { 0. });
        let room = Bounds::from_corners(
            point(left - past(from > -1.), bounds.top()),
            point(area.right() + past(until < width + 1.), bounds.bottom()),
        );
        let mask = ContentMask {
            bounds: room,
            ..Default::default()
        };
        w.with_content_mask(Some(mask), |w| {
            let (top, bottom) = (area.top() - px(2.), area.bottom() + px(2.));
            let part = |from: f32, until: f32, top, bottom| {
                Bounds::from_corners(point(left + px(from), top), point(left + px(until), bottom))
            };
            for (top, bottom) in [(top, top + px(RIM)), (bottom - px(RIM), bottom)] {
                let along = part(from - 1., until + 1., top, bottom);
                w.paint_quad(fill(along, white()));
            }
            let round = px(10.);
            let handles = [
                (
                    from - HANDLE + 4.5,
                    Corners {
                        top_left: round,
                        bottom_left: round,
                        ..Default::default()
                    },
                ),
                (
                    until - 4.5,
                    Corners {
                        top_right: round,
                        bottom_right: round,
                        ..Default::default()
                    },
                ),
            ];
            for (at, corners) in handles {
                let handle = part(at, at + HANDLE, top, bottom);
                w.paint_quad(fill(handle, white()).corner_radii(corners));
                let grip = Bounds::centered_at(handle.center(), size(px(2.5), px(16.)));
                let grey = skaera::black().opacity(0.55);
                w.paint_quad(fill(grip, grey).corner_radii(px(1.25)));
            }
        });
        // It goes on by itself as the video plays.
        let held = trim.held.as_ref().is_some_and(|held| held.end != End::Head);
        if let Content::Playing(playing) = &self.page.content
            && !held
        {
            let (window, bar) = (trim.window(), playing.bar.clone());
            let x = move |at: f64| ((at - window.0) / window.1) as f32 * width;
            let at = x(bar.now());
            let line = Bounds::centered_at(point(left + px(at), middle), size(px(3.5), px(54.)));
            let now = std::rc::Rc::new(move || skaera::Float {
                offset: point(px(x(bar.now()).clamp(from, until) - at), px(0.)),
                moving: bar.moving(),
                ..skaera::Float::REST
            });
            w.paint_floating(line.center(), now, cx, move |w, _| {
                w.paint_quad(fill(line, skaera::rgb(BLUE)).corner_radii(px(1.75)));
            });
        }
    }
}
/// The blue of what's saved and where it plays, over any picture.
pub(super) const BLUE: u32 = 0x4687d7;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_it_all_stays_in_sight() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(400.), px(600.)));
        let wide = |quarters| f32::from(fitted(area, (1600., 800.), quarters).size.width);
        assert_eq!(wide(0.), 400.);
        // On its side it's as tall as there's room for.
        assert!((wide(1.) - 600.).abs() < 0.01);
        assert!((wide(3.) - 600.).abs() < 0.01);
        assert!((400.0..600.).contains(&wide(0.5)));
        assert!((wide(2.) - 400.).abs() < 0.01);
    }
}

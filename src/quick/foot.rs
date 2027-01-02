//! What's at the foot of a video or a sound: play, how far it is, the bar and
//! how it's played. And the hands that go through it.
use super::{Content, HEADER, QuickView, dark, playing::Playing, scrub, white};
#[cfg(not(target_os = "ios"))]
use super::{edit, seek};
use crate::design::icon;
use skaera::widgets::style::radius;
use skaera::widgets::{
    Button, ButtonSize, Popover, Switch, Toggle, ToggleGroup,
    motion::{self, Fade},
};
use skaera::{
    AnyElement, App, Bounds, Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, ScrollDelta, ScrollWheelEvent, TouchPhase, Window, canvas, div,
    linear_color_stop, linear_gradient, prelude::*, px,
};

/// How much of the foot it takes.
pub(super) const FOOT: f32 = BAR + 2. * SIDE;
/// How tall the glass a video's bar is on is.
const BAR: f32 = 52.;
/// How much a sound's bar and buttons take.
pub(super) const SONG_FOOT: f32 = 56. + 20. + 12. + 80.;
/// How far the buttons beside play go, in seconds.
const SKIP: f64 = 10.;
const SIDE: f32 = 12.;
const BUTTON: f32 = 44.;
/// How wide it is under a sound at the most.
const SONG: f32 = 440.;
/// How far up a video's shade goes over it.
const SHADE: f32 = 60.;
/// How many times further than two fingers on a touchpad Skaera scrolls.
const TOUCHPAD: f32 = 3.;
const SPEEDS: [f64; 5] = [0.5, 1., 1.25, 1.5, 2.];
/// Up to this many can be chosen side by side.
const TOGGLES: usize = 3;

/// What has hold of a video or a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hold {
    /// The pointer, on the bar.
    Bar,
    /// A finger that came down on the bar, and is here now.
    Finger(Point<Pixels>),
    /// Two fingers on a touchpad, over the bar.
    Fingers,
}
/// How far from the handle a pointer and a finger still take it.
const REACH: (f64, f64) = (12., 22.);
/// Where a finger came down.
#[derive(Clone, Copy, Debug)]
pub(super) struct Touch {
    pub(super) at: Point<Pixels>,
    on_bar: bool,
}

/// How far along the `bar` a place is, and how far up from it.
fn on_bar(bar: Bounds<Pixels>, at: Point<Pixels>) -> (f32, f32) {
    let up = bar.center().y - at.y;
    ((at.x - bar.left()).into(), up.into())
}

impl QuickView {
    /// How much of the window's foot its controls take: a toast goes above.
    pub(crate) fn foot_room(&self) -> f32 {
        let playing = matches!(self.page.content, Content::Playing(_));
        #[cfg(not(target_os = "ios"))]
        if self.edits() {
            return edit::FOOT + if playing { seek::HEIGHT } else { 0. };
        }
        match playing {
            true if self.page.is_sound() => self.under_song(&self.page) + SONG_FOOT,
            true => FOOT,
            false => 20.,
        }
    }

    /// The foot of the file most in sight. That's the one before while the
    /// arrow keys bring the next, which is the current one from the start.
    pub(super) fn foot(
        &mut self,
        width: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let offset = self.pager.offset();
        let before = usize::from(offset > 0.);
        let before = (offset.abs() > 0.5 && self.beside[before].is_some()).then_some(before);
        let swap = |view: &mut Self| {
            if let Some(page) = before.and_then(|at| view.beside[at].as_mut()) {
                std::mem::swap(&mut view.page, page);
            }
        };
        swap(self);
        let foot = self.foot_shown(width, w, cx);
        swap(self);
        foot
    }
    /// How much of the foot shows, and of Edit: they fade in once the file has
    /// them, and stay as a swipe goes on to another that does.
    pub(super) fn step_came(&mut self, w: &mut Window, cx: &App) {
        let gone = self.pager.offset().abs();
        let gone = gone.min((1. - gone).abs());
        let playing = |page: &super::Page| matches!(page.content, Content::Playing(_));
        let edits = |page: &super::Page| page.edits == Some(true);
        let next = self.next();
        let stays = [next.is_none_or(playing), next.is_none_or(edits)];
        let has = [playing(&self.page), edits(&self.page)];
        for at in 0..2 {
            let fade = &mut self.came[at];
            match has[at] {
                true => fade.head_for(1., motion::animate(cx)),
                false => *fade = Fade::new(motion::MOVE, 0.),
            }
            let (came, moving) = fade.sample();
            if moving {
                w.request_animation_frame();
            }
            self.shown[at] = match stays[at] {
                true => came,
                false => came * motion::ease_in_out((1. - 2. * gone).max(0.)),
            };
        }
    }
    fn foot_shown(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let foot = div().absolute().bottom_0().left_0().right_0();
        let count = self.leaf_pill(cx);
        let Content::Playing(playing) = &self.page.content else {
            return foot
                .pb(px(16.))
                .flex()
                .justify_center()
                .children(count)
                .into_any_element();
        };
        let film = playing.picture().is_some();
        let frame = playing.frame();
        let (at, length) = (playing.bar.now(), playing.length);
        let held = playing.scrub.held();
        // As wide as the longest it says, so the bar stays where it is.
        let digits = scrub::clock(length, frame, false).len() as f32;
        let time = |words: String, more: f32| {
            div()
                .w(px((digits + more) * 7.9 + 6.))
                .flex_none()
                .flex()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(white())
                .child(words)
        };
        let gone = time(scrub::clock(at, frame, false), 0.).debug_selector(|| "quick-time".into());
        let left = scrub::clock(playing.left(), frame, false);
        let left = time(format!("-{left}"), 0.7).justify_end();
        let shown = self.shown[0];
        if !film {
            return self
                .song_foot(width, gone, left, w, cx)
                .opacity(shown)
                .into_any_element();
        }
        // To the frame, while it's gone through, and all but the bar makes way.
        let (telling, fading) = self.telling.sample();
        if fading {
            w.request_animation_frame();
        }
        let clear = 1. - telling;
        let large = (telling > 0.).then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px((HEADER - BUTTON) / 2.))
                .flex()
                .justify_center()
                .opacity((2. * telling - 1.).max(0.))
                .child(
                    div()
                        .debug_selector(|| "quick-frame".into())
                        .h(px(BUTTON))
                        .px(px(20.))
                        .rounded(px(BUTTON / 2.))
                        .bg(skaera::black().opacity(0.6))
                        .flex()
                        .items_center()
                        .text_size(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(white())
                        .child(scrub::clock(at, frame, true)),
                )
        });
        let settings = self.settings_button(cx);
        let bar = self.bar(w, cx);
        let visible = self.controls.sample().0
            * (1. - self.bare.sample().0)
            * self.flight.controls(self.room.height);
        let reveal = visible * shown * clear;
        let inline = (!self.phone).then(|| {
            div()
                .flex_none()
                .size(px(BUTTON))
                .opacity(clear)
                .children((clear > 0.).then(|| self.video_button(reveal, w, cx)))
        });
        // An hour and more, there’s no room for both times on a phone.
        let both = !self.phone || length < 3600.;
        let row = div()
            .relative()
            .h(px(BAR))
            .pl(px(if self.phone { 20. } else { 4. }))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(12.))
            .children(inline)
            .child(gone.opacity(clear))
            .child(div().flex_1().min_w_0().h(px(BUTTON)).child(bar))
            .when(both, |row| row.child(left.opacity(clear)))
            .child(div().flex_none().opacity(clear).child(settings));
        let glass = super::glass::seen(BAR / 2., clear).absolute().inset_0();
        let foot = foot
            .p(px(SIDE))
            .child(div().relative().child(glass).child(row));
        // The bar reads over any frame, by itself too.
        let shade = div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(FOOT + SHADE))
            .opacity(telling)
            .bg(linear_gradient(
                180.,
                linear_color_stop(skaera::black().opacity(0.), 0.),
                linear_color_stop(skaera::black().opacity(0.72), 0.75),
            ));
        // Playback stays at the centre of the video as the overlay fades.
        let middle = (self.phone && clear > 0.).then(|| {
            div()
                .absolute()
                .inset_0()
                .opacity(clear)
                .flex()
                .items_center()
                .justify_center()
                .child(self.video_button(reveal, w, cx))
        });
        // The time goes where the name is, clear of the hand.
        div()
            .absolute()
            .inset_0()
            .opacity(shown)
            .children(middle)
            .children((telling > 0.).then_some(shade))
            .child(foot)
            .children(large.filter(|_| held || fading))
            .into_any_element()
    }
    /// A sound's bar, its times and its buttons, under its cover.
    fn song_foot(
        &mut self,
        width: f32,
        gone: Div,
        left: Div,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let settings = self.settings_button(cx);
        let buttons = self.audio_buttons(cx);
        let under = self.under_song(&self.page);
        let bar = self.bar(w, cx);
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .bottom(px(under))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w(px((width - 56.).min(SONG)))
                            .h(px(SONG_FOOT))
                            .flex()
                            .flex_col()
                            .child(div().h(px(56.)).child(bar))
                            .child(
                                div()
                                    .h(px(20.))
                                    .flex()
                                    .justify_between()
                                    .child(gone)
                                    .child(left),
                            )
                            .child(div().flex_1())
                            .child(buttons),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .right(px(SIDE))
                    .bottom(px(SIDE))
                    .child(settings),
            )
    }
    /// Use the same hit target throughout the entrance and press. Only
    /// the painted glass and symbols change size.
    fn video_button(
        &mut self,
        visible: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let plays = matches!(&self.page.content,Content::Playing(p) if p.plays());
        let animate = motion::animate(cx);
        let edge = if self.phone { 68. } else { BUTTON };
        self.play_icon
            .head_for(if plays { 1. } else { 0. }, animate);
        let (pause, changing) = self.play_icon.sample();
        let (press, moving) = self.play_scale.sample(motion::now());
        if changing || moving {
            w.request_animation_frame();
        }
        let symbol = |name, alpha: f32| {
            let glyph = icon(name, edge * 0.44).text_color(white());
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(super::float::floating(glyph, move || skaera::Float {
                    scale: 0.72 + 0.28 * alpha,
                    opacity: alpha,
                    ..skaera::Float::REST
                }))
        };
        let button = Button::new("quick-play")
            .circular()
            .pill()
            .size(ButtonSize::Large)
            .label(if plays { "Pause" } else { "Play" })
            .shortcut("Space")
            .on_click(cx.listener(|view, _, w, cx| {
                if motion::animate(cx) {
                    view.play_scale.carry(0.91, 0.);
                    view.play_scale.head_for(1., true);
                    cx.notify();
                }
                view.toggle_play(w, cx);
            }))
            .build(&dark(cx))
            .size(px(if self.phone { edge - 2. } else { edge }))
            .debug_selector(|| "quick-play".into())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    if motion::animate(cx) {
                        view.play_scale.head_for(0.91, true);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.play_scale.head_for(1., motion::animate(cx));
                    cx.notify();
                }),
            )
            .children((pause < 1.).then(|| symbol("play", 1. - pause)))
            .children((pause > 0.).then(|| symbol("pause", pause)));
        let behind = if self.phone {
            self.glass(edge / 2.)
        } else {
            div()
        }
        .size(px(edge))
        .flex()
        .items_center()
        .justify_center();
        let play = self.holds_round(behind, button, "quick-play", edge / 2., cx);
        let scale = if animate {
            press * (0.82 + 0.18 * visible)
        } else {
            1.
        };
        super::float::floating(play, move || skaera::Float {
            scale,
            ..skaera::Float::REST
        })
    }
    /// The separate audio player retains its transport controls.
    fn audio_buttons(&self, cx: &mut Context<Self>) -> Div {
        let plays = matches!(&self.page.content,Content::Playing(p) if p.plays());
        let play = if plays {
            ("quick-play", "pause", "Pause", "Space")
        } else {
            ("quick-play", "play", "Play", "Space")
        };
        let skip = |on| {
            move |view: &mut Self, w: &mut Window, cx: &mut Context<Self>| view.skip(on, w, cx)
        };
        let back = ("quick-back", "ten-back", "Back 10 seconds", "Shift+Left");
        let on = ("quick-on", "ten-on", "Forward 10 seconds", "Shift+Right");
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if self.phone { 24. } else { 28. }))
            .child(self.large(back, (56., 26.), cx, skip(false)))
            .child(self.large(play, (80., 32.), cx, Self::toggle_play))
            .child(self.large(on, (56., 26.), cx, skip(true)))
    }
    fn large(
        &self,
        (id, symbol, label, keys): (&'static str, &'static str, &'static str, &'static str),
        (edge, symbol_edge): (f32, f32),
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Div {
        let button = Button::new(id).circular().size(ButtonSize::Large);
        let button = if id == "quick-play" {
            button.pill()
        } else {
            button.flat()
        };
        let corners = if id == "quick-play" { edge / 2. } else { radius::HIGHLIGHT };
        let button = button
            .label(label)
            .shortcut(keys)
            .on_click(cx.listener(move |view, _, w, cx| on_click(view, w, cx)))
            .build(&dark(cx))
            .size(px(edge))
            .debug_selector(move || id.into())
            .child(icon(symbol, symbol_edge).relative().text_color(white()));
        let behind = div()
            .size(px(edge))
            .flex_none()
            .flex()
            .items_center()
            .justify_center();
        self.holds_round(behind, button, id, corners, cx)
    }
    fn toggle_play(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "ios"))]
        let part = self.play_part();
        #[cfg(target_os = "ios")]
        let part = false;
        if !part && let Some(playing) = self.playing() {
            playing.toggle();
        }
        self.wake(w, cx);
    }
    /// Ten seconds on, or back. Whether there's anything playing.
    pub(crate) fn skip(&mut self, on: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.step_table(on, cx) {
            return;
        }
        if !self.editing()
            && let Some(playing) = self.playing()
        {
            playing.skip(if on { SKIP } else { -SKIP });
        }
        self.wake(w, cx);
        cx.notify();
    }

    fn bar(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (thick, moving) = self.thick.sample();
        if moving {
            w.request_animation_frame();
        }
        let Content::Playing(playing) = &mut self.page.content else {
            return div().into_any_element();
        };
        if playing.run() || playing.head(1.)().1 && !playing.bar.moving() {
            w.request_animation_frame();
        }
        if playing.wave().1 < 1. && playing.wave().0.is_some() {
            w.request_animation_frame();
        }
        let (at, frame, length) = (playing.bar.now(), playing.frame(), playing.length);
        let view = cx.entity().downgrade();
        let accent = dark(cx).accent;
        let seek = div()
            .id("quick-seek")
            .debug_selector(|| "quick-seek".into())
            .role(skaera::Role::Slider)
            .aria_label("Position")
            .aria_value(format!(
                "{} of {}",
                scrub::clock(at, frame, false),
                scrub::clock(length, frame, false)
            ))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length)
            .aria_numeric_value(at)
            .size_full()
            .on_key_down(cx.listener(|view, event: &skaera::KeyDownEvent, w, cx| {
                let second = |playing: &Playing| (1. / playing.frame()).round() as i32;
                let Some(playing) = view.playing() else {
                    return;
                };
                match event.keystroke.key.as_str() {
                    "left" => playing.step(-1),
                    "right" => playing.step(1),
                    "pageup" | "up" => playing.step(second(playing)),
                    "pagedown" | "down" => playing.step(-second(playing)),
                    "home" => playing.go(0.),
                    "end" => playing.go(playing.length),
                    "space" if event.is_held => {}
                    "space" => playing.toggle(),
                    _ => return,
                }
                cx.stop_propagation();
                view.wake(w, cx);
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
                    move |bounds, hitbox, w, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.bar = Some(bounds);
                            if let Some(playing) = view.playing() {
                                // Where it is on it is known from its width.
                                playing.measure(bounds.size.width.into());
                                scrub::paint(
                                    bounds,
                                    &playing.scrub,
                                    playing.head(f32::from(bounds.size.width)),
                                    playing.wave(),
                                    thick,
                                    accent,
                                    w,
                                    cx,
                                );
                            }
                        });
                        w.on_mouse_event(move |event: &MouseDownEvent, phase, w, cx| {
                            if phase.bubble()
                                && event.button == MouseButton::Left
                                && hitbox.is_hovered(w)
                            {
                                let _ = view.update(cx, |view, cx| {
                                    let reach = match view.finger_at {
                                        Some(_) => REACH.1,
                                        None => REACH.0,
                                    };
                                    let at = on_bar(bounds, event.position);
                                    if let Some(playing) = view.playing() {
                                        playing.press(at, reach);
                                        view.taken(Hold::Bar, w, cx);
                                    }
                                });
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .size_full(),
            );
        self.ring
            .control(seek, "quick-seek".into(), 22., cx)
            .into_any_element()
    }
    pub(super) fn play_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let plays = matches!(&self.page.content, Content::Playing(playing) if playing.plays());
        self.flat(
            ("quick-play", if plays { "pause" } else { "play" }),
            (if plays { "Pause" } else { "Play" }, Some("Space")),
            cx,
            Self::toggle_play,
        )
    }
    fn settings_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = self.flat(
            ("quick-settings", "sliders"),
            ("Playback", None),
            cx,
            |view, w, cx| view.toggle_settings(w, cx),
        );
        let place = self.settings_from.clone();
        div()
            .relative()
            .flex_none()
            .child(
                canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(button)
            .into_any_element()
    }

    /// How it's played, over its button.
    pub(super) fn settings_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Content::Playing(playing) = &self.page.content else {
            return None;
        };
        let style = dark(cx).on_glass();
        let group = |id: &'static str,
                     label: &'static str,
                     words: Vec<String>,
                     active: usize,
                     cx: &mut Context<Self>,
                     choose: fn(&mut Playing, usize)| {
            let toggles = words.into_iter().enumerate();
            let group = toggles.fold(ToggleGroup::new(id).round(), |group, (at, words)| {
                group.toggle(Toggle::new(format!("{id}-{at}"), words))
            });
            let ring = self.ring.clone();
            group
                .label(label)
                .active(active)
                .on_activate(cx.listener(move |view, at: &usize, _, cx| {
                    if let Some(playing) = view.playing() {
                        choose(playing, *at);
                    }
                    cx.notify();
                }))
                .build_with(&style, |at, toggle| {
                    let id = format!("{id}-{at}");
                    let named = id.clone();
                    let toggle = toggle
                        .debug_selector(move || named.clone())
                        .flex_1()
                        .min_w_0();
                    ring.toggle(toggle, skaera::SharedString::from(id).into(), cx)
                })
                .w_full()
                .into_any_element()
        };
        let titled = |title: &'static str, choices: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(choices)
        };
        let speeds = SPEEDS.map(|speed| format!("{speed}×")).to_vec();
        let speed = SPEEDS.iter().position(|one| *one == playing.speed);
        let speed = group(
            "quick-speed",
            "Speed",
            speeds,
            speed.unwrap_or(1),
            cx,
            |playing, at| playing.set_speed(SPEEDS[at.min(SPEEDS.len() - 1)]),
        );
        #[cfg(target_os = "ios")]
        let (subtitles, languages, has_sound) = (
            None::<AnyElement>,
            None::<AnyElement>,
            playing.player.about.audio,
        );
        #[cfg(not(target_os = "ios"))]
        let (subtitles, languages, has_sound) = {
            let named = |at: usize, name: Option<&str>| match name {
                Some(name) if !name.trim().is_empty() => name.to_owned(),
                _ => format!("Track {}", at + 1),
            };
            // A film's many languages go round on one button; a few are all there.
            let mut choices = |id: &'static str,
                               label: &'static str,
                               names: Vec<String>,
                               now: usize,
                               choose: fn(&mut Playing, usize)| {
                if names.len() > TOGGLES {
                    let next = (now + 1) % names.len();
                    let button = skaera::widgets::Button::new(id)
                        .label(names[now.min(names.len() - 1)].clone())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if let Some(playing) = view.playing() {
                                choose(playing, next);
                            }
                            cx.notify();
                        }))
                        .build(&style)
                        .debug_selector(move || id.into())
                        .w_full();
                    return self
                        .ring
                        .control(button, id.into(), radius::BUTTON, cx)
                        .into_any_element();
                }
                group(id, label, names, now, cx, choose)
            };
            let said = playing.player.subtitles.names();
            let subtitles = (!said.is_empty()).then(|| {
                let names = said.iter().enumerate();
                let names = names.map(|(at, name)| named(at, Some(name)));
                let names = std::iter::once("Off".to_owned()).chain(names).collect();
                let now = playing.said.map_or(0, |track| track + 1);
                let choices = choices("quick-subtitles", "Subtitles", names, now, |playing, at| {
                    playing.set_said(at.checked_sub(1));
                });
                titled("Subtitles", choices)
            });
            let tracks = &playing.player.about.tracks;
            let languages = (tracks.len() > 1).then(|| {
                let names = tracks.iter().enumerate();
                let names = names.map(|(at, track)| named(at, track.language.as_deref()));
                let choices = choices(
                    "quick-language",
                    "Language",
                    names.collect(),
                    playing.track,
                    Playing::set_track,
                );
                titled("Language", choices)
            });
            (subtitles, languages, !tracks.is_empty())
        };
        let sound = has_sound.then(|| {
            let switch = Switch::new("quick-sound", !playing.muted)
                .label("Sound")
                .on_toggle(cx.listener(|view, on: &bool, _, cx| {
                    if let Some(playing) = view.playing() {
                        playing.set_muted(!on);
                    }
                    cx.notify();
                }))
                .build(&style)
                .debug_selector(|| "quick-sound".into());
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("Sound"))
                .child(self.ring.control(switch, "quick-sound".into(), 12., cx))
        });
        let view = cx.entity().downgrade();
        Some(
            Popover::new("quick-playback")
                .anchor(self.settings_from.get())
                .open(self.settings)
                .palette(&dark(cx))
                .label("Playback")
                .glass(true)
                .on_close(move |w, cx| {
                    let _ = view.update(cx, |view, cx| {
                        if view.settings {
                            view.toggle_settings(w, cx);
                        }
                    });
                })
                .child(titled("Speed", speed))
                .children(languages)
                .children(subtitles)
                .children(sound)
                .into_any_element(),
        )
    }

    /// Whether what shows can be gone through by dragging it.
    fn slides(&self, cx: &App) -> bool {
        matches!(self.page.content, Content::Playing(_))
            && !self.zoom.is_in()
            && !self.zoom.is_moving()
            && !self.pager.is_moving()
            && !self.editing()
            && !self.settings
            && !self.menu_open(cx)
            && !self.is_closing()
    }
    /// Something has taken hold of it, or moved it.
    fn taken(&mut self, hold: Hold, w: &mut Window, cx: &mut Context<Self>) {
        if self.hold.is_none() {
            self.telling.head_for(1., motion::animate(cx));
        }
        self.hold = Some(hold);
        let on_bar = matches!(hold, Hold::Bar | Hold::Finger(_));
        if on_bar {
            self.thick.head_for(1., motion::animate(cx));
        }
        self.wake(w, cx);
        cx.notify();
    }
    pub(super) fn cancel_seek(&mut self, cx: &mut Context<Self>) {
        if self.hold.take().is_none() {
            return;
        }
        if let Some(playing) = self.playing() {
            playing.park();
        }
        self.telling.head_for(0., motion::animate(cx));
        self.thick.head_for(0., motion::animate(cx));
        cx.notify();
    }
    /// It's let go, and goes on from there.
    pub(super) fn let_hold_go(&mut self, cx: &mut Context<Self>) {
        if self.hold.take().is_none() {
            return;
        }
        if let Some(playing) = self.playing() {
            playing.release();
        }
        self.telling.head_for(0., motion::animate(cx));
        self.thick.head_for(0., motion::animate(cx));
        self.moved = motion::now();
        cx.notify();
    }
    /// What shows goes on by so many points, as fingers or a pointer do.
    fn slide(&mut self, hold: Hold, by: f32, w: &mut Window, cx: &mut Context<Self>) {
        let (room, new) = (self.room.width, self.hold.is_none());
        if let Some(playing) = self.playing() {
            if new {
                playing.take(room);
            }
            playing.slide(by);
            self.taken(hold, w, cx);
        }
    }

    /// The pointer has moved. Whether that went through a video.
    pub(super) fn pointer_moved(
        &mut self,
        event: &MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // Where the pointer goes as a finger lifts: far off the window.
        if skaera::platform::touch::cancelled(event.position) {
            if matches!(self.hold, Some(Hold::Finger(_))) {
                self.let_hold_go(cx);
            }
            return false;
        }
        let pressed = event.pressed_button == Some(MouseButton::Left);
        match self.hold {
            Some(Hold::Bar) if !pressed => self.let_hold_go(cx),
            Some(Hold::Bar) => {
                if let Some(bar) = self.bar
                    && let Some(playing) = self.playing()
                {
                    playing.drag(on_bar(bar, event.position));
                    self.taken(Hold::Bar, w, cx);
                }
                return true;
            }
            Some(Hold::Finger(_) | Hold::Fingers) => return false,
            None => {}
        }
        let on_bar = self.bar.is_some_and(|bar| bar.contains(&event.position));
        if let Some(playing) = self.playing()
            && playing.hover(on_bar)
        {
            let to = if on_bar { 1. } else { 0. };
            self.thick.head_for(to, motion::animate(cx));
            cx.notify();
        }
        // The files beside it, near the sides.
        let across = f32::from(event.position.x) / f32::from(w.viewport_size().width).max(1.);
        let near = 90. / self.room.width.max(1.);
        for (side, over) in [across < near, across > 1. - near].into_iter().enumerate() {
            let to = if over && !pressed { 1. } else { 0. };
            if self.near[side].to() != to {
                self.near[side].head_for(to, motion::animate(cx));
                cx.notify();
            }
        }
        false
    }

    /// A finger has come down.
    pub(super) fn touch_down(&mut self, at: Point<Pixels>) {
        self.finger_at = Some(Touch {
            at,
            on_bar: self.bar.is_some_and(|bar| bar.contains(&at)),
        });
        self.near = [0; 2].map(|_| Fade::new(motion::QUICK, 0.));
    }
    /// A finger that came down on the bar has moved along it. Whether it did
    /// come down there.
    pub(super) fn finger_on_bar(
        &mut self,
        event: &ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Some(touch), Some(bar), ScrollDelta::Pixels(by)) =
            (self.finger_at, self.bar, event.delta)
        else {
            return false;
        };
        let held = matches!(self.hold, Some(Hold::Finger(_)));
        if event.touch_phase != TouchPhase::Moved || !touch.on_bar || !held && !self.slides(cx) {
            return false;
        }
        let from = match self.hold {
            Some(Hold::Finger(from)) => from,
            _ => touch.at,
        };
        let to = from + by;
        if let Some(playing) = self.playing() {
            if !held {
                playing.press(on_bar(bar, from), REACH.1);
            }
            playing.drag(on_bar(bar, to));
            self.taken(Hold::Finger(to), w, cx);
        }
        true
    }
    /// A finger has been held still for a moment. Whether that's on the bar,
    /// which it then has: moving on, it comes as the pointer does.
    pub(super) fn finger_held(
        &mut self,
        at: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(bar) = self.bar.filter(|bar| bar.contains(&at)) else {
            return false;
        };
        if !self.slides(cx) {
            return false;
        }
        if let Some(playing) = self.playing() {
            playing.press(on_bar(bar, at), REACH.1);
            self.taken(Hold::Finger(at), w, cx);
        }
        true
    }
    /// Two fingers on a touchpad go along the bar, by so much of what they
    /// scrolled.
    pub(super) fn fingers_along(&mut self, by: f32, w: &mut Window, cx: &mut Context<Self>) {
        self.slide(Hold::Fingers, by / TOUCHPAD, w, cx);
    }
    /// Whether fingers going sideways here go through what shows, rather than
    /// to the next file.
    pub(super) fn goes_along(&self, at: Point<Pixels>, cx: &App) -> bool {
        self.bar.is_some_and(|bar| bar.contains(&at)) && self.slides(cx)
    }
    /// The wheel over a video or a sound: a frame, or a second, a notch.
    pub(super) fn notch(&mut self, by: f32, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if by == 0. || !self.slides(cx) {
            return false;
        }
        if let Some(playing) = self.playing() {
            playing.notch(by < 0.);
        }
        self.wake(w, cx);
        cx.notify();
        true
    }
    /// To the file before and the one after, for a pointer near the sides.
    pub(super) fn turners(&self, w: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let busy = self.hold.is_some() || self.editing() || self.settings;
        let sides = [
            ("quick-previous", "go-previous", "Previous file", -1),
            ("quick-next", "go-next", "Next file", 1),
        ];
        let mut turners = vec![];
        for (side, (id, symbol, label, by)) in sides.into_iter().enumerate() {
            let (seen, moving) = self.near[side].sample();
            if moving {
                w.request_animation_frame();
            }
            if seen == 0. || busy || self.zoom.is_in() || self.beside[side].is_none() {
                continue;
            }
            let button = self.round(id, symbol, label, cx, move |view, w, cx| {
                view.send(crate::Cmd::QuickStep(by), w, cx);
            });
            turners.push(
                div()
                    .absolute()
                    .top(px(HEADER))
                    .bottom(px(FOOT))
                    .map(|place| match side {
                        0 => place.left(px(SIDE)),
                        _ => place.right(px(SIDE)),
                    })
                    .flex()
                    .items_center()
                    .opacity(seen)
                    .child(button)
                    .into_any_element(),
            );
        }
        turners
    }
}

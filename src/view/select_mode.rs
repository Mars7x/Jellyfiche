//! Selection mode, as on a phone: holding an item picks it and enters the
//! mode, where a click picks or lets go of items instead of opening them.
//! Each item has a circle to tick, the header counts what's picked, and a bar
//! of actions rises from the bottom. Times are from `motion::now`, so tests
//! can freeze them.
use super::*;
use crate::motion;
use std::time::Instant;

/// How long an item is held before the mode starts, GNOME's long press.
pub(crate) const HOLD_SECONDS: f32 = 0.5;
/// How far the pointer may wander while held, in points, before it's a drag
/// rather than a hold.
pub(crate) const HOLD_SLOP: f32 = 6.;
/// The header, the circles and the bar coming in, and going.
pub(crate) const REVEAL_MS: f32 = 200.;
/// The circle on a grid item, and on a list row's picture.
const CIRCLE: f32 = 22.;
const LIST_CIRCLE: f32 = 18.;

/// An item being held: which, where the press began, and when.
#[derive(Clone)]
pub(crate) struct Hold {
    pub source: super::item::Source,
    pub name: OsString,
    pub inode: u64,
    pub origin: Point<Pixels>,
    pub start: Instant,
}

/// How far through the hold it is, 0 to 1.
pub(crate) fn hold_progress(start: Instant) -> f32 {
    (motion::elapsed(start).as_secs_f32() / HOLD_SECONDS).clamp(0., 1.)
}

/// A pop in from nothing, a little past full and back, `t` 0 to 1.
pub(crate) fn pop(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let c = 1.7;
    1. + (c + 1.) * (t - 1.).powi(3) + c * (t - 1.).powi(2)
}

impl Browser {
    /// A plain press on item `name`: the hold starts, and if it lasts with
    /// the pointer still, selection mode begins with the item picked.
    pub(super) fn start_hold(
        &mut self,
        source: super::item::Source,
        name: &OsString,
        inode: u64,
        origin: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hold = Hold {
            source,
            name: name.clone(),
            inode,
            origin,
            start: motion::now(),
        };
        let start = hold.start;
        self.hold = Some(hold);
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs_f32(HOLD_SECONDS))
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                if s.hold.as_ref().is_some_and(|h| h.start == start) {
                    s.hold_ripe(w, cx);
                }
            });
        })
        .detach();
    }

    /// The hold has lasted: unless the pointer has moved off into a drag,
    /// the mode begins.
    pub(crate) fn hold_ripe(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(hold) = self.hold.take() else { return };
        let moved = (w.mouse_position() - hold.origin)
            .x
            .abs()
            .max((w.mouse_position() - hold.origin).y.abs());
        if cx.has_active_drag() || moved > px(HOLD_SLOP) {
            return;
        }
        // The press's own click, as it's let go, mustn't let go of it again.
        self.held = Some(hold.name.clone());
        self.pressed = None;
        self.file_press = None;
        self.enter_select(hold.source, &hold.name, hold.inode);
        cx.notify();
    }

    /// The press ended or moved on: no hold.
    pub(super) fn cancel_hold(&mut self) {
        self.hold = None;
    }

    /// Selection mode begins, item `name` picked.
    pub(crate) fn enter_select(
        &mut self,
        source: super::item::Source,
        name: &OsString,
        inode: u64,
    ) {
        self.select = true;
        self.select_reveal.retarget(1., self.animations);
        self.unticking.clear();
        let entry = Entry {
            name: name.clone(),
            inode,
            directory: false,
            link: false,
            version: None,
        };
        self.pick_only(source, Some(&entry));
    }

    /// Selection mode ends, letting go of what was picked.
    pub(crate) fn leave_select(&mut self) {
        if !self.select {
            return;
        }
        self.select = false;
        self.select_reveal.retarget(0., self.animations);
        // Shown ticked as they fade, not emptied at once.
        self.unticking = self.picked_names();
        self.here_mut().selected.clear();
        self.search_selected.clear();
        self.recent_selected.clear();
    }

    /// What's picked, by the names the views give their items.
    fn picked_names(&self) -> std::collections::HashSet<OsString> {
        if self.here().recent {
            self.recent_selected
                .iter()
                .map(|(p, _)| p.clone().into_os_string())
                .collect()
        } else if self.showing_results() {
            let here = &self.here().path;
            self.search_selected
                .iter()
                .filter_map(|(p, _)| p.strip_prefix(here).ok())
                .map(|p| p.as_os_str().to_owned())
                .collect()
        } else {
            self.here().selected.keys().cloned().collect()
        }
    }

    /// How many items are picked: the folder's, the results' or Recent's.
    pub(crate) fn picked_count(&self) -> usize {
        if self.here().recent {
            self.recent_selected.len()
        } else if self.showing_results() {
            self.chosen_results().len()
        } else {
            self.here().selected.len()
        }
    }

    /// Where the items shown are picked: Recent's, the results' or the
    /// folder's, and the item the keyboard is on there.
    pub(crate) fn shown_source(&self) -> super::item::Source {
        use super::item::Source;
        if self.here().recent {
            Source::Recent(self.recent_focus.unwrap_or(0))
        } else if self.showing_results() {
            Source::Search(self.result_index.unwrap_or(0))
        } else {
            Source::Folder
        }
    }

    /// What's picked as paths, for what acts on paths wherever they are.
    pub(crate) fn picked_paths(&self) -> Vec<(PathBuf, u64)> {
        if self.here().recent {
            self.recent_items
                .iter()
                .map(|i| (i.path.clone(), i.inode))
                .filter(|k| {
                    self.recent_selected
                        .contains(ItemIdentity::new(k.0.as_path(), k.1))
                })
                .collect()
        } else {
            self.chosen_results()
        }
    }

    /// How far the mode has come in, 0 to 1, and whether it's still moving.
    pub(super) fn select_shown(&self) -> (f32, bool) {
        self.select_reveal.sample()
    }

    /// The ring filling around item `name` as it's held.
    pub(super) fn hold_ring(&self, name: &OsString, list: bool, w: &mut Window) -> Option<Div> {
        let hold = self.hold.as_ref().filter(|h| &h.name == name)?;
        // A quick click shows nothing: the ring starts once it's clearly a
        // hold.
        let t = ((hold_progress(hold.start) - 0.2) / 0.8).clamp(0., 1.);
        if t < 1. {
            w.request_animation_frame();
        }
        Some(
            div()
                .debug_selector(|| "hold-ring".into())
                .absolute()
                .inset_0()
                .rounded(px(file_radius(list)))
                .border_2()
                .border_color(focus_ring_colour(motion::ease(t))),
        )
    }

    /// The check on item `e` in selection mode: Skaera's check drawn over
    /// a picture (a white ring, or the accent with its tick once picked),
    /// `cx` the app it's drawn in. The item speaks for it: screen readers
    /// hear the item selected or not.
    pub(super) fn pick_circle(
        &self,
        e: &Entry,
        picked: bool,
        list: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let name = &e.name;
        let picked = picked || !self.select && self.unticking.contains(name);
        let (shown, _) = self.select_shown();
        if shown <= 0. {
            return None;
        }
        let edge = if list { LIST_CIRCLE } else { CIRCLE };
        // Coming in with the mode it pops, past full and back, and shows at
        // once; going, it fades as it shrinks a little. Shrunk to nothing,
        // its ring filled it and it went as a white dot.
        let (scale, opacity) = if self.select {
            (pop(shown), (shown * 4.).min(1.))
        } else {
            (0.6 + 0.4 * shown, motion::ease(shown))
        };
        let check = skaera::widgets::CheckButton::new(format!("pick-{}", label(name)), picked)
            .over_picture(true)
            .size(edge * scale)
            .spoken_for(true)
            .build(&skaera::widgets::Style::current(), cx);
        let circle = div()
            .debug_selector(|| "pick-circle".into())
            .flex_none()
            .opacity(opacity)
            .child(
                div()
                    .when(picked, |el| el.debug_selector(|| "pick-tick".into()))
                    .child(check),
            );
        // A box of the circle's full size, on whole device pixels, with the
        // circle at its centre: growing and shrinking, it stays centred
        // there. (Snapped itself as it changed size, it wobbled a pixel; set
        // between pixels, its ring came out thicker at the sides.)
        let slot = div()
            .size(px(edge))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(circle);
        if list {
            let open = self.list_pick_room() / (LIST_CIRCLE + SPACE_S);
            // In a row of its own at the row's start, the row's content
            // sliding over to make room as the mode comes in.
            return Some(
                div()
                    .flex_none()
                    // The row's gap after it opens with it.
                    .w(px(LIST_CIRCLE * open))
                    .mr(px(-SPACE_S * (1. - open)))
                    .h(px(edge))
                    .flex()
                    .items_center()
                    .child(crate::design::snapped(slot))
                    .into_any_element(),
            );
        }
        Some(
            crate::design::snapped(
                slot.absolute()
                    // On a folder, on its body below the tab.
                    .top(px(if e.directory {
                        crate::design::FOLDER_BODY_TOP * self.zoom() + 6.
                    } else {
                        6.
                    }))
                    .right(px(6.)),
            )
            .into_any_element(),
        )
    }

    /// How much room a list row's circle takes at its start, opening as the
    /// mode comes in: the column titles move over with the rows.
    pub(crate) fn list_pick_room(&self) -> f32 {
        let (shown, _) = self.select_shown();
        (LIST_CIRCLE + SPACE_S) * motion::ease(shown.clamp(0., 1.))
    }

    /// Whether anything in the mode is moving, so the window keeps drawing.
    pub(super) fn select_moving(&self) -> bool {
        self.select_shown().1 || self.hold.is_some()
    }

    /// A button in the mode's header or bar: an icon, and words if any
    /// (an icon alone says what it does in its tooltip).
    fn select_pill(
        &self,
        id: &'static str,
        name: &'static str,
        text: Option<&'static str>,
        cmd: Option<Cmd>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = text.unwrap_or(match id {
            "select-done" => "Done",
            _ => "More",
        });
        let style = cx.global::<skaera::widgets::Style>().clone();
        let button = skaera::widgets::Button::new(id)
            .size(if text.is_some() {
                skaera::widgets::ButtonSize::Medium
            } else {
                skaera::widgets::ButtonSize::Icon
            })
            .icon(name)
            .touch(self.touch)
            .map(|button| match text {
                Some(text) => button.label(text),
                None => button.label(label).tooltip(label),
            })
            .when_some(cmd, |button, cmd| {
                button.on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    s.dispatch(cmd.clone(), w, cx);
                    cx.notify();
                }))
            })
            .build(&style)
            .debug_selector(move || id.into())
            .flex_none()
            // A press on it is its own: the header behind doesn't move the
            // window, nor the page let go of what's picked.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        self.ring.control(button, id.into(), RADIUS_BUTTON, cx)
    }

    /// The header in selection mode, in the location's place: done, how many
    /// are picked, and Select all.
    pub(super) fn selection_header(&self, cx: &mut Context<Self>) -> Div {
        let (shown, _) = self.select_shown();
        let count = self.picked_count();
        div()
            .debug_selector(|| "selection-header".into())
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(SPACE_S))
            .opacity(shown)
            // Settling down into place as it fades in.
            .mt(px(-6. * (1. - shown)))
            .child(self.select_pill("select-done", "x", None, Some(Cmd::FinishSelection), cx))
            .child(
                div()
                    .debug_selector(|| "selection-count".into())
                    .text_size(skaera::widgets::text::BODY.px())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(TEXT()))
                    .child(format!("{count} selected")),
            )
            .child(div().flex_1())
            .child(self.select_pill(
                "select-all",
                "check",
                Some("Select all"),
                Some(Cmd::SelectAll),
                cx,
            ))
    }

    /// How much room the bar takes at the bottom of what scrolls, growing as
    /// it rises: below the last item, so the bar never covers it, and kept
    /// clear when the keyboard brings an item into view.
    pub(crate) fn selection_bar_room(&self) -> f32 {
        // At phone width the actions are docked, over nothing.
        if self.phone {
            return 0.;
        }
        let (shown, _) = self.select_shown();
        // The pills, the bar's padding and edge, and its gap above the
        // window's bottom.
        let bar = control_height(self.touch) + 2. * 4. + 2.;
        (bar + 16.) * motion::ease(shown.clamp(0., 1.))
    }

    /// The bar of actions on what's picked, rising from the bottom.
    pub(super) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (shown, _) = self.select_shown();
        // At phone width they take the tab bar's place instead.
        if shown <= 0. || self.phone {
            return None;
        }
        let rise = motion::ease(shown);
        Some(
            div()
                .debug_selector(|| "selection-bar".into())
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-60. + 76. * rise))
                .flex()
                .justify_center()
                .opacity(shown)
                .child(
                    skaera::widgets::ActionBar::new("selection-actions")
                        .label("Selection")
                        .children(self.selection_actions(false, cx))
                        .build(&skaera::widgets::Style::current()),
                ),
        )
    }

    /// The actions on what's picked: Copy, Cut, Trash and the item's menu.
    /// `docked`, in the tab bar's place at phone width, they share its width.
    pub(super) fn selection_actions(
        &self,
        docked: bool,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let more = self.focused();
        let trash = if self.showing_results() || self.here().recent {
            Cmd::TrashPaths(self.picked_paths().into())
        } else {
            Cmd::TrashItems(None)
        };
        let (shown, _) = self.select_shown();
        let grow = |pill: Stateful<Div>| {
            if docked {
                pill.flex_1().opacity(shown)
            } else {
                pill
            }
        };
        vec![
            grow(self.select_pill(
                "select-copy",
                "copy",
                Some("Copy"),
                Some(Cmd::Copy(None)),
                cx,
            )),
            grow(self.select_pill(
                "select-cut",
                "scissors",
                Some("Cut"),
                Some(Cmd::Cut(None)),
                cx,
            )),
            grow(self.select_pill("select-trash", "trash-2", Some("Trash"), Some(trash), cx)),
            self.select_pill("select-more", "ellipsis", None, None, cx)
                .when(docked, |el| el.opacity(shown))
                .on_click(cx.listener(move |s, ev: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    // The menu of the item the keyboard is on.
                    match s.shown_source() {
                        super::item::Source::Folder => {
                            s.context(more.clone(), ev.position(), w, cx)
                        }
                        source => {
                            if let Some(e) = s.source_entry(source) {
                                s.item_menu(source, &e, ev.position(), w, cx);
                            }
                        }
                    }
                })),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::pop;

    #[test]
    fn the_tick_pops_past_full_and_settles() {
        assert_eq!(pop(0.), 0.);
        let peak = (0..50).map(|i| pop(i as f32 / 50.)).fold(0f32, f32::max);
        assert!(peak > 1.05 && peak < 1.2, "{peak}");
        assert!((pop(1.) - 1.).abs() < 1e-4);
    }
}

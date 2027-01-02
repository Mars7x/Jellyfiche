//! Selection mode, as on a phone: Select in an item's menu (a right click, or
//! a finger's hold) picks it and enters the mode, where a click picks or lets
//! go of items instead of opening them.
//! Each item has a circle to tick, the header counts what's picked, and a bar
//! of actions rises from the bottom.
use super::*;
use crate::motion;
use skaera::widgets::navigation::floating_palette;

/// The circle on a grid item, and on a list row's picture.
const CIRCLE: f32 = 22.;
const LIST_CIRCLE: f32 = 18.;

/// A pop in from nothing, a little past full and back, `t` 0 to 1.
pub(crate) fn pop(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let c = 1.7;
    1. + (c + 1.) * (t - 1.).powi(3) + c * (t - 1.).powi(2)
}

impl Browser {
    /// Select in item `entry`'s menu: selection mode begins with it picked,
    /// or, picked already, with all that's picked.
    pub(crate) fn select_from(&mut self, entry: &Entry) {
        use super::item::Source;
        let here = |path: &Path| path.as_os_str() == entry.name;
        let source = match self.shown_source() {
            Source::Recent(at) => {
                let found = self.recent_items.iter().position(|i| here(&i.path));
                Source::Recent(found.unwrap_or(at))
            }
            Source::Search(at) => {
                let found = self.search_hits.iter().position(|h| here(&h.path));
                Source::Search(found.unwrap_or(at))
            }
            Source::Folder => Source::Folder,
        };
        if self.is_picked(source, entry) {
            self.begin_select();
        } else {
            self.enter_select(source, &entry.name, entry.inode);
        }
    }

    fn begin_select(&mut self) {
        self.select = true;
        self.reveal_select();
        self.unticking.clear();
    }

    /// The mode's parts head in or out, as it's on or off.
    pub(crate) fn reveal_select(&mut self) {
        let to = if self.select { 1. } else { 0. };
        self.select_reveal.retarget(to, self.animations);
        self.select_bar.set(self.select, self.animations);
    }

    /// Selection mode begins, item `name` picked.
    pub(crate) fn enter_select(
        &mut self,
        source: super::item::Source,
        name: &OsString,
        inode: u64,
    ) {
        self.begin_select();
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
        self.reveal_select();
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
        (LIST_CIRCLE + SPACE_S) * shown.clamp(0., 1.)
    }

    /// Whether anything in the mode is moving, so the window keeps drawing.
    pub(super) fn select_moving(&self) -> bool {
        self.select_shown().1 || self.select_bar.sample().1
    }

    /// A button in the mode's header or bar: an icon, and words if any
    /// (an icon alone says what it does in its tooltip).
    fn select_pill(
        &self,
        id: &'static str,
        name: &'static str,
        text: Option<&'static str>,
        cmd: Cmd,
        style: &skaera::widgets::Style,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = text.unwrap_or("Done");
        let button = skaera::widgets::Button::new(id)
            .size(if text.is_some() {
                skaera::widgets::ButtonSize::Medium
            } else {
                skaera::widgets::ButtonSize::Icon
            })
            .icon(name)
            .touch(self.touch)
            .label(label)
            .on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.dispatch(cmd.clone(), w, cx);
                cx.notify();
            }));
        button
            .build_with_ring(style, &self.ring, cx)
            .debug_selector(move || id.into())
            .flex_none()
            // A press on it is its own: the header behind doesn't move the
            // window, nor the page let go of what's picked.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// The header in selection mode, in the location's place: done, how many
    /// are picked, and Select all.
    pub(super) fn selection_header(&self, cx: &mut Context<Self>) -> Div {
        let (shown, _) = self.select_shown();
        let count = properties::grouped(self.picked_count() as u64);
        let style = skaera::widgets::Style::current();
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
            .child(self.select_pill("select-done", "x", None, Cmd::FinishSelection, &style, cx))
            .child(
                div()
                    .id("selection-count")
                    .debug_selector(|| "selection-count".into())
                    .role(skaera::Role::Status)
                    .aria_live(skaera::Live::Polite)
                    .aria_label(format!("{count} selected"))
                    .text_size(skaera::widgets::text::BODY.px())
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(skaera::widgets::Style::with_current(|s| s.text))
                    .child(format!("{count} selected")),
            )
            .child(div().flex_1())
            .child(self.select_pill(
                "select-all",
                "check",
                Some("Select all"),
                Cmd::SelectAll,
                &style,
                cx,
            ))
    }

    /// How much room the bar takes at the bottom of what scrolls, growing as
    /// it rises: below the last item, so the bar never covers it, and kept
    /// clear when the keyboard brings an item into view.
    pub(crate) fn selection_bar_room(&self) -> f32 {
        // At phone width the actions are in the tabs' place.
        if self.phone {
            return self.foot_room;
        }
        let (shown, _) = self.select_shown();
        // The pills, the bar's padding and edge, and its gap above the
        // window's bottom.
        let bar = control_height(self.touch) + 2. * 4. + 2.;
        (bar + 16.) * shown.clamp(0., 1.)
    }

    /// The bar of actions on what's picked, rising and fading in as a toast
    /// does. Its place in the page never changes: only where it's painted does.
    pub(super) fn selection_bar(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (t, _) = self.select_bar.sample();
        // At phone width they take the tab bar's place instead.
        if t <= 0. && !self.select || self.phone {
            return None;
        }
        let phase = skaera::widgets::motion::Phase::new(t, self.select_bar.leaving());
        Some(
            div()
                .id("selection-bar")
                .focus_section()
                .debug_selector(|| "selection-bar".into())
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(16.))
                .flex()
                .justify_center()
                .child(
                    phase.panel(
                        skaera::widgets::ActionBar::new("selection-actions")
                            .label("Selection")
                            .children(self.selection_actions(false, cx))
                            .build(&skaera::widgets::Style::current()),
                    ),
                ),
        )
    }

    /// The actions on what's picked: Copy, Cut, Trash and the item's menu.
    /// `docked`, in the tab bar's place at phone width, they share its width.
    pub(super) fn selection_actions(
        &self,
        docked: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let trash = if self.showing_results() || self.here().recent {
            Cmd::TrashPaths(self.picked_paths().into())
        } else {
            Cmd::TrashItems(None)
        };
        let style = skaera::widgets::Style::current();
        let style = &match docked {
            true => floating_palette(&style),
            false => style.raised(),
        };
        let (shown, _) = self.select_shown();
        let grow = |pill: Stateful<Div>| {
            if docked {
                pill.flex_1().opacity(shown)
            } else {
                pill
            }
        };
        let mut pill = |id, icon, name, cmd| {
            grow(self.select_pill(id, icon, Some(name), cmd, style, cx)).into_any_element()
        };
        // In the Trash, what's there can only go back, and only whole: what's
        // inside a folder there goes with it.
        let mut pills = vec![pill("select-copy", "copy", "Copy", Cmd::Copy(None))];
        if self.is_trash(&self.here().path) {
            let restore = Cmd::RestoreItems(None);
            pills.push(pill("select-restore", "refresh-cw", "Restore", restore));
        } else if !self.viewing_trash() {
            pills.push(pill("select-cut", "scissors", "Cut", Cmd::Cut(None)));
            pills.push(pill("select-trash", "trash-2", "Trash", trash));
        }
        let menu = self
            .menu
            .as_ref()
            .filter(|m| matches!(m.at, crate::MenuAt::Button("select-more")));
        let rows = menu.map_or_else(Vec::new, |m| m.rows.clone());
        pills.push(
            skaera::widgets::MenuButton::new("select-more")
                .icon("ellipsis")
                .label("More")
                .role(skaera::widgets::ButtonRole::Neutral)
                .touch(self.touch)
                .palette(style)
                .focus_ring(&self.ring)
                .menu(self.menu_of(rows, cx))
                .open(menu.is_some_and(|m| m.open))
                .on_toggle(cx.listener(move |s, open: &bool, _, cx| {
                    if *open {
                        s.picks_menu(cx)
                    } else if s.menu_button_open("select-more") {
                        s.close_menu();
                        cx.notify();
                    }
                }))
                .wrap(move |button| {
                    button
                        .flex_none()
                        .when(docked, |el| el.opacity(shown))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                })
                .into_any_element(),
        );
        pills
    }
}

impl Browser {
    /// The menu of what's picked, from its bar's button: of the item the
    /// keyboard is on if that's picked, or else the first that is.
    fn picks_menu(&mut self, cx: &mut Context<Self>) {
        use super::item::Source;
        let shown = self.shown_source();
        let places: Vec<Source> = match shown {
            Source::Folder => vec![shown],
            Source::Search(_) => (0..self.search_hits.len()).map(Source::Search).collect(),
            Source::Recent(_) => (0..self.recent_items.len()).map(Source::Recent).collect(),
        };
        let picked = |source: &Source| {
            let entry = self.source_entry(*source)?;
            self.is_picked(*source, &entry).then_some((*source, entry))
        };
        let on = picked(&shown).or_else(|| places.iter().find_map(picked));
        // The folder's items by their names.
        let on = on.or_else(|| {
            let mut entries = self.order.iter().map(|&i| &self.entries[i]);
            (shown == Source::Folder)
                .then(|| entries.find(|e| self.is_picked(shown, e)))
                .flatten()
                .map(|e| (shown, e.clone()))
        });
        if let Some((source, entry)) = on {
            self.item_menu(source, &entry, Default::default(), cx);
            if let Some(menu) = &mut self.menu {
                menu.at = crate::MenuAt::Button("select-more");
            }
        }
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

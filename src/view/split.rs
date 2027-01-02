//! Split view: a second folder beside the first, each pane a browser of its
//! own with its own header and history. The first pane keeps what
//! belongs to the window: its frame, the sidebar (which acts on the pane in
//! use), and the drag the compositor carries.
use super::*;

impl Browser {
    /// The other pane of a split view, from either side.
    pub(crate) fn other_pane(&self) -> Option<Entity<Browser>> {
        self.pane
            .clone()
            .or_else(|| self.pane_owner.as_ref()?.upgrade())
    }

    /// Whether this is the second pane of a split view.
    pub(crate) fn is_pane(&self) -> bool {
        self.pane_owner.is_some()
    }

    /// Closes the second pane, which is drawn until it has slid out. Its tabs, if it had several, join
    /// this one's. Its file operations carry on: they
    /// belong to the window, so this pane takes them over, their cards and
    /// all, and they report here as they go and when they finish.
    pub(crate) fn close_pane(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(pane) = self.pane.take() else {
            return;
        };
        self.keep_tabs(&pane, w, cx);
        let host = cx.weak_entity();
        let jobs = pane.update(cx, |p, _| {
            *p.job_host.borrow_mut() = Some(host);
            p.busy = false;
            let clashes = std::mem::take(&mut p.clashes);
            (
                std::mem::take(&mut p.operations),
                std::mem::take(&mut p.checking),
                clashes,
            )
        });
        let (jobs, checking, clashes) = jobs;
        self.operations.extend(jobs);
        self.checking.extend(checking);
        self.clashes.extend(clashes);
        self.busy = !self.operations.is_empty();
        self.pane_active = false;
        self.leaving_pane = Some(pane);
        self.focus.focus(w);
        cx.notify();
    }

    /// Opens the second pane on this folder, or closes it.
    pub(crate) fn toggle_split(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(owner) = self.pane_owner.as_ref().and_then(|o| o.upgrade()) {
            // Once this pane is no longer being updated, the first closes it.
            w.defer(cx, move |w, cx| {
                owner.update(cx, |o, cx| o.toggle_split(w, cx))
            });
            return;
        }
        if self.pane.is_some() {
            self.close_pane(w, cx);
            return;
        }
        // Nor is there one to open at phone width.
        if self.phone {
            return;
        }
        let path = self.here().path.clone();
        let owner = cx.weak_entity();
        let saved = self.saved_preferences.clone();
        BUILDING_PANE.with(|b| b.set(true));
        let order = self.preferences.for_location(&path, self.is_trash(&path));
        let hidden = self.here().hidden;
        let pane = cx.new(|cx| {
            let initial = jobs::InitialScan::configured(&path, order, hidden);
            Browser::with_scan(path, initial, w, cx)
        });
        BUILDING_PANE.with(|b| b.set(false));
        let shared = (
            self.undo_history.clone(),
            self.preferences.clone(),
            self.settings_path.clone(),
            self.gio.clone(),
            (
                self.recent_file.clone(),
                self.recent_sandboxes.clone(),
                self.recent_downloads.clone(),
            ),
            self.file_history,
            self.trash_home.clone(),
            self.hidden_shown(),
            // Until it hears of them itself.
            (self.drives.clone(), self.shares.clone()),
        );
        pane.update(cx, |p, cx| {
            let (undo, prefs, settings, gio, recent, history, trash, hidden, places) = shared;
            p.pane_owner = Some(owner);
            p.undo_history = undo;
            p.show_extensions = prefs.show_extensions;
            p.preferences = prefs;
            p.saved_preferences = saved;
            p.settings_path = settings;
            p.gio = gio;
            (p.recent_file, p.recent_sandboxes, p.recent_downloads) = recent;
            p.file_history = history;
            p.trash_home = trash;
            p.here_mut().hidden = hidden;
            (p.drives, p.shares) = places;
            p.focus.focus(w);
            cx.notify();
        });
        self.pane = Some(pane);
        self.leaving_pane = None;
        self.pane_active = true;
        cx.notify();
    }
    fn hidden_shown(&self) -> bool {
        self.here().hidden
    }

    /// Whether this pane is the one in use: the only one, or the one last
    /// pressed in or with the keyboard.
    pub(crate) fn pane_in_use(&self, cx: &App) -> bool {
        match self.pane_owner.as_ref().and_then(|o| o.upgrade()) {
            Some(owner) => owner.read(cx).pane_active,
            None => !self.pane_active || self.pane.is_none(),
        }
    }

    /// Takes over the drag the other pane started, to drop it here.
    pub(crate) fn adopt_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag_files.is_some() {
            return true;
        }
        let Some(other) = self.other_pane() else {
            return false;
        };
        let drag = other.update(cx, |o, cx| {
            let drag = o.drag_files.take();
            o.drag_visual = None;
            o.pressed = None;
            cx.notify();
            drag
        });
        self.drag_files = drag;
        self.drag_files.is_some()
    }

    /// Whether the other pane is dragging items.
    pub(crate) fn other_dragging(&self, cx: &App) -> bool {
        self.other_pane()
            .is_some_and(|o| o.read(cx).drag_files.is_some())
    }

    /// Marks which pane is in use; the other dims its location.
    pub(crate) fn set_pane_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.pane_active != active {
            self.pane_active = active;
            if let Some(pane) = &self.pane {
                pane.update(cx, |_, cx| cx.notify());
            }
            cx.notify();
        }
    }

    /// The second pane, `width` wide, beside the first with a hairline between
    /// them. `shown` of it is seen, from the window's end; it's never laid out
    /// narrower.
    pub(super) fn pane_slot(
        &mut self,
        pane: Entity<Browser>,
        shown: f32,
        width: f32,
        leaving: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        pane.update(cx, |p, _| p.assigned_width = Some(width - 1.));
        let bounds = self.pane_bounds.clone();
        div()
            .debug_selector(|| "split-slot".into())
            .flex_none()
            .w(px(shown))
            .h_full()
            .relative()
            .flex()
            .justify_end()
            .overflow_hidden()
            .child({
                let pane = div()
                    .id("split-pane")
                    .debug_selector(|| "split-pane".into())
                    .w(px(width - 1.))
                    .flex_none()
                    .h_full()
                    .relative()
                    .capture_any_mouse_down(
                        cx.listener(|s, _: &MouseDownEvent, _, cx| s.set_pane_active(true, cx)),
                    )
                    .capture_key_down(
                        cx.listener(|s, _: &KeyDownEvent, _, cx| s.set_pane_active(true, cx)),
                    )
                    .on_key_down(cx.listener(|s, _: &KeyDownEvent, _, _| s.pane_keyed = true))
                    .capture_key_up(
                        cx.listener(|s, _: &KeyUpEvent, _, cx| s.set_pane_active(true, cx)),
                    )
                    .child(
                        canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(pane);
                // On its way out, it takes no keys or clicks.
                skaera::widgets::motion::layer(pane).inert(leaving)
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(1.))
                    .bg(cx.global::<skaera::widgets::Style>().separator()),
            )
    }

    /// The window's part in a drag, for whichever pane started it: telling
    /// the compositor whether a drop where the pointer is would be taken,
    /// and hiding its icon while Jellyfiche draws the card over the window.
    pub(super) fn window_drag(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let pane = self.pane.clone();
        let pane_drag = pane
            .as_ref()
            .filter(|_| self.drag_files.is_none())
            .and_then(|p| p.read(cx).drag_files.clone());
        let over_pane = pane.is_some() && self.pane_bounds.get().contains(&w.mouse_position());
        // The compositor learns where Jellyfiche's own drag would land, so a drop
        // anywhere else fails there and its icon eases back on its own,
        // seamlessly; drawn by Jellyfiche after the drop, a return flickered.
        if let Some(drag) = self.drag_files.clone().or(pane_drag.clone()) {
            let accepted = match &pane {
                Some(p) if over_pane => p.read(cx).drop_accepted(&drag),
                _ if self.drag_files.is_some() => self.own_drop_accepted(),
                _ => self.drop_accepted(&drag),
            };
            w.set_drop_accepted(accepted);
        } else {
            self.drop_on_places = false;
            self.drag_place = None;
        }
        // Over the window Jellyfiche draws its own drag, where the compositor's
        // icon would be, and hides the icon; outside, the icon carries it.
        // Once the compositor has ended the drag, the card holds still until
        // Jellyfiche hears how it ended, then eases back from there or goes.
        let ended = !w.native_file_drag_active();
        let active = cx.has_active_drag();
        // Jellyfiche draws the card only while all of it is inside the window:
        // near the edge, with the pointer still in, it was cut off by the
        // window, then jumped to the compositor's icon as the pointer left.
        // The icon takes over as soon as the card would cross the edge, at
        // the same place.
        let inset = w.client_inset().unwrap_or_default();
        let window = Bounds::new(
            point(inset, inset),
            w.viewport_size() - size(inset * 2., inset * 2.),
        );
        let shown = |b: &mut Browser| {
            let (rect, _) = b.drag_card_rect(w);
            let inside = window.contains(&rect.origin) && window.contains(&rect.bottom_right());
            let drawn_here = b.drag_files.is_some() && b.drag_visual.is_some();
            let card = drawn_here
                && b.drag_visual.as_ref().is_some_and(|v| v.native)
                && (active && inside || !active && ended && b.drag_card_shown);
            b.drag_card_shown = card;
            drag_icon_shown(card, drawn_here && inside)
        };
        match (pane, pane_drag) {
            (Some(pane), Some(_)) => {
                let icon = pane.update(cx, |p, _| shown(p));
                w.set_drag_icon_visible(icon);
            }
            _ => {
                let icon = shown(self);
                if self.drag_files.is_some() {
                    w.set_drag_icon_visible(icon);
                }
            }
        }
    }

    /// The drag cards over the window: this pane's and the other's.
    pub(super) fn drag_cards(
        &mut self,
        inset: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let mut cards: Vec<Div> = Vec::new();
        cards.extend(self.native_drag_card(inset, w, cx));
        cards.extend(self.returning_drag_card(inset, w));
        cards.extend(self.landing_card(inset, w));
        // A folder still bouncing from a drop keeps the window drawing.
        if self.drop_target.moving() {
            w.request_animation_frame();
        }
        if let Some(pane) = self.pane.clone() {
            cards.extend(pane.update(cx, |p, cx| {
                let mut v: Vec<Div> = Vec::new();
                v.extend(p.native_drag_card(inset, w, cx));
                v.extend(p.returning_drag_card(inset, w));
                v.extend(p.landing_card(inset, w));
                if p.drop_target.moving() {
                    w.request_animation_frame();
                }
                v
            }));
        }
        cards
    }
}

/// Whether the compositor's drag icon shows: only where Jellyfiche doesn't draw
/// the drag itself. Over the window, where Jellyfiche draws its card, it stays
/// hidden even while the card isn't drawn yet, as in a drag's first frame:
/// shown there, the icon, its own size, place and rounding, sat over the
/// card lifting from its tile, a stray corner beside it, for as long as the
/// compositor took to start the drag.
fn drag_icon_shown(card: bool, over_the_window: bool) -> bool {
    !card && !over_the_window
}

#[cfg(test)]
mod drag_icon_tests {
    use super::drag_icon_shown;

    #[test]
    fn the_icon_stays_hidden_over_the_window_before_the_card_is_drawn() {
        // A drag's first frame: over the window, the card not drawn yet.
        assert!(!drag_icon_shown(false, true));
        // The card drawn: hidden.
        assert!(!drag_icon_shown(true, true));
        // Past the window's edge, the icon carries the drag.
        assert!(drag_icon_shown(false, false));
    }
}

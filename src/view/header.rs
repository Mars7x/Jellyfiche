//! Header pieces: the location stack, split title buttons and menu placement.
use super::*;
use skaera::widgets::Fitting;

/// What the header has room for, and which of the window's buttons.
#[derive(Clone, Copy)]
pub(super) struct HeaderRoom {
    /// The window draws its own buttons.
    pub csd: bool,
    /// The least the location is given before a button goes.
    pub location_least: f32,
    /// They have a row to themselves.
    pub split_chrome: bool,
    /// The header reaches the window's end, with the buttons there.
    pub ends_window: bool,
    /// This much of the second pane is over the window's end.
    pub over: f32,
}

impl Browser {
    pub(super) fn location_stack(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let editing_location = matches!(self.surface, Some(Surface::Location));
        self.location_reveal
            .retarget(if editing_location { 1. } else { 0. }, self.animations);
        let (editor_opacity, editor_animating) = self.location_reveal.sample();
        if editor_animating {
            w.request_animation_frame();
        } else if !editing_location {
            self.location_field = None;
        }
        // Keep the display path mounted through editing. Recreating its canvas
        // restarted the horizontal glide and swapped overflow edges on exit.
        div()
            .id("header-location-stack")
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .overflow_hidden()
            .child(
                self.breadcrumb("location", Cmd::Location, cx)
                    .flex_1()
                    // The opaque editor dissolves over a solid title: crossfading
                    // both let the header show through and dimmed the text midway.
                    .opacity(if editor_opacity >= 1. { 0. } else { 1. }),
            )
            .when_some(self.location_field.clone(), |el, field| {
                // The location in the header title's weight; leaving, it
                // fades as it stands, taking nothing.
                let style = cx.global::<skaera::widgets::Style>().clone();
                let content = div()
                    .w_full()
                    .min_w_0()
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        skaera::widgets::Entry::new("location-field", field)
                            .passive(!editing_location)
                            .touch(self.touch)
                            .focus_ring(&self.ring)
                            .build(&style, cx),
                    );
                el.child(
                    div()
                        .id("location-editor-layer")
                        .debug_selector(move || {
                            if editing_location {
                                "inline-location"
                            } else {
                                "departing-location"
                            }
                            .into()
                        })
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .opacity(editor_opacity)
                        .when(editing_location, |el| {
                            el.occlude()
                                .on_mouse_down_out(cx.listener(|s, _, w, cx| {
                                    if matches!(s.surface, Some(Surface::Location)) {
                                        s.close(w);
                                        cx.notify();
                                    }
                                }))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        })
                        .child(content),
                )
            })
    }

    /// The header bar both the sidebar and the file view start with: one
    /// height and one window-moving surface, so the two read as a single bar
    /// across the window and their content and scroll edges begin level.
    pub(super) fn header_bar(&self, id: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .relative()
            // Behind everything in the bar: a drag from anywhere on it, from
            // a control too, moves the window; a double click on its own
            // space does what GNOME says, and a right click shows the window
            // menu (Skaera's, as its header bar has).
            .child(skaera::widgets::window::drag_area(id))
            .flex_none()
            .h(px(header_height(self.touch)))
            // As every header bar's: its ends as far from the window's
            // edge as Skaera's (`header_bar::padding`).
            .px(px(skaera::widgets::header_bar::padding(self.touch)))
            .flex()
            .items_center()
    }

    /// The header over the page shown: the window's buttons on a row of
    /// their own where there's no room beside it, and the bar. `alpha`, how
    /// far a page sliding in at phone width has come.
    pub(super) fn header(
        &mut self,
        room: HeaderRoom,
        alpha: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let HeaderRoom {
            csd,
            location_least,
            split_chrome,
            ends_window,
            over,
        } = room;
        let caps = w.window_controls();
        // Out over the page's side margins, so the bar meets the sidebar's
        // and a drag anywhere along the top moves the window.
        let mut bar = self
            .header_bar("navigation-live")
            .mx(px(-MARGIN))
            .gap(px(4.));
        let header = div().flex_none().flex().flex_col();
        if self.phone {
            if !self.select {
                let head = self.phone_head(alpha);
                return self.phone_header(room, head, w, cx);
            }
            // In selection mode the header is the mode's: done, the count and
            // Select all, as a phone's file app has it.
            if csd {
                bar = bar.children(self.csd_buttons(false, &caps, w, cx));
            }
            bar = bar.child(self.selection_header(cx));
            if csd {
                bar = bar.children(self.csd_buttons(true, &caps, w, cx));
            }
            return header.child(bar);
        }
        if csd && !split_chrome && !self.is_pane() {
            bar = bar.children(self.csd_buttons(false, &caps, w, cx));
        }
        // Split, the pane not in use dims its location. In selection mode the
        // header counts what's picked, in the location's place.
        let middle = if self.select {
            self.selection_header(cx).into_any_element()
        } else {
            self.location_stack(w, cx)
                .opacity(if self.pane_in_use(cx) { 1. } else { 0.5 })
                .into_any_element()
        };
        // Recent has no folder to sort or search.
        let folder = !self.here().recent;
        // Up is the location's own folder before the last, and Alt+Up. In half
        // a window, Forward goes first and then Search, for the location to
        // keep room to be read.
        let row = Fitting::new("header-controls", 4.)
            .item(
                "back",
                9,
                self.control("back", "arrow-left", None, Cmd::Back, cx),
            )
            .item(
                "forward",
                1,
                self.control("forward", "arrow-right", None, Cmd::Forward, cx),
            )
            .filling(location_least, middle)
            .when(folder && !self.select, |row| {
                let sort = self.control("sort", "arrow-down-up", None, Cmd::SortMenu, cx);
                row.item("sort", 9, sort)
            })
            .when(!self.select, |row| {
                let room = div()
                    .debug_selector(|| "main-drag".into())
                    .w(px(HEADER_DRAG))
                    .h(px(control_height(self.touch)));
                row.item("room", 9, room)
            })
            .when(folder, |row| {
                let search = self.control("search", "search", None, Cmd::ToggleSearch, cx);
                row.item("search", 5, search)
            });
        bar = bar.child(row);
        if csd && !split_chrome && ends_window {
            bar = bar
                .children(self.csd_buttons(true, &caps, w, cx))
                .mr(px(-MARGIN - over));
        }
        // The folders open beside this one, as wide as the bar's own row.
        let ends = skaera::widgets::header_bar::padding(self.touch) - MARGIN;
        let tabs = self
            .tab_strip(self.pane_width + self.tab_room.taken - 2. * ends, w, cx)
            .map(|tabs| tabs.mx(px(ends)));
        header
            .children(split_chrome.then(|| self.split_chrome_row(&caps, w, cx)))
            .child(bar)
            .children(tabs)
    }

    /// A page's header at phone width, with what `head` says.
    pub(super) fn phone_header(
        &mut self,
        room: HeaderRoom,
        head: PhoneHead,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let caps = w.window_controls();
        let bar = self
            .header_bar("navigation-live")
            .mx(px(-MARGIN))
            .gap(px(4.));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .child(self.phone_bar(bar, &caps, room.csd, head, w, cx))
    }

    /// The Trash's own row under the header: emptying it, with something in it.
    pub(super) fn empty_trash_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        // Recent and a phone's list of places are over the folder last shown.
        let over = self.here().recent || self.phone && self.browse_root;
        (!over && self.is_trash(&self.here().path) && !self.entries.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .justify_end()
                .pb(px(8.))
                .child(self.control(
                    "empty-trash-action",
                    "trash-2",
                    Some("Empty Trash".into()),
                    Cmd::EmptyTrash,
                    cx,
                ))
        })
    }

    pub(super) fn split_chrome_row(
        &mut self,
        caps: &WindowControls,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(control_height(self.touch)));
        row = row
            .relative()
            .child(skaera::widgets::window::drag_area("compact-drag"));
        row = row.children(self.csd_buttons(false, caps, w, cx));
        row = row.child(
            div()
                .debug_selector(|| "compact-drag".into())
                .flex_1()
                .h_full(),
        );
        row = row.children(self.csd_buttons(true, caps, w, cx));
        row
    }
}

//! Keyboard handling for the browser window.
use super::*;
use skaera::FocusDirection;
use skaera::widgets::SelectionChange;

/// Jellyfiche leaves function keys free. Ctrl+Shift+M separately targets the folder.
fn item_menu_key(e: &KeyDownEvent) -> bool {
    e.keystroke.key != "f10" && skaera::widgets::menu::context::is_menu_key(&e.keystroke)
}

impl Browser {
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        if k == "escape" && self.drag_files.is_some() && cx.has_active_drag() {
            self.cancel_file_drag(w, cx);
            cx.stop_propagation();
            return;
        }
        // A menu answers its own keys; what it leaves does nothing under it.
        if self.menu_shown().is_some() {
            cx.stop_propagation();
            return;
        }

        let m = e.keystroke.modifiers;
        if focus::navigation_key(k) {
            self.enter_keyboard();
        }
        cx.notify();
        if self
            .field
            .as_ref()
            .is_some_and(|f| f.read(cx).is_composing())
        {
            return;
        }
        // From the sidebar, the pane in use has the window's keys.
        if self.surface.is_none()
            && self.pane_active
            && let Some(pane) = self.pane.clone()
        {
            pane.update(cx, |pane, cx| pane.key(e, w, cx));
            return;
        }

        let scope = match self.surface {
            None => shortcuts::Scope::Browser,
            Some(Surface::Search) => shortcuts::Scope::Search,
            Some(Surface::Location) => shortcuts::Scope::Location,
            _ => shortcuts::Scope::Modal,
        };
        let on_items = self.focus.is_focused(w) && !self.on_places();
        let results = matches!(self.surface, Some(Surface::Search));
        // Typing over the folder starts a search with what's typed (GTK's
        // key capture, by Skaera's rule: a plain printable key, outside a
        // field); over the results, it goes on with it.
        if (self.surface.is_none() && !self.here().recent || results)
            && on_items
            && let Some(typed) = skaera::widgets::input::search::typed(e, w)
        {
            if !results {
                self.search_recursive = false;
                self.open(Surface::Search, w, cx);
            }
            self.type_in_search(Some(&typed), w, cx);
            cx.stop_propagation();
            w.prevent_default();
            return;
        }
        if let Some(command) = shortcuts::window_command(k, m.control, m.shift, m.alt, scope) {
            use shortcuts::WindowCommand as W;
            let cmd = match command {
                W::Search => Cmd::Search,
                W::Location => Cmd::Location,
                W::CloseView => Cmd::CloseView,
                W::NewTab => Cmd::NewTab,
                W::NextTab => Cmd::StepTab(1),
                W::PreviousTab => Cmd::StepTab(-1),
                W::Hidden => Cmd::Hidden,
                W::Shortcuts => Cmd::Shortcuts,
                W::Settings => Cmd::Settings,
                W::Back => Cmd::Back,
                W::Forward => Cmd::Forward,
                W::Up => Cmd::Up,
            };
            cx.stop_propagation();
            if !e.is_held {
                // The shortcuts and Settings open over a search, which goes
                // on after.
                if !matches!(command, W::Search | W::Location | W::Hidden)
                    && (scope == shortcuts::Scope::Location
                        || results && !matches!(command, W::Shortcuts | W::Settings))
                {
                    self.close(w);
                }
                self.dispatch(cmd, w, cx);
            }
            return;
        }
        let plain = !m.modified();
        // In selection mode Space and Enter tick, and Escape leaves it from
        // anywhere.
        if self.select && plain && (self.surface.is_none() || results) {
            if k == "escape" {
                cx.stop_propagation();
                self.leave_select();
                self.here_mut().selected.clear();
                self.focus.focus(w);
                return;
            }
            if on_items && matches!(k, "enter" | "space") {
                cx.stop_propagation();
                let source = self.shown_source();
                if !e.is_held
                    && let Some(entry) = self.source_entry(source)
                {
                    self.toggle_pick(source, &entry);
                }
                return;
            }
        }
        // Recent answers the keys for its own items; the rest go on as
        // anywhere else.
        if self.here().recent
            && self.surface.is_none()
            && on_items
            && self.recent_key(k, m, e.is_held, w, cx)
        {
            cx.stop_propagation();
            return;
        }
        // Left from the first column goes to the sidebar.
        if k == "left"
            && plain
            && on_items
            && (self.surface.is_none() || results)
            && self.in_first_column()
        {
            cx.stop_propagation();
            // At phone width there's none, and nothing beside the items.
            if (self.phone || !w.focus_toward(FocusDirection::Left)) && !e.is_held {
                w.stop_focus(FocusDirection::Left);
            }
            return;
        }
        if results {
            self.search_key(e, on_items, w, cx);
            return;
        }
        if self.surface.is_none()
            && !on_items
            && !m.alt
            && (!m.control
                || matches!(
                    k,
                    "space"
                        | "enter"
                        | "a"
                        | "c"
                        | "x"
                        | "v"
                        | "r"
                        | "left"
                        | "right"
                        | "up"
                        | "down"
                        | "home"
                        | "end"
                        | "pageup"
                        | "pagedown"
                ))
            && k != "menu"
        {
            return;
        }
        // Into a PDF's password, all but what closes it or tries it. Typed over
        // the preview, as over a folder, letters go there too.
        if matches!(self.surface, Some(Surface::QuickLook(_)))
            && let Some(quick) = self.quick.clone()
        {
            if k == "f" && m.control && !m.shift && !m.alt {
                cx.stop_propagation();
                quick.update(cx, |quick, cx| match quick.typing_find(w, cx) {
                    true => quick.stop_find(w, cx),
                    false => _ = quick.find(w, cx),
                });
                return;
            }
            if quick.read(cx).typing_find(w, cx) {
                match k {
                    "enter" => {
                        cx.stop_propagation();
                        quick.update(cx, |quick, cx| quick.find_next(m.shift, w, cx));
                    }
                    "escape" => {
                        cx.stop_propagation();
                        quick.update(cx, |quick, cx| quick.escape_find(w, cx));
                    }
                    _ => {}
                }
                return;
            }
            if quick.read(cx).finds() && k == "escape" && plain {
                cx.stop_propagation();
                return quick.update(cx, |quick, cx| quick.stop_find(w, cx));
            }
            if m.shift && !m.control && !m.alt && matches!(k, "left" | "right") {
                cx.stop_propagation();
                return quick.update(cx, |quick, cx| quick.skip(k == "right", w, cx));
            }
            if quick.read(cx).password(w, cx) {
                match k {
                    "enter" if plain => {
                        cx.stop_propagation();
                        return quick.update(cx, |quick, cx| quick.unlock(cx));
                    }
                    "escape" => {}
                    _ => return,
                }
            } else if let Some(typed) = skaera::widgets::input::search::typed(e, w)
                && quick.update(cx, |quick, cx| quick.type_password(&typed, w, cx))
            {
                cx.stop_propagation();
                w.prevent_default();
                return;
            }
        }
        if matches!(self.surface, Some(Surface::QuickLook(_)))
            && plain
            && let Some(quick) = self.quick.clone()
        {
            let keyboard = self.keyboard;
            let taken = quick.update(cx, |quick, cx| {
                quick.keyboard = keyboard;
                quick.key(k, e.is_held, w, cx)
            });
            if taken {
                cx.stop_propagation();
                return;
            }
            // The keyboard's button hears them itself, as they're let go.
            let focus = &quick.read(cx).focus;
            if matches!(k, "enter" | "space")
                && w.focus_visible()
                && !focus.is_focused(w)
                && focus.contains_focused(w, cx)
            {
                return;
            }
        }
        let cmd = if let Some(s) = &self.surface {
            if k == "escape" {
                Cmd::Close
            } else if matches!(s, Surface::Location)
                && !m.control
                && !m.alt
                && matches!(k, "down" | "tab")
            {
                // Down and Tab leave the location for the files, and
                // Shift+Tab goes back from where it is.
                let field = self.field.clone();
                self.close(w);
                match field.filter(|_| m.shift) {
                    Some(field) => field.read(cx).focus_handle(cx).focus(w),
                    None => cx.stop_propagation(),
                }
                return;
            } else if self.field.is_some() {
                if k == "enter"
                    && self
                        .field
                        .as_ref()
                        .is_some_and(|f| f.read(cx).focus_handle(cx).is_focused(w))
                {
                    Cmd::Apply
                } else {
                    return;
                }
            } else if let Surface::QuickLook(item) = s {
                match k {
                    "left" => Cmd::QuickStep(-1),
                    "right" => Cmd::QuickStep(1),
                    // Through a PDF, or a text longer than the window.
                    "up" | "down" | "pageup" | "pagedown" | "home" | "end" => {
                        let Some(quick) = self.quick.clone() else {
                            return;
                        };
                        let scroll = quick.read(cx).scroll().clone();
                        let (handle, most) = (&scroll.handle, scroll.handle.max_offset().height);
                        let page = f32::from(handle.bounds().size.height) * 0.9;
                        match k {
                            // With nothing to scroll, they go between files.
                            "up" if most <= px(0.) => Cmd::QuickStep(-1),
                            "down" if most <= px(0.) => Cmd::QuickStep(1),
                            _ => {
                                cx.stop_propagation();
                                let held = e.is_held;
                                quick.update(cx, |quick, cx| match k {
                                    "up" | "down" => quick.scroll_key(k == "down", held, cx),
                                    _ => quick.stop_scrolling(),
                                });
                                match k {
                                    "up" | "down" => {}
                                    "pageup" => scroll.reveal_by(page),
                                    "pagedown" => scroll.reveal_by(-page),
                                    "home" => scroll.to_top(),
                                    _ => handle.set_offset(skaera::point(px(0.), -most)),
                                }
                                quick.update(cx, |_, cx| cx.notify());
                                return;
                            }
                        }
                    }
                    "c" if m.control && !m.shift && !m.alt => {
                        cx.stop_propagation();
                        Cmd::CopyChosen
                    }
                    "a" if m.control && !m.shift && !m.alt => {
                        if let Some(quick) = self.quick.clone()
                            && quick.update(cx, |quick, cx| quick.choose_all(cx))
                        {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    "=" | "+" | "-" | "0" if m.control && !m.alt => {
                        cx.stop_propagation();
                        if let Some(quick) = self.quick.clone() {
                            let times = match k {
                                "-" => 1. / 1.5,
                                "0" => 0.,
                                _ => 1.5,
                            };
                            quick.update(cx, |quick, cx| quick.zoom(times, None, w, cx));
                        }
                        return;
                    }
                    "space" => Cmd::Close,
                    "enter" => Cmd::QuickOpen(item.clone()),
                    _ => return,
                }
            } else if matches!(s, Surface::About | Surface::Settings) {
                // Skaera's dialogs answer their own keys: each focused page,
                // row and button presses itself.
                return;
            } else if k == "enter" || k == "space" {
                Cmd::Close
            } else {
                return;
            }
        } else if item_menu_key(e) {
            cx.stop_propagation();
            if !e.is_held {
                let item = self.keyed_item().filter(|_| on_items);
                self.key_menu(item, cx);
            }
            return;
        } else if m.control
            && !matches!(
                k,
                "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
            )
        {
            match k {
                "enter" => {
                    let Some(e) = self.keyed_item() else { return };
                    Cmd::Launch(e, false)
                }
                "n" if m.shift => Cmd::NewFolder,
                // Rename, the split view and the menu, without F keys.
                "r" => {
                    let Some(e) = self.keyed_item() else { return };
                    Cmd::Rename(e)
                }
                "m" if m.shift && !m.alt && !m.platform => {
                    cx.stop_propagation();
                    if !e.is_held {
                        self.key_menu(None, cx);
                    }
                    return;
                }
                "c" => Cmd::Copy(None),
                "x" => Cmd::Cut(None),
                "v" => Cmd::Paste,
                _ => match Self::view_key(k, m) {
                    Some(cmd) => cmd,
                    None => return,
                },
            }
        } else if m.alt {
            match k {
                "enter" if on_items => {
                    let Some(item) = self.keyed_item() else {
                        return;
                    };
                    Cmd::Inspect(item)
                }
                _ => return,
            }
        } else {
            match k {
                "delete" => {
                    // Not an item nothing shows the keyboard is on: this
                    // press brings its ring back.
                    if self.here().selected.is_empty()
                        && (self.ring_woken || self.keyed_item().is_none())
                    {
                        cx.stop_propagation();
                        return;
                    }
                    Cmd::TrashItems(None)
                }
                "enter" | "space" => {
                    let Some(item) = self.keyed_item() else {
                        return;
                    };
                    if k == "space" {
                        Cmd::QuickLook(item)
                    } else {
                        if !e.is_held {
                            self.key_tap(&item.name, item.inode, item.directory);
                        }
                        Cmd::Activate(item)
                    }
                }
                // The file view moves through the folder by these (with
                // its focus). In the list, Right steps on to the next item,
                // as the grid's does, and stays on the last. What's left
                // goes to what's nearest that way: the header, over the
                // first row.
                "left" | "right" if k == "right" || self.here().list && m.shift => {
                    cx.stop_propagation();
                    let Some(i) = self
                        .here()
                        .focus
                        .as_ref()
                        .and_then(|name| self.visible_position(name))
                    else {
                        return;
                    };
                    let j = match k {
                        "left" => i.saturating_sub(1),
                        _ => (i + 1).min(self.order.len().saturating_sub(1)),
                    };
                    if j == i
                        && !e.is_held
                        && let Some(direction) = FocusDirection::from_key(k)
                    {
                        w.stop_focus(direction);
                    }
                    let change = if m.shift {
                        SelectionChange::Range {
                            to: j,
                            add: m.control,
                        }
                    } else {
                        SelectionChange::Only(j)
                    };
                    self.view_select(&change, false, w, cx);
                    return;
                }
                _ => return,
            }
        };
        cx.stop_propagation();
        if e.is_held {
            return;
        }
        self.dispatch(cmd, w, cx)
    }

    /// The keys that act on the whole view, in a folder or its results.
    fn view_key(k: &str, m: Modifiers) -> Option<Cmd> {
        Some(match k {
            "\\" => Cmd::SplitView,
            "=" | "+" => Cmd::Zoom(1),
            "-" => Cmd::Zoom(-1),
            "0" => Cmd::Zoom(0),
            "z" if !m.shift => Cmd::Undo,
            "z" | "y" => Cmd::Redo,
            _ => return None,
        })
    }

    /// Whether Browse's list of places is the page, at phone width. It holds
    /// the keyboard where the files do, but the folder's under it, unseen:
    /// no key acts on that, and the arrows go to the places.
    pub(super) fn on_places(&self) -> bool {
        self.phone && self.browse_root && !self.here().recent
    }

    /// Whether the item the keyboard is on is in the first column, where
    /// Left leaves the items: every row of a list is.
    pub(super) fn in_first_column(&self) -> bool {
        let at = match self.shown_source() {
            super::item::Source::Search(at) => Some(at),
            // Recent has said where its own edges are (`recent_step`).
            super::item::Source::Recent(_) => return true,
            super::item::Source::Folder => {
                let name = self.here().focus.as_ref();
                name.and_then(|name| self.visible_position(name))
            }
        };
        self.here().list || at.is_some_and(|at| at % self.cols.max(1) == 0)
    }

    /// The caret goes to the end of the search field, `typed` after what's
    /// there; or, with nothing typed, its last letter goes.
    fn type_in_search(&mut self, typed: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.field.clone() else {
            return;
        };
        let text = field.update(cx, |field, cx| {
            field.focus_handle(cx).focus(w);
            let mut text = field.text().to_string();
            match typed {
                Some(typed) => text.push_str(typed),
                None => {
                    text.pop();
                }
            }
            field.set_text(text.clone(), cx);
            text
        });
        // Searched for here, as a field just made isn't watched yet.
        self.edit_query(text.clone());
        self.start_search(text, cx);
    }

    /// The keys of a search: from its field into the results, and among
    /// them. The view moves through them (`view_select`).
    fn search_key(
        &mut self,
        e: &KeyDownEvent,
        on_items: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        let plain = !m.modified();
        let field = self.field.clone();
        let in_field = field
            .as_ref()
            .is_some_and(|f| f.read(cx).focus_handle(cx).is_focused(w));
        if k == "escape" {
            cx.stop_propagation();
            if on_items {
                // Back to the field, the results still there.
                if let Some(field) = field {
                    field.read(cx).focus_handle(cx).focus(w);
                }
            } else if field.is_none_or(|f| skaera::widgets::input::search::escape(&f, cx))
                && !e.is_held
            {
                self.close(w);
            }
            return;
        }
        if in_field && plain && matches!(k, "down" | "enter") {
            cx.stop_propagation();
            if !self.search_hits.is_empty() {
                let at = self.result_index.unwrap_or(0);
                self.enter_keyboard();
                self.focus.focus(w);
                self.view_select(&SelectionChange::Only(at), true, w, cx);
            }
            return;
        }
        let cmd = if on_items {
            let entry = self
                .result_index
                .and_then(|at| self.source_entry(super::item::Source::Search(at)));
            match k {
                "backspace" if plain => {
                    cx.stop_propagation();
                    self.type_in_search(None, w, cx);
                    return;
                }
                // Up from the first row.
                "up" if plain => {
                    cx.stop_propagation();
                    if let Some(field) = field {
                        field.read(cx).focus_handle(cx).focus(w);
                    }
                    return;
                }
                // Past the last, as in a folder.
                "right" if plain => {
                    cx.stop_propagation();
                    let last = self.search_hits.len().saturating_sub(1);
                    if self.result_index == Some(last) && !e.is_held {
                        w.stop_focus(FocusDirection::Right);
                    }
                    self.view_select(&SelectionChange::Only(last), true, w, cx);
                    return;
                }
                "enter" if !m.alt && !m.shift => {
                    let hit = self.result_index.and_then(|at| self.search_hits.get(at));
                    let Some(hit) = hit.cloned() else { return };
                    if !e.is_held {
                        self.key_tap(hit.path.as_os_str(), hit.inode, hit.directory);
                    }
                    Some(Cmd::OpenMatch(hit))
                }
                "space" if plain => entry.map(Cmd::QuickLook),
                "enter" if m.alt => entry.map(Cmd::Inspect),
                // Delete sends the chosen results, or the current one, to
                // Trash.
                "delete" if plain && !self.viewing_trash() => {
                    let mut items = self.chosen_results();
                    if items.is_empty()
                        && !self.ring_woken
                        && !self.result_clicked
                        && let Some(entry) = &entry
                    {
                        items.push((self.here().path.join(&entry.name), entry.inode));
                    }
                    (!items.is_empty()).then(|| Cmd::TrashPaths(items.into()))
                }
                _ if item_menu_key(e) => {
                    cx.stop_propagation();
                    if let (Some(at), Some(entry), false) = (self.result_index, entry, e.is_held) {
                        let point = self.item_point(&entry.name);
                        self.search_context(at, point, cx);
                    }
                    return;
                }
                "c" if m.control && !m.shift => Some(Cmd::Copy(None)),
                "x" if m.control && !m.shift => Some(Cmd::Cut(None)),
                "v" if m.control && !m.shift => Some(Cmd::Paste),
                // One in this folder itself is renamed as there.
                "r" if m.control && !m.shift => entry
                    .filter(|entry| Path::new(&entry.name).components().count() == 1)
                    .map(Cmd::Rename),
                _ if m.control && !m.alt => Self::view_key(k, m),
                _ => None,
            }
        } else if m.control && !m.alt {
            Self::view_key(k, m).filter(|cmd| !matches!(cmd, Cmd::Undo | Cmd::Redo))
        } else {
            None
        };
        if let Some(cmd) = cmd {
            cx.stop_propagation();
            if !e.is_held {
                self.dispatch(cmd, w, cx);
            }
        }
    }

    /// What the file view's keys and rubber band ask of the selection
    /// (Skaera's `SelectionChange`), over the folder or the search
    /// `results`. The keys move the keyboard's item and choose it (in
    /// selection mode, the picks stay), Shift choosing a range and Ctrl
    /// moving alone; Ctrl+Space picks one, Ctrl+A all, and Escape leaves
    /// selection mode, choosing nothing. A band chooses what it covers, in
    /// place of what was chosen, or (in selection mode, or with Ctrl or
    /// Shift) added to it.
    pub(super) fn view_select(
        &mut self,
        change: &SelectionChange,
        results: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use SelectionChange as Change;
        cx.notify();
        if let Change::Band { items, add, first } = change {
            self.band_select(items, *add, *first, results);
            return;
        }
        self.enter_keyboard();
        if results {
            self.result_select(change);
            return;
        }
        let entry = |s: &Self, at: usize| {
            // Items still arriving follow the folder's: the keys stop at
            // its last.
            let at = at.min(s.order.len().checked_sub(1)?);
            Some((at, s.entries[s.order[at]].clone()))
        };
        match change {
            Change::All => {
                self.here_mut().automatic_selection = None;
                self.here_mut().selected = self
                    .order
                    .iter()
                    .map(|i| (self.entries[*i].name.clone(), self.entries[*i].inode))
                    .collect();
            }
            Change::Clear => {
                self.leave_select();
                self.here_mut().selected.clear();
            }
            Change::Toggle(at) => {
                if let Some((_, e)) = entry(self, *at) {
                    self.dispatch(Cmd::Toggle(e), w, cx);
                }
            }
            Change::Range { to, .. } => {
                if let Some((at, e)) = entry(self, *to) {
                    self.here_mut().restore_offset = None;
                    self.dispatch(Cmd::Range(e), w, cx);
                    self.reveal_row(at / self.cols.max(1), false);
                }
            }
            Change::Only(at) | Change::Cursor(at) => {
                let Some((at, e)) = entry(self, *at) else {
                    return;
                };
                // The keyboard moves the selection, as in search and GNOME
                // Files; selection mode keeps its picks, as does Ctrl.
                let choose = matches!(change, Change::Only(_)) && !self.select;
                let tab = self.here_mut();
                tab.restore_offset = None;
                tab.anchor = None;
                if choose {
                    tab.selected.clear();
                    tab.selected.insert(e.name.clone(), e.inode);
                }
                tab.focus = Some(e.name);
                tab.focus_position = at;
                // Above selection mode's bar, and at once with Jellyfiche's
                // motion off.
                self.reveal_row(at / self.cols.max(1), false);
            }
            Change::Band { .. } => {}
        }
    }

    /// What the view's keys ask of the search results, as of a folder's
    /// items ([`Browser::view_select`]).
    fn result_select(&mut self, change: &SelectionChange) {
        use SelectionChange as Change;
        let Some(last) = self.search_hits.len().checked_sub(1) else {
            return;
        };
        let here = self.here().path.clone();
        let chosen = |hits: &[search::Hit]| {
            hits.iter()
                .map(|hit| (here.join(&hit.path), hit.inode))
                .collect()
        };
        if !matches!(change, Change::Range { .. }) {
            self.range_from = None;
        }
        match change {
            Change::All => self.search_selected = chosen(&self.search_hits),
            Change::Clear => self.search_selected.clear(),
            Change::Toggle(at) => {
                let source = super::item::Source::Search(*at);
                if let Some(entry) = self.source_entry(source) {
                    self.toggle_pick(source, &entry);
                }
            }
            Change::Range { to, .. } => {
                let from = self.range_from.or(self.result_index).unwrap_or(*to);
                self.range_from = Some(from);
                let range = jellyfiche_core::selection::range(&self.search_hits, from, *to);
                self.search_selected = chosen(range);
            }
            Change::Only(_) if !self.select => self.search_selected.clear(),
            _ => {}
        }
        if let Some(at) = change.cursor() {
            let at = at.min(last);
            self.result_index = Some(at);
            self.result_clicked = false;
            self.reveal_row(at / self.cols.max(1), true);
        }
    }

    /// What a rubber band over the folder or the search `results` covers,
    /// by position: from its press (`first`), it replaces what was chosen
    /// then, or adds to it.
    fn band_select(&mut self, items: &[usize], add: bool, first: bool, results: bool) {
        if first {
            self.band = Some(crate::BandStart {
                original: self.here().selected.clone(),
                original_results: self.search_selected.clone(),
            });
            self.here_mut().anchor = None;
            // A search can return results before the header finishes
            // opening. Keep the viewport at its last drawn position while
            // the pointer owns the selection, then resume.
            if matches!(self.surface, Some(Surface::Search)) && !self.phone {
                self.search_slide.hold();
            }
        }
        // A band dropped (the folder changed under it) chooses nothing more.
        let Some(start) = self.band.as_ref() else {
            return;
        };
        let additive = add || self.select;
        let here = self.here().path.clone();
        if results {
            let mut chosen = if additive {
                start.original_results.clone()
            } else {
                Default::default()
            };
            for &at in items {
                if let Some(hit) = self.search_hits.get(at) {
                    chosen.insert(here.join(&hit.path), hit.inode);
                }
            }
            self.search_selected = chosen;
        } else {
            let mut selected = if additive {
                start.original.clone()
            } else {
                Default::default()
            };
            for &at in items {
                if let Some(&i) = self.order.get(at) {
                    selected.insert(self.entries[i].name.clone(), self.entries[i].inode);
                }
            }
            let tab = self.here_mut();
            tab.automatic_selection = None;
            tab.selected = selected;
        }
    }

    pub(crate) fn focused(&self) -> Option<Entry> {
        let n = self.here().focus.as_ref()?;
        self.visible_position(n)
            .map(|p| self.entries[self.order[p]].clone())
    }
}

impl Browser {
    /// Coming to the items from the keyboard, with none of them its own
    /// yet, it's on the first.
    pub(super) fn place_keyboard(&mut self, w: &mut Window) {
        if !self.keyboard || !self.focus.is_focused(w) || self.on_places() {
            return;
        }
        if let Some(arrival) = w.take_focus_arrival(&self.focus) {
            self.arrive(arrival);
        }
        if self.here().recent {
            if self.recent_focus.is_none() && !self.recent_items.is_empty() {
                self.recent_focus = Some(0);
            }
        } else if self.showing_results() {
            if self.result_index.is_none() && !self.search_hits.is_empty() {
                self.result_index = Some(0);
                self.result_clicked = false;
            }
        } else if self.here().focus.is_none()
            && let Some(&first) = self.order.first()
        {
            self.here_mut().focus = Some(self.entries[first].name.clone());
        }
    }

    /// An arrow brought the keyboard to the items, from the sidebar, the
    /// header or the tabs: it goes to the one nearest where it was, of those
    /// in sight, taking the selection along as it does within them. Several
    /// chosen stay so, the keyboard where it left them.
    fn arrive(&mut self, arrival: skaera::FocusArrival) {
        let source = self.shown_source();
        let chosen = match source {
            super::item::Source::Recent(_) => self.recent_selected.len(),
            super::item::Source::Search(_) => self.search_selected.len(),
            super::item::Source::Folder => self.here().selected.len(),
        };
        if chosen > 1 {
            return;
        }
        let view = match source {
            super::item::Source::Recent(_) => self.recent_scroll.handle.bounds(),
            _ => self.items_bounds(),
        };
        let seen = |(_, at): &(usize, Bounds<Pixels>)| view.contains(&at.center());
        let to = match source {
            super::item::Source::Recent(_) => {
                let drawn = self.recent_bounds.borrow();
                arrival.nearest(drawn.iter().map(|(at, bounds)| (*at, *bounds)).filter(seen))
            }
            source => {
                let results = matches!(source, super::item::Source::Search(_));
                let drawn = self.frame_bounds.borrow();
                let places = drawn.iter().filter_map(|(name, bounds)| {
                    let at = match results {
                        true => self
                            .search_hits
                            .iter()
                            .position(|hit| hit.path.as_os_str() == name.as_os_str())?,
                        false => self.visible_position(name)?,
                    };
                    Some((at, *bounds))
                });
                arrival.nearest(places.filter(seen))
            }
        };
        let Some(to) = to else { return };
        let follows = chosen == 1 && !self.select;
        match source {
            super::item::Source::Recent(_) => {
                self.recent_focus = Some(to);
                if let Some(item) = self.recent_items.get(to).filter(|_| follows) {
                    self.recent_selected = [(item.path.clone(), item.inode)].into_iter().collect();
                }
            }
            super::item::Source::Search(_) => {
                self.result_index = Some(to);
                self.result_clicked = false;
                self.search_selected.clear();
            }
            super::item::Source::Folder => {
                let Some(&entry) = self.order.get(to) else {
                    return;
                };
                let entry = self.entries[entry].clone();
                let tab = self.here_mut();
                tab.anchor = None;
                if follows {
                    tab.selected.clear();
                    tab.selected.insert(entry.name.clone(), entry.inode);
                }
                tab.focus = Some(entry.name);
                tab.focus_position = to;
            }
        }
    }

    /// The item the keyboard is on, for a key to act on: one that shows it,
    /// chosen or by the keyboard's ring. A folder just opened with the
    /// pointer has none.
    pub(crate) fn keyed_item(&self) -> Option<Entry> {
        self.focused()
            .filter(|e| self.keyboard || self.here().selected.contains(e.identity()))
    }

    /// The menu of `item`, at it, or the folder's own (`None`), from the
    /// keys.
    fn key_menu(&mut self, item: Option<Entry>, cx: &mut Context<Self>) {
        let at = match &item {
            Some(item) => self.item_point(&item.name),
            None => self.items_bounds().center(),
        };
        self.context(item, at, cx);
    }

    /// The middle of the picture of the item called `name`, where it's
    /// drawn, for its menu; else of what shows the items.
    fn item_point(&self, name: &std::ffi::OsStr) -> Point<Pixels> {
        let drawn = self.frame_bounds.borrow().get(name).copied();
        let shown = self.items_bounds();
        drawn
            .map(|bounds| bounds.center())
            .filter(|at| shown.contains(at))
            .unwrap_or(shown.center())
    }

    /// Where the folder's items show, or a search's results.
    fn items_bounds(&self) -> Bounds<Pixels> {
        let handle = if self.showing_results() {
            &self.result_scroll
        } else {
            &self.here().scroll
        };
        handle.0.borrow().base_handle.bounds()
    }
}

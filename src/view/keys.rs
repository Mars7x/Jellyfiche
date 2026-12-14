//! Keyboard handling for the browser window.
use super::*;
use skaera::widgets::SelectionChange;

impl Browser {
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = e.keystroke.key.as_str();
        if k == "escape" && self.drag_files.is_some() && cx.has_active_drag() {
            self.cancel_file_drag(w, cx);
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

        let scope = match self.surface {
            None => shortcuts::Scope::Browser,
            Some(Surface::Search) => shortcuts::Scope::Search,
            Some(Surface::Location) => shortcuts::Scope::Location,
            _ => shortcuts::Scope::Modal,
        };
        // Typing over the folder starts a search with what's typed (GTK's
        // key capture, by Skaera's rule: a plain printable key, outside a
        // field).
        if self.surface.is_none()
            && !self.here().recent
            && self.focus.is_focused(w)
            && let Some(typed) = skaera::widgets::input::search::typed(e, w)
        {
            self.search_recursive = false;
            self.open(Surface::Search, w, cx);
            if let Some(field) = self.field.clone() {
                field.update(cx, |f, cx| f.replace_text_in_range(None, &typed, w, cx));
            }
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
                W::CloseWindow => Cmd::CloseWindow,
                W::Hidden => Cmd::Hidden,
                W::Shortcuts => Cmd::Shortcuts,
                W::Back => Cmd::Back,
                W::Forward => Cmd::Forward,
                W::Up => Cmd::Up,
            };
            cx.stop_propagation();
            if !e.is_held {
                if !matches!(command, W::Search | W::Location | W::Hidden)
                    && matches!(
                        self.surface,
                        Some(Surface::Search) | Some(Surface::Location)
                    )
                {
                    self.close(w);
                }
                self.dispatch(cmd, w, cx);
            }
            return;
        }
        // Recent answers the keys for its own items; the rest go on as
        // anywhere else.
        if self.here().recent && self.surface.is_none() && self.recent_key(k, m, e.is_held, w, cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(self.surface, Some(Surface::Search))
            && self.focus.is_focused(w)
            && !m.alt
            && !m.shift
            && matches!(k, "enter" | "space")
        {
            cx.stop_propagation();
            if !e.is_held
                && let Some(hit) = self
                    .result_index
                    .and_then(|i| self.search_hits.get(i))
                    .cloned()
            {
                let cmd = if k == "space" {
                    let saved = SavedSearch {
                        path: self.here().path.clone(),
                        text: self.search_text.clone(),
                        recursive: self.search_recursive,
                        hits: self.search_hits.clone(),
                        status: self.search_status.clone(),
                        index: self.result_index.unwrap_or(0),
                    };
                    let Some(entry) = saved.entry(saved.index) else {
                        return;
                    };
                    self.quick_search = Some(saved);
                    Cmd::QuickLook(entry)
                } else {
                    self.key_tap(hit.path.as_os_str(), hit.inode, hit.directory);
                    Cmd::OpenMatch(hit)
                };
                self.dispatch(cmd, w, cx);
            }
            return;
        }
        // Delete sends the chosen results, or the current one, to Trash.
        if matches!(self.surface, Some(Surface::Search))
            && self.focus.is_focused(w)
            && k == "delete"
            && !m.modified()
            && !self.viewing_trash()
        {
            cx.stop_propagation();
            let mut items = self.chosen_results();
            if items.is_empty()
                && let Some(hit) = self.result_index.and_then(|i| self.search_hits.get(i))
            {
                items.push((self.here().path.join(&hit.path), hit.inode));
            }
            if !items.is_empty() && !e.is_held {
                self.dispatch(Cmd::TrashPaths(items.into()), w, cx);
            }
            return;
        }
        if matches!(self.surface, Some(Surface::Search))
            && self.focus.is_focused(w)
            && m.control
            && !m.alt
            && !m.shift
        {
            if k == "a" {
                cx.stop_propagation();
                let here = self.here().path.clone();
                self.search_selected = self
                    .search_hits
                    .iter()
                    .map(|h| (here.join(&h.path), h.inode))
                    .collect();
                cx.notify();
                return;
            }
            let cmd = match k {
                "c" => Some(Cmd::Copy(None)),
                "x" => Some(Cmd::Cut(None)),
                "v" => Some(Cmd::Paste),
                _ => None,
            };
            if let Some(cmd) = cmd {
                cx.stop_propagation();
                if !e.is_held {
                    self.dispatch(cmd, w, cx);
                }
                return;
            }
        }
        if matches!(self.surface, Some(Surface::Search))
            && matches!(k, "down" | "up")
            && !m.modified()
            && !self.search_hits.is_empty()
        {
            let cols = self.cols.max(1);
            let index = self.result_index.map_or(0, |i| {
                focus::vertical_item(i, cols, self.search_hits.len(), k == "down")
            });
            self.result_index = Some(index);
            self.result_clicked = false;
            if !self.select {
                self.search_selected.clear();
            }
            self.focus.focus(w);
            self.reveal_row(index / cols, true);
            cx.stop_propagation();
            return;
        }
        // Left, Right, Home and End move through results once they have focus;
        // in the search field they stay with the text.
        if matches!(self.surface, Some(Surface::Search))
            && self.focus.is_focused(w)
            && matches!(k, "left" | "right" | "home" | "end")
            && !m.modified()
            && !self.search_hits.is_empty()
        {
            let last = self.search_hits.len() - 1;
            let index = match (k, self.result_index) {
                ("home", _) => 0,
                ("end", _) => last,
                ("left", Some(i)) => i.saturating_sub(1),
                ("right", Some(i)) => (i + 1).min(last),
                _ => 0,
            };
            self.result_index = Some(index);
            self.result_clicked = false;
            if !self.select {
                self.search_selected.clear();
            }
            self.keyboard = true;
            self.reveal_row(index / self.cols.max(1), true);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if k == "tab" && !m.control && !m.alt {
            cx.stop_propagation();
            // Tab moves between the window's sections (the sidebar, the
            // header bar, the files), the arrows within one. A dialog keeps
            // Tab among its own controls (Skaera's dialogs stop it there); a
            // menu closes on it, and Tab goes on.
            if self.surface.as_ref().is_some_and(Surface::is_menu) {
                self.close(w);
            }
            if m.shift {
                w.focus_prev_section()
            } else {
                w.focus_next_section()
            }
            if self.focus.is_focused(w)
                && self.here().focus.is_none()
                && let Some(&i) = self.order.first()
            {
                self.here_mut().focus = Some(self.entries[i].name.clone());
            }
            cx.notify();
            return;
        }
        if self.surface.is_none()
            && !m.modified()
            && matches!(k, "up" | "down" | "right" | "home" | "end")
        {
            // Every place in the sidebar, in its order: Recent sits after
            // Home, where the sidebar shows it.
            let mut ids: Vec<ElementId> = vec!["home".into(), "recent".into()];
            ids.extend(
                self.places
                    .iter()
                    .map(|p| ElementId::Path(p.path.clone().into())),
            );
            ids.extend(["trash".into(), "root".into()]);
            ids.extend(
                self.drives
                    .iter()
                    .map(|d| ElementId::from(SharedString::from(d.id.clone()))),
            );
            let stops: Vec<_> = ids.iter().filter_map(|id| self.ring.existing(id)).collect();
            if let Some(index) = stops.iter().position(|h| h.is_focused(w)) {
                if k == "right" {
                    self.focus.focus(w);
                    if self.here().focus.is_none()
                        && let Some(&i) = self.order.first()
                    {
                        self.here_mut().focus = Some(self.entries[i].name.clone());
                    }
                } else {
                    let next = match k {
                        "up" => index.saturating_sub(1),
                        "down" => (index + 1).min(stops.len() - 1),
                        "home" => 0,
                        _ => stops.len() - 1,
                    };
                    stops[next].focus(w);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        if self.surface.is_none()
            && !self.focus.is_focused(w)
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
                        | "left"
                        | "right"
                        | "up"
                        | "down"
                        | "home"
                        | "end"
                        | "pageup"
                        | "pagedown"
                ))
        {
            return;
        }
        // Escape in search empties its field first, and closes it once
        // it's empty.
        if k == "escape"
            && matches!(self.surface, Some(Surface::Search))
            && let Some(field) = self.field.clone()
            && !skaera::widgets::input::search::escape(&field, cx)
        {
            cx.stop_propagation();
            return;
        }
        let cmd = if let Some(s) = &self.surface {
            if k == "escape" {
                Cmd::Close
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
                    "left" | "up" => Cmd::QuickStep(-1),
                    "right" | "down" => Cmd::QuickStep(1),
                    "space" => Cmd::Close,
                    "enter" => {
                        let item = item.clone();
                        let hit = self
                            .quick_search
                            .as_ref()
                            .and_then(|saved| saved.hits.get(saved.index).cloned());
                        self.close(w);
                        match hit {
                            Some(hit) => Cmd::OpenMatch(hit),
                            None => Cmd::Activate(item),
                        }
                    }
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
        } else if m.control
            && !matches!(
                k,
                "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown"
            )
        {
            match k {
                "enter" => {
                    let Some(e) = self.focused() else { return };
                    Cmd::Launch(e, false)
                }
                "n" if m.shift => Cmd::NewFolder,
                // Rename, the split view and the menu, without F keys.
                "r" => {
                    let Some(e) = self.focused() else { return };
                    Cmd::Rename(e)
                }
                "\\" => Cmd::SplitView,
                "m" => {
                    cx.stop_propagation();
                    if !e.is_held {
                        self.key_menu(w, cx);
                    }
                    return;
                }
                "=" | "+" => Cmd::Zoom(1),
                "-" => Cmd::Zoom(-1),
                "0" => Cmd::Zoom(0),
                "c" => Cmd::Copy(None),
                "x" => Cmd::Cut(None),
                "v" => Cmd::Paste,
                "z" if !m.shift => Cmd::Undo,
                "z" | "y" => Cmd::Redo,
                "a" => {
                    self.here_mut().automatic_selection = None;
                    self.here_mut().selected = self
                        .order
                        .iter()
                        .map(|i| (self.entries[*i].name.clone(), self.entries[*i].inode))
                        .collect();
                    cx.stop_propagation();
                    return;
                }
                "space" => {
                    let Some(e) = self.focused() else { return };
                    Cmd::Toggle(e)
                }
                _ => return,
            }
        } else if m.alt {
            match k {
                "enter" => {
                    let Some(item) = self.focused() else { return };
                    Cmd::Inspect(item)
                }
                "left" => Cmd::Back,
                "right" => Cmd::Forward,
                "up" => Cmd::Up,
                _ => return,
            }
        } else {
            match k {
                "menu" => {
                    cx.stop_propagation();
                    if !e.is_held {
                        self.key_menu(w, cx);
                    }
                    return;
                }
                "delete" => Cmd::TrashItems(None),
                "escape" => {
                    self.leave_select();
                    self.here_mut().selected.clear();
                    cx.stop_propagation();
                    return;
                }
                "enter" | "space" => {
                    let Some(item) = self.focused() else { return };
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
                // its focus). What it leaves: one at an edge keeps the
                // keyboard on its item, chosen; and in the list, Left and
                // Right step back and on, as they did before it.
                "home" | "end" | "left" | "right" | "down" | "up" | "pageup" | "pagedown" => {
                    cx.stop_propagation();
                    let Some(i) = self
                        .here()
                        .focus
                        .as_ref()
                        .and_then(|name| self.visible_position(name))
                    else {
                        return;
                    };
                    let last = self.order.len().saturating_sub(1);
                    let j = match k {
                        "left" if self.here().list => i.saturating_sub(1),
                        "right" if self.here().list => (i + 1).min(last),
                        _ => i,
                    };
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
        if self.surface.as_ref().is_some_and(Surface::is_menu) {
            self.close(w)
        }
        self.dispatch(cmd, w, cx)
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
        // Only the folder's keys are the view's.
        if results {
            return;
        }
        self.enter_keyboard();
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
                // Above selection mode's bar, and at once with Aera's
                // motion off.
                self.reveal_row(at / self.cols.max(1), false);
            }
            Change::Band { .. } => {}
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
                self.search_reveal
                    .retarget(self.search_drawn_progress, false);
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
    /// The focused item's menu, or the folder's, from the keys: Ctrl+M or
    /// the Menu key.
    fn key_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.context(
            self.focused(),
            point(w.viewport_size().width / 2., w.viewport_size().height / 2.),
            w,
            cx,
        );
    }
}

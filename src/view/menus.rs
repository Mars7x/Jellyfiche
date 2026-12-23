//! Context menus, the overflow and places menus, and their rows. Skaera's
//! `PopoverMenu` draws them: as a native popup where one can open (free to
//! pass the window's edge), in the window otherwise and in tests.
use super::*;
use skaera::widgets::{ItemKind, Menu, MenuItem, PopoverMenu};

impl Browser {
    pub(super) fn context(
        &mut self,
        item: Option<Entry>,
        point: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.surface.is_some() {
            return;
        }
        self.pressed = None;
        if let Some(e) = &item {
            if self.here().selected.get(&e.name) != Some(&e.inode) {
                self.here_mut().selected.clear();
            }
            self.here_mut().focus = Some(e.name.clone());
        }
        let targets = if item.is_none() {
            Vec::new()
        } else if self.here().selected.is_empty() {
            item.iter().map(|e| (e.name.clone(), e.inode)).collect()
        } else {
            self.here()
                .selected
                .iter()
                .map(|(n, i)| (n.clone(), *i))
                .collect()
        };
        self.paste_available = cx
            .read_from_clipboard()
            .is_some_and(|v| file_clipboard::available(&v));
        self.open(Surface::Context(item, point, targets.into()), w, cx);
        #[cfg(not(feature = "ui-tests"))]
        self.open_native_context(point, self.menu_rows(), w, cx);
        cx.notify();
    }

    /// A right-click menu for a search result. Search stays open beneath it,
    /// so the menu is the native popup only.
    pub(crate) fn search_context(
        &mut self,
        pos: usize,
        point: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.search_hits.get(pos).cloned() else {
            return;
        };
        self.result_index = Some(pos);
        self.result_clicked = true;
        self.choice_menu(self.search_choices(&hit), point, w, cx);
    }

    /// The chosen search results that are still listed, in result order.
    pub(crate) fn chosen_results(&self) -> Vec<(PathBuf, u64)> {
        let here = &self.here().path;
        self.search_hits
            .iter()
            .map(|h| (here.join(&h.path), h.inode))
            .filter(|key| {
                self.search_selected
                    .contains(ItemIdentity::new(key.0.as_path(), key.1))
            })
            .collect()
    }

    /// What a search result's menu offers. Its entry is named by its path
    /// relative to the searched folder, which every command here accepts.
    pub(crate) fn search_choices(&self, hit: &search::Hit) -> Vec<(String, Cmd)> {
        let path = self.here().path.join(&hit.path);
        // Right-clicking one of several chosen results acts on all of them.
        let chosen = self.chosen_results();
        if chosen.len() > 1 && chosen.iter().any(|(p, i)| p == &path && *i == hit.inode) {
            let mut rows = Vec::new();
            if !self.viewing_trash() {
                rows.push((format!("Copy {} items", chosen.len()), Cmd::Copy(None)));
                rows.push((format!("Cut {} items", chosen.len()), Cmd::Cut(None)));
                rows.push(("Move to Trash".into(), Cmd::TrashPaths(chosen.into())));
            }
            return rows;
        }
        let e = Entry {
            name: hit.path.clone().into_os_string(),
            inode: hit.inode,
            directory: hit.directory,
            link: hit.link,
            version: None,
        };
        let mut rows = vec![
            ("Open", Cmd::OpenMatch(hit.clone())),
            (
                "Open item location",
                Cmd::OpenLocation(path.clone(), hit.inode),
            ),
        ];
        if !hit.directory {
            rows.push(("Open with…", Cmd::Launch(e.clone(), true)));
        }
        rows.push(("Properties", Cmd::Inspect(e.clone())));
        rows.push(("Copy path", Cmd::CopyPath(path.clone())));
        if hit.directory {
            rows.push(("Open terminal here", Cmd::OpenTerminal(path.clone())));
        }
        if !self.select {
            rows.push(("Select", Cmd::Select(e.clone())));
        }
        if !self.viewing_trash() {
            rows.push(("Copy", Cmd::Copy(Some(e.clone()))));
            rows.push(("Cut", Cmd::Cut(Some(e))));
            rows.push((
                "Move to Trash",
                Cmd::TrashPaths(vec![(path, hit.inode)].into()),
            ));
        }
        rows.into_iter()
            .map(|(name, cmd)| (name.into(), cmd))
            .collect()
    }

    // UI tests use the in-window menu but open real popups directly.
    #[cfg_attr(feature = "ui-tests", allow(dead_code))]
    pub(crate) fn open_native_context(
        &mut self,
        point: Point<Pixels>,
        rows: Vec<(ChoiceLabel, Cmd)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = self.open_popup(point, None, rows, w, cx) {
            self.flash(format!("Native menu unavailable: {error}"), cx);
        }
    }

    /// Forgets the native popup once it has closed. The menu it stood in
    /// for closes with it, and the keyboard returns to the files.
    pub(crate) fn popup_closed(&mut self, w: &mut Window) {
        self.native_context = None;
        self.closing = None;
        if self.surface.as_ref().is_some_and(Surface::is_menu) {
            self.surface = None;
            self.focus.focus(w);
        }
    }
    /// Whether a native popup stands in for the open surface: a right-click
    /// or header menu. A popup opened from a dialog, such as Settings' sort
    /// menu, leaves the dialog in place.
    pub(crate) fn popup_replaces_surface(&self) -> bool {
        self.native_context.is_some() && self.surface.as_ref().is_some_and(Surface::is_menu)
    }

    /// A header menu (`Surface::Sort` or `Surface::Menu`) opening from the
    /// button `id`: a native popup, free to pass the window's edge, over the
    /// in-window menu's state, which draws instead where popups can't open.
    pub(crate) fn open_menu(
        &mut self,
        surface: Surface,
        id: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(surface, w, cx);
        #[cfg(not(feature = "ui-tests"))]
        if let Some(button) = {
            let buttons = self.menu_buttons.borrow();
            buttons.get(id).copied()
        } {
            let rows = self.menu_rows();
            let _ = self.open_popup(button.origin, Some(button), rows, w, cx);
        }
        #[cfg(feature = "ui-tests")]
        let _ = id;
    }

    /// `rows` as a Skaera menu: each row's icon and shortcut, a section per
    /// group of rows (`ChoiceLabel::separator` starts one), the sort
    /// orders as radio items and Reverse order as a check item, the place
    /// you're in as the chosen radio item, Open in bold and moving to the
    /// Trash in red. Choosing a row dispatches its command, once the menu
    /// has closed. Row `i` is item `choice-{i}`.
    pub(crate) fn menu_of(&self, rows: Vec<(ChoiceLabel, Cmd)>, cx: &Context<Self>) -> Menu {
        let browser = cx.entity().downgrade();
        let mut menu = Menu::new();
        let mut group: Vec<MenuItem> = Vec::new();
        for (index, (label, cmd)) in rows.into_iter().enumerate() {
            if label.separator && !group.is_empty() {
                menu = menu.section(None::<&str>, Menu::new().items(std::mem::take(&mut group)));
            }
            let kind = match &cmd {
                Cmd::Sort(_) | Cmd::SetDefaultSort(_) => ItemKind::Radio(label.checked),
                Cmd::ReverseSort => ItemKind::Check(label.checked),
                Cmd::Go(_) | Cmd::Drive(_) | Cmd::ShowTrash => ItemKind::Radio(label.selected),
                _ => ItemKind::Plain,
            };
            let default = matches!(cmd, Cmd::Activate(_) | Cmd::OpenMatch(_));
            let destructive = matches!(
                cmd,
                Cmd::TrashItems(_) | Cmd::TrashPaths(_) | Cmd::EmptyTrash
            );
            let browser = browser.clone();
            group.push(
                MenuItem::new(format!("choice-{index}"), label.name)
                    .icon(label.symbol)
                    .shortcut(label.shortcut)
                    .kind(kind)
                    .default(default)
                    .destructive(destructive)
                    .on_activate(move |w, cx| {
                        let _ = browser.update(cx, |s, cx| {
                            s.dispatch(cmd.clone(), w, cx);
                            cx.notify();
                        });
                    }),
            );
        }
        if !group.is_empty() {
            menu = menu.section(None::<&str>, Menu::new().items(group));
        }
        menu
    }

    /// A native popup menu of `rows`, at `point`, or opening from `anchor`:
    /// below it, right edges aligned, and above only when the screen has no
    /// room below. Opened from the keyboard, its chosen or first row has
    /// the focus.
    #[cfg_attr(feature = "ui-tests", allow(dead_code))]
    pub(crate) fn open_popup(
        &mut self,
        point: Point<Pixels>,
        anchor: Option<Bounds<Pixels>>,
        rows: Vec<(ChoiceLabel, Cmd)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> skaera::Result<()> {
        // A popup closed since may tell of its closing after this one
        // opens: only the current one's closing clears the state.
        self.popup_serial += 1;
        let serial = self.popup_serial;
        let closed = cx.entity().downgrade();
        let opened = closed.clone();
        let popover = PopoverMenu::new("native-menu", self.menu_of(rows, cx))
            .touch(self.touch)
            .min_width(252.)
            .keyboard(self.keyboard)
            .on_close(move |w, cx| {
                let _ = closed.update(cx, |s, cx| {
                    if s.popup_serial == serial && s.native_context.is_some() {
                        s.popup_closed(w);
                        cx.notify();
                    }
                });
            })
            // Told as it opens, which may be inside this very update: the
            // handle is kept once it's done.
            .on_popup(move |popup, _, cx| {
                let opened = opened.clone();
                cx.defer(move |cx| {
                    let _ = opened.update(cx, |s, cx| {
                        if s.popup_serial == serial {
                            s.native_context = Some(popup);
                            cx.notify();
                        }
                    });
                });
            });
        let popover = match anchor {
            Some(anchor) => popover.anchor(anchor),
            None => popover.at(point),
        };
        popover.open_popup(w, cx)
    }

    /// The open menu, drawn in the window where no native popup stands in
    /// for it: below its header button, or at the pointer for a context
    /// menu. Escape, a press or the wheel outside it closes it.
    pub(super) fn menu_popover(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let menu = self.menu_of(self.menu_rows(), cx);
        let browser = cx.entity().downgrade();
        let popover = PopoverMenu::new("menu", menu)
            .touch(self.touch)
            .min_width(252.)
            .keyboard(self.keyboard)
            .on_close(move |w, cx| {
                let _ = browser.update(cx, |s, cx| {
                    if s.surface.as_ref().is_some_and(Surface::is_menu) {
                        s.close(w);
                        cx.notify();
                    }
                });
            });
        let button = |id: &str| self.menu_buttons.borrow().get(id).copied();
        match &self.surface {
            Some(Surface::Context(_, at, _)) => popover.at(*at),
            Some(Surface::Sort) => match button("sort") {
                Some(bounds) => popover.anchor(bounds).label("Sort"),
                None => popover.label("Sort"),
            },
            _ => match button("actions") {
                Some(bounds) => popover.anchor(bounds).label("Main menu"),
                None => popover.label("Main menu"),
            },
        }
        .into_any_element()
    }

    pub(crate) fn context_choices(
        &self,
        item: Option<&Entry>,
        targets: &Arc<[(OsString, u64)]>,
    ) -> Vec<(String, Cmd)> {
        let mut rows = Vec::new();
        if let Some(e) = item {
            if e.directory || !extract::supported(&e.name) {
                rows.push(("Open", Cmd::Activate(e.clone())));
            }
            if !e.directory && extract::supported(&e.name) && !self.viewing_trash() {
                rows.push((
                    "Extract here",
                    Cmd::Extract(self.here().path.join(&e.name), e.inode),
                ));
            }
            if !e.directory {
                rows.push(("Open with…", Cmd::Launch(e.clone(), true)));
            }
            rows.push(("Quick look", Cmd::QuickLook(e.clone())));
            rows.push(("Properties", Cmd::Inspect(e.clone())));
            let path = self.here().path.join(&e.name);
            rows.push(("Copy path", Cmd::CopyPath(path.clone())));
            if e.directory && !self.viewing_trash() {
                if self.is_pinned(&path) {
                    rows.push(("Unpin from sidebar", Cmd::Unpin(path.clone())));
                } else if !e.link && !self.is_place(&path) {
                    rows.push(("Pin to sidebar", Cmd::Pin(vec![path.clone()])));
                }
                rows.push(recent_choice(&self.preferences, &path));
                rows.push(("Open terminal here", Cmd::OpenTerminal(path)));
            }
            if !self.select {
                rows.push(("Select", Cmd::Select(e.clone())));
            }
            if !self.viewing_trash() {
                rows.push(("Copy", Cmd::Copy(Some(e.clone()))));
                rows.push(("Cut", Cmd::Cut(Some(e.clone()))));
                rows.push((
                    if targets.len() > 1 {
                        "Rename items…"
                    } else {
                        "Rename"
                    },
                    Cmd::Rename(e.clone()),
                ));
                rows.push(("Compress…", Cmd::Compress(targets.clone())));
                rows.push((
                    if targets.len() > 1 {
                        "Move selection to Trash"
                    } else {
                        "Move to Trash"
                    },
                    Cmd::TrashItems(Some(targets.clone())),
                ));
            } else if self.trash_view.as_ref() == Some(&self.here().path) {
                rows.push((
                    "Restore to original location",
                    Cmd::RestoreItems(Some(targets.clone())),
                ));
            }
        } else {
            if !self.viewing_trash() {
                rows.push(("New folder", Cmd::NewFolder));
                rows.push(("New file…", Cmd::NewFile));
                if self.paste_available {
                    rows.push(("Paste", Cmd::Paste));
                }
            }
            rows.push((
                if self.here().list {
                    "Grid view"
                } else {
                    "List view"
                },
                Cmd::View,
            ));
            let here = self.here().path.clone();
            rows.push(("Copy location", Cmd::CopyPath(here.clone())));
            if !self.viewing_trash() {
                if self.is_pinned(&here) {
                    rows.push(("Unpin from sidebar", Cmd::Unpin(here.clone())));
                } else if !self.is_place(&here) {
                    rows.push(("Pin to sidebar", Cmd::Pin(vec![here.clone()])));
                }
            }
            if !self.viewing_trash() {
                rows.push(("Open terminal here", Cmd::OpenTerminal(here)));
            }
            if self.trash_view.as_ref() == Some(&self.here().path) {
                rows.push(("Empty Trash…", Cmd::EmptyTrash));
            }
        }
        rows.into_iter()
            .map(|(name, cmd)| (name.into(), cmd))
            .collect()
    }

    pub(crate) fn menu_rows(&self) -> Vec<(ChoiceLabel, Cmd)> {
        let separators = matches!(self.surface, Some(Surface::Context(..)));
        self.label_rows(self.choices(), separators)
    }

    /// Icons, shortcuts and group separators for menu choices.
    pub(crate) fn label_rows(
        &self,
        choices: Vec<(String, Cmd)>,
        separators: bool,
    ) -> Vec<(ChoiceLabel, Cmd)> {
        let mut last = None;
        choices
            .into_iter()
            .map(|(name, cmd)| {
                let (symbol, shortcut, group) = match &cmd {
                    Cmd::Activate(_) => ("arrow-right", "Enter", 0),
                    Cmd::Launch(..) => ("list", "", 0),
                    Cmd::QuickLook(_) => ("eye", "Space", 0),
                    Cmd::OpenMatch(_) => ("arrow-right", "Enter", 0),
                    Cmd::OpenLocation(..) => ("folder", "", 0),
                    Cmd::TrashPaths(..) => ("trash-2", "", 2),
                    Cmd::Inspect(_) => ("info", "Alt+Enter", 0),
                    Cmd::Select(_) => ("circle-check", "", 1),
                    Cmd::Copy(_) => ("copy", "Ctrl+C", 1),
                    Cmd::Cut(_) => ("scissors", "Ctrl+X", 1),
                    Cmd::Rename(_) => ("pencil", "Ctrl+R", 1),
                    Cmd::Compress(_) => ("file-archive", "", 1),
                    Cmd::TrashItems(_) => ("trash-2", "Delete", 2),
                    Cmd::EmptyTrash => ("trash-2", "", 2),
                    Cmd::RestoreItems(_) => ("refresh-cw", "", 2),
                    Cmd::NewFolder => ("folder", "Ctrl+Shift+N", 1),
                    Cmd::NewFile => ("file-text", "", 1),
                    Cmd::Extract(..) => ("file-archive", "", 0),
                    Cmd::Paste => ("copy", "Ctrl+V", 1),
                    Cmd::Sort(_) | Cmd::ReverseSort => ("arrow-down-up", "", 0),
                    // The default order menu groups each order's two directions.
                    Cmd::SetDefaultSort(order) => (
                        "arrow-down-up",
                        "",
                        match order.map(|o| o.key) {
                            None => 0,
                            Some(sorting::Sort::Name) => 1,
                            Some(sorting::Sort::Date) => 2,
                            Some(sorting::Sort::Size) => 3,
                            Some(_) => 4,
                        },
                    ),
                    Cmd::CopyPath(_) => ("link", "", 3),
                    Cmd::Pin(_) | Cmd::Unpin(_) => ("bookmark", "", 3),
                    Cmd::OpenTerminal(_) => ("terminal", "", 3),
                    // Hidden from Recent, like a closed eye; shown again, open.
                    Cmd::HideFromRecent(_, true) => ("eye-off", "", 3),
                    Cmd::HideFromRecent(_, false) => ("eye", "", 3),
                    Cmd::View => (if self.here().list { "grid-2x2" } else { "list" }, "", 3),
                    Cmd::Search => ("search", "Ctrl+F", 3),
                    Cmd::Settings => ("settings", "", 3),
                    Cmd::About => ("info", "", 3),
                    Cmd::Shortcuts => ("info", "Ctrl+?", 3),
                    Cmd::SplitView => ("panel-left", "Ctrl+\\", 3),
                    Cmd::Go(p) if p == &self.home => ("house", "", 0),
                    Cmd::Go(p) if p == Path::new("/") => ("hard-drive", "", 0),
                    Cmd::Go(p) => (
                        self.places
                            .iter()
                            .find(|v| &v.path == p)
                            .map_or("folder", |v| v.icon),
                        "",
                        0,
                    ),
                    Cmd::Drive(id) => (
                        self.drives
                            .iter()
                            .find(|d| &d.id == id)
                            .map_or("hard-drive", |d| d.icon),
                        "",
                        0,
                    ),
                    Cmd::Eject(_) => ("eject", "", 2),
                    Cmd::ShowTrash => ("trash-2", "", 0),
                    _ => ("menu", "", 0),
                };
                let selected = match &cmd {
                    Cmd::Drive(id) => self
                        .drives
                        .iter()
                        .any(|d| &d.id == id && d.mount.as_ref() == Some(&self.here().path)),
                    Cmd::Go(p) => p == &self.here().path,
                    Cmd::ShowTrash => self.viewing_trash(),
                    _ => false,
                };
                // Toggles and exclusive choices are checked without the highlight,
                // which marks only where you are.
                let checked = match &cmd {
                    Cmd::Sort(sort) => self.here().sort == *sort,
                    Cmd::ReverseSort => self.here().reversed,
                    Cmd::SetDefaultSort(order) => self.preferences.default_order() == *order,
                    _ => false,
                };
                let separator = separators && last.is_some_and(|g| g != group);
                last = Some(group);
                (
                    ChoiceLabel {
                        name,
                        symbol,
                        shortcut,
                        separator,
                        selected,
                        checked,
                    },
                    cmd,
                )
            })
            .collect()
    }

    pub(crate) fn choices(&self) -> Vec<(String, Cmd)> {
        match self.surface {
            Some(Surface::Context(ref item, _, ref targets)) => {
                self.context_choices(item.as_ref(), targets)
            }
            Some(Surface::Sort) => [
                sorting::Sort::Name,
                sorting::Sort::Date,
                sorting::Sort::Size,
                sorting::Sort::Type,
            ]
            .into_iter()
            .chain(if self.viewing_trash() {
                Some(sorting::Sort::Deleted)
            } else if dirs::download_dir().as_ref() == Some(&self.here().path)
                || self.here().sort == sorting::Sort::Downloaded
            {
                Some(sorting::Sort::Downloaded)
            } else {
                None
            })
            .map(|sort| (sort.label().into(), Cmd::Sort(sort)))
            .chain(std::iter::once(("Reverse order".into(), Cmd::ReverseSort)))
            .collect(),
            _ if self.here().recent => {
                let mut a = Vec::new();
                // At phone width there's no split view to offer.
                if !self.phone {
                    a.push((
                        if self.pane.is_some() || self.is_pane() {
                            "Close split view"
                        } else {
                            "Split view"
                        },
                        Cmd::SplitView,
                    ));
                }
                a.extend([
                    ("Keyboard shortcuts", Cmd::Shortcuts),
                    ("About Aera", Cmd::About),
                    ("Settings", Cmd::Settings),
                ]);
                a.into_iter().map(|(n, c)| (n.into(), c)).collect()
            }
            _ => {
                let mut a = Vec::new();
                if !self.toolbar_shortcuts {
                    a.push(("Search this folder", Cmd::Search));
                }
                a.push((
                    if self.here().list {
                        "Grid view"
                    } else {
                        "List view"
                    },
                    Cmd::View,
                ));
                // At phone width there's no split view to offer.
                if !self.phone {
                    a.push((
                        if self.pane.is_some() || self.is_pane() {
                            "Close split view"
                        } else {
                            "Split view"
                        },
                        Cmd::SplitView,
                    ));
                }
                a.extend([
                    ("Keyboard shortcuts", Cmd::Shortcuts),
                    ("About Aera", Cmd::About),
                    ("Settings", Cmd::Settings),
                ]);
                a.into_iter().map(|(n, c)| (n.into(), c)).collect()
            }
        }
    }
}

/// A drive's or folder's menu row to hide it from Recent, or show it again.
pub(super) fn recent_choice(
    prefs: &crate::preferences::Preferences,
    path: &std::path::Path,
) -> (&'static str, Cmd) {
    if prefs.hidden_from_recent(path) {
        (
            "Show in Recent",
            Cmd::HideFromRecent(path.to_path_buf(), false),
        )
    } else {
        (
            "Hide from Recent",
            Cmd::HideFromRecent(path.to_path_buf(), true),
        )
    }
}

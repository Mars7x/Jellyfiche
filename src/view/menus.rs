//! Context menus, the header's two, and their rows, drawn in the window by
//! Skaera's `PopoverMenu`.
use super::*;
use crate::{MenuAt, MenuOf, OpenMenu};
use skaera::widgets::menu::Align;
use skaera::widgets::{ItemKind, Lift, Menu, MenuItem, PopoverMenu};

impl Browser {
    pub(super) fn context(
        &mut self,
        item: Option<Entry>,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.surface.is_some() {
            return;
        }
        self.pressed = None;
        if let Some(e) = &item {
            // In selection mode the picks stay, the menu this item's alone.
            if !self.select && !self.here().selected.contains(e.identity()) {
                self.here_mut().selected.clear();
            }
            self.here_mut().focus = Some(e.name.clone());
        }
        let targets: Vec<_> = match &item {
            Some(e) if self.here().selected.contains(e.identity()) => self
                .here()
                .selected
                .iter()
                .map(|(n, i)| (n.clone(), *i))
                .collect(),
            _ => item.iter().map(|e| (e.name.clone(), e.inode)).collect(),
        };
        self.open_menu(
            MenuOf::Context(item, targets.into()),
            Self::asked_at(point, cx),
            cx,
        );
    }

    /// A right-click menu for a search result. The search stays open under it.
    pub(crate) fn search_context(
        &mut self,
        pos: usize,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.search_hits.get(pos).cloned() else {
            return;
        };
        self.result_index = Some(pos);
        self.result_clicked = true;
        self.choice_menu(self.search_choices(&hit), point, cx);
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

    /// What the menu of one of several chosen results, or Recent items,
    /// offers: it acts on all of them.
    pub(crate) fn picked_choices(&self, path: &Path, inode: u64) -> Option<Vec<(String, Cmd)>> {
        let chosen = self.picked_paths();
        if chosen.len() < 2 || !chosen.iter().any(|(p, i)| p == path && *i == inode) {
            return None;
        }
        if self.viewing_trash() && !self.here().recent {
            return Some(Vec::new());
        }
        Some(vec![
            (format!("Copy {} items", chosen.len()), Cmd::Copy(None)),
            (format!("Cut {} items", chosen.len()), Cmd::Cut(None)),
            ("Move to Trash".into(), Cmd::TrashPaths(chosen.into())),
        ])
    }

    /// What a search result's menu offers. Its entry is named by its path
    /// relative to the searched folder, which every command here accepts.
    pub(crate) fn search_choices(&self, hit: &search::Hit) -> Vec<(String, Cmd)> {
        let path = self.here().path.join(&hit.path);
        if let Some(rows) = self.picked_choices(&path, hit.inode) {
            return rows;
        }
        let e = Entry {
            name: hit.path.clone().into_os_string(),
            inode: hit.inode,
            directory: hit.directory,
            link: hit.link,
            version: None,
        };
        let mut rows = vec![(
            "Open item location",
            Cmd::OpenLocation(path.clone(), hit.inode),
        )];
        if !hit.directory {
            rows.push(("Open with", Cmd::Launch(e.clone(), true)));
        }
        rows.push(("Properties", Cmd::Inspect(e.clone())));
        if hit.directory {
            if !self.phone {
                rows.push(("Open in new tab", Cmd::OpenTab(path.clone())));
            }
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

    /// Opens a menu; the search under it goes on.
    pub(crate) fn open_menu(&mut self, of: MenuOf, at: MenuAt, cx: &mut Context<Self>) {
        self.paste_available = cx
            .read_from_clipboard()
            .is_some_and(|v| file_clipboard::available(&v));
        self.band = None;
        let separators = matches!(of, MenuOf::Context(..));
        let rows = self.label_rows(self.choices(&of), separators);
        self.show_menu(of, at, rows, cx);
    }

    /// A menu of `choices` at `point`: a sidebar place's, a search result's
    /// or one of Recent's items'.
    pub(crate) fn choice_menu(
        &mut self,
        choices: Vec<(String, Cmd)>,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let rows = self.label_rows(choices, true);
        self.show_menu(MenuOf::Choices, Self::asked_at(point, cx), rows, cx);
    }

    /// Where the menu asked for at `point` opens from: by the item, if a
    /// finger is held on one.
    fn asked_at(point: Point<Pixels>, cx: &App) -> MenuAt {
        Lift::anchor(cx).map_or(MenuAt::Point(point), MenuAt::Item)
    }

    /// Every tab, listed under the button `id` that counts them.
    pub(super) fn tabs_menu(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let rows = self.label_rows(self.tab_choices(), false);
        self.show_menu(MenuOf::Choices, MenuAt::Button(id), rows, cx);
    }

    /// The quick view's: the file's own, and for a result the search's.
    pub(crate) fn quick_menu_of(
        &mut self,
        of: MenuOf,
        hit: Option<search::Hit>,
        cx: &mut Context<Self>,
    ) {
        let at = MenuAt::Button("quick-name");
        self.paste_available = false;
        let mut rows = match hit {
            Some(hit) => self.search_choices(&hit),
            None => self.choices(&of),
        };
        if let Some(crate::Surface::QuickLook(entry)) = &self.surface {
            let app = self.quick.as_ref();
            let app = app.and_then(|quick| quick.read(cx).app().map(str::to_owned));
            let name = app.map_or("Open".into(), |app| format!("Open in {app}"));
            rows.insert(0, (name, Cmd::QuickOpen(entry.clone())));
        }
        let rows = self.label_rows(rows, true);
        self.show_menu(of, at, rows, cx);
    }

    /// Under the quick view's Save button.
    pub(crate) fn quick_save_choices(&mut self, rows: Vec<(String, Cmd)>, cx: &mut Context<Self>) {
        let rows = self.label_rows(rows, true);
        self.show_menu(MenuOf::Choices, MenuAt::Button("quick-save"), rows, cx);
    }

    fn show_menu(
        &mut self,
        of: MenuOf,
        at: MenuAt,
        rows: Vec<(ChoiceLabel, Cmd)>,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some(OpenMenu {
            of,
            at,
            rows,
            open: true,
        });
        cx.notify();
    }

    /// Closes the menu; it fades out.
    pub(crate) fn close_menu(&mut self) {
        if let Some(menu) = &mut self.menu {
            menu.open = false;
        }
    }

    /// The menu open, if any.
    pub(crate) fn menu_shown(&self) -> Option<&OpenMenu> {
        self.menu.as_ref().filter(|menu| menu.open)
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
                Cmd::Go(_) | Cmd::Drive(_) | Cmd::ShowTrash | Cmd::ShowTab(_) => {
                    ItemKind::Radio(label.selected)
                }
                _ => ItemKind::Plain,
            };
            let default = matches!(
                cmd,
                Cmd::Activate(_) | Cmd::OpenMatch(_) | Cmd::QuickOpen(_)
            );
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

    /// The menu, open or fading out: below its button, or at the pointer.
    /// Escape, a press or the wheel outside it closes it.
    pub(super) fn menu_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let browser = cx.entity().downgrade();
        let popover = PopoverMenu::new("menu", self.menu_of(menu.rows.clone(), cx))
            .open(menu.open)
            .touch(self.touch)
            .min_width(252.)
            .keyboard(self.keyboard)
            .on_close(move |_, cx| {
                let _ = browser.update(cx, |s, cx| {
                    s.close_menu();
                    cx.notify();
                });
            });
        let popover = match menu.of {
            MenuOf::Sort => popover.label("Sort"),
            MenuOf::Main => popover.label("Main menu"),
            _ => popover,
        };
        let popover = match menu.at {
            MenuAt::Point(at) => popover.at(at),
            MenuAt::Item(bounds) => popover.anchor(bounds).align(Align::Start),
            MenuAt::Button(id) => match self.menu_buttons.borrow().get(id) {
                Some(bounds) => popover.anchor(*bounds),
                None => popover,
            },
        };
        Some(popover.into_any_element())
    }

    pub(crate) fn context_choices(
        &self,
        item: Option<&Entry>,
        targets: &Arc<[(OsString, u64)]>,
    ) -> Vec<(String, Cmd)> {
        let mut rows = Vec::new();
        if let Some(e) = item {
            if !e.directory && extract::supported(&e.name) && !self.viewing_trash() {
                rows.push((
                    "Extract here",
                    Cmd::Extract(self.here().path.join(&e.name), e.inode),
                ));
            }
            if !e.directory {
                rows.push(("Open with", Cmd::Launch(e.clone(), true)));
            }
            rows.push(("Properties", Cmd::Inspect(e.clone())));
            let path = self.here().path.join(&e.name);
            if e.directory && !self.viewing_trash() {
                if !self.phone {
                    rows.push(("Open in new tab", Cmd::OpenTab(path.clone())));
                }
                if self.is_pinned(&path) {
                    rows.push(("Unpin from sidebar", Cmd::Unpin(path.clone())));
                }
                rows.push(("Open terminal here", Cmd::OpenTerminal(path)));
            }
            if !self.select {
                rows.push(("Select", Cmd::Select(e.clone())));
            }
            if !self.viewing_trash() {
                // On one of several chosen, they're of them all.
                let one = (targets.len() < 2).then(|| e.clone());
                rows.push(("Copy", Cmd::Copy(one.clone())));
                rows.push(("Cut", Cmd::Cut(one)));
                rows.push((
                    if targets.len() > 1 {
                        "Rename items"
                    } else {
                        "Rename"
                    },
                    Cmd::Rename(e.clone()),
                ));
                rows.push(("Compress", Cmd::Compress(targets.clone())));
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
                rows.push(("New file", Cmd::NewFile));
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
            if !self.viewing_trash() {
                if self.is_pinned(&here) {
                    rows.push(("Unpin from sidebar", Cmd::Unpin(here.clone())));
                }
                rows.push(("Open terminal here", Cmd::OpenTerminal(here)));
            }
            if self.trash_view.as_ref() == Some(&self.here().path) {
                rows.push(("Empty Trash", Cmd::EmptyTrash));
            }
        }
        rows.into_iter()
            .map(|(name, cmd)| (name.into(), cmd))
            .collect()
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
                    Cmd::QuickOpen(_) => ("external-link", "Enter", 0),
                    Cmd::Launch(..) => ("list", "", 0),
                    Cmd::QuickLook(_) => ("eye", "Space", 0),
                    Cmd::OpenMatch(_) => ("arrow-right", "Enter", 0),
                    Cmd::OpenLocation(..) => ("folder", "", 0),
                    Cmd::TrashPaths(..) => ("trash-2", "", 2),
                    Cmd::Inspect(_) => ("info", "Alt+Enter", 0),
                    Cmd::Select(_) => ("circle-check", "", 1),
                    Cmd::QuickSave { copy: true } => ("copy", "", 0),
                    Cmd::QuickSave { copy: false } => ("swap", "", 1),
                    Cmd::Copy(_) | Cmd::CopyChosen => ("copy", "Ctrl+C", 1),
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
                    Cmd::Pin(_) | Cmd::Unpin(_) => ("bookmark", "", 3),
                    Cmd::OpenTerminal(_) => ("terminal", "", 3),
                    Cmd::View => (if self.here().list { "grid-2x2" } else { "list" }, "", 3),
                    Cmd::Search => ("search", "Ctrl+F", 3),
                    Cmd::Settings => ("settings", "Ctrl+,", 3),
                    Cmd::About => ("info", "", 3),
                    Cmd::Shortcuts => ("info", "Ctrl+?", 3),
                    Cmd::SplitView => ("panel-left", "Ctrl+\\", 3),
                    Cmd::NewTab => ("plus", "Ctrl+T", 3),
                    Cmd::OpenTab(_) => ("plus", "", 0),
                    Cmd::ShowTab(id) => (self.tab_icon(*id), "", 0),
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
                    Cmd::ShowTab(id) => *id == self.tabs.id(self.tabs.shown()),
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

    pub(crate) fn choices(&self, of: &MenuOf) -> Vec<(String, Cmd)> {
        match of {
            MenuOf::Context(item, targets) => self.context_choices(item.as_ref(), targets),
            MenuOf::Sort => [
                sorting::Sort::Name,
                sorting::Sort::Date,
                sorting::Sort::Size,
                sorting::Sort::Type,
            ]
            .into_iter()
            .chain(if self.viewing_trash() {
                Some(sorting::Sort::Deleted)
            } else if jellyfiche_core::dirs::download_dir().as_ref() == Some(&self.here().path)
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
                // At phone width there are no tabs or split view to offer.
                if !self.phone {
                    a.push(("New tab", Cmd::NewTab));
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
                    ("About Jellyfiche", Cmd::About),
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
                // At phone width there are no tabs or split view to offer.
                if !self.phone {
                    a.push(("New tab", Cmd::NewTab));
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
                    ("About Jellyfiche", Cmd::About),
                    ("Settings", Cmd::Settings),
                ]);
                a.into_iter().map(|(n, c)| (n.into(), c)).collect()
            }
        }
    }
}

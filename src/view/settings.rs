//! The Settings dialog: its pages (Display, Behavior, Sorting, Sidebar and
//! Privacy) listed down its side, the chosen one's rows beside them in
//! groups on cards (the shared `skaera::widgets::PreferencesDialog` and
//! `skaera::widgets::PreferencesGroup`), each row with a title, an optional
//! description and one control. The widgets bring the close button, the
//! head that moves the window, the focus ring and every key: Tab goes
//! round the pages and the page's controls, each answering Enter and Space
//! itself.
use super::*;
use crate::{places::STANDARD, preferences::SortOrder, sorting::Sort};
use skaera::widgets::motion::Phase;
use skaera::widgets::preferences::{GROUP_GAP, PageTab};
use skaera::widgets::{ButtonRow, ComboRow, PreferencesDialog, PreferencesGroup, SwitchRow};

/// Focus ids for the sidebar folder switches, by `places::STANDARD` index.
const PLACE_IDS: [&str; STANDARD.len()] = [
    "place-desktop",
    "place-documents",
    "place-downloads",
    "place-pictures",
    "place-music",
    "place-videos",
    "place-public",
    "place-templates",
    "place-projects",
];

/// The orders the default sort order menu offers, each with its direction.
const ORDERS: [(&str, Sort, bool); 8] = [
    ("Name, A to Z", Sort::Name, false),
    ("Name, Z to A", Sort::Name, true),
    ("Date modified, newest first", Sort::Date, false),
    ("Date modified, oldest first", Sort::Date, true),
    ("Size, largest first", Sort::Size, false),
    ("Size, smallest first", Sort::Size, true),
    ("Type, A to Z", Sort::Type, false),
    ("Type, Z to A", Sort::Type, true),
];

/// A page of Settings, as its side list offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    Display,
    Behavior,
    Sorting,
    Sidebar,
    Privacy,
}
impl SettingsPage {
    const ALL: [Self; 5] = [
        Self::Display,
        Self::Behavior,
        Self::Sorting,
        Self::Sidebar,
        Self::Privacy,
    ];
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Behavior => "Behaviour",
            Self::Sorting => "Sorting",
            Self::Sidebar => "Sidebar",
            Self::Privacy => "Privacy",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::Display => "eye",
            Self::Behavior => "sliders",
            Self::Sorting => "arrow-down-up",
            Self::Sidebar => "panel-left",
            Self::Privacy => "lock",
        }
    }
    /// Its entry's focus id in the side list.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Display => "settings-page-display",
            Self::Behavior => "settings-page-behavior",
            Self::Sorting => "settings-page-sorting",
            Self::Sidebar => "settings-page-sidebar",
            Self::Privacy => "settings-page-privacy",
        }
    }
}

impl Browser {
    /// The pages Settings has: Sidebar once there are standard folders to
    /// show or hide, Privacy once there is file history or a hidden place.
    pub(crate) fn settings_pages(&self) -> Vec<SettingsPage> {
        SettingsPage::ALL
            .into_iter()
            .filter(|page| match page {
                SettingsPage::Sidebar => self.found_places.iter().any(|p| p.standard.is_some()),
                SettingsPage::Privacy => {
                    self.file_history.is_some() || self.preferences.recent_hidden().next().is_some()
                }
                _ => true,
            })
            .collect()
    }

    /// The page shown: the one chosen, or Display once it has gone.
    pub(crate) fn settings_page(&self) -> SettingsPage {
        if self.settings_pages().contains(&self.settings_page) {
            self.settings_page
        } else {
            SettingsPage::Display
        }
    }

    /// Settings' Privacy groups: the file history switch, where GNOME has
    /// one, then each place hidden from Recent, with a way to show it again.
    fn privacy_groups(&self, cx: &mut Context<Self>) -> Vec<PreferencesGroup> {
        let hidden: Vec<PathBuf> = self.preferences.recent_hidden().cloned().collect();
        let mut groups = Vec::new();
        if let Some(on) = self.file_history {
            groups.push(
                PreferencesGroup::new()
                    .heading("History")
                    .row(self.switch_row(
                        "file-history",
                        "File history",
                        Some("Remember the files you open, for Recent and other apps"),
                        on,
                        Cmd::FileHistory(!on),
                        cx,
                    )),
            );
        }
        if !hidden.is_empty() {
            let rows = hidden.into_iter().enumerate().map(|(i, path)| {
                let name = path
                    .file_name()
                    .map_or_else(|| label(path.as_os_str()), label);
                self.row_button(
                    recent_hidden_id(i),
                    &name,
                    Some(path.display().to_string()),
                    "Show",
                    Cmd::HideFromRecent(path, false),
                    cx,
                )
            });
            groups.push(
                PreferencesGroup::new()
                    .heading("Hidden from Recent")
                    .rows(rows.collect::<Vec<_>>()),
            );
        }
        groups
    }

    /// The default sort order menu: Automatic, then each order both ways.
    pub(crate) fn default_sort_choices(&self) -> Vec<(String, Cmd)> {
        std::iter::once(("Automatic".to_string(), Cmd::SetDefaultSort(None)))
            .chain(ORDERS.iter().map(|&(name, key, reversed)| {
                (
                    name.to_string(),
                    Cmd::SetDefaultSort(Some(SortOrder { key, reversed })),
                )
            }))
            .collect()
    }

    /// What the default sort order button says.
    pub(crate) fn default_sort_label(&self) -> &'static str {
        match self.preferences.default_order() {
            None => "Automatic",
            Some(order) => ORDERS
                .iter()
                .find(|(_, key, reversed)| *key == order.key && *reversed == order.reversed)
                .map_or("Automatic", |(name, ..)| name),
        }
    }

    /// Opens or closes the default sort order menu, which drops from its
    /// button inside the dialog: a native popup where one can open, the
    /// in-window menu otherwise ([`Browser::sort_popover`]).
    pub(crate) fn toggle_sort_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A press on the button while its popup is open closes it: Aera's
        // own window still takes presses during the popup's grab.
        if self.dismiss_popup(cx) {
            cx.notify();
            return;
        }
        if self.sort_menu {
            self.close_sort_menu();
        } else {
            // A native popup, free to open past the window's edge and
            // flipped above only when the screen has no room below.
            #[cfg(not(feature = "ui-tests"))]
            if let Some(anchor) = self.sort_menu_anchor.get() {
                let rows = self.label_rows(self.default_sort_choices(), true);
                if self
                    .open_popup(anchor.origin, Some(anchor), rows, w, cx)
                    .is_ok()
                {
                    cx.notify();
                    return;
                }
            }
            let _ = w;
            self.sort_menu = true;
        }
        cx.notify();
    }
    /// Closes the in-window menu; it fades out.
    pub(crate) fn close_sort_menu(&mut self) {
        self.sort_menu = false;
    }

    /// Settings: Skaera's `PreferencesDialog`, its pages down its side and
    /// the one shown beside them, with the default sort order's menu where
    /// no native popup stands in for it.
    pub(super) fn settings_dialog(
        &self,
        phase: Phase,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let prefs = &self.preferences;
        let display = [
            (
                "show-thumbnails",
                "Thumbnails",
                "Previews for images, videos, album art and applications",
                !prefs.hide_thumbnails,
                Cmd::ToggleThumbnails,
            ),
            (
                "show-extensions",
                "File extensions",
                "Show extensions such as .pdf in file names",
                self.show_extensions,
                Cmd::ToggleExtensions,
            ),
            (
                "show-hidden",
                "Hidden files",
                "Show items whose names begin with a dot",
                prefs.show_hidden,
                Cmd::Hidden,
            ),
        ];
        let display = PreferencesGroup::new().rows(
            display
                .into_iter()
                .map(|(id, title, description, on, cmd)| {
                    self.switch_row(id, title, Some(description), on, cmd, cx)
                })
                .collect::<Vec<_>>(),
        );
        let behavior = PreferencesGroup::new().row(
            skaera::widgets::ActionRow::new("Open items with")
                .id("open-items-row")
                // No room for the choice beside its title there.
                .stacked(self.phone)
                .suffix(self.click_choice(w, cx))
                .build(&dialog_style()),
        );
        let custom = prefs.folder_orders();
        let mut sorting = PreferencesGroup::new().row(self.menu_row(cx));
        if custom > 0 {
            let folders = if custom == 1 {
                "folder uses"
            } else {
                "folders use"
            };
            sorting = sorting.row(self.row_button(
                "reset-folder-orders",
                "Custom folder orders",
                Some(format!("{custom} {folders} their own sort order")),
                "Reset",
                Cmd::ClearFolderOrders,
                cx,
            ));
        }
        // The standard folders, by name: the sidebar's own icons stay in
        // the sidebar.
        let sidebar = PreferencesGroup::new().rows(
            self.found_places
                .iter()
                .filter_map(|p| p.standard.map(|i| (i, p)))
                .map(|(i, p)| {
                    self.switch_row(
                        PLACE_IDS[i],
                        &p.name,
                        None,
                        !prefs.place_hidden(i),
                        Cmd::TogglePlace(i),
                        cx,
                    )
                })
                .collect::<Vec<_>>(),
        );
        let sheet = self.phone;
        let page = self.settings_page();
        let groups = match page {
            SettingsPage::Display => vec![display],
            SettingsPage::Behavior => vec![behavior],
            SettingsPage::Sorting => vec![sorting],
            SettingsPage::Sidebar => vec![sidebar],
            SettingsPage::Privacy => self.privacy_groups(cx),
        };
        let style = dialog_style();
        let scroll = self
            .dialog_scroll
            .attach(div().id("settings-content"))
            .debug_selector(|| "settings-content".into())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .px(px(SPACE_XL))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(GROUP_GAP))
                    .children(groups.into_iter().map(|group| group.build(&style))),
            )
            // The page's bottom spacing, inside the scroll.
            .child(
                div()
                    .flex_none()
                    .h(px(SPACE_XL))
                    .debug_selector(|| "settings-end".into()),
            );
        let content = self.dialog_page(scroll);
        let pages = self.settings_pages();
        let shown = pages.iter().position(|p| *p == page).unwrap_or(0);
        let exiting = self.closing.is_some() && self.surface_motion.is_none();
        let tabs = pages.clone();
        let browser = cx.entity().downgrade();
        let dialog = PreferencesDialog::new("settings", "Settings")
            .sheet(sheet)
            .touch(self.touch)
            .phase(phase)
            .focus_ring(&self.ring)
            .pages(
                pages
                    .iter()
                    .map(|page| PageTab::new(page.id(), page.title(), page.icon())),
            )
            .shown(shown)
            .content(content)
            // Scrolled, the content passes under the title, and at phone
            // width runs on over the tabs, with the shadows every page's
            // header and tab bar cast (Skaera's `ToolbarView`).
            .scroll(&self.dialog_scroll.handle)
            .on_page(move |index: &usize, w, cx| {
                if !exiting && let Some(page) = tabs.get(*index) {
                    let page = Cmd::SettingsPage(*page);
                    let _ = browser.update(cx, |s, cx| s.dispatch(page, w, cx));
                }
            })
            .on_close(self.act(Cmd::Close, cx));
        // The wheel anywhere over it, margins and titles included, scrolls
        // its page.
        let scroll = self.dialog_scroll.clone();
        div()
            .size_full()
            .on_scroll_wheel(move |e, w, cx| scroll.wheel(e, w, cx))
            .child(dialog)
            .children(self.sort_popover(cx))
            .into_any_element()
    }

    /// A dialog page's scrolling content with its scrollbar beside it.
    pub(super) fn dialog_page(&self, scroll: impl IntoElement) -> Div {
        div()
            .relative()
            .size_full()
            .min_h_0()
            .child(scroll)
            // Inside the dialog's edge as the file view's sits in the
            // window's: the shared placement.
            .children(self.dialog_scroll.scrollbar(0., "overlay-scrollbar"))
    }

    /// The default sort order menu in the window, where no native popup
    /// stands in for it: Skaera's `PopoverMenu`, under its button above the
    /// rest of the dialog. Drawn while closed too, so it fades out.
    fn sort_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let anchor = self.sort_menu_anchor.get()?;
        let rows = self.label_rows(self.default_sort_choices(), true);
        let browser = cx.entity().downgrade();
        Some(
            skaera::widgets::PopoverMenu::new("sort-menu", self.menu_of(rows, cx))
                .label("Default sort order")
                .anchor(anchor)
                .open(self.sort_menu)
                .keyboard(self.keyboard)
                .touch(self.touch)
                .min_width(252.)
                .on_close(move |_, cx| {
                    let _ = browser.update(cx, |s, cx| {
                        s.close_sort_menu();
                        cx.notify();
                    });
                })
                .into_any_element(),
        )
    }

    /// A row that is itself the control: clicking anywhere on it, or Enter
    /// or Space with it focused, toggles its switch.
    fn switch_row(
        &self,
        id: &'static str,
        title: &str,
        description: Option<&str>,
        on: bool,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let exiting = self.closing.is_some() && self.surface_motion.is_none();
        let mut row = SwitchRow::new(id, title.to_string(), on);
        if let Some(description) = description {
            row = row.subtitle(description.to_string());
        }
        let row = row
            .on_toggle(cx.listener(move |s, _: &bool, w, cx| {
                cx.stop_propagation();
                if !exiting {
                    s.dispatch(cmd.clone(), w, cx)
                }
            }))
            .build(&dialog_style());
        self.ring
            .control(row, id.into(), RADIUS_CONTROL, cx)
            .into_any_element()
    }

    /// The default sort order row: the whole row opens the menu, which
    /// drops from the chooser showing the current order.
    fn menu_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = "default-order";
        let exiting = self.closing.is_some() && self.surface_motion.is_none();
        let row = ComboRow::new(id, "Default sort order", self.default_sort_label())
            .subtitle("Automatic sorts Downloads by date and other folders by name")
            .open(self.sort_menu)
            .touch(self.touch)
            .anchor(self.sort_menu_anchor.clone())
            .on_open(cx.listener(move |s, _: &Bounds<Pixels>, w, cx| {
                if !exiting {
                    s.dispatch(Cmd::DefaultSortMenu, w, cx)
                }
            }))
            .build(&dialog_style());
        self.ring
            .control(row, id.into(), RADIUS_CONTROL, cx)
            .into_any_element()
    }

    /// Single click or Double click: two equal segments with a pill that
    /// slides to the chosen one and settles with a small bounce.
    fn click_choice(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let double = self.preferences.double_click;
        self.two_way(
            "open-items-with",
            double,
            [
                ("open-single", "Single click", Cmd::SetDoubleClick(false)),
                ("open-double", "Double click", Cmd::SetDoubleClick(true)),
            ],
            w,
            cx,
        )
    }

    /// Two choices side by side, the chosen one (`second`) filled where it
    /// is; `id` names the pair.
    fn two_way(
        &self,
        id: &'static str,
        second: bool,
        choices: [(&'static str, &'static str, Cmd); 2],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.segmented(id, usize::from(second), choices, self.phone, w, cx)
    }
    /// A row of `N` choices called `id`, the chosen one filled where it is
    /// (the shared `skaera::widgets::ToggleGroup`), sharing the page's
    /// width where they `fill` it.
    pub(super) fn segmented<const N: usize>(
        &self,
        id: &'static str,
        chosen: usize,
        choices: [(&'static str, &'static str, Cmd); N],
        fill: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Three short choices share a narrower width, so the row fits a
        // small window. The track's gap and padding are the widgets'.
        const GAP: f32 = 2.;
        const PAD: f32 = 3.;
        // Narrower still where the row hasn't room for them, as at phone
        // width: the choices share what there is.
        let room = self.settings_row_width(w);
        let fit = ((room - (N - 1) as f32 * GAP - 2. * PAD) / N as f32).floor();
        let segment = (if N > 2 { 84f32 } else { 104. }).min(fit).max(48.);
        let exiting = self.closing.is_some() && self.surface_motion.is_none();
        let style = dialog_style();
        let control = choices
            .iter()
            .fold(
                skaera::widgets::ToggleGroup::new(id),
                |group, (id, label, _)| group.toggle(skaera::widgets::Toggle::new(*id, *label)),
            )
            .active(chosen);
        let ring = self.ring.clone();
        let commands: Vec<Cmd> = choices.iter().map(|(_, _, cmd)| cmd.clone()).collect();
        let browser = cx.entity().downgrade();
        control
            .on_activate(move |index: &usize, w, cx| {
                cx.stop_propagation();
                if !exiting && let Some(cmd) = commands.get(*index).cloned() {
                    let _ = browser.update(cx, |s, cx| s.dispatch(cmd, w, cx));
                }
            })
            .build_with(&style, |i, el| {
                let id = choices[i].0;
                let el = el.debug_selector(move || id.into()).map(|el| match fill {
                    true => el.flex_1().min_w_0(),
                    false => el.flex_none().w(px(segment)),
                });
                // Concentric with the toggle group's track, inside its 3
                // points.
                ring.control(el, id.into(), RADIUS_BUTTON - 3., cx)
            })
            .map(|group| {
                if fill {
                    group.w_full()
                } else {
                    group.flex_none()
                }
            })
            .into_any_element()
    }
    /// How wide a row's control may be: the page's width inside its margins.
    fn settings_row_width(&self, w: &Window) -> f32 {
        let inset = w.client_inset().map(f32::from).unwrap_or(0.);
        let width = f32::from(w.viewport_size().width) - 2. * inset;
        let page = if self.phone {
            width
        } else {
            let dialog = (width - 24.).min(SETTINGS_WIDTH);
            dialog - if dialog < 560. { 56. } else { SIDEBAR_W }
        };
        page - 2. * SPACE_XL - 2. * SPACE_XS
    }
    /// A row titled `title` with a small button called `id` at its end.
    fn row_button(
        &self,
        id: impl Into<SharedString>,
        title: &str,
        description: Option<String>,
        label: &'static str,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id: SharedString = id.into();
        let exiting = self.closing.is_some() && self.surface_motion.is_none();
        let mut row = ButtonRow::new(id.clone(), title.to_string(), label).touch(self.touch);
        if let Some(description) = description {
            row = row.subtitle(description);
        }
        let ring = self.ring.clone();
        row.on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
            cx.stop_propagation();
            if !exiting {
                s.dispatch(cmd.clone(), w, cx)
            }
        }))
        .build_with(&dialog_style(), |button| {
            ring.control(button, id.into(), RADIUS_BUTTON, cx)
        })
        .into_any_element()
    }
}

/// The id of the `i`th place hidden from Recent's Show button.
fn recent_hidden_id(i: usize) -> SharedString {
    format!("recent-hidden-{i}").into()
}

/// Ids for the default sort order menu's rows.
/// How wide Settings is, where the window has room.
pub(crate) const SETTINGS_WIDTH: f32 = skaera::widgets::preferences::dialog::WIDTH;

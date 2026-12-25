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
use skaera::widgets::motion::{MOVE, Phase, Track, ease_in_out};
use skaera::widgets::preferences::{GROUP_GAP, PageTab};
use skaera::widgets::{
    ActionRow, Button, ButtonRow, ButtonSize, ComboRow, Footnote, PreferencesDialog,
    PreferencesGroup, SwitchRow,
};
use std::collections::BTreeSet;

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
    /// The pages Settings has.
    pub(crate) fn settings_pages(&self) -> Vec<SettingsPage> {
        SettingsPage::ALL.to_vec()
    }

    /// The page shown: the one chosen last.
    pub(crate) fn settings_page(&self) -> SettingsPage {
        self.settings_page
    }

    /// Settings' Privacy groups: the file history switch, where GNOME has
    /// one, then the folders kept out of Recent, each with a button to let
    /// it back in, and a row to add another.
    fn privacy_groups(&self, w: &Window, cx: &mut Context<Self>) -> Vec<Div> {
        let style = dialog_style();
        let history = self.file_history.map(|on| {
            PreferencesGroup::new()
                .heading("History")
                .row(self.switch_row(
                    "file-history",
                    "File history",
                    Some("Remember the files you open, for Recent and other apps"),
                    on,
                    Cmd::FileHistory(!on),
                    cx,
                ))
                .build(&style)
        });
        let kept_out = self.folder_group(FolderKind::KeptOut, w, cx);
        history.into_iter().chain([kept_out]).collect()
    }

    /// The Sidebar page: the standard folders, by name, and those pinned.
    fn sidebar_groups(&self, w: &Window, cx: &mut Context<Self>) -> Vec<Div> {
        // The sidebar's own icons stay in the sidebar.
        let standard: Vec<_> = self
            .found_places
            .iter()
            .filter_map(|p| p.standard.map(|i| (i, p)))
            .map(|(i, p)| {
                self.switch_row(
                    PLACE_IDS[i],
                    &p.name,
                    None,
                    !self.preferences.place_hidden(i),
                    Cmd::TogglePlace(i),
                    cx,
                )
            })
            .collect();
        let standard = (!standard.is_empty()).then(|| {
            PreferencesGroup::new()
                .heading("Standard folders")
                .rows(standard)
                .build(&dialog_style())
        });
        let pinned = self.folder_group(FolderKind::Pinned, w, cx);
        standard.into_iter().chain([pinned]).collect()
    }

    /// The folders in the list `kind` now.
    fn folders_listed(&self, kind: FolderKind) -> BTreeSet<PathBuf> {
        match kind {
            FolderKind::KeptOut => self.preferences.recent_hidden().cloned().collect(),
            FolderKind::Pinned => self
                .found_places
                .iter()
                .filter(|p| p.bookmark)
                .map(|p| p.path.clone())
                .collect(),
        }
    }

    /// A list of folders with a button that adds one, and one on each that
    /// takes it off; they come and go smoothly.
    fn folder_group(&self, kind: FolderKind, w: &Window, cx: &mut Context<Self>) -> Div {
        let style = dialog_style();
        let now = self.folders_listed(kind);
        let mut list = self.folder_list.borrow_mut();
        // One list's page is shown at a time: another's starts afresh.
        let list = match &mut *list {
            Some((of, list)) if *of == kind => list,
            list => &mut list.insert((kind, FolderList::new(&now))).1,
        };
        if list.follow(&now, self.animations) {
            skaera::widgets::motion::next_frame(w);
        }
        let empty = list.empty.clone();
        let rows = list.rows.clone();
        // The note there's nothing here goes as the first folder comes.
        let mut parts = Vec::new();
        if empty.shown() > 0. {
            parts.push(empty.draw(self.no_folders(kind, cx)));
        }
        // How many are here to stay, and how much shows above the next row:
        // the line between them comes and goes with it.
        let (mut i, mut above) = (0, 0f32);
        for (path, folding) in rows {
            let staying = (!folding.track.leaving()).then_some(i);
            i += usize::from(staying.is_some());
            let row = div()
                .w_full()
                .border_t_1()
                .border_color(style.rule.opacity(above))
                .child(self.folder_row(kind, staying, path, cx));
            above = above.max(folding.shown());
            parts.push(folding.draw(row));
        }
        let plus = if i > 0 {
            self.add_folder(kind, true, cx)
                .opacity(1. - empty.shown())
                .into_any_element()
        } else {
            // Its room, so the card stays where it is.
            div()
                .h(px(ButtonSize::Icon.metrics(self.touch).0))
                .into_any_element()
        };
        PreferencesGroup::new()
            .heading(kind.heading())
            .header_suffix(plus)
            .parted(parts)
            .build(&style)
    }

    /// What the list says with no folders in it.
    fn no_folders(&self, kind: FolderKind, cx: &mut Context<Self>) -> Div {
        div()
            .debug_selector(move || format!("{}-empty", kind.id()))
            .w_full()
            .py(px(SPACE_L))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .text_size(skaera::widgets::text::BODY.px())
                    .child("No folders"),
            )
            .child(
                Footnote::new(kind.note())
                    .build(&dialog_style())
                    .text_center(),
            )
            .child(div().h(px(SPACE_M)))
            .child(self.add_folder(kind, false, cx))
    }

    /// The button that adds a folder to the list: a plus
    /// beside their heading, or named, where there are none.
    fn add_folder(&self, kind: FolderKind, small: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = if small { "add" } else { "add-first" };
        let id = SharedString::from(format!("{}-{id}", kind.id()));
        let selector = id.clone();
        let button = Button::new(id.clone())
            .icon("plus")
            .label("Add folder")
            .touch(self.touch)
            .when(small, |button| button.flat().size(ButtonSize::Icon))
            .on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.dispatch(Cmd::AddFolders(kind), w, cx)
            }))
            .build(&dialog_style())
            .debug_selector(move || selector.to_string());
        self.ring.control(button, id.into(), RADIUS_BUTTON, cx)
    }

    /// The list's `i`th folder: its name, where it is, and a
    /// button that takes it off the list. One on its way off has no number,
    /// and its button does nothing.
    fn folder_row(
        &self,
        kind: FolderKind,
        i: Option<usize>,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = dialog_style();
        let name = path
            .file_name()
            .map_or_else(|| label(path.as_os_str()), label);
        // The folder it's in, from the home folder as the location bar has it.
        let home = jellyfiche_core::dirs::home_dir();
        let at = path.parent().map(|at| {
            match home.as_deref().and_then(|home| at.strip_prefix(home).ok()) {
                Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
                Some(rest) => format!("~/{}", rest.display()),
                None => at.display().to_string(),
            }
        });
        let id = SharedString::from(match i {
            Some(i) => format!("{}-{i}", kind.id()),
            None => format!("{}-leaving-{}", kind.id(), path.display()),
        });
        let selector = id.clone();
        let remove = Button::new(id.clone())
            .flat()
            .size(ButtonSize::Icon)
            .icon("x")
            .label(format!("Remove {name}"))
            .touch(self.touch)
            .on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.dispatch(kind.remove(path.clone()), w, cx)
            }))
            .build(&style)
            .debug_selector(move || selector.to_string());
        let row = SharedString::from(format!("{id}-row"));
        let remove = if i.is_some() {
            self.ring.control(remove, id.into(), RADIUS_BUTTON, cx)
        } else {
            remove
        };
        ActionRow::new(name)
            .id(row)
            .prefix(
                div()
                    .relative()
                    .w(px(32.))
                    .h(px(26.))
                    .child(folder_art(accent_palette())),
            )
            // A long way down, where it is gives way to its name.
            .suffixes(at.clone().map(|at| {
                skaera::widgets::preferences::row_value(at, &style).max_w(px(if self.phone {
                    110.
                } else {
                    200.
                }))
            }))
            .suffix(remove)
            .build(&style)
            .when_some(at, |row, at| row.aria_value(at))
            .into_any_element()
    }

    /// Asks the desktop for folders to add to the list.
    pub(crate) fn choose_folders(
        &mut self,
        kind: FolderKind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = cx.prompt_for_paths(skaera::PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(w, async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(e)) => {
                    let _ = this.update_in(cx, |s, w, cx| {
                        s.open(Surface::Notice(e.to_string()), w, cx);
                    });
                    return;
                }
                // Closed with nothing chosen.
                _ => return,
            };
            let _ = this.update_in(cx, |s, w, cx| {
                for cmd in kind.add(paths) {
                    s.dispatch(cmd, w, cx);
                }
            });
        })
        .detach();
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
    /// button ([`Browser::sort_popover`]).
    pub(crate) fn toggle_sort_menu(&mut self) {
        self.sort_menu = !self.sort_menu;
    }
    /// Closes it; it fades out.
    pub(crate) fn close_sort_menu(&mut self) {
        self.sort_menu = false;
    }

    /// Settings: Skaera's `PreferencesDialog`, its pages down its side and
    /// the one shown beside them, with the default sort order's menu.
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
            ActionRow::new("Open items with")
                .id("open-items-row")
                // No room for the choice beside its title there.
                .stacked(self.phone)
                .suffix(self.click_choice(w, cx))
                .build(&dialog_style()),
        );
        let previews = [
            (
                "preview-on-tap",
                "Tap",
                !prefs.taps_open,
                Cmd::ToggleTapPreview,
            ),
            (
                "preview-on-click",
                "Click",
                prefs.clicks_preview,
                Cmd::ToggleClickPreview,
            ),
        ];
        let previews = PreferencesGroup::new()
            .heading("Show files in Quick look")
            .rows(
                previews
                    .into_iter()
                    .map(|(id, title, on, cmd)| self.switch_row(id, title, None, on, cmd, cx))
                    .collect::<Vec<_>>(),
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
        let sheet = self.phone;
        let page = self.settings_page();
        let groups = match page {
            SettingsPage::Display => vec![display],
            SettingsPage::Behavior => vec![behavior, previews],
            SettingsPage::Sorting => vec![sorting],
            SettingsPage::Sidebar | SettingsPage::Privacy => Vec::new(),
        };
        let style = dialog_style();
        let mut groups: Vec<Div> = groups
            .into_iter()
            .map(|group| group.build(&style))
            .collect();
        match page {
            SettingsPage::Sidebar => groups = self.sidebar_groups(w, cx),
            SettingsPage::Privacy => groups = self.privacy_groups(w, cx),
            _ => drop(self.folder_list.take()),
        }
        let scroll = self
            .dialog_scroll
            .attach(div().id("settings-content"))
            .debug_selector(|| "settings-content".into())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .px(px(SPACE_XL))
            .child(div().flex().flex_col().gap(px(GROUP_GAP)).children(groups))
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
                if let Some(page) = tabs.get(*index) {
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

    /// The default sort order menu: Skaera's `PopoverMenu`, under its button
    /// above the rest of the dialog. Drawn while closed too, so it fades out.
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
        let mut row = SwitchRow::new(id, title.to_string(), on);
        if let Some(description) = description {
            row = row.subtitle(description.to_string());
        }
        let row = row
            .on_toggle(cx.listener(move |s, _: &bool, w, cx| {
                cx.stop_propagation();
                s.dispatch(cmd.clone(), w, cx)
            }))
            .build(&dialog_style());
        self.ring.card_row(row, id.into(), cx).into_any_element()
    }

    /// The default sort order row: the whole row opens the menu, which
    /// drops from the chooser showing the current order.
    fn menu_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let id = "default-order";
        let row = ComboRow::new(id, "Default sort order", self.default_sort_label())
            .subtitle("Automatic sorts Downloads by date and other folders by name")
            .open(self.sort_menu)
            .touch(self.touch)
            .anchor(self.sort_menu_anchor.clone())
            .on_open(cx.listener(move |s, _: &Bounds<Pixels>, w, cx| {
                s.dispatch(Cmd::DefaultSortMenu, w, cx)
            }))
            .build(&dialog_style());
        self.ring.card_row(row, id.into(), cx).into_any_element()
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
                if let Some(cmd) = commands.get(*index).cloned() {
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
        let mut row = ButtonRow::new(id.clone(), title.to_string(), label).touch(self.touch);
        if let Some(description) = description {
            row = row.subtitle(description);
        }
        let ring = self.ring.clone();
        row.on_click(cx.listener(move |s, _: &ClickEvent, w, cx| {
            cx.stop_propagation();
            s.dispatch(cmd.clone(), w, cx)
        }))
        .build_with(&dialog_style(), |button| {
            ring.control(button, id.into(), RADIUS_BUTTON, cx)
        })
        .into_any_element()
    }
}

/// A row of a list on its way in or out: it grows or shrinks as it fades,
/// and what's below moves with it.
#[derive(Clone)]
struct Folding {
    track: Track,
    /// Its whole height, once drawn.
    height: std::rc::Rc<std::cell::Cell<f32>>,
}

impl Folding {
    fn new(here: bool) -> Self {
        Self {
            track: Track::new(MOVE, MOVE, f32::from(u8::from(here))),
            height: Default::default(),
        }
    }

    /// How much of it shows, eased: 0 gone, 1 all of it.
    fn shown(&self) -> f32 {
        ease_in_out(self.track.sample().0)
    }

    fn draw(&self, row: impl IntoElement) -> AnyElement {
        let shown = self.shown();
        let height = self.height.clone();
        let full = height.get();
        div()
            .w_full()
            .flex()
            .flex_col()
            .when(shown < 1., |fold| {
                fold.h(px(full * shown)).overflow_hidden().opacity(shown)
            })
            .child(
                div().relative().w_full().flex_none().child(row).child(
                    canvas(
                        move |bounds, _, _| height.set(f32::from(bounds.size.height)),
                        |_, _, _, _| (),
                    )
                    .absolute()
                    .inset_0(),
                ),
            )
            .into_any_element()
    }
}

/// A list of folders in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FolderKind {
    /// Those whose files Recent leaves out.
    KeptOut,
    /// Those pinned to the sidebar.
    Pinned,
}

impl FolderKind {
    /// What its controls' ids start with.
    fn id(self) -> &'static str {
        match self {
            Self::KeptOut => "recent-hidden",
            Self::Pinned => "pinned",
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::KeptOut => "Kept out of Recent",
            Self::Pinned => "Pinned folders",
        }
    }

    /// What it says with no folders, under that.
    fn note(self) -> &'static str {
        match self {
            Self::KeptOut => "Add one to keep its files out of Recent",
            Self::Pinned => "Add one here, or drag it to the sidebar",
        }
    }

    fn add(self, paths: Vec<PathBuf>) -> Vec<Cmd> {
        match self {
            Self::KeptOut => paths
                .into_iter()
                .map(|path| Cmd::HideFromRecent(path, true))
                .collect(),
            Self::Pinned => vec![Cmd::Pin(paths)],
        }
    }

    fn remove(self, path: PathBuf) -> Cmd {
        match self {
            Self::KeptOut => Cmd::HideFromRecent(path, false),
            Self::Pinned => Cmd::Unpin(path),
        }
    }
}

/// A list's folders as Settings shows them, in order, with those just taken
/// off still on their way out; and the note for none.
pub(crate) struct FolderList {
    rows: Vec<(PathBuf, Folding)>,
    empty: Folding,
}

impl FolderList {
    /// As the page opens: everything in place.
    fn new(now: &BTreeSet<PathBuf>) -> Self {
        Self {
            rows: now
                .iter()
                .map(|path| (path.clone(), Folding::new(true)))
                .collect(),
            empty: Folding::new(now.is_empty()),
        }
    }

    /// Catches up with the folders there are now, and says whether anything
    /// is still moving.
    fn follow(&mut self, now: &BTreeSet<PathBuf>, animate: bool) -> bool {
        for path in now {
            if let Err(at) = self.rows.binary_search_by(|(row, _)| row.cmp(path)) {
                self.rows.insert(at, (path.clone(), Folding::new(false)));
            }
        }
        for (path, folding) in &mut self.rows {
            folding.track.set(now.contains(path), animate);
        }
        self.empty.track.set(now.is_empty(), animate);
        self.rows
            .retain(|(_, folding)| !folding.track.leaving() || folding.track.sample().1);
        self.empty.track.sample().1 || self.rows.iter().any(|(_, row)| row.track.sample().1)
    }
}

/// Ids for the default sort order menu's rows.
/// How wide Settings is, where the window has room.
pub(crate) const SETTINGS_WIDTH: f32 = skaera::widgets::preferences::dialog::WIDTH;

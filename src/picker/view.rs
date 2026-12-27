//! The browsing window: the places, the header with the path, the grid, and
//! the card at the foot.
use super::{Drives, Notice, Picker, Place};
use crate::{Browser, Preview, catalog::Entry, design, sorting::Sort};
use skaera::widgets::{
    ActionBar, AlertDialog, Button, ButtonSize, CheckButton, Fitting, GridLayout, GridView,
    HeaderBar, Item, Menu, MenuButton, MenuItem, NavigationPage, NavigationSplitView,
    NavigationView, PathBar, PathSegment, ScrolledWindow, SearchBar, SearchEntry, SelectionChange,
    SelectionMode, Sidebar, SidebarItem, SidebarSection, StatusPage, Style, ToolbarView, Windowing,
    collections::{REVEAL_ROOM, reveal_offset},
    dialog::ResponseAppearance,
    header_bar,
    motion::{self, Glide, Phase},
    navigation::{
        breakpoints::{Layout, available_width},
        page_title,
    },
    style::{size, text},
    window::{self, ButtonLayout, WindowButton},
};
use skaera::{prelude::*, *};
use std::path::{Path, PathBuf};

/// The least the path is given before a button beside it goes.
const PATH_LEAST: f32 = 120.;
/// How large the pictures are drawn: as the file view draws them, four
/// across the window as it opens. On a phone they shrink a little, so two
/// always fit.
const ZOOM: f32 = 1.;
fn zoom(room: f32) -> f32 {
    let lane = (room - 2. * SIDES) / 2. - 2. * PLATE;
    (lane / design::frame_size(false, 1.).0).min(ZOOM)
}
/// The room round an item, which its grey fill takes when it's chosen.
const PLATE: f32 = 8.;
/// Between the picture and the name, and the name's line.
const NAME_GAP: f32 = 8.;
const NAME_LINE: f32 = 20.;
/// The page's room at its sides, and under its last row, clear of the card.
const SIDES: f32 = 14.;
const FOOT_ROOM: f32 = 96.;
/// The card's gap over the window's edge.
const FOOT_GAP: f32 = 18.;
/// What the card has beside its words: the pictures, the button and the gaps.
const WORDS_BESIDE: f32 = 190.;
/// The card's picture, over the frame a list's row has.
const CARD_ZOOM: f32 = 1.2;

/// `f` as what a menu item does.
pub(super) fn act(
    cx: &Context<Picker>,
    f: impl Fn(&mut Picker, &mut Window, &mut Context<Picker>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    let picker = cx.weak_entity();
    move |window, cx| {
        let _ = picker.update(cx, |picker, cx| f(picker, window, cx));
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = cx.global::<Style>().clone();
        self.ring.begin();
        self.ring.follow_focus(true);
        let floating = window::floating(window);
        window::set_inset(floating, window);
        let width = available_width(window);
        self.collapsed = Layout::of(width).collapsed();
        self.files_shown |= !self.collapsed;
        self.room = match self.collapsed {
            true => width,
            false => width - design::SIDEBAR_W,
        };
        let content = if !self.ask.saving() {
            self.browse(&style, window, cx).into_any_element()
        } else {
            let page = match self.card {
                true => self.save_card(&style, window, cx),
                false => NavigationPage::new("browse", "Folders")
                    .no_header()
                    .content(self.browse(&style, window, cx)),
            };
            NavigationView::new("save")
                .page(page)
                .depth(usize::from(!self.card))
                .leaving(div())
                .on_pop(act(cx, Self::back_out))
                .pop_on_escape(false)
                .into_any_element()
        };
        let notice = self.notice_dialog(&style, cx);
        let root = div()
            .id("picker")
            .debug_selector(|| "picker".into())
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(style.main)
            .text_color(style.text)
            .font_family(style.font.clone())
            .font_weight(FontWeight::MEDIUM)
            .text_size(text::BODY.px())
            .capture_key_down(cx.listener(|s, event: &KeyDownEvent, window, cx| {
                if crate::focus::navigation_key(&event.keystroke.key) && !s.keyboard {
                    s.keyboard = true;
                }
                cx.notify();
                s.grid_key(event, window, cx);
            }))
            .on_key_down(cx.listener(|s, event, window, cx| s.key(event, window, cx)))
            .capture_any_mouse_down(cx.listener(|s, event: &MouseDownEvent, window, cx| {
                if s.keyboard {
                    s.keyboard = false;
                    cx.notify();
                }
                let MouseButton::Navigate(way) = event.button else {
                    return;
                };
                if !s.card && s.notice.is_none() {
                    cx.stop_propagation();
                    match way {
                        NavigationDirection::Back => s.go_back(window, cx),
                        NavigationDirection::Forward => s.go_forward(window, cx),
                    }
                }
            }))
            .child(content)
            .when_some(notice, |root, notice| {
                root.child(self.ring.raise()).child(notice)
            })
            .child(self.ring.overlay(
                self.keyboard && window.focus_visible(),
                cx.animations_enabled(),
            ));
        window::frame(window::surface(root, floating, &style), floating, &style)
    }
}

impl Picker {
    /// Out of the innermost thing open, or back a page.
    fn back_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching {
            self.close_search(window, cx);
        } else {
            self.go_back(window, cx);
        }
    }
    /// Keys the grid would take for itself, as the main window's: Enter
    /// finishes; choosing several, Space ticks the item the keyboard is on;
    /// Left from the first column goes to the places, and Right stays on the
    /// last item. Down goes from the search to what it found.
    fn grid_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.card || self.notice.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if !self.focus.is_focused(window) {
            let field = self.search.as_ref().filter(|_| self.searching);
            if key == "down"
                && !modifiers.modified()
                && field.is_some_and(|field| field.read(cx).focus_handle(cx).is_focused(window))
            {
                cx.stop_propagation();
                self.enter_results(window, cx);
            }
            return;
        }
        match key {
            "left"
                if !modifiers.modified()
                    && self
                        .cursor
                        .is_some_and(|at| at.is_multiple_of(self.columns)) =>
            {
                cx.stop_propagation();
                // In a narrow window there's nothing beside the files.
                if (self.collapsed || !window.focus_toward(FocusDirection::Left)) && !event.is_held
                {
                    window.stop_focus(FocusDirection::Left);
                }
            }
            "right"
                if !modifiers.modified()
                    && self.cursor.is_some_and(|at| at + 1 == self.entries.len()) =>
            {
                cx.stop_propagation();
                if !event.is_held {
                    window.stop_focus(FocusDirection::Right);
                }
            }
            "enter" if !modifiers.modified() => {
                cx.stop_propagation();
                if !event.is_held {
                    self.enter(window, cx);
                }
            }
            "space" if self.ask.several() && !modifiers.alt && !modifiers.platform => {
                cx.stop_propagation();
                if let Some(at) = self.cursor
                    && self
                        .entries
                        .get(at)
                        .is_some_and(|entry| self.choosable(entry))
                {
                    self.toggle(at, cx);
                }
            }
            _ => {}
        }
    }
    /// Keys nothing else took.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        let modifiers = keys.modifiers;
        if keys.key == "escape" && !modifiers.modified() {
            cx.stop_propagation();
            return self.escape(window, cx);
        }
        if keys.key == "q" && modifiers.control {
            return self.cancel(window, cx);
        }
        if self.card || self.notice.is_some() {
            return;
        }
        match keys.key.as_str() {
            "f" if modifiers.control => {
                let field = self.search.as_ref().filter(|_| self.searching);
                let closes = field.is_some_and(|field| {
                    skaera::widgets::input::search::find_closes(field, window, cx)
                });
                if closes {
                    self.close_search(window, cx);
                } else {
                    self.open_search("", window, cx);
                }
            }
            "h" if modifiers.control => {
                self.hidden = !self.hidden;
                self.look(cx);
            }
            "left" if modifiers.alt => self.go_back(window, cx),
            "right" if modifiers.alt => self.go_forward(window, cx),
            "up" if modifiers.alt => {
                let above = self.place.folder().and_then(Path::parent);
                if let Some(above) = above.map(Path::to_owned) {
                    self.go_out(above, 1, window, cx);
                }
            }
            "backspace" if !modifiers.modified() && self.focus.is_focused(window) => {
                if self.searching {
                    self.type_in_search(None, window, cx)
                } else {
                    self.go_back(window, cx)
                }
            }
            _ => {
                // Letters look for a file by its name. Any other key goes on,
                // those typed in the search to its field.
                let typed = skaera::widgets::input::search::typed(event, window);
                match typed.filter(|_| self.files_shown) {
                    Some(text) if self.searching => self.type_in_search(Some(&text), window, cx),
                    Some(text) => self.open_search(&text, window, cx),
                    None => return,
                }
            }
        }
        cx.stop_propagation();
    }

    /// The places beside the files; in a narrow window, one at a time, the
    /// files sliding in over the places.
    fn browse(
        &mut self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> NavigationSplitView {
        let places = self.places_page(style, cx);
        let files = self.files_page(style, window, cx);
        NavigationSplitView::new("picker-split")
            .sidebar(
                NavigationPage::new("places", "Places")
                    .no_header()
                    .content(places),
            )
            .content(
                NavigationPage::new("files", "Files")
                    .no_header()
                    .content(files),
            )
            .sidebar_width(design::SIDEBAR_W)
            .collapsed(self.collapsed)
            .show_content(self.files_shown)
            .on_show_sidebar(act(cx, Self::back_out))
    }

    /// The places, under what the app asks for.
    fn places_page(&self, style: &Style, cx: &mut Context<Self>) -> Stateful<Div> {
        // Saving, Back and Cancel are the ways out.
        let ends = self.collapsed && !self.ask.saving();
        let cancel = act(cx, |s, window, cx| s.cancel(window, cx));
        let title = match self.ask.saving() {
            true => "Save in".into(),
            false => self.ask.title.clone(),
        };
        let header = HeaderBar::new("places-header")
            .start_buttons(!self.ask.saving())
            .end_buttons(ends)
            .when(self.ask.saving() && self.collapsed, |bar| {
                bar.back(self.back_button(style, cx))
            })
            .title(page_title("picker-title", title, style))
            .on_close(move |window, cx| cancel(window, cx));
        let places = div()
            .track_focus(&self.places_focus)
            .px(px(12.))
            .pt(px(4.))
            .pb(px(8.))
            .child(self.places(style, cx));
        ToolbarView::new("places-page")
            .shadow_colour(design::edge_shadow_colour())
            .shadow_inset(design::EDGE_CLEAR)
            .scroll(&self.places_scroll)
            .top_bar(header)
            .content(
                ScrolledWindow::new("places-scroll", &self.places_scroll, &self.places_bar)
                    .shadows(false, false)
                    .child(places)
                    .build(style)
                    .into_any_element(),
            )
            .build(style)
    }

    /// Every place, in the sections Jellyfiche's own sidebar has.
    fn places(&self, style: &Style, cx: &mut Context<Self>) -> Stateful<Div> {
        let setup = &self.setup;
        let folder = |path: &Path| Place::Folder(path.to_owned());
        let mut seen = vec![setup.home.clone()];
        let mut start = SidebarSection::new().item(self.place_row(
            "Home",
            "house",
            To::Place(folder(&setup.home)),
            cx,
        ));
        if setup.recent && !self.ask.saving() {
            let to = To::Place(Place::Recent);
            start = start.item(self.place_row("Recent", "clock", to, cx));
        }
        let mut folders = SidebarSection::titled("Folders");
        let mut bookmarks = SidebarSection::titled("Bookmarks");
        let shown = setup.places.iter().filter(|place| {
            let hidden = |at| setup.preferences.place_hidden(at);
            !place.standard.is_some_and(hidden)
        });
        for place in shown {
            seen.push(place.path.clone());
            let row = self.place_row(&place.name, place.icon, To::Place(folder(&place.path)), cx);
            match place.bookmark {
                true => bookmarks = bookmarks.item(row),
                false => folders = folders.item(row),
            }
        }
        // Where the app usually goes, and where it suggests, if they aren't
        // among them.
        for path in [&setup.usual, &setup.suggested].into_iter().flatten() {
            if !seen.contains(path) {
                seen.push(path.clone());
                let name = crate::names::folder(path);
                start = start.item(self.place_row(&name, "folder", To::Place(folder(path)), cx));
            }
        }
        let root = To::Place(Place::Folder(jellyfiche_core::outside::root()));
        let storage = SidebarSection::titled("Storage").item(self.place_row(
            "Filesystem",
            "hard-drive",
            root,
            cx,
        ));
        let mut drives = SidebarSection::titled("Drives");
        for drive in Drives::external(cx).chain(Drives::internal(cx)) {
            let to = match &drive.mount {
                Some(path) => To::Place(folder(path)),
                None => To::Mount(drive.id.clone()),
            };
            let row = self.place_row(&drive.name, drive.icon, to, cx);
            drives = drives.item(row.dimmed(drive.mount.is_none()));
        }
        [start, folders, bookmarks, storage, drives]
            .into_iter()
            .filter(|section| !section.is_empty())
            .fold(Sidebar::new("places").label("Places"), Sidebar::section)
            .build_with(style, |id, row| {
                let selector = id.to_string();
                row.debug_selector(move || selector)
            })
    }
    fn place_row(&self, name: &str, icon: &'static str, to: To, cx: &Context<Self>) -> SidebarItem {
        // On a page of their own, they're there to choose from.
        let choosing = self.collapsed && !self.files_shown;
        let here = matches!(&to, To::Place(place) if *place == self.place);
        // One of a name in two places is told apart by where it is.
        let id: SharedString = format!("place-{name}").into();
        SidebarItem::new(id, name.to_owned())
            .icon(icon)
            .selected(here && !choosing)
            .on_activate({
                let go = act(cx, move |s, window, cx| match &to {
                    To::Place(place) => s.go_to_place(place.clone(), window, cx),
                    To::Mount(id) => s.mount(id.clone(), window, cx),
                });
                move |_, window, cx| go(window, cx)
            })
    }

    /// The files, under the header and the search, with the card over them.
    fn files_page(
        &mut self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let header = self.header(style, window, cx);
        let search = self.search.clone().map(|field| {
            SearchEntry::new("search-field", field)
                .passive(!self.searching)
                .build(style, cx)
        });
        let search = SearchBar::new("search-bar", self.searching)
            .inset(SIDES + PLATE)
            .when_some(search, |bar, entry| bar.entry(entry));
        let grid = self.grid(style, cx);
        let foot = self.foot(style, window, cx);
        // The folders slide over one another under the header, which stays.
        let pages = NavigationView::new(format!("folders-{}", self.run))
            .page(
                NavigationPage::new(format!("page-{}", self.page), "")
                    .no_header()
                    .content(grid),
            )
            .depth(self.depth)
            .leaving(div())
            .pop_on_escape(false);
        ToolbarView::new("picker-page")
            .shadow_colour(design::edge_shadow_colour())
            .shadow_inset(design::EDGE_CLEAR)
            .scroll(&self.scroll)
            .top_bar(header)
            .top_bar(search)
            .content(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(pages)
                    .children(foot),
            )
            .build(style)
    }

    fn back_button(&self, style: &Style, cx: &mut Context<Self>) -> Stateful<Div> {
        header_button("back", "arrow-left", "Back")
            .shortcut("alt-left")
            .disabled(!self.can_go_back())
            .on_click(cx.listener(|s, _, window, cx| s.go_back(window, cx)))
            .build(style)
            .debug_selector(|| "back".into())
    }

    /// The header Jellyfiche's own window has: Back and Forward, the path,
    /// and what the page offers.
    fn header(&self, style: &Style, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let saving = self.ask.saving();
        // The save form's window is a small one: only what choosing a folder
        // takes. Letters still search.
        let few = saving && self.collapsed;
        let mut row =
            Fitting::new("picker-controls", 4.).item("back", 9, self.back_button(style, cx));
        if !few {
            let forward = header_button("forward", "arrow-right", "Forward")
                .shortcut("alt-right")
                .disabled(self.forward.is_empty())
                .on_click(cx.listener(|s, _, window, cx| s.go_forward(window, cx)))
                .build(style)
                .debug_selector(|| "forward".into());
            row = row.item("forward", 1, forward);
        }
        row = row.filling(PATH_LEAST, self.path_bar(style, cx));
        if saving || self.ask.folders() {
            let new_folder = header_button("new-folder", "list-add", "New folder")
                .disabled(self.place.folder().is_none())
                .on_click(cx.listener(|s, _, window, cx| s.name_folder(window, cx)))
                .build(style)
                .debug_selector(|| "new-folder".into());
            row = row.item("new-folder", 8, new_folder);
        }
        let menu = self.options(cx);
        if !few && !menu.is_empty() {
            let sort = MenuButton::new("sort")
                .icon("sort")
                .menu_label("Sort and show")
                .menu(menu)
                .build(style, window, cx);
            row = row.item("sort", 7, sort);
        }
        if !few {
            let search = header_button("search", "system-search", "Search")
                .shortcut("ctrl-f")
                .chosen(self.searching)
                .on_click(cx.listener(|s, _, window, cx| {
                    if s.searching {
                        s.close_search(window, cx);
                    } else {
                        s.open_search("", window, cx);
                    }
                }))
                .build(style)
                .debug_selector(|| "search".into());
            row = row.item("search", 6, search);
        }
        let choose = saving.then(|| {
            Button::new("choose")
                .primary()
                .label("Choose")
                .disabled(self.place.folder().is_none())
                .on_click(cx.listener(|s, _, window, cx| {
                    let folder = s.place.folder().map(Path::to_owned);
                    s.save_in(folder, window, cx)
                }))
                .build(style)
                .debug_selector(|| "choose".into())
                .flex_none()
                .ml(px(4.))
        });
        let (start, end) = match saving {
            true => Default::default(),
            false => self.window_buttons(style, window, cx),
        };
        div()
            .id("picker-header")
            .debug_selector(|| "picker-header".into())
            .relative()
            .flex_none()
            .h(px(size::header_height(false)))
            .px(px(header_bar::padding(false)))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(window::drag_area("picker-header"))
            .children(start.into_iter().filter(|_| self.collapsed))
            .child(row)
            .children(choose)
            .children(end)
    }
    /// The window's own buttons, at its start and its end; Close cancels.
    fn window_buttons(
        &self,
        style: &Style,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        let layout = cx.try_global::<ButtonLayout>().cloned().unwrap_or_default();
        let controls = window.window_controls();
        let side = |buttons: &[WindowButton]| {
            let buttons = buttons.iter().filter(|button| button.allowed(&controls));
            let build = |&button: &WindowButton| {
                window::window_button(button, window.is_maximized(), Default::default(), style)
                    .on_click(cx.listener(move |s, _, window, cx| match button {
                        WindowButton::Close => s.cancel(window, cx),
                        _ => window::perform(button.action(), window, cx),
                    }))
                    .into_any_element()
            };
            buttons.map(build).collect::<Vec<_>>()
        };
        (side(&layout.start), side(&layout.end))
    }

    /// The folders on the way to this one, each a way back to it.
    fn path_bar(&self, style: &Style, cx: &mut Context<Self>) -> Stateful<Div> {
        use jellyfiche_core::{navigation::breadcrumb_paths, outside};
        let bar = PathBar::new("path").label("Location");
        let Some(path) = self.place.folder() else {
            let recent = PathSegment::new("Recent").icon("clock");
            return bar.segment(recent).build(style);
        };
        let home = &self.setup.home;
        let mounted = |cx| {
            let drives = Drives::external(cx).chain(Drives::internal(cx));
            drives.filter_map(|drive| Some((drive.mount.as_deref()?, drive)))
        };
        let roots = mounted(cx)
            .map(|(mount, _)| mount)
            .filter(|mount| *mount != Path::new("/"));
        let paths = breadcrumb_paths(
            &outside::shown(path),
            roots.chain(std::iter::once(home.as_path())),
        );
        let last = paths.len().saturating_sub(1);
        let bar = paths.iter().enumerate().fold(bar, |bar, (at, path)| {
            let drive = mounted(cx).find(|(mount, _)| at == 0 && mount == path);
            bar.segment(match drive {
                _ if at == 0 && path == home => PathSegment::new("Home").icon("house"),
                Some((_, drive)) => PathSegment::new(drive.name.clone()).icon(drive.icon),
                None => PathSegment::new(crate::names::label(
                    path.file_name().unwrap_or(path.as_os_str()),
                )),
            })
        });
        let go = cx.listener(move |s, at: &usize, window, cx| {
            let path = outside::reach(&paths[*at]).into_owned();
            s.go_out(path, last - at, window, cx);
        });
        bar.on_activate(go).build(style)
    }

    /// What the header's menu holds: the order, the app's file types, and
    /// its own settings.
    fn options(&self, cx: &mut Context<Self>) -> Menu {
        let mut menu = Menu::new();
        // Recent is in its own order, and what's searched for in the
        // search's.
        if self.place != Place::Recent && !self.searching {
            let sorts = [Sort::Name, Sort::Date, Sort::Size, Sort::Type].map(|sort| {
                MenuItem::radio(
                    format!("sort-{sort:?}"),
                    sort.label(),
                    self.order.key == sort,
                )
                .on_activate(act(cx, move |s, _, cx| {
                    s.order.key = sort;
                    s.look(cx);
                }))
            });
            let reversed = MenuItem::check("sort-reversed", "Reversed", self.order.reversed)
                .on_activate(act(cx, |s, _, cx| {
                    s.order.reversed = !s.order.reversed;
                    s.look(cx);
                }));
            menu = menu
                .section(Some("Sort by"), Menu::new().items(sorts))
                .section(None::<SharedString>, Menu::new().item(reversed));
        }
        // With a field to put it in, the type is chosen there.
        if self.ask.filters.len() > 1 && !self.ask.saving() {
            menu = menu.section(Some("Show"), self.types_menu(cx));
        }
        for (at, choice) in self.ask.choices.iter().enumerate() {
            let items = choice_items(at, choice, cx);
            let heading = (!choice.options.is_empty()).then(|| choice.label.clone());
            menu = menu.section(heading, Menu::new().items(items));
        }
        menu
    }
    /// The app's file types, to choose from.
    pub(super) fn types_menu(&self, cx: &mut Context<Self>) -> Menu {
        Menu::new().items(self.ask.filters.iter().enumerate().map(|(at, filter)| {
            MenuItem::radio(
                format!("type-{at}"),
                filter.name.clone(),
                at == self.ask.filter,
            )
            .on_activate(act(cx, move |s, _, cx| s.set_filter(at, cx)))
        }))
    }

    fn grid(&mut self, style: &Style, cx: &mut Context<Self>) -> AnyElement {
        if self.entries.is_empty() {
            return self.nothing(style).into_any_element();
        }
        self.drawn.clear();
        let (width, height, _) = design::frame_size(false, zoom(self.room));
        let layout = GridLayout::spread_lanes(
            self.room - 2. * SIDES,
            width + 2. * PLATE,
            height + NAME_GAP + NAME_LINE + 2. * PLATE,
            0.,
            4.,
        );
        self.columns = layout.columns.max(1);
        // Gone out of a folder, it's in view, clear of the card.
        if std::mem::take(&mut self.reveal)
            && let Some(at) = self.cursor
        {
            let top = layout.cell_y(at);
            let bottom = top + layout.cell_height + FOOT_ROOM - REVEAL_ROOM;
            if let Some(to) = reveal_offset(&self.scroll, top, bottom) {
                self.scroll.set_offset(skaera::point(px(0.), px(to)));
            }
        }
        let item = cx.processor(|s: &mut Picker, at: usize, window, cx| s.item(at, window, cx));
        let on_select = cx.listener(|s, change: &SelectionChange, _, cx| match *change {
            SelectionChange::Only(at)
            | SelectionChange::Toggle(at)
            | SelectionChange::Cursor(at) => {
                // A press waits for its click; a key has come here.
                if s.keyboard {
                    s.come_to(at, cx);
                } else {
                    s.cursor = Some(at);
                    cx.notify();
                }
            }
            SelectionChange::Range { to, .. } => {
                s.cursor = Some(to);
                if s.keyboard {
                    s.choose_through(to, cx);
                }
                cx.notify();
            }
            SelectionChange::All => s.choose_all(cx),
            SelectionChange::Clear | SelectionChange::Band { .. } => {}
        });
        let picker = cx.weak_entity();
        let mode = if self.ask.several() {
            SelectionMode::Multiple
        } else {
            SelectionMode::Single
        };
        let name = match &self.place {
            Place::Recent => "Recent".into(),
            Place::Folder(path) => crate::names::folder(path),
        };
        let view = GridView::new(
            "files",
            Windowing::in_page(&self.lazy, &self.scroll),
            self.entries.len(),
            layout,
            item,
        )
        .label(name)
        .mode(mode)
        .cursor(self.cursor)
        .focus(&self.focus)
        .focus_ring(&self.ring)
        .single_click_activate(true)
        .rubber_band(false)
        // The keyboard's item stops clear of the card at the foot.
        .padding(0., SIDES, FOOT_ROOM)
        .fill(Some(
            design::frame_size(false, zoom(self.room)).2 + PLATE / 2.,
        ))
        .on_select(on_select)
        .on_activate(move |at, window, cx| {
            let _ = picker.update(cx, |s, cx| s.click(at, window, cx));
        });
        let grid = Files {
            view,
            style: style.clone(),
        };
        ScrolledWindow::new("files-page", &self.scroll, &self.bar)
            .shadows(false, false)
            .child(grid)
            .build(style)
            .into_any_element()
    }

    /// What there is to say with nothing to show; nothing at all while it's
    /// still coming.
    fn nothing(&self, style: &Style) -> Div {
        // It holds the keyboard as the grid would.
        let page = div()
            .size_full()
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .justify_center()
            .pb(px(FOOT_ROOM));
        if !self.listed {
            return page;
        }
        let folders = self.ask.folders();
        let status = if let Some(trouble) = &self.trouble {
            StatusPage::new("trouble", "Couldn’t open this folder")
                .icon("dialog-warning")
                .description(trouble.clone())
        } else if self.searching {
            StatusPage::new("nothing-found", "No results found").icon("system-search")
        } else if self.place == Place::Recent {
            let title = if folders {
                "No recent folders"
            } else {
                "No recent files"
            };
            StatusPage::new("no-recent", title).icon("document-open-recent")
        } else if folders {
            StatusPage::new("no-folders", "No folders in here").icon("folder")
        } else if self.ask.filters.is_empty() {
            StatusPage::new("no-files", "Empty folder").icon("folder")
        } else {
            let title = format!("No {}", lowered(&self.ask.filters[self.ask.filter].name));
            StatusPage::new("no-files", title).icon("folder")
        };
        page.child(status.build(style))
    }

    fn item(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Item {
        let Some(entry) = self.entries.get(at).cloned() else {
            return Item::new("", div());
        };
        let style = cx.global::<Style>().clone();
        let sharp = window.scale_factor() * zoom(self.room) > crate::jobs::SHARP as f32;
        self.picture(&entry, sharp);
        self.inside(&entry);
        let chosen = self.is_chosen(&entry);
        let ticks = self.choosable(&entry) && (chosen || self.ask.several());
        let frame = self.frame(&entry, false, zoom(self.room), window);
        let name = Path::new(&entry.name)
            .file_name()
            .unwrap_or(&entry.name)
            .to_owned();
        let shown = Entry {
            name,
            ..entry.clone()
        };
        let label: SharedString =
            crate::view::caption(&shown, self.setup.preferences.show_extensions).into();
        let spoken = crate::names::label(&shown.name);
        let selector = format!("file-{spoken}");
        let content = div()
            .debug_selector(move || selector.clone())
            .size_full()
            .p(px(PLATE))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(NAME_GAP))
            .child(div().relative().child(frame).when(ticks, |picture| {
                let tick = CheckButton::new(format!("tick-{at}"), chosen)
                    .over_picture(true)
                    .size(24.)
                    .spoken_for(true)
                    .build(&style, cx);
                picture.child(
                    div()
                        .debug_selector(move || format!("ticked-{chosen}"))
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .child(tick),
                )
            }))
            .child(
                div()
                    .w_full()
                    .h(px(NAME_LINE))
                    .text_center()
                    .text_size(text::SECONDARY.px())
                    .line_height(px(NAME_LINE))
                    .truncate()
                    .child(label),
            );
        let kind = if entry.directory { "Folder" } else { "File" };
        Item::new(spoken, content)
            .selected(chosen)
            // Saving, files are there to see and to name it after.
            .dimmed(self.ask.saving() && !entry.directory)
            .description(kind)
    }
    /// The pictures of what's in a folder, for its own.
    fn inside(&mut self, entry: &Entry) {
        let Some(Preview::Folder(inside, ..)) = self.previews.get(&entry.name) else {
            return;
        };
        let children = inside.iter().take(6).filter(|child| !child.directory);
        let children: Vec<Entry> = children
            .map(|child| Entry {
                name: Path::new(&entry.name).join(&child.name).into_os_string(),
                ..child.clone()
            })
            .collect();
        for child in children {
            self.picture(&child, false);
        }
    }
    /// An item's picture, as the file view draws it.
    fn frame(&self, entry: &Entry, small: bool, zoom: f32, window: &mut Window) -> Div {
        let moving = |name: &std::ffi::OsStr| matches!(self.previews.get(name), Some(Preview::Image(image)) if image.reveal().1);
        let inside = match self.previews.get(&entry.name) {
            Some(Preview::Folder(inside, ..)) => inside.as_slice(),
            _ => &[],
        };
        let folder = Path::new(&entry.name);
        if moving(&entry.name)
            || inside
                .iter()
                .take(6)
                .any(|c| moving(folder.join(&c.name).as_os_str()))
        {
            window.request_animation_frame();
        }
        let emblem = self
            .setup
            .places
            .iter()
            .find(|place| place.standard.is_some() && place.path == folder)
            .map(|place| place.icon);
        Browser::paint_cached_frame(
            entry,
            small,
            zoom,
            &self.previews,
            !small,
            emblem,
            design::accent_palette(),
            Some(zoom),
        )
    }

    /// The card at the foot, with what's chosen and the button that finishes.
    fn foot(&mut self, style: &Style, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (t, _) = self.foot.sample();
        let result = self.result();
        let shown = !self.ask.saving() && !result.is_empty();
        if t <= 0. && !shown {
            self.parting.clear();
            self.words.set(0.);
            (self.words_glide, self.fan) = (None, None);
            return None;
        }
        let raised = style.raised();
        let done = Button::new("accept")
            .primary()
            .label(self.ask.accept.clone())
            .disabled(!self.can_finish(cx))
            .on_click(cx.listener(|s, _, window, cx| s.finish(window, cx)))
            .build(&raised)
            .debug_selector(|| "accept".into())
            .flex_none();
        if shown {
            self.parting = result.iter().take(3).map(|path| self.known(path)).collect();
        }
        let (title, detail) = self.summary(&result);
        let pictures = self.parting.clone();
        let bar = ActionBar::new("foot")
            .label("Chosen")
            .child(self.stack(&pictures, window, cx))
            .child(self.words(title, detail, style, window, cx))
            .child(done)
            .build(&raised);
        let phase = Phase::new(t, self.foot.leaving()).along(self.foot);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(FOOT_GAP))
                .flex()
                .justify_center()
                .child(phase.panel(bar.occlude())),
        )
    }
    /// The card's two lines. As they change, their room grows or shrinks to
    /// them, and the card with it.
    fn words(
        &mut self,
        title: String,
        detail: SharedString,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let most = (self.room - 2. * FOOT_GAP - WORDS_BESIDE).clamp(60., 300.);
        let (width, picker) = (self.words.clone(), cx.entity_id());
        let measure = canvas(
            move |bounds, _, cx| {
                let now = f32::from(bounds.size.width);
                if (now - width.replace(now)).abs() > 0.5 {
                    cx.defer(move |cx| cx.notify(picker));
                }
            },
            |_, _, _, _| {},
        );
        let lines = div()
            .relative()
            .flex_none()
            .max_w(px(most))
            .pr(px(12.))
            .flex()
            .flex_col()
            .child(measure.absolute().inset_0())
            .child(div().truncate().child(title))
            .when(!detail.is_empty(), |words| {
                words.child(
                    div()
                        .text_size(text::CAPTION.px())
                        .text_color(style.muted)
                        .truncate()
                        .child(detail),
                )
            });
        let room = div().flex().overflow_hidden().child(lines);
        match self.words.get() {
            // Not drawn yet: as wide as they are.
            0. => room,
            wide => room.w(px(glided(&mut self.words_glide, wide, window, cx))),
        }
    }
    /// An item as it's listed, or made of its path if it's elsewhere.
    fn known(&self, path: &Path) -> Entry {
        let listed = self
            .entries
            .iter()
            .find(|entry| entry.name == path.as_os_str());
        listed
            .cloned()
            .unwrap_or_else(|| at(path, self.ask.folders()))
    }
    /// The first few pictures, one over the next.
    fn stack(&mut self, entries: &[Entry], window: &mut Window, cx: &mut Context<Self>) -> Div {
        const STEP: f32 = 14.;
        let (width, height, _) = design::frame_size(true, CARD_ZOOM);
        let count = entries.len().max(1);
        let fan = glided(&mut self.fan, STEP * (count - 1) as f32, window, cx);
        let mut stack = div()
            .debug_selector(move || format!("stack-{count}"))
            .relative()
            .flex_none()
            .ml(px(4.))
            .w(px(width + fan))
            .h(px(height));
        for (at, entry) in entries.iter().enumerate().rev() {
            let zoom = CARD_ZOOM * (1. - 0.1 * at as f32);
            let (narrow, tall, _) = design::frame_size(true, zoom);
            let frame = self.frame(entry, true, zoom, window);
            stack = stack.child(
                div()
                    .absolute()
                    .left(px(width - narrow + (STEP * at as f32).min(fan)))
                    .top(px((height - tall) / 2.))
                    .child(frame),
            );
        }
        stack
    }
    /// The card's two lines.
    fn summary(&self, result: &[PathBuf]) -> (String, SharedString) {
        let entries = &self.parting;
        let title = match (result, entries.as_slice()) {
            ([], [entry]) => {
                crate::names::label(Path::new(&entry.name).file_name().unwrap_or(&entry.name))
            }
            ([one], _) if *one == self.setup.home => "Home".into(),
            ([one], _) => crate::names::label(one.file_name().unwrap_or(one.as_os_str())),
            ([], _) => String::new(),
            (many, _) => {
                let pictures = !self.ask.folders()
                    && many
                        .iter()
                        .all(|path| crate::view::kind(&at(path, false)) == "image");
                let word = match (self.ask.folders(), pictures) {
                    (true, _) => "folders",
                    (_, true) => "pictures",
                    _ => "files",
                };
                format!("{} {word}", crate::properties::grouped(many.len() as u64))
            }
        };
        // Kept as it was until the new sizes are read, rather than flashing
        // away.
        let detail = self
            .facts
            .as_ref()
            .filter(|facts| !self.ask.folders() && !facts.of.is_empty());
        (
            title,
            detail.map(|facts| facts.text.clone()).unwrap_or_default(),
        )
    }

    fn notice_dialog(&mut self, style: &Style, cx: &mut Context<Self>) -> Option<AlertDialog> {
        let close = act(cx, |s, window, cx| s.close_notice(window, cx));
        let (alert, does): (_, Option<Notice>) = match self.notice.clone()? {
            Notice::Replace(path) => {
                let name = crate::names::folder(&path);
                let alert = AlertDialog::new("replace", format!("Replace “{name}”?"))
                    .body("The file that’s there now will be gone for good.")
                    .response("cancel", "Cancel", ResponseAppearance::Default)
                    .response("go", "Replace", ResponseAppearance::Destructive);
                (alert, Some(Notice::Replace(path)))
            }
            Notice::Trouble(title, reason) => {
                let alert = AlertDialog::new("trouble-saving", title)
                    .body(reason)
                    .response("cancel", "Close", ResponseAppearance::Suggested)
                    .default_response("cancel");
                (alert, None)
            }
            Notice::NewFolder => {
                let field = self.new_folder.clone()?;
                let valid = super::request::valid_name(field.read(cx).text().trim());
                let palette = skaera::widgets::dialog::content_palette(style);
                let entry = skaera::widgets::Entry::new("folder-field", field)
                    .focus_ring(&self.ring)
                    .build(&palette, cx);
                let alert = AlertDialog::new("name-folder", "New folder")
                    .extra_child(entry)
                    .response("cancel", "Cancel", ResponseAppearance::Default)
                    .response("go", "Create", ResponseAppearance::Suggested)
                    .response_enabled("go", valid);
                (alert, Some(Notice::NewFolder))
            }
        };
        let answer = cx.listener(move |s, id: &SharedString, window, cx| {
            match does.clone().filter(|_| id == "go") {
                Some(Notice::Replace(path)) => s.answer(vec![path], window, cx),
                Some(_) => s.make_folder(window, cx),
                None => s.close_notice(window, cx),
            }
        });
        Some(
            alert
                .focus_ring(&self.ring)
                .close_response("cancel")
                .on_response(answer)
                .on_close(close),
        )
    }
}

/// An item as its path alone has it.
fn at(path: &Path, directory: bool) -> Entry {
    Entry {
        version: None,
        name: path.as_os_str().to_owned(),
        inode: 0,
        directory,
        link: false,
    }
}

/// A button of the header: an icon alone, `label` saying what it does.
fn header_button(id: &'static str, icon: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .flat()
        .size(ButtonSize::Icon)
        .icon(icon)
        .label(label)
}

/// `glide` on its way to `to`; there at once, if it's only starting.
fn glided(glide: &mut Option<Glide>, to: f32, window: &Window, cx: &App) -> f32 {
    let glide = glide.get_or_insert_with(|| Glide::new(to));
    glide.head_for(to, motion::animate(cx));
    let (at, moving) = glide.sample(motion::now());
    if moving {
        motion::next_frame(window);
    }
    at.max(0.)
}

/// Where a place in the sidebar leads.
enum To {
    Place(Place),
    /// A drive to mount first, by its id.
    Mount(String),
}
/// The menu items for one of the app's own settings: a tick for a switch, or
/// its options.
pub(super) fn choice_items(
    at: usize,
    choice: &super::request::Choice,
    cx: &mut Context<Picker>,
) -> Vec<MenuItem> {
    let id = choice.id.clone();
    if choice.options.is_empty() {
        let on = choice.value == "true";
        let to = if on { "false" } else { "true" };
        let item = MenuItem::check(format!("choice-{at}"), choice.label.clone(), on)
            .on_activate(act(cx, move |s, _, cx| s.set_choice(&id, to, cx)));
        return vec![item];
    }
    let options = choice
        .options
        .iter()
        .enumerate()
        .map(|(option, (value, label))| {
            let (id, value) = (id.clone(), value.clone());
            MenuItem::radio(
                format!("choice-{at}-{option}"),
                label.clone(),
                value == choice.value,
            )
            .on_activate(act(cx, move |s, _, cx| s.set_choice(&id, &value, cx)))
        });
    options.collect()
}

/// "pictures" from "Pictures"; "PNG files" as it is.
fn lowered(name: &str) -> String {
    let mut letters = name.chars();
    match (letters.next(), letters.clone().next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            first.to_lowercase().chain(letters).collect()
        }
        _ => name.into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_types_name_reads_within_a_sentence() {
        assert_eq!(super::lowered("Pictures"), "pictures");
        assert_eq!(super::lowered("PNG files"), "PNG files");
        assert_eq!(super::lowered(""), "");
    }
}

/// The files, drawn once the picker has drawn: a view in a page builds its
/// rows as it's built, asking the picker for each item, which it can only
/// answer once it has finished.
#[derive(IntoElement)]
struct Files {
    view: GridView,
    style: Style,
}
impl RenderOnce for Files {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.view.build(&self.style, window, cx)
    }
}

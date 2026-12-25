//! The browsing window: the header, the row of places, the grid, and the
//! card at the foot.
use super::{Drives, Notice, Picker, Place, WINDOW};
use crate::{Browser, Preview, catalog::Entry, design, sorting::Sort};
use skaera::widgets::{
    ActionBar, AlertDialog, Button, ButtonSize, CheckButton, GridLayout, GridView, HeaderBar, Item,
    Menu, MenuButton, MenuItem, ScrolledWindow, SearchEntry, SelectionChange, SelectionMode,
    StatusPage, Style, ToolbarView, Windowing,
    dialog::ResponseAppearance,
    menu::Align,
    motion::Phase,
    navigation::{back_button, breakpoints::available_width, page_title},
    style::text,
    window,
};
use skaera::{prelude::*, *};
use std::path::{Path, PathBuf};

/// How wide a window shows every place in the row.
const PLACES_WIDTH: f32 = 760.;
/// How many places the row holds; More has the rest.
const IN_ROW: usize = 5;
/// How large the pictures are drawn, over the file view's own frame: five
/// across the window as it opens. On a phone they shrink a little, so two
/// always fit.
const ZOOM: f32 = 1.1;
fn zoom(window: &Window) -> f32 {
    let lane = (available_width(window) - 2. * SIDES) / 2. - 2. * PLATE;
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
        let content = if self.card {
            self.save_card(&style, window, cx).into_any_element()
        } else {
            self.browse(&style, window, cx).into_any_element()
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
                s.wake_ring(cx);
                s.grid_key(event, window, cx);
            }))
            .on_key_down(cx.listener(|s, event, window, cx| s.key(event, window, cx)))
            .capture_any_mouse_down(cx.listener(|s, event: &MouseDownEvent, window, cx| {
                if s.keyboard {
                    s.keyboard = false;
                    cx.notify();
                }
                if event.button == MouseButton::Navigate(NavigationDirection::Back)
                    && !s.card
                    && s.notice.is_none()
                {
                    s.go_back(window, cx);
                }
            }))
            .child(content)
            .when_some(notice, |root, notice| {
                root.child(self.ring.raise()).child(notice)
            })
            .child(
                self.ring
                    .overlay(self.keyboard && !self.ring_idle, cx.animations_enabled()),
            );
        window::frame(window::surface(root, floating, &style), floating, &style)
    }
}

impl Picker {
    /// A key's pressed: the focus ring shows, and hides a while later.
    fn wake_ring(&mut self, cx: &mut Context<Self>) {
        self.ring_idle = false;
        self.ring_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::RING_IDLE).await;
            let _ = this.update(cx, |s, cx| {
                s.ring_idle = true;
                cx.notify();
            });
        }));
        cx.notify();
    }
    /// Keys the grid would take for itself: Enter finishes, and choosing
    /// several, Space ticks the item the keyboard is on.
    fn grid_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.card || self.notice.is_some() || !self.focus.is_focused(window) {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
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
                let closes = self.search.as_ref().is_some_and(|field| {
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
            "up" if modifiers.alt => {
                if let Some(parent) = self.place.folder().and_then(Path::parent) {
                    self.go(Place::Folder(parent.to_owned()), window, cx);
                }
            }
            "backspace" if !modifiers.modified() && self.focus.is_focused(window) => {
                self.go_back(window, cx)
            }
            _ => {
                // Letters look for a file by its name.
                let typed = skaera::widgets::input::search::typed(event, window);
                if let Some(text) = typed.filter(|_| self.search.is_none()) {
                    self.open_search(&text, window, cx);
                }
            }
        }
        cx.stop_propagation();
    }

    fn browse(
        &mut self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let grid = self.grid(style, window, cx);
        let foot = self.foot(style, window, cx);
        ToolbarView::new("picker-page")
            .shadow_colour(design::edge_shadow_colour())
            .shadow_inset(design::EDGE_CLEAR)
            .scroll(&self.scroll)
            .top_bar(self.header(style, window, cx))
            .top_bar(self.places_row(style, window, cx))
            .content(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(grid)
                    .children(foot),
            )
            .build(style)
    }

    fn header(&self, style: &Style, window: &mut Window, cx: &mut Context<Self>) -> HeaderBar {
        let search = Button::new("search")
            .circular()
            .size(ButtonSize::Icon)
            .icon("system-search")
            .label("Search")
            .shortcut("ctrl-f")
            .chosen(self.search.is_some())
            .on_click(cx.listener(|s, _, window, cx| {
                if s.search.is_some() {
                    s.close_search(window, cx);
                } else {
                    s.open_search("", window, cx);
                }
            }))
            .build(style)
            .debug_selector(|| "search".into());
        let menu = self.options(cx);
        let new_folder = (self.ask.saving() || self.ask.folders()).then(|| {
            Button::new("new-folder")
                .circular()
                .size(ButtonSize::Icon)
                .icon("list-add")
                .label("New folder")
                .disabled(self.place.folder().is_none())
                .on_click(cx.listener(|s, _, window, cx| s.name_folder(window, cx)))
                .build(style)
                .debug_selector(|| "new-folder".into())
        });
        let mut bar = HeaderBar::new("picker-header")
            .start(search)
            .title(page_title("picker-title", self.ask.title.clone(), style))
            .on_close({
                let cancel = act(cx, |s, window, cx| s.cancel(window, cx));
                move |window, cx| cancel(window, cx)
            });
        if let Some(button) = new_folder {
            bar = bar.end(button);
        }
        if !menu.is_empty() {
            let button = MenuButton::new("sort")
                .icon("sort")
                .menu_label("Sort and show")
                .menu(menu)
                .build(style, window, cx);
            bar = bar.end(button);
        }
        bar.px(px(skaera::widgets::header_bar::padding(false)))
    }

    /// What the header's menu holds: the order, the app's file types, and
    /// its own settings.
    fn options(&self, cx: &mut Context<Self>) -> Menu {
        let mut menu = Menu::new();
        // Recent is in its own order, and what's searched for in the
        // search's.
        if self.place != Place::Recent && self.search.is_none() {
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

    fn lead(&mut self, to: &To, window: &mut Window, cx: &mut Context<Self>) {
        match to {
            To::Place(place) => self.arrive(place.clone(), window, cx),
            To::Mount(id) => self.mount(id.clone(), window, cx),
        }
    }

    /// The places in the row, and those left for More.
    fn row_places(&self, cx: &App) -> (Vec<Shortcut>, Vec<Shortcut>) {
        let mut row = Vec::new();
        if !self.ask.saving() {
            row.push(Shortcut::new(
                "Recent",
                "document-open-recent",
                Place::Recent,
            ));
        }
        let folder = |place: &crate::places::Place| {
            Shortcut::new(&place.name, place.icon, Place::Folder(place.path.clone()))
        };
        let named = |path: &Path| {
            if *path == *self.setup.home {
                return Shortcut::new("Home", "house", Place::Folder(path.to_owned()));
            }
            if let Some(place) = self.setup.places.iter().find(|place| place.path == path) {
                return folder(place);
            }
            let name = crate::names::label(path.file_name().unwrap_or(path.as_os_str()));
            Shortcut::new(&name, "folder", Place::Folder(path.to_owned()))
        };
        // Where the app usually goes, where it suggests, and what's been
        // plugged in are likelier than the rest.
        row.extend(self.setup.usual.as_deref().map(named));
        row.extend(self.ask.folder.as_deref().map(named));
        row.extend(Drives::external(cx).map(Shortcut::drive));
        // Pictures, Downloads, Documents.
        row.extend(
            [3, 2, 1]
                .into_iter()
                .filter_map(|at| self.setup.standard(at))
                .map(folder),
        );
        row.push(Shortcut::new(
            "Home",
            "house",
            Place::Folder(self.setup.home.clone()),
        ));
        let others = self.setup.places.iter().filter(|place| {
            !matches!(place.standard, Some(1..=3))
                && place
                    .standard
                    .is_none_or(|at| !self.setup.preferences.place_hidden(at))
        });
        let main = row.len();
        row.extend(others.map(folder));
        row.extend(Drives::internal(cx).map(Shortcut::drive));
        row.push(Shortcut::new(
            "Filesystem",
            "drive",
            Place::Folder("/".into()),
        ));
        let mut seen: Vec<To> = Vec::new();
        let mut at = 0;
        let mut twice = 0;
        row.retain(|shortcut| {
            let new = !seen.contains(&shortcut.to);
            twice += usize::from(!new && at < main);
            at += 1;
            seen.push(shortcut.to.clone());
            new
        });
        let more = row.split_off((main - twice).min(IN_ROW));
        (row, more)
    }

    /// Under the header: the search, while there's one; the places; or in a
    /// folder that isn't one of them, the way back and its name.
    fn places_row(
        &self,
        style: &Style,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let bar = div()
            .id("places")
            .flex_none()
            .h(px(52.))
            .pb(px(12.))
            .px(px(SIDES + PLATE))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.));
        if let Some(field) = &self.search {
            let entry = SearchEntry::new("search-field", field.clone()).build(style, cx);
            return bar.child(div().w_full().max_w(px(440.)).flex().child(entry));
        }
        let (row, more) = self.row_places(cx);
        let on = row
            .iter()
            .position(|shortcut| shortcut.to == To::Place(self.place.clone()));
        if on.is_none()
            && let Some(path) = self.place.folder()
        {
            let name = match path == self.setup.home {
                true => "Home".into(),
                false => crate::names::label(path.file_name().unwrap_or(path.as_os_str())),
            };
            let back = back_button("back", None, "arrow-left", false, style, cx)
                .debug_selector(|| "back".into())
                .on_click(cx.listener(|s, _, window, cx| s.go_back(window, cx)));
            return bar
                .justify_start()
                .px(px(skaera::widgets::header_bar::padding(false)))
                .child(back)
                .child(
                    div()
                        .id("folder-name")
                        .debug_selector(|| "folder-name".into())
                        .role(Role::Heading)
                        .aria_label(name.clone())
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                );
        }
        let buttons = row.into_iter().enumerate().map(|(at, shortcut)| {
            let Shortcut { name, icon, to } = shortcut;
            let selector = format!("place-{name}");
            Button::new(selector.clone())
                .flat()
                .pill()
                .size(ButtonSize::Medium)
                .icon(icon)
                .label(name)
                .chosen(on == Some(at))
                .on_click(cx.listener(move |s, _, window, cx| {
                    // Each is somewhere to start from, not a step on.
                    s.back.clear();
                    s.lead(&to, window, cx);
                }))
                .build(style)
                .debug_selector(move || selector.clone())
        });
        let buttons: Vec<_> = buttons.collect();
        let menu = Menu::new().items(more.into_iter().enumerate().map(|(at, shortcut)| {
            let to = shortcut.to;
            MenuItem::new(format!("more-{at}"), shortcut.name)
                .icon(shortcut.icon)
                .on_activate(act(cx, move |s, window, cx| {
                    s.back.push(s.place.clone());
                    s.lead(&to, window, cx)
                }))
        }));
        let more = MenuButton::new("more-places")
            .label("More")
            .role(skaera::widgets::ButtonRole::Flat)
            .align(Align::Center)
            .menu(menu)
            // As the places beside it.
            .wrap({
                let muted = style.muted;
                move |button| button.rounded_full().text_color(muted)
            })
            .build(style, window, cx);
        // On a phone they run on past the edge, and scroll.
        bar.role(Role::Navigation)
            .aria_label("Places")
            .when(available_width(window) < PLACES_WIDTH, |bar| {
                bar.justify_start().overflow_x_scroll()
            })
            .children(buttons)
            .child(more)
    }

    fn grid(&mut self, style: &Style, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if self.entries.is_empty() {
            return self.nothing(style).into_any_element();
        }
        self.drawn.clear();
        let (width, height, _) = design::frame_size(false, zoom(window));
        let layout = GridLayout::spread_lanes(
            available_width(window) - 2. * SIDES,
            width + 2. * PLATE,
            height + NAME_GAP + NAME_LINE + 2. * PLATE,
            0.,
            4.,
        );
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
            Place::Folder(path) => {
                crate::names::label(path.file_name().unwrap_or(path.as_os_str()))
            }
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
        .fill(Some(design::frame_size(false, zoom(window)).2 + PLATE / 2.))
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
            .child(div().px(px(SIDES)).pb(px(FOOT_ROOM)).child(grid))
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
        } else if self.search.is_some() {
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
        let sharp = window.scale_factor() * zoom(window) > crate::jobs::SHARP as f32;
        self.picture(&entry, sharp);
        self.inside(&entry);
        let chosen = self.is_chosen(&entry);
        let ticks = self.choosable(&entry) && (chosen || self.ask.several());
        let frame = self.frame(&entry, false, zoom(window), window);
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

    /// The card at the foot, with what's chosen and the button that finishes;
    /// saving, with the name.
    fn foot(&mut self, style: &Style, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (t, _) = self.foot.sample();
        let result = self.result();
        let shown = self.ask.saving() || !result.is_empty();
        if t <= 0. && !shown {
            self.parting.clear();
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
        let bar = ActionBar::new("foot").label("Chosen");
        let bar = if self.ask.saving() {
            let field = self.name_field(&raised, window, cx);
            let wide = (available_width(window) - 2. * FOOT_GAP).min(500.);
            bar.child(div().flex_1().min_w_0().children(field))
                .child(done)
                .build(&raised)
                .w(px(wide))
        } else {
            if shown {
                self.parting = result.iter().take(3).map(|path| self.known(path)).collect();
            }
            let (title, detail) = self.summary(&result);
            let pictures = self.parting.clone();
            bar.child(self.stack(&pictures, window))
                .child(
                    div()
                        .max_w(px(300.))
                        .min_w_0()
                        .pr(px(12.))
                        .flex()
                        .flex_col()
                        .child(div().truncate().child(title))
                        .when(!detail.is_empty(), |words| {
                            words.child(
                                div()
                                    .text_size(text::CAPTION.px())
                                    .text_color(style.muted)
                                    .truncate()
                                    .child(detail),
                            )
                        }),
                )
                .child(done)
                .build(&raised)
        };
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
    /// An item as it's listed, or made of its path if it's elsewhere.
    fn known(&self, path: &Path) -> Entry {
        let listed = self
            .entries
            .iter()
            .find(|entry| entry.name == path.as_os_str());
        listed.cloned().unwrap_or_else(|| Entry {
            version: None,
            name: path.as_os_str().to_owned(),
            inode: 0,
            directory: self.ask.folders(),
            link: false,
        })
    }
    /// The first few pictures, one over the next.
    fn stack(&self, entries: &[Entry], window: &mut Window) -> Div {
        const STEP: f32 = 14.;
        let (width, height, _) = design::frame_size(true, CARD_ZOOM);
        let count = entries.len().max(1);
        let mut stack = div()
            .debug_selector(move || format!("stack-{count}"))
            .relative()
            .flex_none()
            .ml(px(4.))
            .w(px(width + STEP * (count - 1) as f32))
            .h(px(height));
        for (at, entry) in entries.iter().enumerate().rev() {
            let zoom = CARD_ZOOM * (1. - 0.1 * at as f32);
            let (_, tall, _) = design::frame_size(true, zoom);
            let frame = self.frame(entry, true, zoom, window);
            stack = stack.child(
                div()
                    .absolute()
                    .right(px(STEP * (count - 1 - at) as f32))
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
                        .all(|path| crate::view::kind(&self.known(path)) == "image");
                let word = match (self.ask.folders(), pictures) {
                    (true, _) => "folders",
                    (_, true) => "pictures",
                    _ => "files",
                };
                format!("{} {word}", many.len())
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
                let name = crate::names::label(path.file_name().unwrap_or(path.as_os_str()));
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

/// A place in the row, or in More.
struct Shortcut {
    name: SharedString,
    icon: &'static str,
    to: To,
}
/// Where a [`Shortcut`] leads.
#[derive(Clone, PartialEq, Eq)]
enum To {
    Place(Place),
    /// A drive to mount first, by its id.
    Mount(String),
}
impl Shortcut {
    fn new(name: &str, icon: &'static str, place: Place) -> Self {
        Shortcut {
            name: name.to_owned().into(),
            icon,
            to: To::Place(place),
        }
    }
    fn drive(drive: &crate::drives::Volume) -> Self {
        Shortcut {
            name: drive.name.clone().into(),
            icon: match drive.icon {
                "hard-drive" => "drive",
                icon => icon,
            },
            to: match &drive.mount {
                Some(path) => To::Place(Place::Folder(path.clone())),
                None => To::Mount(drive.id.clone()),
            },
        }
    }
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

/// The size the whole window opens at, its shadow included.
pub(super) fn window_size(window: &Window) -> Size<Pixels> {
    let room = window.client_inset().unwrap_or_default() * 2.;
    size(px(WINDOW.0) + room, px(WINDOW.1) + room)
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

//! Tabs: folders kept open beside the one shown. Only the one shown is
//! listed and watched; the rest are places to come back to, each with its
//! history, its picks and how far it was scrolled. In split view each side
//! has its own.
use super::*;
use skaera::widgets::navigation::{DraggedTab, Tab, TabBar, TabBarState, TabPart};
use std::sync::atomic::{AtomicU64, Ordering};

/// The button that counts the tabs, for its menu to open from.
const LIST: &str = "tabs-list";

/// A folder tab: the same one wherever it moves, to the other side too.
struct FolderTab {
    id: u64,
    /// What it shows, while another tab is shown.
    kept: Option<KeptTab>,
}

/// A tab not shown now, as it was left.
pub(crate) struct KeptTab {
    here: Browsing,
    page: Option<Rc<DepartingDirectory>>,
    recent_over_list: bool,
}

/// One side's tabs, in order, and which is shown.
pub(crate) struct FolderTabs {
    all: Vec<FolderTab>,
    shown: usize,
    bar: TabBarState,
}

impl Default for FolderTabs {
    fn default() -> Self {
        FolderTabs {
            all: vec![FolderTab {
                id: next_id(),
                kept: None,
            }],
            shown: 0,
            bar: TabBarState::default(),
        }
    }
}

/// Tabs are told apart by number, whichever side they're on.
fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl FolderTabs {
    pub fn count(&self) -> usize {
        self.all.len()
    }

    pub fn shown(&self) -> usize {
        self.shown
    }

    /// The number of the tab at `index`.
    pub fn id(&self, index: usize) -> u64 {
        self.all[index].id
    }

    fn position(&self, id: u64) -> Option<usize> {
        self.all.iter().position(|tab| tab.id == id)
    }
}

/// What a window has from the one its tab came out of.
struct Like {
    preferences: preferences::Preferences,
    settings_path: Option<PathBuf>,
    gio: Option<String>,
    recent: (Option<PathBuf>, Vec<PathBuf>, Option<PathBuf>),
    /// Until it has found them itself.
    places: (Vec<drives::Volume>, Vec<crate::network::Share>),
    trash_home: Option<PathBuf>,
    ui_font: SharedString,
}

impl Like {
    fn give(self, browser: &mut Browser) {
        browser.set_saved_preferences(self.preferences.clone());
        browser.show_extensions = self.preferences.show_extensions;
        browser.preferences = self.preferences;
        browser.settings_path = self.settings_path;
        browser.gio = self.gio;
        (
            browser.recent_file,
            browser.recent_sandboxes,
            browser.recent_downloads,
        ) = self.recent;
        (browser.drives, browser.shares) = self.places;
        browser.trash_home = self.trash_home;
        browser.ui_font = self.ui_font;
    }
}

impl KeptTab {
    fn new(path: PathBuf, like: &Browsing) -> Self {
        let mut here = Browsing::new(path);
        (here.hidden, here.list) = (like.hidden, like.list);
        KeptTab {
            here,
            page: None,
            recent_over_list: false,
        }
    }
}

impl Browser {
    /// The tabs not shown that were left in one of `places` go to `home`.
    pub(crate) fn leave_behind(&mut self, places: &[PathBuf]) {
        let home = self.home.clone();
        let behind = self.tabs.all.iter_mut();
        for kept in behind.filter_map(|tab| tab.kept.as_mut()) {
            let path = &kept.here.path;
            if places.iter().any(|place| path.starts_with(place)) {
                *kept = KeptTab::new(home.clone(), &kept.here);
            }
        }
    }

    /// Whether the strip of tabs shows: with more than one, and not at phone
    /// width, whose tabs are its pages.
    pub(crate) fn tabs_shown(&self) -> bool {
        self.tabs.count() > 1 && !self.phone
    }

    /// Takes the tab shown off the view, as it is.
    fn put_away(&mut self, w: &mut Window) -> KeptTab {
        self.close(w);
        self.leave_select();
        if self.here().recent {
            self.stop_recent_updates();
        }
        // Not listed yet, it's what it held until then, if that's its own.
        let page = match self.is_awaited() {
            true => self
                .arriving
                .take()
                .filter(|page| page.path == self.here().path),
            false => self.page_left(),
        };
        let mut here = std::mem::replace(&mut self.here, Browsing::new(PathBuf::new()));
        let left = std::mem::take(&mut here.scroll);
        here.restore_offset
            .get_or_insert_with(|| left.0.borrow().base_handle.offset_now());
        KeptTab {
            here,
            page,
            recent_over_list: self.recent_over_list,
        }
    }

    /// Nothing of the folder shown has been listed yet.
    fn is_awaited(&self) -> bool {
        self.listing && self.entries.is_empty()
    }

    /// What a new tab on `path` shows until that's listed, rather than
    /// nothing for a frame or two: the same folder from its top, or else what
    /// was there before. A phone or a share takes too long for that.
    fn held_for(&self, path: &Path) -> Option<Rc<DepartingDirectory>> {
        if self.is_awaited() {
            return self.arriving.clone();
        }
        let here = self.here();
        if here.recent || jellyfiche_core::watch::gvfs(path) {
            return None;
        }
        match here.path == path && here.query.is_empty() {
            true => Some(Rc::new(self.directory_from(0.))),
            false => self.page_left(),
        }
    }

    /// Shows a tab as it was left, its folder listed again.
    fn bring_out(&mut self, tab: KeptTab, cx: &mut Context<Self>) {
        self.here = tab.here;
        self.browse_root = false;
        self.browse_base = 0;
        self.list_over = false;
        self.at_start = false;
        self.page_slide = None;
        self.folder_left = None;
        self.last_activation = None;
        // The order may have been changed since, for this folder or all.
        let order = self
            .preferences
            .for_location(&self.here().path, self.viewing_trash());
        let recent = {
            let here = self.here_mut();
            (here.sort, here.reversed) = (order.key, order.reversed);
            std::mem::take(&mut here.recent)
        };
        self.reload(cx);
        self.change_watch();
        // Its files as they were, until they're listed.
        self.arriving = tab.page.filter(|_| !recent);
        let depth = self.arriving.as_ref().map_or(0., |page| page.depth);
        self.header_fade.retarget(header_edge(depth), false);
        if recent {
            self.enter_recent(tab.recent_over_list, cx);
        }
        cx.notify();
    }

    /// Shows the tab numbered `id`.
    pub(crate) fn show_tab(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tabs.position(id) else {
            return;
        };
        if let Some(mut tab) = self.tabs.all[index].kept.take() {
            if tab.page.is_none() {
                tab.page = self.held_for(&tab.here.path);
            }
            let left = self.put_away(w);
            let shown = std::mem::replace(&mut self.tabs.shown, index);
            self.tabs.all[shown].kept = Some(left);
            self.bring_out(tab, cx);
        }
    }

    /// Shows the tab `by` along from the one shown, round from either end
    /// to the other.
    pub(crate) fn step_tab(&mut self, by: isize, w: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.count() as isize;
        let to = (self.tabs.shown as isize + by).rem_euclid(count);
        self.show_tab(self.tabs.id(to as usize), w, cx);
        self.focus.focus(w);
    }

    /// Opens a tab on `path`, after the rest, and shows it unless it's to
    /// open `behind` the one shown.
    pub(crate) fn open_tab(
        &mut self,
        path: PathBuf,
        behind: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // At phone width there's no strip to reach it by.
        if self.phone {
            return;
        }
        let id = next_id();
        self.tabs.all.push(FolderTab {
            id,
            kept: Some(KeptTab::new(outside::reach(&path).into_owned(), &self.here)),
        });
        if !behind {
            self.show_tab(id, w, cx);
            self.focus.focus(w);
        }
        cx.notify();
    }

    /// Takes the tab numbered `id` out of the strip, unless it's the only
    /// one. Shown, the one after it takes its place, or the one before.
    fn take_tab(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) -> Option<KeptTab> {
        let index = self.tabs.position(id)?;
        if self.tabs.count() < 2 {
            return None;
        }
        if index == self.tabs.shown {
            let next = if index + 1 < self.tabs.count() {
                index + 1
            } else {
                index - 1
            };
            self.show_tab(self.tabs.id(next), w, cx);
        }
        let taken = self.tabs.all.remove(index);
        if self.tabs.shown > index {
            self.tabs.shown -= 1;
        }
        cx.notify();
        taken.kept
    }

    /// Closes the tab numbered `id`; what it was doing goes on.
    pub(crate) fn close_tab(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        self.take_tab(id, w, cx);
        self.focus.focus(w);
    }

    /// Puts `tab`, numbered `id`, at `index` in the strip, and shows it.
    fn put_tab(
        &mut self,
        id: u64,
        tab: KeptTab,
        index: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = index.min(self.tabs.count());
        if index <= self.tabs.shown {
            self.tabs.shown += 1;
        }
        let kept = Some(tab);
        self.tabs.all.insert(index, FolderTab { id, kept });
        self.show_tab(id, w, cx);
        self.focus.focus(w);
    }

    /// Takes the other side's tab, dropped here at `index`.
    fn adopt_tab(&mut self, id: u64, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(other) = self.other_pane() else {
            return;
        };
        if let Some(tab) = other.update(cx, |other, cx| other.take_tab(id, w, cx)) {
            self.put_tab(id, tab, index, w, cx);
        }
    }

    /// Opens split view with the tab numbered `id` on the second side.
    fn split_with(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        if self.phone || self.pane.is_some() || self.is_pane() {
            return;
        }
        let Some(tab) = self.take_tab(id, w, cx) else {
            return;
        };
        self.toggle_split(w, cx);
        if let Some(pane) = &self.pane {
            pane.update(cx, |pane, cx| {
                // In place of the folder it opened on.
                let own = pane.tabs.id(0);
                pane.put_tab(id, tab, 1, w, cx);
                pane.take_tab(own, w, cx);
            });
        }
    }

    /// Finds the phones and shares there are, and what the desktop keeps a
    /// record of, as every window does for itself.
    pub(crate) fn look_about(&mut self, cx: &mut Context<Self>) {
        self.refresh_shares(cx);
        self.watch_devices(cx);
        self.check_file_history(cx);
    }

    fn like(&self) -> Like {
        Like {
            preferences: self.preferences.clone(),
            settings_path: self.settings_path.clone(),
            gio: self.gio.clone(),
            recent: (
                self.recent_file.clone(),
                self.recent_sandboxes.clone(),
                self.recent_downloads.clone(),
            ),
            places: (self.drives.clone(), self.shares.clone()),
            trash_home: self.trash_home.clone(),
            ui_font: self.ui_font.clone(),
        }
    }

    /// Gives the tab numbered `id` a window of its own: `own`, which was
    /// opened for it. It has its own settings and Undo from then on, as one
    /// Jellyfiche beside another has.
    pub(crate) fn move_out(
        browser: &WeakEntity<Browser>,
        from: AnyWindowHandle,
        id: u64,
        own: &mut Window,
        cx: &mut App,
    ) {
        let taken = from.update(cx, |_, w, cx| {
            browser.update(cx, |s, cx| {
                let tab = s.take_tab(id, w, cx)?;
                Some((tab, s.like()))
            })
        });
        // Closed as it was let go: there's nothing to show.
        let Ok(Ok(Some((tab, like)))) = taken else {
            return own.remove_window();
        };
        own.replace_root(cx, |w, cx| {
            let path = tab.here.path.clone();
            let order = like.preferences.for_directory(&path);
            let initial = jobs::InitialScan::configured(&path, order, tab.here.hidden);
            let mut browser = Browser::with_scan(path, initial, w, cx);
            like.give(&mut browser);
            browser.look_about(cx);
            let first = browser.tabs.id(0);
            browser.put_tab(id, tab, 1, w, cx);
            browser.take_tab(first, w, cx);
            browser
        });
    }

    /// Takes over the tabs of a side that's closing, after its own, if it
    /// had several; a lone folder goes with its side. The number of the one
    /// it showed.
    pub(crate) fn keep_tabs(
        &mut self,
        pane: &Entity<Browser>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        pane.update(cx, |pane, _| {
            if pane.tabs.count() < 2 {
                return None;
            }
            let shown = pane.tabs.shown;
            let here = pane.here();
            let (path, scroll) = (here.path.clone(), here.scroll.clone());
            let (list, recent) = (here.list, here.recent);
            pane.tabs.all[shown].kept = Some(pane.put_away(w));
            // It's drawn as it was until it has slid out.
            let here = pane.here_mut();
            (here.path, here.scroll) = (path, scroll);
            (here.list, here.recent) = (list, recent);
            let id = pane.tabs.id(shown);
            self.tabs.all.append(&mut pane.tabs.all);
            pane.tabs = FolderTabs::default();
            Some(id)
        })
    }

    /// Moves a tab along the strip.
    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        // One may have closed since the strip was drawn.
        if from.max(to) >= self.tabs.count() {
            return;
        }
        let shown = self.tabs.id(self.tabs.shown);
        let tab = self.tabs.all.remove(from);
        self.tabs.all.insert(to, tab);
        self.tabs.shown = self.tabs.position(shown).unwrap_or(0);
        cx.notify();
    }

    /// What each tab is called, with its icon, and its number.
    fn tab_labels(&self) -> Vec<(u64, String, &'static str)> {
        self.tabs
            .all
            .iter()
            .map(|tab| {
                let here = tab.kept.as_ref().map_or(&self.here, |kept| &kept.here);
                if here.recent {
                    return (tab.id, "Recent".into(), "clock");
                }
                let icon = if here.path == self.home {
                    "house"
                } else if self.is_trash(&here.path) {
                    "trash-2"
                } else {
                    let place = self.places.iter().find(|place| place.path == here.path);
                    place.map_or("folder", |place| place.icon)
                };
                (tab.id, self.folder_title(&here.path), icon)
            })
            .collect()
    }

    pub(super) fn tab_icon(&self, id: u64) -> &'static str {
        let mut labels = self.tab_labels().into_iter();
        labels
            .find(|(tab, ..)| *tab == id)
            .map_or("folder", |(.., icon)| icon)
    }

    /// Every tab, to choose from.
    pub(super) fn tab_choices(&self) -> Vec<(String, Cmd)> {
        self.tab_labels()
            .into_iter()
            .map(|(id, label, _)| (label, Cmd::ShowTab(id)))
            .collect()
    }

    /// What this side's strip is called.
    fn tab_strip_id(&self) -> &'static str {
        if self.is_pane() {
            "pane-tabs"
        } else {
            "folder-tabs"
        }
    }

    /// The strip under the header, `width` points wide. It opens and closes by
    /// itself with the second tab.
    pub(super) fn tab_strip(
        &mut self,
        width: f32,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if self.phone {
            return None;
        }
        let style = cx.global::<skaera::widgets::Style>().clone();
        let labels = self.tab_labels();
        // By number: two clicks can come before the strip's drawn again, and
        // the second still means the tab it was on.
        let ids: Rc<[u64]> = labels.iter().map(|(id, ..)| *id).collect();
        let closing = ids.clone();
        let bar = labels
            .into_iter()
            .fold(
                TabBar::new(self.tab_strip_id(), &self.tabs.bar, width),
                |bar, (id, label, icon)| bar.tab(Tab::new(tab_name(id), label).icon(icon)),
            )
            .active(self.tabs.shown)
            .touch(self.touch)
            .below(SPACE_S)
            .label("Folders")
            .list_open(self.menu_button_open(LIST))
            .on_activate(cx.listener(move |s, index: &usize, w, cx| {
                s.show_tab(ids[*index], w, cx);
                s.focus.focus(w);
            }))
            .on_close(cx.listener(move |s, index: &usize, w, cx| {
                s.close_tab(closing[*index], w, cx);
            }))
            .on_move(
                cx.listener(|s, (from, to): &(usize, usize), _, cx| s.move_tab(*from, *to, cx)),
            )
            .on_adopt(cx.listener(|s, (tab, index): &(DraggedTab, usize), w, cx| {
                if let Some(id) = tab_number(tab) {
                    s.adopt_tab(id, *index, w, cx);
                }
            }))
            .on_detach(
                {
                    let browser = cx.entity().downgrade();
                    move |_, cx| {
                        let size = browser.read_with(cx, |s, _| s.preferences.window_size);
                        let size = size.ok().flatten().unwrap_or(crate::WINDOW_SIZE);
                        crate::window_options(size, cx)
                    }
                },
                {
                    let (browser, from) = (cx.entity().downgrade(), w.window_handle());
                    move |tab: &DraggedTab, own, cx| {
                        if let Some(id) = tab_number(tab) {
                            Browser::move_out(&browser, from, id, own, cx);
                        }
                    }
                },
            )
            .on_list({
                let browser = cx.entity().downgrade();
                move |w, cx| {
                    let _ = browser.update(cx, |s, cx| {
                        s.close(w);
                        s.tabs_menu(LIST, cx);
                    });
                }
            })
            .on_new({
                let browser = cx.entity().downgrade();
                move |w, cx| {
                    let _ = browser.update(cx, |s, cx| s.dispatch(Cmd::NewTab, w, cx));
                }
            })
            .build_with(&style, |part, el| {
                let id: ElementId = match part {
                    TabPart::Tab(index) => tab_name(self.tabs.id(index)).into(),
                    TabPart::List => LIST.into(),
                    TabPart::New => "tabs-new".into(),
                };
                let radius = match part {
                    TabPart::Tab(_) => skaera::widgets::style::radius::TAB,
                    _ => skaera::widgets::style::radius::HIGHLIGHT,
                };
                let el = el.when(part == TabPart::List, |el| el.child(self.menu_place(LIST)));
                self.ring.control(el, id, radius, cx)
            });
        // The side not in use dims its tabs, as its location.
        let opacity = if self.pane_in_use(cx) { 1. } else { 0.5 };
        Some(div().flex_none().opacity(opacity).child(bar))
    }

    /// How far under the window's top what's under the header and the strip
    /// begins: they take a drop of their own.
    fn under_strip(&self) -> f32 {
        let strip = control_height(self.touch) + SPACE_S;
        header_height(self.touch) + if self.tabs_shown() { strip } else { 0. }
    }

    /// The page makes a little room at its end as soon as a tab is off the
    /// strip, and the other side's whole half, `half` wide, once the tab is
    /// over it. Let go there, it keeps that until split view, `shown` wide so
    /// far and `opening` still, has opened over it.
    pub(super) fn make_tab_room(
        &mut self,
        half: f32,
        shown: f32,
        opening: bool,
        w: &Window,
        cx: &App,
    ) {
        let split = self.pane.is_some() || self.is_pane();
        let out = !split && !self.phone && self.tabs.bar.is_out(cx);
        let at = w.mouse_position();
        let inset = w.client_inset().unwrap_or_default();
        let end = w.viewport_size().width - inset;
        // Once over it, it isn't left again by a hair.
        let near = if self.tab_room.over { TAB_LEAVES } else { 0. };
        self.tab_room.over = out
            && at.y > inset + px(self.under_strip())
            && at.x > end - px(half + near)
            && at.x < end;
        if split {
            if !opening {
                self.tab_room = TabRoom::default();
            }
        } else {
            let to = match (out, self.tab_room.over) {
                (_, true) => 1.,
                (true, false) => (TAB_ROOM / half.max(1.)).min(1.),
                (false, false) => 0.,
            };
            self.tab_room.open.head_for(to, self.animations);
        }
        let (open, moving) = self.tab_room.open.sample(motion::now());
        if moving {
            skaera::widgets::motion::next_frame(w);
        }
        self.tab_room.taken = ((half * open.clamp(0., 1.)).floor() - shown).max(0.);
    }

    /// While a tab is dragged: where letting it go puts it on the other
    /// side, or opens split view with it there.
    pub(super) fn tab_drop(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.phone || !cx.is_dragging::<DraggedTab>() {
            return None;
        }
        let split = self.pane.is_some() || self.is_pane();
        let own = self.tab_strip_id();
        let wash = tab_drop_wash(cx.global::<skaera::widgets::Style>());
        let over = self.tab_room.over;
        let place = div()
            .id("tab-drop")
            .debug_selector(move || format!("{own}-drop"))
            .absolute()
            .inset_0()
            // The files under it don't light up as the tab goes over them.
            .occlude()
            .rounded(px(skaera::widgets::style::radius::TAB))
            .can_drop(move |dragged, _, _| {
                dragged
                    .downcast_ref::<DraggedTab>()
                    .is_some_and(|tab| (tab.bar != own) == split && (split || over))
            })
            .when(split, |place| {
                place.drag_over::<DraggedTab>(move |place, _, _, _| place.bg(wash))
            })
            .on_drop(cx.listener(move |s, tab: &DraggedTab, w, cx| {
                let Some(id) = tab_number(tab) else {
                    return;
                };
                if split {
                    s.adopt_tab(id, usize::MAX, w, cx);
                } else {
                    s.split_with(id, w, cx);
                }
            }));
        Some(
            div()
                .absolute()
                .inset_0()
                .top(px(self.under_strip()))
                .child(place),
        )
    }
}

/// How much room the page makes for a tab that's off the strip, and how far
/// back from the other side's half the tab goes before that closes again.
const TAB_ROOM: f32 = 50.;
const TAB_LEAVES: f32 = 30.;

/// The room the page makes at its end for a tab that's dragged off the strip,
/// where split view will open with it (`Browser::make_tab_room`).
pub(crate) struct TabRoom {
    /// How much of the half it has.
    open: skaera::widgets::motion::Glide,
    /// The tab is over that half: let go, it opens split view.
    over: bool,
    /// How much narrower the page is for it, in points.
    pub(crate) taken: f32,
}

impl TabRoom {
    /// What fills the room, laid over the page's end: that split view opens
    /// there.
    pub(super) fn panel(&self) -> Option<Div> {
        let wide = self.taken - MARGIN;
        let style = skaera::widgets::Style::current();
        let accent = style.accent;
        (wide > 0.).then(|| {
            div()
                .debug_selector(|| "tab-room".into())
                .absolute()
                .top_0()
                .bottom(px(MARGIN))
                .right(px(MARGIN))
                .w(px(wide))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(px(skaera::widgets::style::radius::TAB))
                .bg(tab_drop_wash(&style))
                .border_1()
                .border_color(accent)
                .child(icon("split-view", 24.).text_color(accent))
        })
    }
}

impl Default for TabRoom {
    fn default() -> TabRoom {
        TabRoom {
            open: skaera::widgets::motion::Glide::page(0.),
            over: false,
            taken: 0.,
        }
    }
}

/// A tab's name in the strip, from its number, and back.
pub(crate) fn tab_name(id: u64) -> SharedString {
    format!("tab-{id}").into()
}

fn tab_number(tab: &DraggedTab) -> Option<u64> {
    tab.tab.name.strip_prefix("tab-")?.parse().ok()
}

fn tab_drop_wash(style: &skaera::widgets::Style) -> Hsla {
    style
        .accent
        .opacity(if style.high_contrast { 0.32 } else { 0.16 })
}

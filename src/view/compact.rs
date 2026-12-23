//! The window at phone width: a stack of pages, as a phone's file app has.
//! Two tabs along the bottom, Recent and Browse; Browse starts on a page
//! listing the places, and a folder opened from it fills the window, with a
//! back button, its name centred in the header, and a field to search it.
use super::*;
use skaera::widgets::navigation::{PageTransition, back_button, page_title};
use skaera::widgets::{NavigationPage, NavigationView, ViewSwitcherBar, ViewSwitcherItem};

/// The page a slide leaves: drawn from what it showed, as it was.
pub(crate) enum OldPage {
    /// Browse's list of places.
    Browse,
    /// A folder: its title and the files that were in view.
    Folder {
        snapshot: Box<crate::DepartingDirectory>,
        title: String,
    },
}

/// At phone width, a page coming in as a phone's do: going in, it slides
/// across the window from the right over the page before, which drifts a
/// little way left and fades under it; going back, the page on top slides
/// away to the right, uncovering the one before. Changing tabs, the page
/// fades in where it is.
pub(crate) struct PageSlide {
    start: std::time::Instant,
    /// 1 going in, -1 going back, 0 changing tabs.
    side: f32,
    old: Option<OldPage>,
}
impl PageSlide {
    /// Whether the page it replaces was a folder's, which has the header's
    /// sort button too.
    pub(crate) fn leaves_a_folder(&self) -> bool {
        matches!(self.old, Some(OldPage::Folder { .. }))
    }
    pub(crate) fn new(side: f32, old: Option<OldPage>) -> Self {
        Self {
            start: crate::motion::now(),
            side,
            old,
        }
    }
}

/// The room Cancel takes beside the search field, with the gap before it.
const CANCEL_WIDTH: f32 = 84.;

/// A page's search field while no search is open: Skaera's `SearchEntry`
/// drawn as it stands, saying what it searches ("Search Downloads"). A tap
/// on it opens search, typed in the field that takes its place. The page a
/// slide leaves keeps one of its own, with its own folder's name.
pub(crate) struct RestSearch {
    field: Entity<TextInput>,
    title: std::cell::RefCell<String>,
}
impl RestSearch {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self {
            field: cx.new(|cx| TextInput::new("", "", cx)),
            title: Default::default(),
        }
    }
}

impl Browser {
    /// Whether the window lays out as a phone's: narrow, and not split.
    pub(crate) fn phone_layout(&self, width: f32) -> bool {
        !self.is_pane() && self.pane.is_none() && width < SIDEBAR_WINDOW
    }

    /// The page's large title: Browse, Recent, or the folder shown.
    pub(crate) fn page_title(&self) -> String {
        if self.here().recent {
            return "Recent".into();
        }
        if self.browse_root {
            return "Browse".into();
        }
        self.folder_title(&self.here().path)
    }

    /// A folder's name as a page's title.
    pub(super) fn folder_title(&self, path: &Path) -> String {
        if *path == self.home {
            return "Home".into();
        }
        if path.as_os_str() == "/" {
            return "Filesystem".into();
        }
        if let Some(d) = self
            .drives
            .iter()
            .find(|d| d.mount.as_deref() == Some(path))
        {
            return d.name.clone();
        }
        path.file_name()
            .map_or_else(|| label(path.as_os_str()), label)
    }

    /// Where the back button goes, and what it says: the folder before,
    /// back in history, or Browse once the folder was opened from it (or
    /// from Recent: back never leads to Recent).
    /// None on Browse and Recent, which are where a tab starts.
    pub(crate) fn page_back(&self) -> Option<(String, Cmd)> {
        if self.browse_root || self.here().recent {
            return None;
        }
        let history = &self.here().history;
        // Opened from Browse's list, or from Recent, back goes to the list:
        // Browse's pages never lead back to Recent, which has its own tab.
        let Some(last) = history
            .previous()
            .filter(|last| history.back_len() > self.browse_base && !last.location.recent)
            .map(|visit| &visit.location)
        else {
            return Some(("Browse".into(), Cmd::BrowseRoot));
        };
        let name = if last.path == self.home {
            "Home".into()
        } else {
            last.path
                .file_name()
                .map_or_else(|| label(last.path.as_os_str()), label)
        };
        Some((name, Cmd::Back))
    }

    /// How far the page coming in has come, eased, or None once it's in.
    pub(super) fn page_progress(&mut self, w: &mut Window) -> Option<f32> {
        let slide = self.page_slide.as_ref().filter(|_| self.phone)?;
        let (progress, moving) = skaera::widgets::motion::page_progress(slide.start);
        if !moving {
            self.page_slide = None;
            return None;
        }
        w.request_animation_frame();
        Some(progress)
    }

    /// The pages under the header, on the shared navigation view: the one
    /// shown, `page`, and while one is coming in, the one it replaces,
    /// each moving as libadwaita's pages do (a page going in slides over
    /// the one before, which drifts back and dims; going back, it slides
    /// off; changing tabs, the page fades in where it is). Aera times the
    /// move itself (`page_slide`), and draws the page left from what it
    /// showed. Clipped to the window, so nothing slides past its edges.
    pub(super) fn page_stack(
        &self,
        page: Div,
        progress: Option<f32>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let layer = |content: Div| {
            div()
                .size_full()
                .px(px(MARGIN))
                .flex()
                .flex_col()
                .bg(rgb(MAIN()))
                .child(content.flex_1().min_h_0())
        };
        let slide = progress.zip(self.page_slide.as_ref());
        let transition = slide.map(|(progress, slide)| PageTransition {
            side: slide.side,
            progress,
        });
        // Changing tabs, the page fades in alone.
        let leaving = slide
            .and_then(|(_, slide)| slide.old.as_ref().filter(|_| slide.side != 0.))
            .map(|old| layer(self.old_page(old, w, cx)));
        let view = NavigationView::new("page")
            .page(
                NavigationPage::new("page", "")
                    .no_header()
                    .content(layer(page)),
            )
            .transition(transition);
        div()
            .debug_selector(|| "page-stack".into())
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(-MARGIN))
            .overflow_hidden()
            .child(match leaving {
                Some(old) => view.leaving(old),
                None => view,
            })
    }

    /// The page a slide leaves, as it was: its search field and what it
    /// showed. Its title is the header's, which doesn't move.
    pub(super) fn old_page(&self, old: &OldPage, w: &mut Window, cx: &mut Context<Self>) -> Div {
        match old {
            OldPage::Browse => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    // Scrolled to where it was.
                    self.browse_sections(cx)
                        .flex_none()
                        .relative()
                        .top(self.browse_scroll.handle.offset().y),
                ),
            OldPage::Folder { snapshot, title } => div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .mb(px(SPACE_S))
                        .child(self.search_look(title, true, cx)),
                )
                .child(self.departing_page(snapshot, w, cx)),
        }
    }

    /// The header's buttons at phone width: back on the left, sort and the
    /// menu on the right, the window's own buttons at either end.
    pub(super) fn phone_bar(
        &mut self,
        mut bar: Stateful<Div>,
        caps: &WindowControls,
        csd: bool,
        alpha: f32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // In selection mode the header is the mode's: done, the count and
        // Select all, as a phone's file app has it.
        if self.select {
            if csd {
                bar = bar.children(self.csd_buttons(false, caps, w, cx));
            }
            bar = bar.child(self.selection_header(cx));
            if csd {
                bar = bar.children(self.csd_buttons(true, caps, w, cx));
            }
            return bar;
        }
        // As Skaera's header bar: the two sides share the room the title
        // leaves equally, so the title sits on the bar's middle whatever is
        // at either end (centred in what was left, it sat to one side).
        let mut start: Vec<AnyElement> = Vec::new();
        let mut end: Vec<AnyElement> = Vec::new();
        if csd {
            start.extend(self.csd_buttons(false, caps, w, cx));
        }
        if let Some((_, cmd)) = self.page_back() {
            start.push(
                self.page_back_button(cmd, cx)
                    .opacity(alpha)
                    .into_any_element(),
            );
        }
        if !self.browse_root && !self.here().recent {
            // On both pages, folder to folder, it stays as it is: it fades
            // only coming in from a page without it, such as Browse's list.
            // Faded with the slide, it blinked though it never changed.
            end.push(
                div()
                    .opacity(self.sort_opacity(alpha))
                    .child(self.control("sort", "arrow-down-up", None, Cmd::SortMenu, cx))
                    .into_any_element(),
            );
        }
        // The main menu (☰) is the places page's, as the sidebar's header
        // has it where the sidebar shows.
        if self.browse_root {
            end.push(self.control("actions", "open-menu", None, Cmd::Menu, cx));
        }
        if csd {
            end.extend(self.csd_buttons(true, caps, w, cx));
        }
        let style = cx.global::<skaera::widgets::Style>().clone();
        // Never narrower than what's in them: a long title is what gives way.
        let side = || div().flex_1().h_full().flex().items_center();
        bar.child(side().children(start))
            .child(
                // The page's name; the header around it moves the window.
                div()
                    .id("phone-drag")
                    .debug_selector(|| "phone-drag".into())
                    .flex_shrink()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(page_title("page-title", self.page_title(), &style)),
            )
            .child(side().justify_end().children(end))
    }

    /// How much the header's sort button shows while a page slides in,
    /// `alpha` of the way: fully, when the page it replaces had one too.
    pub(crate) fn sort_opacity(&self, alpha: f32) -> f32 {
        if self
            .page_slide
            .as_ref()
            .is_some_and(PageSlide::leaves_a_folder)
        {
            1.
        } else {
            alpha
        }
    }

    /// Back: an icon alone, as every page's header has it (the shared
    /// navigation view's), named "Back" for screen readers. A press on it
    /// can also start a window move, as on any header control.
    fn page_back_button(&self, cmd: Cmd, cx: &mut Context<Self>) -> Stateful<Div> {
        let style = cx.global::<skaera::widgets::Style>().clone();
        back_button(
            "page-back",
            Some(&self.ring),
            "chevron-left",
            self.touch,
            &style,
            cx,
        )
        .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            if e.is_keyboard() || !super::moved_click(e) {
                s.dispatch(cmd.clone(), w, cx)
            }
        }))
    }

    /// The search field's look at rest, with its folder's name: `leaving`,
    /// on the page a slide leaves.
    fn search_look(&self, title: &str, leaving: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let rest = &self.rest_search[usize::from(leaving)];
        if *rest.title.borrow() != title {
            *rest.title.borrow_mut() = title.to_owned();
            let placeholder = format!("Search {title}");
            rest.field
                .update(cx, |field, cx| field.set_placeholder(placeholder, cx));
        }
        let style = cx.global::<skaera::widgets::Style>().clone();
        SearchEntry::new("page-search-rest", rest.field.clone())
            .passive(true)
            .touch(self.touch)
            .build(&style, cx)
    }

    /// How far search has opened at phone width, 0 to 1, easing as the
    /// file view's search row does.
    pub(super) fn phone_search_progress(&mut self, w: &mut Window) -> f32 {
        let searching = matches!(self.surface, Some(Surface::Search));
        self.search_reveal
            .retarget(if searching { 1. } else { 0. }, self.animations);
        let (open, moving) = self.search_reveal.sample();
        if moving {
            w.request_animation_frame();
        }
        open
    }

    /// The folder's search field. Tapped, it's where the search is typed,
    /// in place: the title above folds away and Cancel slides in beside it,
    /// as a phone's search does. Results take the page under it.
    pub(super) fn page_search_field(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let open = self.phone_search_progress(w);
        let searching = matches!(self.surface, Some(Surface::Search));
        let typing = self.field.clone().filter(|_| searching);
        let title = self.page_title();
        let field = match typing {
            Some(field) => {
                let style = cx.global::<skaera::widgets::Style>().clone();
                div()
                    .debug_selector(|| "page-search".into())
                    .flex_none()
                    .child(
                        div().debug_selector(|| "search-input".into()).child(
                            SearchEntry::new("search-entry", field)
                                .touch(self.touch)
                                .focus_ring(&self.ring)
                                .build(&style, cx),
                        ),
                    )
                    .into_any_element()
            }
            None => div()
                .id("page-search")
                .debug_selector(|| "page-search".into())
                .role(skaera::Role::Button)
                .aria_label(format!("Search {title}"))
                .map(|el| {
                    self.ring
                        .control(el, "page-search".into(), RADIUS_CONTROL, cx)
                })
                .flex_none()
                .child(self.search_look(&title, false, cx))
                .on_click(cx.listener(|s, _: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    s.dispatch(Cmd::Search, w, cx)
                }))
                .into_any_element(),
        };
        let style = cx.global::<skaera::widgets::Style>().clone();
        let cancel = skaera::widgets::Button::new("search-cancel")
            .flat()
            .size(skaera::widgets::ButtonSize::Medium)
            .label("Cancel")
            .touch(self.touch)
            .on_click(cx.listener(|s, _: &ClickEvent, w, cx| {
                cx.stop_propagation();
                s.dispatch(Cmd::Close, w, cx)
            }))
            .build(&style)
            .debug_selector(|| "search-cancel".into());
        div()
            .flex_none()
            .mb(px(SPACE_S))
            .flex()
            .items_center()
            .child(div().flex_1().min_w_0().child(field))
            // Cancel slides in from the side, taking its room as it comes.
            .child(
                div()
                    .flex_none()
                    .w(px(CANCEL_WIDTH * open))
                    .overflow_hidden()
                    .opacity(open)
                    .flex()
                    .justify_end()
                    .when(open > 0., |el| el.child(cancel)),
            )
    }

    /// Browse's first page: the places, as the sidebar lists them, the
    /// same rows in the same sections; Recent has its own tab. Scrolled, it
    /// passes under the header with the edge every header has (`page_view`).
    pub(super) fn browse_page(&self, cx: &mut Context<Self>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .mx(px(-MARGIN))
            .child(
                self.browse_scroll
                    .attach(div().id("browse-page"))
                    .debug_selector(|| "browse-page".into())
                    .flex_1()
                    .min_h_0()
                    .px(px(MARGIN))
                    .pb(px(SPACE_L))
                    .child(self.browse_sections(cx)),
            )
            // In the margin at the window's edge, as Recent's is.
            .children(self.browse_scroll.scrollbar(0., "browse-scrollbar"))
    }

    /// Browse's places, as the sidebar lists them, the same rows in the same
    /// sections; the filesystem and each drive show their free space at
    /// their end, or that they aren't mounted.
    pub(super) fn browse_sections(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let free = |path: &Path| {
            self.browse_free
                .get(path)
                .map(|bytes| format!("{} free", crate::properties::human_size(*bytes)))
        };
        self.place_list(false, &free, cx)
    }

    /// Measures, in the background, the free space Browse shows for the
    /// filesystem and each mounted drive, again whenever they change. Network
    /// shares are left out: they can be slow to answer.
    pub(super) fn measure_free_space(&mut self, cx: &mut Context<Self>) {
        let mut wanted = vec![std::path::PathBuf::from("/")];
        wanted.extend(self.drives.iter().filter_map(|d| d.mount.clone()));
        if wanted == self.browse_free_for {
            return;
        }
        self.browse_free_for = wanted.clone();
        self.browse_free_task = Some(cx.spawn(async move |this, cx| {
            let measured = cx
                .background_executor()
                .spawn(async move {
                    wanted
                        .into_iter()
                        .filter_map(|p| Some((p.clone(), crate::properties::space(&p).ok()?.free)))
                        .collect::<HashMap<_, _>>()
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.browse_free = measured;
                cx.notify();
            });
        }));
    }

    /// The scroll of the page shown: Browse's, Recent's, the search
    /// results' or the folder's.
    pub(super) fn page_scroll(&self) -> skaera::ScrollHandle {
        if self.browse_root && !self.here().recent && self.phone {
            self.browse_scroll.handle.clone()
        } else if self.here().recent {
            self.recent_scroll.handle.clone()
        } else {
            self.shown_scroll()
        }
    }

    /// How strong the header's edge over the page shown is, easing toward
    /// how far it has scrolled under it, as every header's edge does.
    /// Browse keeps its own fade.
    pub(super) fn page_edge(&mut self, w: &mut Window) -> f32 {
        // A folder a swipe brought is where it was left before it's listed.
        let depth = match &self.arriving {
            Some(left) if self.listing && self.entries.is_empty() => left.depth,
            _ => -f32::from(self.page_scroll().offset().y),
        };
        let browse = self.phone && self.browse_root && !self.here().recent;
        let mut browse_edge = self.browse_edge.borrow_mut();
        let fade = if browse {
            &mut *browse_edge
        } else {
            &mut self.header_fade
        };
        fade.retarget(header_edge(depth), self.animations);
        let (strength, moving) = fade.sample();
        if moving {
            w.request_animation_frame();
        }
        strength
    }

    /// How strong the edge along the tab bar's top is: easing in and out
    /// as the header's does, while the page shown runs on beneath.
    pub(super) fn tab_bar_edge(&self, w: &mut Window) -> f32 {
        let handle = self.page_scroll();
        let below = f32::from(handle.max_offset().height) + f32::from(handle.offset().y);
        let mut fade = self.tab_edge.borrow_mut();
        fade.retarget(header_edge(below), self.animations);
        let (strength, moving) = fade.sample();
        if moving {
            w.request_animation_frame();
        }
        strength
    }

    /// The tabs along the window's bottom, Recent and Browse, on the page's
    /// colour: the one shown is a selected control, as the sidebar marks
    /// where you are. With the page running on under it, the header's edge
    /// shows along its top (`tab_bar_edge`, cast by the phone's page view).
    pub(super) fn tab_bar(&self, corner: Pixels, cx: &mut Context<Self>) -> Stateful<Div> {
        let recent = self.here().recent;
        // In selection mode the tabs give way to the actions on what's
        // picked, in their place rather than over the files.
        let actions = if self.select {
            self.selection_actions(true, cx)
        } else {
            Vec::new()
        };
        // Recent (where it shows) and Browse, on the shared view switcher's
        // bar: the one shown filled where it is.
        let tabs: Vec<(&'static str, &'static str, &'static str, Cmd)> = [
            ("tab-recent", "clock", "Recent", Cmd::ShowRecent),
            ("tab-browse", "folder", "Browse", Cmd::BrowseTab),
        ]
        .into_iter()
        .filter(|(id, ..)| *id != "tab-recent" || self.recent_shown())
        .collect();
        let active = tabs
            .iter()
            .position(|(id, ..)| (*id == "tab-recent") == recent)
            .unwrap_or(0);
        let switcher = (!self.select).then(|| {
            let style = cx.global::<skaera::widgets::Style>().clone();
            let ids: Vec<&'static str> = tabs.iter().map(|(id, ..)| *id).collect();
            let commands: Vec<Cmd> = tabs.iter().map(|(.., cmd)| cmd.clone()).collect();
            tabs.iter()
                .fold(
                    ViewSwitcherBar::new("tab-switcher")
                        .label("Views")
                        .touch(self.touch),
                    |bar, (id, symbol, name, _)| {
                        bar.item(ViewSwitcherItem::new(*id, *name).icon(*symbol))
                    },
                )
                .active(active)
                .on_activate(cx.listener(move |s, index: &usize, w, cx| {
                    if let Some(cmd) = commands.get(*index) {
                        s.dispatch(cmd.clone(), w, cx)
                    }
                }))
                .build_with(&style, |index, tab| {
                    let id = ids[index];
                    tab.debug_selector(move || id.into())
                })
        });
        div()
            .id("tab-bar")
            .debug_selector(|| "tab-bar".into())
            .flex_none()
            .h(px(header_height(self.touch)))
            .mx(px(-MARGIN))
            // The tabs keep their own room, the same on every side.
            .when(self.select, |bar| bar.px(px(MARGIN)))
            .flex()
            .items_center()
            .gap(px(SPACE_S))
            .relative()
            .bg(rgb(MAIN()))
            .rounded_b(corner)
            .children(actions)
            .children(switcher)
    }
}

//! The folder left behind while navigation slides to the next, and swiping
//! back to one.
use super::*;
use skaera::widgets::navigation::{PageTransition, is_back_key, is_forward_key};
use skaera::widgets::{NavigationPage, NavigationView};
use std::rc::Rc;

impl Browser {
    /// The folder shown, as it is now.
    pub(crate) fn capture_directory(&self) -> DepartingDirectory {
        let mut left = self.directory_in_view();
        left.previews = previews_of(&left.entries, |name| {
            self.previews.get(name.as_os_str()).cloned()
        });
        left
    }

    /// The folder being left, for its place in the history: without its
    /// pictures, which the preview cache may free meanwhile. None from
    /// Recent, which isn't a folder.
    pub(crate) fn page_left(&self) -> Option<Rc<DepartingDirectory>> {
        (!self.here().recent).then(|| Rc::new(self.directory_in_view()))
    }

    /// A folder from the history, with those of its pictures still kept,
    /// laid out as the view is now.
    pub(super) fn directory_returning(&self, left: &DepartingDirectory) -> DepartingDirectory {
        let mut left = left.clone();
        left.previews = previews_of(&left.entries, |name| {
            let path = left.path.join(name);
            if let Some(kept) = self.resident.get(&path) {
                return Some(kept.preview.clone());
            }
            // One on the tray of the folder shown now is in use there.
            let shown = path.strip_prefix(&self.preview_dir).ok()?;
            self.previews.get(shown.as_os_str()).cloned()
        });
        // Nothing's chosen in a folder gone back to.
        left.selected.clear();
        let width = f32::from(
            self.here()
                .scroll
                .0
                .borrow()
                .base_handle
                .bounds()
                .size
                .width,
        );
        let (cols, list) = (self.cols.max(1), self.here().list);
        if (left.cols, left.list) != (cols, list) {
            // Its rows are others by now: from the first that was in view.
            left.top = 0.;
        }
        (left.cols, left.list) = (cols, list);
        if width > 0. {
            left.width = width;
        }
        left
    }

    /// Whether there's a page to swipe back to, and one forward: where the
    /// back button leads, and Forward.
    fn swipes_to(&self) -> (bool, bool) {
        // Dragging, choosing or typing, the page stays.
        if self.surface.is_some() || self.select || self.band.is_some() || self.drag_files.is_some()
        {
            return (false, false);
        }
        let history = &self.here().history;
        if !self.phone {
            return (history.previous().is_some(), history.next().is_some());
        }
        let forward = if self.browse_root {
            self.list_over
        } else {
            !self.here().recent && history.next().is_some()
        };
        (self.page_back().is_some(), forward)
    }

    /// What tells the page shown from others, for a swipe to know it's come
    /// to another.
    pub(super) fn page_tag(&self) -> String {
        if self.here().recent {
            "recent".into()
        } else if self.phone && self.browse_root {
            "browse".into()
        } else {
            format!("folder-{}", self.here().path.display())
        }
    }

    /// A swipe went all the way, forward or back: the page is in its place
    /// already, so it doesn't slide in.
    fn swiped_to(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let history = &self.here().history;
        let visit = if forward {
            history.next()
        } else {
            history.previous()
        };
        let page = visit.and_then(|visit| visit.restore.page.clone());
        self.page_slide = None;
        self.slide_held = true;
        self.dispatch(if forward { Cmd::Forward } else { Cmd::Back }, w, cx);
        self.slide_held = false;
        self.arriving = page.filter(|page| page.path == self.here().path && !self.here().recent);
        // Its header's edge came with it.
        if let Some(page) = &self.arriving {
            self.header_fade.retarget(header_edge(page.depth), false);
        }
    }

    /// Where a swipe under way leads, and how much of the way there it is.
    pub(crate) fn swiping_to(&self) -> Option<(&HistoryLocation, f32)> {
        let (back, forward) = self.swipes_to();
        let history = &self.here().history;
        let (uncovered, covered) = (self.swipe.uncovered(), self.swipe.covered());
        if back && uncovered > 0. {
            Some((&history.previous()?.location, uncovered))
        } else if forward && covered > 0. {
            Some((&history.next()?.location, covered))
        } else {
            None
        }
    }

    /// `page`, header and all, which a swipe takes back and forward: the page
    /// before under it, and the one after coming in over it. At phone width,
    /// gone to by a tap, it slides the same way over the page before, or
    /// that off it (`slide`).
    pub(super) fn swiped(
        &mut self,
        page: Div,
        slide: Option<PageTransition>,
        room: HeaderRoom,
        corner: Pixels,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let leaving = slide.and_then(|_| self.page_leaving(room, corner, w, cx));
        let (back, forward) = self.swipes_to();
        let under = (back && self.swipe.uncovered() > 0.)
            .then(|| self.page_elsewhere(false, room, corner, w, cx));
        let over = (forward && self.swipe.covered() > 0.)
            .then(|| self.page_elsewhere(true, room, corner, w, cx));
        let to = |forward: bool| {
            let browser = cx.weak_entity();
            move |w: &mut Window, cx: &mut App| {
                let _ = browser.update(cx, |s, cx| s.swiped_to(forward, w, cx));
            }
        };
        let page_of =
            |tag: String, page: Div| NavigationPage::new(tag, "").no_header().content(page);
        let view = NavigationView::new("swiped")
            .page(page_of(self.page_tag(), page))
            .transition(slide)
            .when_some(leaving, |view, page| view.leaving(page))
            .swipe(&self.swipe)
            .forward_follows(true)
            .pop_on_escape(false)
            .depth(usize::from(back))
            .when(back, |view| view.on_pop(to(false)))
            .when(forward, |view| view.on_forward(to(true)))
            .when_some(under, |view, page| {
                view.under(page_of("under".into(), page))
            })
            .when_some(over, |view, page| view.over(page_of("over".into(), page)));
        // The window's corners the page reaches. At phone width the tabs have
        // the lower ones.
        let start = self.page_corner_left;
        let foot = |corner| if self.phone { px(0.) } else { corner };
        div()
            .debug_selector(|| "swiped-page".into())
            .flex_1()
            .min_h_0()
            .mx(px(-MARGIN))
            .overflow_hidden()
            .rounded_tl(start)
            .rounded_tr(corner)
            .rounded_bl(foot(start))
            .rounded_br(foot(corner))
            // The keys for back and forward are Jellyfiche's own, as anywhere in
            // the window: the view's are for its swipes.
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if s.surface.is_none()
                    && (is_back_key(&e.keystroke) || is_forward_key(&e.keystroke))
                {
                    s.key(e, w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(view)
    }

    /// The page back leads to, or `forward`, as it was left: its header, and
    /// its files as they were; Recent, as it last listed them, until it's
    /// there and reads them again.
    fn page_elsewhere(
        &mut self,
        forward: bool,
        room: HeaderRoom,
        corner: Pixels,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let on_list = self.phone && self.browse_root;
        let to_list =
            !forward && matches!(self.page_back(), Some((_, Cmd::BrowseRoot))) && self.phone;
        let here = self.here();
        let visit = if forward {
            here.history.next()
        } else {
            here.history.previous()
        };
        // Browse's list is over the folder it was gone back to from.
        let (location, left) = match visit.filter(|_| !on_list && !to_list) {
            Some(visit) => (
                visit.location.clone(),
                visit
                    .restore
                    .page
                    .clone()
                    .filter(|_| !visit.location.recent),
            ),
            None => {
                let location = HistoryLocation {
                    path: here.path.clone(),
                    recent: false,
                };
                (location, self.page_left().filter(|_| !to_list))
            }
        };
        let left = left.map(|left| self.directory_returning(&left));
        let to_recent = location.recent;
        // Drawn as if there already.
        let tab = self.here_mut();
        let path = std::mem::replace(&mut tab.path, location.path);
        let recent = std::mem::replace(&mut tab.recent, location.recent);
        let browse_root = std::mem::replace(&mut self.browse_root, to_list);
        self.stepped = (!on_list && !to_list).then_some(forward);
        // Its controls are called what those of the page shown are. With a
        // ring of its own, the focus stays on those.
        let ring = std::mem::take(&mut self.ring);
        let header = self.header(room, 1., w, cx);
        let page = if self.phone {
            let page = match left {
                _ if to_list => self.old_page(&OldPage::Browse, corner, w, cx),
                Some(left) => {
                    let title = self.folder_title(&left.path);
                    let snapshot = Box::new(left);
                    self.old_page(&OldPage::Folder { snapshot, title }, corner, w, cx)
                }
                None if to_recent => self.old_page(&OldPage::Recent, corner, w, cx),
                None => div().into_any_element(),
            };
            page_layer().child(header).child(page)
        } else {
            let over = header.children(self.empty_trash_row(cx));
            let edge = if to_recent {
                scrolled_edge(&self.recent_scroll.handle)
            } else {
                left.as_ref().map_or(0., |left| header_edge(left.depth))
            };
            let titles = left.as_ref().is_some_and(|left| left.list);
            let files = left.map(|left| self.departing_page(&left, w, cx));
            let pages = if to_recent {
                self.recent_page(true, corner, cx)
            } else {
                let content = div().id("elsewhere").flex().flex_col().children(files);
                self.directory_pages(content, corner)
            };
            page_layer().child(page_frame(over, pages, &TabRoom::default(), edge, titles))
        };
        self.ring = ring;
        self.browse_root = browse_root;
        self.stepped = None;
        let tab = self.here_mut();
        (tab.path, tab.recent) = (path, recent);
        page
    }

    /// A folder left behind in the room its files had, under the list's
    /// column titles if it's a list.
    pub(super) fn departing_page(
        &self,
        old: &DepartingDirectory,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let titles = (old.list && !old.entries.is_empty()).then(|| self.list_header(old.order, cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(titles)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.departing_directory_view(old, w, cx))
                    // An empty folder's message comes and goes with it.
                    .children(old.nothing.clone().map(|nothing| {
                        div()
                            .absolute()
                            .inset_0()
                            .child(self.nothing_page("departing-message", nothing))
                    })),
            )
    }

    /// The files in view, without their pictures.
    fn directory_in_view(&self) -> DepartingDirectory {
        let scroll = self.here().scroll.0.borrow().base_handle.clone();
        self.directory_from(f32::from(scroll.offset_now().y))
    }

    /// The files that would be in view scrolled to `offset`, without their
    /// pictures.
    pub(super) fn directory_from(&self, offset: f32) -> DepartingDirectory {
        let scroll = self.here().scroll.0.borrow().base_handle.clone();
        let cols = self.cols.max(1);
        let pitch = self.row_pitch();
        let first = ((-offset).max(0.) / pitch).floor() as usize;
        let count = ((f32::from(scroll.bounds().size.height) / pitch).ceil() as usize + 2) * cols;
        let entries: Vec<_> = self
            .order
            .iter()
            .skip(first * cols)
            .take(count.min(256))
            .map(|&i| self.entries[i].clone())
            .collect();
        let selected = entries
            .iter()
            .filter(|e| self.here().selected.get(&e.name) == Some(&e.inode))
            .map(|e| e.name.clone())
            .collect();
        DepartingDirectory {
            cells: entries.iter().map(|e| self.cell_texts(e)).collect(),
            previews: HashMap::new(),
            cols,
            list: self.here().list,
            order: (self.here().sort, self.here().reversed),
            path: self.here().path.clone(),
            entries,
            width: f32::from(scroll.bounds().size.width),
            top: offset + first as f32 * pitch,
            depth: -offset,
            selected,
            nothing: (self.order.is_empty() && !self.listing).then(|| self.nothing_shown()),
        }
    }

    /// The folder left behind, as it was: Skaera's grid or list holding
    /// its items still, the chosen ones filled as they were, taking no
    /// presses or keys. Its rows start where the first was in view.
    pub(super) fn departing_directory_view(
        &self,
        old: &DepartingDirectory,
        w: &mut Window,
        cx: &mut App,
    ) -> Div {
        use skaera::widgets::{GridLayout, GridView, Item, ListView, SelectionMode};
        let (list, cols) = (old.list, old.cols.max(1));
        let lane = lane_width(old.width, cols);
        let (tile, row, zoom) = (self.tile_size(), self.list_row(), self.zoom());
        let frame_zoom = if list { self.list_zoom() } else { zoom };
        let columns = self.list_columns();
        let texts: std::rc::Rc<[(String, String)]> = old.cells.clone().into();
        let show_extensions = self.show_extensions;
        let rows = old.entries.len().div_ceil(if list { 1 } else { cols });
        let pitch = if list { row } else { tile + GAP };
        let layout = if list {
            GridLayout::list(row)
        } else {
            GridLayout {
                columns: cols,
                cell_width: Some(tile),
                cell_height: tile,
                lane,
                column_gap: GAP,
                row_gap: GAP,
            }
        };
        // What each item shows, made once: the closure is the view's.
        let items: std::rc::Rc<[(Entry, Option<&'static str>, bool)]> = old
            .entries
            .iter()
            .map(|e| {
                (
                    e.clone(),
                    self.folder_emblem(&old.path.join(&e.name)),
                    old.selected.contains(&e.name),
                )
            })
            .collect();
        let previews = std::rc::Rc::new(old.previews.clone());
        let item = move |pos: usize, _: &mut Window, _: &mut App| {
            let Some((e, emblem, chosen)) = items.get(pos).cloned() else {
                return Item::new("", div());
            };
            let id = format!("departing-{}", e.name.to_string_lossy());
            let frame_id = format!("departing-frame-{}", e.name.to_string_lossy());
            let content = div()
                .debug_selector(move || id.clone())
                .flex()
                .items_center()
                .gap(px(8.))
                .when(list, |v| v.w_full().h(px(row)).px(px(8.)))
                .when(!list, |v| {
                    v.flex_col().w(px(tile)).h(px(tile)).justify_center()
                })
                .child(
                    Self::paint_cached_frame(
                        &e,
                        list,
                        frame_zoom,
                        &previews,
                        true,
                        emblem,
                        accent_palette(),
                        Some(frame_zoom),
                    )
                    .debug_selector(move || frame_id.clone()),
                )
                .child(filename_caption(
                    caption(&e, show_extensions),
                    list,
                    caption_suffix(&e, show_extensions),
                    144. * zoom,
                ))
                .when(list, |v| {
                    let format = (!e.directory).then(|| type_label(&e));
                    let texts = texts.get(pos).cloned().unwrap_or_default();
                    v.children(Self::cells(columns, texts, format))
                });
            // A tile is on whole pixels, as the grid's own are.
            let content = if list {
                content.into_any_element()
            } else {
                snapped(content).into_any_element()
            };
            Item::new(label(&e.name), content).selected(chosen)
        };
        // Its own handle, at its top: the rows are placed where they were by
        // the view's place in the page, not by scrolling.
        let handle = skaera::UniformListScrollHandle::new();
        let style = skaera::widgets::Style::current();
        let count = old.entries.len();
        let view = if list {
            ListView::new("departing", &handle, count, row, item)
                .mode(SelectionMode::None)
                .fill(Some(file_radius(true)))
                .item_presses(false)
                .keys(false)
                .rubber_band(false)
                .build(&style, w, cx)
        } else {
            GridView::new("departing", &handle, count, layout, item)
                .mode(SelectionMode::None)
                .fill(Some(file_radius(false)))
                .item_presses(false)
                .keys(false)
                .rubber_band(false)
                .build(&style, w, cx)
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(rgb(MAIN()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(old.top))
                    .w(px(old.width))
                    .h(px(rows as f32 * pitch))
                    .child(view),
            )
    }
}

/// The pictures of `entries`, and of what each folder shows on its tray, by
/// their names under the folder.
fn previews_of(
    entries: &[Entry],
    find: impl Fn(&Path) -> Option<Preview>,
) -> HashMap<OsString, Preview> {
    let mut previews = HashMap::new();
    for entry in entries {
        let Some(preview) = find(Path::new(&entry.name)) else {
            continue;
        };
        if let Preview::Folder(children, ..) = &preview {
            for child in children.iter().take(6) {
                let key = Path::new(&entry.name).join(&child.name);
                if let Some(preview) = find(&key) {
                    previews.insert(key.into_os_string(), preview);
                }
            }
        }
        previews.insert(entry.name.clone(), preview);
    }
    previews
}

/// A page as a swipe moves it, in the margins every page keeps.
pub(super) fn page_layer() -> Div {
    div().size_full().px(px(MARGIN)).flex().flex_col()
}

//! Search row, directory grid/list, feedback, page transitions and drag return.
use super::*;
use skaera::widgets::collections::{REVEAL_ROOM, dnd};

/// How long a cancelled drag takes to glide back to its tile.
pub(super) const DRAG_RETURN_SECONDS: f32 = jellyfiche_core::drag_motion::RETURN_SECONDS;

impl Browser {
    /// What a folder with nothing to show says instead: that it's empty,
    /// that nothing matches what's typed, that all it holds is hidden, or
    /// that it couldn't be listed and why.
    pub(super) fn nothing_shown(&self) -> Nothing {
        let (title, icon, description) =
            if let Some(why) = self.status.strip_prefix("Listing incomplete — ") {
                ("Can’t show this folder", "circle-alert", why)
            } else if self.status.is_empty() && !self.here().query.is_empty() {
                (
                    "No results found",
                    "search",
                    "Nothing here has what you typed in its name.",
                )
            } else if self.status.is_empty() && !self.entries.is_empty() {
                (
                    "Only hidden items",
                    "eye-off",
                    "Show hidden files with Ctrl+H.",
                )
            } else if self.viewing_trash() {
                (
                    "Trash is empty",
                    "trash-2",
                    "Items you move to the Trash appear here.",
                )
            } else if self.status == "This folder is empty" {
                (
                    "Folder is empty",
                    "folder",
                    "Drop files here, or paste with Ctrl+V.",
                )
            } else {
                (self.status.as_str(), "folder", "")
            };
        Nothing {
            title: title.to_owned(),
            icon,
            description: description.to_owned(),
        }
    }

    /// `nothing` as a page of its own, called `id`.
    pub(super) fn nothing_page(&self, id: &'static str, nothing: Nothing) -> Stateful<Div> {
        StatusPage::new(id, nothing.title)
            .icon(nothing.icon)
            .description(nothing.description)
            .narrow(self.phone)
            .build(&skaera::widgets::Style::current())
    }

    pub(super) fn search_row(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let searching = matches!(self.surface, Some(Surface::Search));
        if self.band.is_none() {
            self.search_slide.head_for(searching, self.animations);
        }
        let (search_progress, search_active) = self.search_slide.sample();
        if search_active {
            w.request_animation_frame();
        }
        if searching && let Some(field) = &self.field {
            self.search_shown = Some(field.clone());
        } else if search_progress <= 0. {
            self.search_shown = None;
        }
        if searching || search_progress > 0. {
            // Closing, the field fades with its last words, taking nothing.
            let field = self.search_shown.clone()?;
            let style = cx.global::<skaera::widgets::Style>().clone();
            let entry = div()
                .debug_selector(|| "search-input".into())
                .flex_1()
                .min_w_0()
                .child(
                    SearchEntry::new("search-entry", field)
                        .passive(!searching)
                        .touch(self.touch)
                        .build(&style, cx),
                );
            // Jellyfiche times the slide itself: it holds still while a
            // rubber-band selection is drawn.
            Some(
                SearchBar::new("search-controls", searching)
                    .slide(self.search_slide)
                    .inset(MARGIN)
                    .entry(entry)
                    .into_any_element(),
            )
        } else if !self.here().query.is_empty() {
            Some(self.control(
                "filter",
                "search",
                Some(self.here().query.clone()),
                Cmd::Search,
                cx,
            ))
        } else {
            None
        }
    }

    pub(super) fn directory_content(
        &mut self,
        results: bool,
        lane: f32,
        directory_focused: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let list = self.here().list;
        let cols = self.cols;
        let accept_external = (self.surface.is_none()
            || matches!(self.surface, Some(Surface::Search)))
            && !self.viewing_trash();
        // Once a frame, not once an item: what's still arriving here.
        let (incoming, replacing) = match results {
            true => Default::default(),
            false => self.arriving(),
        };
        self.replacing = replacing;
        let incoming: std::rc::Rc<[crate::progress::Item]> = incoming.into();
        let n = if results {
            self.search_hits.len()
        } else {
            self.order.len() + incoming.len()
        };
        let no_view = results && n == 0;
        let mut content = div()
            .id("directory-drop-zone")
            .can_drop({
                let entity = cx.weak_entity();
                move |value, _, cx| {
                    accept_external
                        && (value.is::<ExternalPaths>()
                            || value.is::<(u64, Entry)>()
                                && entity.upgrade().is_some_and(|s| {
                                    let s = s.read(cx);
                                    // From the other pane, or from another
                                    // folder, as after a drag opened this one.
                                    s.other_dragging(cx)
                                        || s.drag_files
                                            .as_ref()
                                            .is_some_and(|d| d.parent != s.here().path)
                                }))
                }
            })
            // Dropped here from the other pane of a split view, items come
            // into this folder.
            .on_drop(cx.listener(|s, _: &(u64, Entry), w, cx| {
                let from_elsewhere = s
                    .drag_files
                    .as_ref()
                    .is_some_and(|d| d.parent != s.here().path);
                if from_elsewhere || s.drag_files.is_none() && s.adopt_drag(cx) {
                    cx.stop_propagation();
                    let paths = s
                        .drag_files
                        .as_ref()
                        .map(|d| d.sources.iter().map(|(n, _)| d.parent.join(n)).collect());
                    if let Some(paths) = paths {
                        s.dispatch(Cmd::ImportFiles(paths, None), w, cx);
                    }
                }
            }))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                cx.stop_propagation();
                if s.drag_files
                    .as_ref()
                    .is_some_and(|d| d.parent == s.here().path)
                {
                    s.cancel_file_drop(w, cx);
                    return;
                }
                s.dispatch(Cmd::ImportFiles(paths.paths().to_vec(), None), w, cx);
            }))
            .debug_selector(|| "directory-content".into())
            .capture_scroll_wheel(cx.listener(Self::wheel_capture))
            // The file view holds the keyboard where there is one (so
            // screen readers hear the item it's on); a search that found
            // nothing has none.
            .when(no_view, |pane| pane.track_focus(&self.focus).tab_index(0))
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .relative()
            // A press anywhere in the pane gives it the keyboard; a drag on
            // its empty space is the file view's rubber band.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _: &MouseDownEvent, w, _| {
                    if s.surface.is_none() || matches!(s.surface, Some(Surface::Search)) {
                        s.focus.focus(w);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    s.context(None, ev.position, cx)
                }),
            );
        if no_view {
            // Once the search has finished with nothing, a page that says so.
            if self.search_status != "Searching…" {
                content = content.child(
                    StatusPage::new("no-results", "No results found")
                        .icon("search")
                        .description("Try a different search.")
                        .narrow(self.phone),
                );
            }
        } else if n == 0 {
            // The file view, without items, still holds the keyboard and
            // draws a rubber band over what the folder shows instead.
            let view = div().absolute().inset_0().child(self.file_view(
                false,
                lane,
                directory_focused,
                (0, incoming),
                w,
                cx,
            ));
            let mut empty = div().id("empty-directory").relative().size_full();
            if self.status == "Loading…" {
                let alpha = 0.7;
                empty = empty.child(
                    div()
                        .flex()
                        .gap(px(GAP))
                        .opacity(alpha)
                        .children((0..cols.min(6)).map(|_| self.loading_frame())),
                );
                content = content.child(
                    empty
                        .child(
                            div()
                                .debug_selector(|| "loading-message".into())
                                .p(px(16.))
                                .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                                .font_weight(FontWeight::NORMAL)
                                .child(self.status.clone()),
                        )
                        .child(view),
                );
            } else if self.loading_feedback.is_some() {
                // Still being listed (going back, say): nothing yet, rather
                // than the empty folder's page flashing up before its items.
                // One a swipe uncovered stays as it was drawn.
                let arriving = self.arriving.clone().map(|left| {
                    let left = self.directory_returning(&left);
                    self.departing_page(&left, w, cx).size_full()
                });
                content = content.child(empty.children(arriving).child(view));
            } else {
                let (fade, rise) = match self.emptied {
                    Some(start) => {
                        let t =
                            (motion::elapsed(start).as_secs_f32() / motion::MOVE_SECONDS).min(1.);
                        if t < 1. {
                            w.request_animation_frame();
                        }
                        (motion::ease(t), 6. * (1. - motion::ease(t)))
                    }
                    None => (1., 0.),
                };
                content = content.child(
                    empty
                        .child(
                            self.nothing_page("empty-message", self.nothing_shown())
                                .relative()
                                .top(px(rise))
                                .opacity(fade),
                        )
                        .child(view),
                )
            }
        } else {
            // The list's column titles sit above it; the rows fill the rest,
            // their scrollbar in the margin beside them.
            let header = (list && !results)
                .then(|| self.list_header((self.here().sort, self.here().reversed), cx));
            let view = self.file_view(results, lane, directory_focused, (n, incoming), w, cx);
            let scrollbar = self
                .file_scrollbar(results)
                .map(|bar| bar.right(px(-MARGIN)));
            content = content.flex().flex_col().children(header).child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(view)
                    .children(scrollbar),
            );
        }
        // Uniform-list layout updates its handle after Browser::render. Request
        // one follow-up paint when its measured geometry changes, not an idle loop.
        let measured = if results {
            &self.result_scroll
        } else {
            &self.here().scroll
        }
        .0
        .borrow()
        .base_handle
        .clone();
        let previous = (measured.bounds(), measured.max_offset());
        content = content.child(
            canvas(
                |_, _, _| {},
                move |_, _, w, _| {
                    if previous != (measured.bounds(), measured.max_offset()) {
                        w.request_animation_frame();
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        content
    }

    /// A file's picture frame standing empty while the folder loads, where
    /// its first row of tiles will be.
    fn loading_frame(&self) -> Div {
        let (width, height, _) = frame_size(false, self.zoom());
        div()
            .w(px(self.tile_size()))
            .h(px(self.tile_size()))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(width))
                    .h(px(height))
                    .rounded(px(crate::design::RADIUS_FILE * self.zoom()))
                    .bg(skaera::widgets::Style::with_current(|s| s.inset)),
            )
    }

    /// The folder's items (or the search results), `n` of them with those
    /// still `incoming`, as Skaera's windowed grid or list: only the rows in
    /// view are built, and only
    /// their pictures are kept and asked for. The views place and fill each
    /// item (grey when it's chosen), tell screen readers what it is and
    /// which one the keyboard is on, draw the rubber band (reaching into
    /// the pane's padding), and answer the folder's arrows, Home, End and
    /// page keys, Ctrl+A, Ctrl+Space and Escape (`view_select`). What's in
    /// an item, and how it answers a press, a hold or a drag, is Jellyfiche's
    /// (`tile`, `result_tile`, `item_surface`), as are the search results'
    /// keys, which work from the search field too (`keys.rs`).
    fn file_view(
        &mut self,
        results: bool,
        lane: f32,
        directory_focused: bool,
        (n, incoming): (usize, std::rc::Rc<[crate::progress::Item]>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use skaera::widgets::{GridView, ListView, SelectionChange, SelectionMode};
        let list = self.here().list;
        let handle = if results {
            self.result_scroll.clone()
        } else {
            self.here().scroll.clone()
        };
        let id = if results {
            "search-directory"
        } else {
            "directory"
        };
        let this = cx.weak_entity();
        let item = {
            let this = this.clone();
            move |pos: usize, w: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.file_item(pos, results, &incoming, lane, directory_focused, w, cx)
                })
                .unwrap_or_else(|_| skaera::widgets::Item::new("", div()))
            }
        };
        // Every realized row's previews are kept before the first tile can
        // evict one belonging to a later row.
        let on_range = move |range: std::ops::Range<usize>, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |s, _| {
                let shown: Vec<OsString> = range
                    .filter_map(|pos| {
                        if results {
                            s.search_hits
                                .get(pos)
                                .map(|h| h.path.clone().into_os_string())
                        } else {
                            s.order.get(pos).map(|&i| s.entries[i].name.clone())
                        }
                    })
                    .collect();
                s.keep_previews(shown);
            });
        };
        let label = if results { "Search results" } else { "Files" };
        // Room under the last item for selection mode's bar, or for the
        // focus ring.
        let room = self.selection_bar_room().max(REVEAL_ROOM);
        let style = skaera::widgets::Style::current();
        // The keyboard's item, for screen readers (and the view's keys).
        let cursor = if results {
            self.result_index
        } else {
            let focus = self.here().focus.as_ref();
            focus.and_then(|name| self.visible_position(name))
        };
        let on_select = cx.listener(move |s, change: &SelectionChange, w, cx| {
            s.view_select(change, results, w, cx)
        });
        // A band is drawn over the folder or search results, not under a
        // dialog or menu, nor with touch, where a drag scrolls.
        let searching = matches!(self.surface, Some(Surface::Search));
        let band = !self.touch && (self.surface.is_none() || searching);
        // A dialog takes the keys while it's open.
        let keys = results || self.surface.is_none();
        // Whether Escape has a selection to clear here; with none, Skaera
        // lets it go on (going back, closing what's open).
        let any_selected = if results {
            !self.search_selected.is_empty()
        } else {
            !self.here().selected.is_empty()
        };
        // The grid and the list take the same options.
        macro_rules! with_options {
            ($w:expr, $view:expr) => {
                $view
                    .mode(SelectionMode::Multiple)
                    .label(label)
                    .padding(0., 0., room)
                    .on_range(on_range)
                    .focus(&self.focus)
                    .cursor(cursor)
                    .has_selection(any_selected)
                    .item_presses(false)
                    .keys(keys)
                    .rubber_band(band)
                    .band_margin(MARGIN)
                    .on_select(on_select)
                    .build(&style, $w, cx)
            };
        }
        // Each folder's view keeps its own state: sharing it, the item now in
        // the place of the last folder's, pressed or lit, came in lit as
        // that was.
        let folder = SharedString::from(self.here().path.display().to_string());
        w.with_global_id(folder.into(), |_, w| {
            if list {
                with_options!(
                    w,
                    ListView::new(id, &handle, n, self.list_row(), item)
                        .fill(Some(file_radius(true)))
                )
            } else {
                with_options!(
                    w,
                    GridView::new(id, &handle, n, self.file_layout(lane), item)
                        .fill(Some(file_radius(false)))
                )
            }
        })
    }

    /// Where the file view's items go, its lanes `lane` wide: a list's rows,
    /// or Jellyfiche's own count of grid columns (`design::window_cols`, which
    /// keeps a narrowing window from gaining one), each tile in the middle
    /// of its lane.
    pub(super) fn file_layout(&self, lane: f32) -> skaera::widgets::GridLayout {
        if self.here().list {
            return skaera::widgets::GridLayout::list(self.list_row());
        }
        let tile = self.tile_size();
        skaera::widgets::GridLayout {
            columns: self.cols.max(1),
            cell_width: Some(tile),
            cell_height: tile,
            lane,
            column_gap: GAP,
            row_gap: GAP,
        }
    }

    /// Item `pos` of the view: one of the folder's (or one still arriving,
    /// after them), or a search result. In the grid it's placed whole on
    /// device pixels; after a new sort or a zoom, it glides from where it
    /// was.
    #[allow(clippy::too_many_arguments)]
    fn file_item(
        &mut self,
        pos: usize,
        results: bool,
        incoming: &[crate::progress::Item],
        lane: f32,
        directory_focused: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> skaera::widgets::Item {
        use skaera::widgets::Item;
        let list = self.here().list;
        // Spread lanes put tiles between pixels, by an amount that changes
        // as the window is resized. Placed whole, a tile's frame (already
        // snapped) and its name move together, where they shuffled a pixel
        // apart.
        let placed = |tile: AnyElement| {
            if list {
                tile
            } else {
                snapped(tile).into_any_element()
            }
        };
        if !results && pos >= self.order.len() {
            // Items still arriving follow the folder's own.
            let Some(item) = incoming.get(pos - self.order.len()).cloned() else {
                return Item::new("", div());
            };
            let name = label(&item.name);
            return Item::new(name, placed(self.incoming_tile(item, w)));
        }
        if results {
            let hit = &self.search_hits[pos];
            let name = label(hit.path.as_os_str());
            let picked = self.search_selected.contains(ItemIdentity::new(
                self.here().path.join(&hit.path).as_path(),
                hit.inode,
            ));
            let chosen = picked || (self.result_index == Some(pos) && !self.result_clicked);
            let hit_name = hit.path.clone().into_os_string();
            let tile = self.result_tile(pos, list, cx);
            let tile = self.lifting(hit_name, list, tile).into_any_element();
            return Item::new(name, placed(tile)).selected(chosen);
        }
        let e = self.entries[self.order[pos]].clone();
        let name = label(&e.name);
        let selected = self.here().selected.get(&e.name) == Some(&e.inode);
        let mut tile = if list {
            let tile = self.tile(e.clone(), directory_focused, w, cx);
            self.lifting(e.name.clone(), list, tile).into_any_element()
        } else {
            // Scrolled, it's what it was, further on. Always in here, drawn
            // itself or not: a press on it would be lost halfway otherwise.
            self.request_previews(&e, cx);
            let look = self.tile_look(&e, selected, directory_focused);
            let still = look.is_some();
            let id = ElementId::Path(PathBuf::from(e.name.clone()).into());
            let (browser, entry) = (cx.weak_entity(), e.clone());
            skaera::kept(id, look, move |w, cx| {
                let drawn = browser.update(cx, |s, cx| {
                    let tile = s.tile(entry.clone(), directory_focused, w, cx);
                    s.lifting(entry.name, false, tile).into_any_element()
                });
                drawn.unwrap_or_else(|_| div().into_any_element())
            })
            .live(!still)
            .size(px(self.tile_size()))
            .into_any_element()
        };
        if let Some(flow) = &self.reflow {
            let cols = self.cols.max(1);
            let p = motion::reveal(crate::motion::elapsed(flow.start)).0;
            let previous = flow
                .positions
                .get(&e.name)
                .filter(|(ino, _)| *ino == e.inode)
                .map(|(_, i)| *i);
            let pitch = self.row_pitch();
            // Every item glides from where it was. One that moves far, as
            // a new sort order moves most, starts just past the visible
            // rows and fades in as it arrives, rather than crossing the
            // folder.
            let viewport = self.here().scroll.0.borrow().base_handle.bounds();
            let reach = (f32::from(viewport.size.height) / pitch).ceil() + 1.;
            let (dx, dy, opacity) = if let Some(old) = previous {
                // Tiles sit centred in their lanes.
                let dx = (old % cols) as f32 * (lane + GAP) - (pos % cols) as f32 * (lane + GAP);
                let dy = (old / cols) as f32 - (pos / cols) as f32;
                let far = dy.abs() > reach;
                (
                    dx * (1. - p),
                    dy.clamp(-reach, reach) * pitch * (1. - p),
                    if far { p } else { 1. },
                )
            } else {
                (0., 0., p)
            };
            tile = div()
                .relative()
                .left(px(dx))
                .top(px(dy))
                .opacity(opacity)
                .when(list, |v| v.w_full())
                .child(tile)
                .into_any_element();
        }
        Item::new(name, placed(tile)).selected(selected)
    }

    /// The progress cards of running jobs (live toasts, newest at the
    /// bottom), then the last finished job's message: done, with its
    /// picture and Undo; failed, with its error; or a plain message. All at
    /// the window's foot, on the shared toast.
    pub(super) fn operation_feedback(
        &mut self,
        cx: &mut Context<Self>,
    ) -> skaera::widgets::ToastOverlay {
        let browser = cx.entity().downgrade();
        let mut overlay = skaera::widgets::ToastOverlay::new(&self.toasts)
            .palette(&skaera::widgets::Style::current())
            .focus_ring(&self.ring)
            .on_action(move |action, w, cx| {
                let cmd = match action.action.as_ref() {
                    "notice-undo" => Cmd::Undo,
                    "notice-details" => Cmd::NoticeDetails,
                    "cancel-operation" => Cmd::CancelOperation(action.toast.0),
                    _ => return,
                };
                let _ = browser.update(cx, |s, cx| s.dispatch(cmd, w, cx));
            });
        for job in self.operations.iter().filter(|j| j.visible) {
            let (fraction, detail) = job
                .progress
                .lock()
                .map(|p| (p.fraction(), p.detail()))
                .unwrap_or((None, String::new()));
            let mut toast = skaera::widgets::Toast::new(format!("{}…", job.title))
                .id(skaera::widgets::toast::ToastId(job.id))
                .action("cancel-operation", "Cancel");
            if !detail.is_empty() {
                toast = toast.detail(detail);
            }
            if let Some(fraction) = fraction {
                toast = toast.progress(fraction);
            }
            if let Some(subject) = &job.subject {
                toast = toast.picture(subject_picture(cx.entity().downgrade(), subject.clone()));
            }
            overlay = overlay.live(toast);
        }
        overlay
    }

    pub(super) fn directory_pages(&mut self, content: Stateful<Div>, corner: Pixels) -> Div {
        // The pages reach the window's bottom-right corner, so they round it
        // as the window does, clipping the page's background to the curve: a
        // square one showed past the window's edge.
        let pages = div()
            .flex_1()
            .min_h_0()
            .mx(px(-MARGIN))
            .overflow_hidden()
            .rounded_br(corner)
            .rounded_bl(self.page_corner_left)
            .relative();
        // Its edges are the page view's (`page_view`).
        pages.child(
            content
                .bg(skaera::widgets::Style::with_current(|s| s.main))
                .absolute()
                .inset_0()
                .px(px(MARGIN)),
        )
    }

    /// Jellyfiche's native drag drawn over its own window, centred on the pointer
    /// at the size of the compositor's icon, which is hidden meanwhile: a
    /// drop or cancel then continues from what is on screen, with no frame
    /// between the icon going and a return appearing.
    pub(super) fn native_drag_card(
        &self,
        inset: f32,
        w: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.drag_card_shown {
            return None;
        }
        let visual = self.drag_visual.as_ref()?;
        let (rect, easing) = self.drag_card_rect(w);
        if easing {
            w.request_animation_frame();
        }
        Some(
            div()
                .debug_selector(|| "native-drag-card".into())
                .absolute()
                .left(rect.origin.x - px(inset))
                .top(rect.origin.y - px(inset))
                .w(rect.size.width)
                .h(rect.size.height)
                // On whole device pixels, as it follows the pointer between
                // them: its layers rounded to different ones otherwise.
                .child(snapped(self.live_stack(&visual.entry, rect))),
        )
    }

    /// Dropped items flying into the folder that took them.
    pub(super) fn landing_card(&mut self, inset: f32, w: &mut Window) -> Option<Div> {
        let landing = self.landing.as_ref()?;
        let t = crate::motion::elapsed(landing.start).as_secs_f32() / dnd::FLY_SECONDS;
        if !self.animations || t >= 1. {
            self.landing = None;
            w.request_animation_frame();
            return None;
        }
        let (rect, shown) = dnd::landing(landing.from, landing.to, t);
        w.request_animation_frame();
        Some(
            div()
                .debug_selector(|| "drop-landing".into())
                .absolute()
                .left(rect.origin.x - px(inset))
                .top(rect.origin.y - px(inset))
                .w(rect.size.width)
                .h(rect.size.height)
                .opacity(shown)
                .child(snapped(self.drag_stack(drag::StackLook {
                    entry: &landing.entry,
                    stack: &landing.stack,
                    count: landing.count,
                    rect,
                    start: None,
                    gather: &[],
                    copying: false,
                    label: None,
                    previews: Some(&landing.previews),
                }))),
        )
    }

    pub(super) fn returning_drag_card(&mut self, inset: f32, w: &mut Window) -> Option<Div> {
        let visual = self.returning_drag.as_ref()?;
        let t = crate::motion::elapsed(visual.start).as_secs_f32() / DRAG_RETURN_SECONDS;
        if !self.animations || t >= 1. {
            self.returning_drag = None;
            w.request_animation_frame();
            None
        } else {
            // It glides home decelerating, solid while it travels, and fades
            // only as it settles onto its tile, so it reads as the item going
            // back rather than a ghost dissolving on the way.
            let (p, fade) = jellyfiche_core::drag_motion::returning(t * DRAG_RETURN_SECONDS);
            let position = visual.from + (visual.origin - visual.from) * p;
            let width = visual.drag_size.width + (visual.size.width - visual.drag_size.width) * p;
            let height =
                visual.drag_size.height + (visual.size.height - visual.drag_size.height) * p;
            // The others in its stack glide back to their own tiles too,
            // from their places behind it, their dimming lifting as they land.
            // From their places behind it in the drag's stack.
            let step = px(dnd::STACK_STEP);
            let mut cards = div().absolute().top_0().left_0().size_full();
            for (k, behind) in visual.stack.iter().enumerate().rev() {
                let d = step * (k + 1) as f32;
                let slot = Bounds::new(visual.from + point(d, -d), visual.drag_size);
                let home = visual.gather.get(k).copied().flatten().unwrap_or(slot);
                let mix = |a: Pixels, b: Pixels| a + (b - a) * p;
                let at = Bounds::new(
                    point(mix(slot.left(), home.left()), mix(slot.top(), home.top())),
                    size(
                        mix(slot.size.width, home.size.width),
                        mix(slot.size.height, home.size.height),
                    ),
                );
                cards = cards.child(
                    div()
                        .debug_selector(move || format!("drag-return-{k}"))
                        .absolute()
                        .left(at.left() - px(inset))
                        .top(at.top() - px(inset))
                        .w(at.size.width)
                        .h(at.size.height)
                        .opacity(1. - fade)
                        .child(snapped(self.drag_frame_from(
                            &visual.previews,
                            behind,
                            at.size.width,
                            blend(MAIN(), self.tile_colour(&behind.name), p),
                            0.6 + 0.4 * p,
                            true,
                        ))),
                );
            }
            // It fades by opacity onto the item's own tile, which it lines up
            // with by then, so it blends into the same picture beneath.
            let card = div()
                .debug_selector(|| "drag-return".into())
                .absolute()
                .left(position.x - px(inset))
                .top(position.y - px(inset))
                .w(width)
                .h(height)
                .opacity(1. - fade)
                // As it was dragged; its tile beneath keeps the pill. What
                // shows through its placeholder turns, as it glides, from the
                // window's background to its tile's highlight, so it lands
                // looking exactly like the tile and merges into it.
                .child(snapped(self.drag_frame_from(
                    &visual.previews,
                    &visual.entry,
                    width,
                    blend(MAIN(), self.tile_colour(&visual.name), p),
                    1.,
                    true,
                )));
            w.request_animation_frame();
            Some(cards.child(card))
        }
    }
}

/// Draws what a job acted on, for its toast: its picture as a drag shows
/// it, `size` points wide.
pub(crate) fn subject_picture(
    browser: WeakEntity<Browser>,
    subject: crate::Subject,
) -> impl Fn(f32, &mut Window, &mut App) -> AnyElement + 'static {
    move |size, _, cx| match browser.upgrade() {
        Some(browser) => browser
            .read(cx)
            .drag_frame_from(
                &subject.previews,
                &subject.entry,
                px(size),
                SURFACE(),
                1.,
                false,
            )
            .into_any_element(),
        None => div().into_any_element(),
    }
}

//! Command dispatch. Small commands are handled inline; larger ones live in
//! the submodules, grouped by area.
mod files;
mod navigation;

use crate::*;

impl Browser {
    pub(crate) fn quick_select(
        &mut self,
        at: usize,
        e: Entry,
        step: i32,
        slides: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Surface::QuickLook(current)) = &self.surface else {
            return;
        };
        // The keyboard is on it once this closes. If the one it came
        // from was chosen, alone, it is instead: what's done next is
        // to the one last seen.
        let (was, tick) = ((current.name.clone(), current.inode), self.select);
        if let Some(saved) = self.quick_search.as_mut() {
            saved.index = Some(at);
            if !saved.select
                && let [chosen] = &mut saved.selected[..]
                && *chosen == (saved.path.join(&was.0), was.1)
            {
                *chosen = (saved.path.join(&e.name), e.inode);
            }
        } else if self.here().recent {
            let was = ItemIdentity::new(Path::new(&was.0), was.1);
            if !tick && self.recent_selected.len() == 1 && self.recent_selected.contains(was) {
                self.pick_only(crate::view::item::Source::Recent(at), Some(&e));
            }
            self.recent_focus = Some(at);
            // In sight, for it to go back into.
            self.reveal_recent(at);
        } else {
            let selected = &self.here().selected;
            let was = ItemIdentity::new(was.0.as_os_str(), was.1);
            if !tick && selected.len() == 1 && selected.contains(was) {
                self.pick_only(crate::view::item::Source::Folder, Some(&e));
            }
            self.here_mut().focus = Some(e.name.clone());
            self.reveal_row(at / self.cols.max(1), false);
        }
        self.surface = Some(Surface::QuickLook(e.clone()));
        self.show_quick(e, step, slides, w, cx);
        cx.notify();
    }

    pub(crate) fn dispatch(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let selecting = self.select;
        self.run(cmd, w, cx);
        // Selection mode's header and bar go with it: the focus goes back
        // to the files.
        if selecting && !self.select && self.surface.as_ref().is_none_or(|s| !s.is_dialog()) {
            self.focus.focus(w);
        }
    }

    fn run(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        // A place opened from Browse's list keeps Browse as where back goes.
        if self.browse_root
            && matches!(
                cmd,
                Cmd::Go(_) | Cmd::ShowTrash | Cmd::Drive(_) | Cmd::OpenDevice(_)
            )
        {
            return self.dispatch(Cmd::BrowseOpen(Box::new(cmd)), w, cx);
        }
        // Split view: the sidebar, and the places menu, act on the pane in
        // use; the window's own commands belong to the first pane.
        if let Some(pane) = self.pane.clone()
            && self.pane_active
            && matches!(
                cmd,
                Cmd::Go(_)
                    | Cmd::ShowTrash
                    | Cmd::ShowRecent
                    | Cmd::Drive(_)
                    | Cmd::NewTab
                    | Cmd::OpenTab(_)
                    | Cmd::Search
                    | Cmd::View
            )
        {
            self.close(w);
            pane.update(cx, |p, cx| {
                // Typed in, the search field has the keyboard.
                let searches = matches!(cmd, Cmd::Search);
                p.dispatch(cmd, w, cx);
                if !searches {
                    p.focus.focus(w);
                }
            });
            cx.notify();
            return;
        }
        if let Some(owner) = self.pane_owner.as_ref().and_then(|o| o.upgrade())
            && matches!(
                cmd,
                Cmd::Settings | Cmd::CloseWindow | Cmd::Shortcuts | Cmd::About
            )
        {
            self.close(w);
            w.defer(cx, move |w, cx| {
                owner.update(cx, |o, cx| o.dispatch(cmd, w, cx))
            });
            return;
        }
        if matches!(self.surface, Some(Surface::Location))
            && matches!(cmd, Cmd::Back | Cmd::Forward | Cmd::Up)
        {
            self.close(w);
        }
        // Recent shows files from everywhere: what acts on a folder, its
        // view or its items there has nothing to act on.
        // Picked there, Recent's items copy and cut as a folder's do.
        let recent_picks = !self.recent_selected.is_empty();
        if self.here().recent
            && (matches!(cmd, Cmd::Cut(None) | Cmd::Copy(None)) && !recent_picks
                || matches!(
                    cmd,
                    Cmd::Rename(_)
                        | Cmd::Paste
                        | Cmd::NewFolder
                        | Cmd::NewFile
                        | Cmd::TrashItems(_)
                        | Cmd::Search
                        | Cmd::ToggleSearch
                        | Cmd::Up
                        | Cmd::Hidden
                        | Cmd::View
                        | Cmd::SortMenu
                        | Cmd::Sort(_)
                        | Cmd::ReverseSort
                        | Cmd::Compress(_)
                        | Cmd::ImportFiles(..)
                ))
        {
            return;
        }
        if self.viewing_trash()
            && matches!(
                cmd,
                Cmd::Rename(_)
                    | Cmd::Cut(_)
                    | Cmd::Paste
                    | Cmd::NewFolder
                    | Cmd::NewFile
                    | Cmd::TrashItems(_)
            )
        {
            return;
        }
        match cmd {
            Cmd::Settings => {
                self.sort_menu = false;
                self.folder_list.take();
                self.check_file_history(cx);
                self.open(Surface::Settings, w, cx)
            }
            Cmd::Compress(items) => {
                if !items.is_empty() && !self.viewing_trash() {
                    self.open(Surface::Compress(items, archive::Format::Zip), w, cx);
                }
            }
            Cmd::ArchiveFormat(format) => {
                if let Some(Surface::Compress(_, current)) = &mut self.surface {
                    *current = format;
                }
            }
            Cmd::ImportFiles(paths, target) => self.import_files(paths, target, w, cx),
            Cmd::DropFiles(drag, target) => self.drop_files(drag, target, w, cx),
            Cmd::Drive(id) => self.open_drive(id, w, cx),
            Cmd::OpenMatch(hit) => {
                let path = self.here().path.join(hit.path);
                if hit.directory {
                    self.close(w);
                    self.focus.focus(w);
                    self.go(path, Navigation::Open, cx);
                } else {
                    self.activate_file(path, hit.inode, w, cx);
                }
            }
            Cmd::Extract(path, inode) => {
                self.close(w);
                self.extract_archive(path, inode, None, w, cx);
            }
            Cmd::ToggleExtensions => {
                let mut prefs = self.preferences.clone();
                prefs.show_extensions = !prefs.show_extensions;
                self.save_preferences(prefs, w, cx);
            }
            Cmd::Zoom(steps) => {
                let mut prefs = self.preferences.clone();
                prefs.step_zoom(steps);
                if prefs.zoom() != self.preferences.zoom() {
                    self.zoom_anchor = self.zoom_anchor();
                    let percent = (prefs.zoom() * 100.).round();
                    self.save_preferences(prefs, w, cx);
                    self.flash(format!("Zoom {percent}%"), cx);
                }
            }
            Cmd::ToggleThumbnails => {
                let mut prefs = self.preferences.clone();
                prefs.hide_thumbnails = !prefs.hide_thumbnails;
                self.save_preferences(prefs, w, cx);
            }
            Cmd::TogglePlace(i) => {
                let mut prefs = self.preferences.clone();
                prefs.places_changed ^= 1 << i;
                self.save_preferences(prefs, w, cx);
                self.filter_places();
            }
            Cmd::SetDoubleClick(on) => {
                let mut prefs = self.preferences.clone();
                prefs.double_click = on;
                self.save_preferences(prefs, w, cx);
            }
            Cmd::ToggleTapPreview => {
                let mut prefs = self.preferences.clone();
                prefs.taps_open = !prefs.taps_open;
                self.save_preferences(prefs, w, cx);
            }
            Cmd::ToggleClickPreview => {
                let mut prefs = self.preferences.clone();
                prefs.clicks_preview = !prefs.clicks_preview;
                self.save_preferences(prefs, w, cx);
            }
            Cmd::SetDefaultSort(order) => {
                let mut prefs = self.preferences.clone();
                prefs.set_default(order);
                self.save_preferences(prefs, w, cx);
            }
            Cmd::DefaultSortMenu => self.toggle_sort_menu(),
            Cmd::BrowseRoot => {
                self.close(w);
                self.slide_page(-1.);
                self.browse_root = true;
                self.browse_free_for.clear();
                self.list_over = true;
                self.focus.focus(w);
                cx.notify();
            }
            Cmd::BrowseTab => {
                self.close(w);
                if self.here().recent {
                    // Back to what Recent was opened over: the folder, or
                    // Browse's list.
                    let path = self.here().path.clone();
                    self.go(path.clone(), Navigation::Open, cx);
                    self.browse_root = self.recent_over_list;
                    // As it was left, scroll and all.
                    if let Some((left, focus, offset)) = self.folder_left.take()
                        && left == path
                    {
                        let tab = self.here_mut();
                        tab.focus = focus;
                        tab.restore_offset = Some(offset);
                    }
                    self.slide_page(0.);
                } else {
                    // On its own tab, Browse goes back to its list.
                    if !self.browse_root {
                        self.slide_page(-1.);
                    }
                    self.browse_root = true;
                    self.browse_free_for.clear();
                    self.list_over = false;
                }
                self.focus.focus(w);
                cx.notify();
            }
            // These aren't there at once: a drive is mounted first. The list
            // stays until they are.
            Cmd::BrowseOpen(cmd) if self.opens_late(&cmd) => {
                self.browse_root = false;
                self.dispatch(*cmd, w, cx);
                self.browse_root = true;
                self.browse_free_for.clear();
                cx.notify();
            }
            Cmd::BrowseOpen(cmd) => {
                let depth = self.here().history.back_len();
                // The list slides away under the place, however it opens.
                self.start_slide(1., true);
                self.slide_held = true;
                self.browse_root = false;
                self.dispatch(*cmd, w, cx);
                self.slide_held = false;
                self.browse_root = false;
                // Back from here leads to the list again.
                self.browse_base = self.here().history.back_len().max(depth);
                cx.notify();
            }
            Cmd::SettingsPage(page) => {
                // A new page starts at its top, its menu closed.
                self.close_sort_menu();
                self.settings_page = page;
                self.dialog_scroll = Default::default();
                cx.notify();
            }
            Cmd::ClearFolderOrders => {
                let mut prefs = self.preferences.clone();
                prefs.clear_folder_orders();
                self.save_preferences(prefs, w, cx);
                // The row goes; keep the focus in Settings.
                if matches!(self.surface, Some(Surface::Settings)) {
                    self.ring.handle("default-order".into(), cx).focus(w);
                }
            }
            Cmd::MinimizeWindow => w.minimize_window(),
            Cmd::MaximizeWindow => w.zoom_window(),
            Cmd::CloseWindow => self.close_window(w, cx),
            Cmd::EmptyTrash => self.empty_trash(w, cx),
            Cmd::RunProgram(path, file) => {
                self.close(w);
                match platform::run_program(&file, &path) {
                    Ok(()) => self.note_opened(path, cx),
                    Err(error) => self.open(Surface::Notice(error.to_string()), w, cx),
                }
            }
            Cmd::MountImage(path) => {
                self.close(w);
                self.open_image(path, w, cx);
            }
            Cmd::ConfirmEmpty(plan) => self.confirm_empty_trash(plan, w, cx),
            Cmd::Resolve(transfer, conflict) => self.resolve_transfer(transfer, conflict, w, cx),
            Cmd::Eject(id) => self.eject_drive(id, w, cx),
            Cmd::About => {
                self.about_home_scroll = Default::default();
                // Opening resets the dialog's scrolling; About's pages
                // scroll through it, on a fresh first page.
                self.open(Surface::About, w, cx);
                self.about_details = Self::system_details(w, cx);
                let (home, page) = (
                    self.about_home_scroll.handle.clone(),
                    self.dialog_scroll.handle.clone(),
                );
                self.about =
                    cx.new(|_| skaera::widgets::about::AboutState::with_scrolls(home, page));
            }
            Cmd::AboutPage(page) => {
                if page == Some(view::AboutPage::Details) {
                    self.about_details = Self::system_details(w, cx);
                }
                // A row pressed with the pointer has shown its page already;
                // a key comes here first.
                let animate = self.animations;
                self.about.update(cx, |about, _| about.show(page, animate));
                let focus = match page {
                    Some(_) => "about-back",
                    None => self
                        .about
                        .read(cx)
                        .leaving()
                        .map_or("about-close", view::about_page_id),
                };
                self.ring.handle(focus.into(), cx).focus(w);
                cx.notify();
            }
            Cmd::Shortcuts => self.open(Surface::Shortcuts, w, cx),
            Cmd::QuickLook(e) => self.open(Surface::QuickLook(e), w, cx),
            Cmd::QuickLink(link, other) => {
                let path = self.here().path.join(&link.name);
                let epoch = self.epoch;
                cx.spawn_in(w, async move |this, cx| {
                    let seen = cx
                        .background_executor()
                        .spawn(async move { crate::quick::leads_to_a_view(&path) })
                        .await;
                    let _ = this.update_in(cx, |s, w, cx| {
                        if s.epoch == epoch {
                            s.dispatch(if seen { Cmd::QuickLook(link) } else { *other }, w, cx);
                        }
                    });
                })
                .detach();
            }
            Cmd::OpenLocation(path, inode) => {
                let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                    return;
                };
                let name = name.to_os_string();
                self.close(w);
                self.focus.focus(w);
                // The view goes to the item itself, in the middle of it: at
                // once in this folder, or once the folder it is in has listed.
                let here = parent == self.here().path && !self.here().recent;
                if here {
                    self.reset_search();
                } else {
                    self.go(parent.to_path_buf(), Navigation::Open, cx);
                }
                let tab = self.here_mut();
                tab.focus = Some(name.clone());
                tab.selected.clear();
                tab.selected.insert(name.clone(), inode);
                if here {
                    if let Some(position) = self.visible_position(&name) {
                        self.here()
                            .scroll
                            .scroll_to_item(position / self.cols.max(1), ScrollStrategy::Center);
                    }
                } else {
                    self.here_mut().center_on_load = true;
                }
                cx.notify();
            }
            Cmd::TrashPaths(items) => {
                let Some(home) = self.trash_home.clone() else {
                    return;
                };
                let subject = match &*items {
                    [(path, _)] => label(path.file_name().unwrap_or_default()),
                    _ => properties::items(items.len()),
                };
                // By path: another name for the same file stays.
                let gone: std::collections::HashSet<PathBuf> =
                    items.iter().map(|(path, _)| path.clone()).collect();
                let cancel = self.cancel.clone();
                self.operation_with_feedback(
                    format!("Moving {subject} to Trash"),
                    Some(format!("Moved {subject} to Trash")),
                    move || {
                        let count = items.len();
                        for (i, (path, inode)) in items.iter().enumerate() {
                            crate::progress::step(i, count);
                            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                                return Err(std::io::ErrorKind::Interrupted.into());
                            }
                            let (Some(parent), Some(name)) = (path.parent(), path.file_name())
                            else {
                                continue;
                            };
                            trash::put(parent, name, *inode, &home).map_err(|e| {
                                std::io::Error::other(format!(
                                    "Completed {i} of {count} items. {}: {e}",
                                    label(name)
                                ))
                            })?;
                        }
                        Ok(())
                    },
                    cx,
                );
                // The results are gone; drop them from the list. The picks
                // stay when they weren't what went.
                let picked = self.picked_paths();
                if !self.select || picked.iter().any(|(path, _)| gone.contains(path)) {
                    self.search_selected.clear();
                    self.leave_select();
                }
                let here = self.here().path.clone();
                self.search_hits
                    .retain(|h| !gone.contains(&here.join(&h.path)));
                self.result_index = self
                    .result_index
                    .filter(|_| self.keyboard && !self.search_hits.is_empty())
                    .map(|at| at.min(self.search_hits.len() - 1));
            }
            Cmd::QuickSave { copy } => self.save_edit(copy, w, cx),
            Cmd::QuickOpen(item) => {
                let hit = self
                    .quick_search
                    .as_ref()
                    .and_then(|saved| saved.hits.get(saved.index?).cloned());
                self.close(w);
                let cmd = match hit {
                    Some(hit) => Cmd::OpenMatch(hit),
                    None if item.directory => Cmd::Activate(item),
                    None => Cmd::Launch(item, false),
                };
                self.dispatch(cmd, w, cx);
            }
            Cmd::QuickStep(step) | Cmd::QuickTurn(step) => {
                let slides = matches!(cmd, Cmd::QuickStep(_));
                let Some(Surface::QuickLook(current)) = &self.surface else {
                    return;
                };
                let Some((at, e)) = self.quick_next(current, step) else {
                    return;
                };
                self.quick_select(at, e, step, slides, w, cx);
            }
            Cmd::Pin(paths) => {
                let paths: Vec<_> = paths.into_iter().filter(|p| self.may_pin(p)).collect();
                if paths.is_empty() {
                    return;
                }
                let Some(file) = self.bookmarks.clone() else {
                    return;
                };
                // A standard folder Settings hides is shown again, as there.
                let (hidden, new): (Vec<_>, Vec<_>) =
                    paths.iter().partition(|p| self.hidden_place(p).is_some());
                if !hidden.is_empty() {
                    let mut prefs = self.preferences.clone();
                    for i in hidden.iter().filter_map(|p| self.hidden_place(p)) {
                        prefs.places_changed ^= 1 << i;
                    }
                    self.save_preferences(prefs, w, cx);
                    self.filter_places();
                }
                match new.iter().try_for_each(|p| places::pin(&file, p)) {
                    Ok(()) => {
                        let what = match &paths[..] {
                            [one] => format!(
                                "Pinned {}",
                                label(one.file_name().unwrap_or(one.as_os_str()))
                            ),
                            many => format!("Pinned {} folders", many.len()),
                        };
                        self.flash(what, cx);
                    }
                    Err(e) => self.open(Surface::Notice(e.to_string()), w, cx),
                }
                Self::reload_places(self.home.clone(), self.bookmarks.clone(), cx);
            }
            Cmd::Unpin(path) => {
                let Some(file) = self.bookmarks.clone() else {
                    return;
                };
                if let Err(e) = places::unpin(&file, &path) {
                    self.open(Surface::Notice(e.to_string()), w, cx);
                }
                Self::reload_places(self.home.clone(), self.bookmarks.clone(), cx);
            }
            Cmd::CopyText(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.flash("Address copied".into(), cx);
            }
            Cmd::CopyChosen => {
                if let Some(quick) = self.quick.clone() {
                    quick.update(cx, |quick, cx| quick.copy_chosen(cx));
                }
            }
            Cmd::OpenTerminal(path) => {
                if let Err(e) = platform::open_terminal(&path) {
                    self.open(Surface::Notice(e.to_string()), w, cx);
                }
            }
            Cmd::ShowTrash => {
                self.focus.focus(w);
                self.show_trash(cx)
            }
            Cmd::TrashItems(items) => {
                // One item's menu, not picked, leaves the picks be.
                let picks = items.as_ref().is_none_or(|items| {
                    let selected = &self.here().selected;
                    items.iter().any(|(name, i)| selected.get(name) == Some(i))
                });
                self.trash_or_restore(false, items, cx);
                if picks {
                    self.leave_select();
                }
            }
            Cmd::RestoreItems(items) => self.trash_or_restore(true, items, cx),
            Cmd::NoticeDetails => {
                if let Some(error) = self.notice.error.clone() {
                    self.dismiss_notice(cx);
                    self.open(Surface::Notice(error), w, cx);
                } else if let Some(skipped) = self.notice.skipped.clone() {
                    self.dismiss_notice(cx);
                    self.open(Surface::Skipped(skipped), w, cx);
                }
            }
            Cmd::Answer(id, answer) => {
                self.close(w);
                if let Some(job) = self.operations.iter().find(|j| j.id == id)
                    && let Ok(mut state) = job.progress.lock()
                {
                    state.answer(answer);
                }
            }
            Cmd::RetrySkipped(skipped) => {
                self.close(w);
                self.retry_skipped(skipped, cx);
            }
            Cmd::CancelOperation(id) => {
                if let Some(job) = self.operations.iter().find(|j| j.id == id) {
                    job.cancel.store(true, std::sync::atomic::Ordering::Release)
                }
            }
            Cmd::Launch(e, ask) => {
                // From a search result's menu, the search stays as it was,
                // as for the menu's other choices: closed, it went back to
                // the folder with the item selected, like Open item location.
                if !matches!(self.surface, Some(Surface::Search)) {
                    self.close(w);
                }
                self.launch(e, ask, w, cx);
            }
            Cmd::Close => self.close(w),
            Cmd::SortMenu => self.open_menu(MenuOf::Sort, MenuAt::Button("sort"), cx),
            Cmd::ReverseSort => self.update_directory_sort(|o| o.reversed = !o.reversed, w, cx),
            Cmd::Sort(key) => self.update_directory_sort(|o| o.key = key, w, cx),
            Cmd::Menu => self.open_menu(MenuOf::Main, MenuAt::Button("actions"), cx),
            Cmd::Inspect(e) => {
                // On one of several chosen together, Properties is of them
                // all, in the order they're shown.
                let chosen = &self.here().selected;
                if chosen.len() > 1 && chosen.get(&e.name) == Some(&e.inode) && !self.here().recent
                {
                    let entries: Vec<_> = self
                        .order
                        .iter()
                        .map(|&i| &self.entries[i])
                        .filter(|x| chosen.get(&x.name) == Some(&x.inode))
                        .cloned()
                        .collect();
                    if entries.len() > 1 {
                        self.open(Surface::InspectMany(entries), w, cx);
                        return;
                    }
                }
                self.open(Surface::Inspect(e), w, cx)
            }
            Cmd::InspectPlace(path) => {
                // Away from the window: a drive may be asleep, or a share gone.
                let read = cx
                    .background_executor()
                    .spawn(async move { properties_entry(&path) });
                cx.spawn_in(w, async move |this, cx| {
                    let read = read.await;
                    let _ = this.update_in(cx, |s, w, cx| {
                        match read {
                            // Something else was opened meanwhile.
                            _ if s.surface.as_ref().is_some_and(Surface::is_dialog) => {}
                            Ok(entry) => s.open(Surface::Inspect(entry), w, cx),
                            Err(error) => s.trouble = Some(error.to_string()),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Cmd::Location => {
                if matches!(self.surface, Some(Surface::Location))
                    && let Some(field) = &self.field
                {
                    field.update(cx, |f, cx| {
                        f.select_all(cx);
                        f.focus_handle(cx).focus(w);
                    });
                } else {
                    self.open(Surface::Location, w, cx);
                }
            }
            Cmd::ToggleSearch => {
                if matches!(self.surface, Some(Surface::Search)) {
                    self.close(w);
                } else {
                    self.dispatch(Cmd::Search, w, cx);
                }
            }
            Cmd::Search => self.search_command(w, cx),
            // Ctrl+R or Rename on one of several chosen items renames them all.
            Cmd::Rename(e)
                if self.here().selected.len() > 1
                    && self.here().selected.get(&e.name) == Some(&e.inode) =>
            {
                self.open_batch_rename(w, cx)
            }
            Cmd::Rename(e) => self.open(Surface::Rename(e), w, cx),
            Cmd::BatchMode(pattern) => {
                if let Some(batch) = &mut self.batch {
                    batch.pattern = pattern;
                    let field = batch.primary().clone();
                    field.read(cx).focus_handle(cx).focus(w);
                    self.field = Some(field);
                }
            }
            Cmd::BatchOrder(order) => {
                if let Some(batch) = &mut self.batch {
                    batch.order = order;
                }
            }
            Cmd::BatchInsert(piece) => {
                if let Some(batch) = &self.batch {
                    let field = batch.template.clone();
                    field.update(cx, |f, cx| f.replace_text_in_range(None, piece, w, cx));
                    field.read(cx).focus_handle(cx).focus(w);
                }
            }
            Cmd::NewFolder => self.open(Surface::NewFolder, w, cx),
            Cmd::NewFile => self.open(Surface::NewFile, w, cx),
            Cmd::Apply => self.apply_field(w, cx),
            Cmd::Go(p) => {
                self.close(w);
                self.focus.focus(w);
                self.go(p, Navigation::Open, cx)
            }
            // At phone width, back stays within Browse: where it leads is
            // what the back button says (Browse's list, never Recent).
            Cmd::Back
                if self.phone
                    && !self.browse_root
                    && !self.here().recent
                    && self
                        .page_back()
                        .is_some_and(|(_, cmd)| matches!(cmd, Cmd::BrowseRoot)) =>
            {
                self.dispatch(Cmd::BrowseRoot, w, cx)
            }
            Cmd::Back => {
                if let Some(p) = self.here_mut().history.take_back() {
                    self.close(w);
                    if p.location.recent {
                        self.restore_recent(p, Navigation::Back, cx);
                        self.focus_after_step("back", w);
                        return;
                    }
                    self.go(p.location.path, Navigation::Back, cx);
                    self.here_mut().focus = p.restore.focus;
                    self.here_mut().restore_offset = Some(p.restore.offset);
                    self.focus_after_step("back", w);
                }
            }
            // Forward from Browse's list, to the folder it was gone back to
            // from.
            Cmd::Forward if self.phone && self.browse_root && self.list_over => {
                self.close(w);
                self.slide_page(1.);
                self.browse_root = false;
                self.list_over = false;
                self.focus.focus(w);
                cx.notify();
            }
            Cmd::Forward => {
                if let Some(p) = self.here_mut().history.take_forward() {
                    self.close(w);
                    if p.location.recent {
                        self.restore_recent(p, Navigation::Forward, cx);
                        self.focus_after_step("forward", w);
                        return;
                    }
                    self.go(p.location.path, Navigation::Forward, cx);
                    self.here_mut().focus = p.restore.focus;
                    self.here_mut().restore_offset = Some(p.restore.offset);
                    self.focus_after_step("forward", w);
                }
            }
            Cmd::Up => {
                if let Some(p) = outside::shown(&self.here().path)
                    .parent()
                    .map(Path::to_owned)
                {
                    self.close(w);
                    self.focus.focus(w);
                    self.go(p, Navigation::Open, cx)
                }
            }
            Cmd::ShowRecent => {
                self.close(w);
                let there = self.here().recent;
                self.show_recent(Navigation::Open, cx);
                if !there {
                    self.slide_page(0.);
                }
                self.focus.focus(w);
            }
            Cmd::FileHistory(on) => self.set_file_history(on, cx),
            Cmd::HideFromRecent(path, hidden) => {
                let mut prefs = self.preferences.clone();
                prefs.set_hidden_from_recent(path, hidden);
                self.save_preferences(prefs, w, cx);
                if self.here().recent {
                    self.load_recent(cx);
                }
            }
            Cmd::AddFolders(kind) => self.choose_folders(kind, w, cx),
            Cmd::SplitView => {
                self.close(w);
                self.toggle_split(w, cx)
            }
            Cmd::ConnectTo(uri, login, choice) => {
                self.close(w);
                self.connect(uri, login, choice, w, cx)
            }
            Cmd::Disconnect(uri) => self.disconnect(uri, cx),
            Cmd::OpenDevice(uri) => {
                self.focus.focus(w);
                self.open_device(uri, w, cx)
            }
            Cmd::Hidden => self.toggle_hidden(w, cx),
            Cmd::View => {
                self.here_mut().list = !self.here().list;
            }
            Cmd::CloseView => self.close_view(w, cx),
            Cmd::NewTab => self.open_tab(self.home.clone(), false, w, cx),
            Cmd::OpenTab(path) => {
                self.close(w);
                self.open_tab(path, true, w, cx)
            }
            Cmd::ShowTab(id) => {
                self.show_tab(id, w, cx);
                self.focus.focus(w);
            }
            Cmd::StepTab(by) => self.step_tab(by, w, cx),
            Cmd::Activate(e) => self.activate(e, w, cx),
            Cmd::Toggle(e) => self.toggle_pick(crate::view::item::Source::Folder, &e),
            Cmd::Select(e) => self.select_from(&e),
            Cmd::FinishSelection => self.leave_select(),
            Cmd::CloseWhenDone => {
                self.close_when_done = true;
                self.close(w);
            }
            Cmd::StopAndClose => {
                self.close_when_done = true;
                self.close(w);
                // Each stops and removes what it had half built; the window
                // closes once they have.
                let stop = |jobs: &[Job]| {
                    for job in jobs {
                        job.cancel.store(true, std::sync::atomic::Ordering::Release);
                    }
                };
                stop(&self.operations);
                self.checking.clear();
                self.clashes.clear();
                if let Some(pane) = &self.pane {
                    pane.update(cx, |pane, _| {
                        stop(&pane.operations);
                        pane.checking.clear();
                        pane.clashes.clear();
                    });
                }
            }
            Cmd::SelectAll if self.here().recent => {
                for i in &self.recent_items {
                    self.recent_selected.insert(i.path.clone(), i.inode);
                }
            }
            Cmd::SelectAll if self.showing_results() => {
                let here = self.here().path.clone();
                for h in &self.search_hits {
                    self.search_selected.insert(here.join(&h.path), h.inode);
                }
            }
            Cmd::SelectAll => {
                let all: Selection<_> = self
                    .order
                    .iter()
                    .map(|i| (self.entries[*i].name.clone(), self.entries[*i].inode))
                    .collect();
                self.here_mut().automatic_selection = None;
                self.here_mut().selected = all;
            }
            Cmd::Range(e) => self.select_range(e),
            Cmd::Copy(ref target) | Cmd::Cut(ref target) => {
                // Acted on, the picks are done with; one item's menu, not
                // picked, leaves them be.
                let picks = target
                    .as_ref()
                    .is_none_or(|e| self.is_picked(self.shown_source(), e));
                let cut = matches!(cmd, Cmd::Cut(_));
                self.copy_to_clipboard(target.clone(), cut, w, cx);
                if picks {
                    self.leave_select();
                }
            }
            Cmd::Undo => self.undo(cx),
            Cmd::Redo => self.redo(cx),
            Cmd::Paste => self.paste(w, cx),
        }
        cx.notify()
    }
}

impl Browser {
    /// After going back or forward by the header button `id`: the focus
    /// stays on it, to press again, while there's somewhere to go. From
    /// anywhere else, it goes to the files.
    fn focus_after_step(&self, id: &'static str, w: &mut Window) {
        let pressed = self
            .ring
            .existing(&id.into())
            .is_some_and(|button| button.is_focused(w));
        if !pressed || !self.can_step(id) {
            self.focus.focus(w);
        }
    }

    /// Whether the history leads anywhere, `back` or `forward`.
    pub(crate) fn can_step(&self, id: &str) -> bool {
        let history = &self.here().history;
        match (id, self.stepped) {
            ("back", Some(true)) | ("forward", Some(false)) => true,
            ("back", Some(false)) => history.back_len() > 1,
            (_, Some(true)) => history.forward_len() > 1,
            ("back", None) => history.previous().is_some(),
            _ => history.next().is_some(),
        }
    }

    /// Ctrl+W: a tab beside others closes. Alone on its side, the second
    /// pane closes the split view; the first, with a
    /// second beside it, gives the window to that pane's folder (taking over
    /// its file operations); alone, the window closes, once no file
    /// operation is running.
    fn close_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.count() > 1 {
            self.close_tab(self.tabs.id(self.tabs.shown()), w, cx);
            return;
        }
        if self.is_pane() {
            self.toggle_split(w, cx);
            return;
        }
        if let Some(pane) = self.pane.clone() {
            // The second side's tabs come over whole.
            let own = self.tabs.id(0);
            if let Some(shown) = self.keep_tabs(&pane, w, cx) {
                self.close_pane(w, cx);
                self.show_tab(shown, w, cx);
                self.close_tab(own, w, cx);
                return;
            }
            let (path, recent) = {
                let p = pane.read(cx);
                (p.here().path.clone(), p.here().recent)
            };
            // Its file operations carry on here.
            self.close_pane(w, cx);
            self.go(path, Navigation::Open, cx);
            if recent {
                self.show_recent(Navigation::Open, cx);
            }
            self.focus.focus(w);
            return;
        }
        self.close_window(w, cx);
    }
    /// Closes the window, keeping its size, unless a file operation is
    /// running, which says to wait.
    fn close_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.any_busy(cx) {
            self.open(Surface::CloseBusy, w, cx)
        } else {
            self.persist_window_size();
            w.remove_window()
        }
    }
}
/// An entry Properties can open for a sidebar folder. It is named by its full
/// path, which Properties joins onto the current folder unchanged.
fn properties_entry(path: &Path) -> std::io::Result<Entry> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path)?;
    Ok(Entry {
        name: path.as_os_str().to_os_string(),
        inode: meta.ino(),
        directory: meta.is_dir(),
        link: meta.is_symlink(),
        version: None,
    })
}

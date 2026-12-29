//! File, Trash and clipboard commands.
use crate::*;
use jellyfiche_core::{catalog::Version, edited};
use jellyfiche_player::trim;

impl Browser {
    pub(super) fn import_files(
        &mut self,
        paths: Vec<PathBuf>,
        target: Option<Entry>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if target.as_ref().is_some_and(|e| !e.directory || e.link) {
            return;
        }
        if self
            .surface
            .as_ref()
            .is_some_and(|s| !matches!(s, Surface::Search))
            || self.viewing_trash()
        {
            return;
        }
        // Jellyfiche's own drag comes back as paths when it is dropped in the
        // window: it moves or copies as the drag says, not as an import.
        // From the other pane of a split view, this pane takes it over.
        let dropped: std::collections::HashSet<&PathBuf> = paths.iter().collect();
        let matches = |drag: &DragFiles| {
            drag.sources.len() == paths.len()
                && drag
                    .sources
                    .iter()
                    .all(|(name, _)| dropped.contains(&drag.parent.join(name)))
        };
        if self.drag_files.is_none()
            && self
                .other_pane()
                .is_some_and(|o| o.read(cx).drag_files.as_ref().is_some_and(matches))
        {
            self.adopt_drag(cx);
        }
        if let Some(drag) = self.drag_files.take_if(|drag| matches(drag)) {
            if let Some(t) = target.as_ref().filter(|t| t.directory && !t.link) {
                self.land(&t.name, w);
            }
            match target {
                Some(target)
                    if drag.parent == self.here().path
                        && Path::new(&target.name).components().count() == 1
                        && drag.all_in_parent() =>
                {
                    self.drop_files(drag, target, w, cx)
                }
                target => {
                    let dest =
                        target.map_or(self.here().path.clone(), |e| self.here().path.join(e.name));
                    let moving = drag.moving && (drag.forced || same_drive(&drag.parent, &dest));
                    let items = drag
                        .sources
                        .iter()
                        .map(|(name, inode)| (drag.parent.join(name), Some(*inode)))
                        .collect();
                    self.drag_visual = None;
                    self.pressed = None;
                    self.begin_transfer(
                        Transfer::Paste(file_clipboard::Files { items, cut: moving }, dest),
                        w,
                        cx,
                    );
                }
            }
            return;
        }
        let (path, inode) = target.map_or((self.here().path.clone(), None), |e| {
            (self.here().path.join(e.name), Some(e.inode))
        });
        self.begin_transfer(Transfer::Import(paths, path, inode), w, cx);
    }

    pub(super) fn drop_files(
        &mut self,
        mut drag: DragFiles,
        target: Entry,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.surface.is_none() && !self.viewing_trash() && target.directory && !target.link {
            self.land(&target.name, w);
        }
        self.drag_visual = None;
        self.pressed = None;
        if self.surface.is_some() || self.viewing_trash() || !target.directory || target.link {
            return;
        }
        if self.epoch == drag.epoch && self.here().path == drag.parent && drag.all_in_parent() {
            let dest = drag.parent.join(&target.name);
            drag.moving = drag.moving && (drag.forced || same_drive(&drag.parent, &dest));
            self.begin_transfer(Transfer::Drop(drag, target), w, cx);
        } else {
            // From another folder, as after a drag opened this one: its
            // items go by their paths, as a paste.
            let dest = self.here().path.join(&target.name);
            let moving = drag.moving && (drag.forced || same_drive(&drag.parent, &dest));
            let items = drag
                .sources
                .iter()
                .map(|(name, inode)| (drag.parent.join(name), Some(*inode)))
                .collect();
            self.begin_transfer(
                Transfer::Paste(file_clipboard::Files { items, cut: moving }, dest),
                w,
                cx,
            );
        }
    }

    /// Starts a copy or move, first asking what to do if any names clash.
    fn begin_transfer(&mut self, transfer: Transfer, w: &mut Window, cx: &mut Context<Self>) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.checking.push(id);
        // Its pane may close meanwhile, and the window's other one takes it on.
        let host = self.job_host.clone();
        let (sources, dest) = transfer.sources();
        // A share or a phone takes its time to say.
        let clashes = cx
            .background_executor()
            .spawn(async move { operations::conflicts(&sources, &dest) });
        cx.spawn_in(w, async move |this, cx| {
            let clashes = clashes.await;
            let this = host.borrow().clone().unwrap_or(this);
            let _ = this.update_in(cx, |s, w, cx| {
                let Some(at) = s.checking.iter().position(|check| *check == id) else {
                    // Stopped, as the window closes.
                    return;
                };
                s.checking.remove(at);
                cx.notify();
                if clashes.is_empty() {
                    s.run_transfer(Arc::new(transfer), operations::Conflict::Fail, cx);
                } else {
                    s.clashes.push_back((Arc::new(transfer), clashes.into()));
                    s.ask_about_clashes(w, cx);
                }
            });
        })
        .detach();
    }

    /// Asks what to do about names that clash, once no other dialog is open:
    /// over one, Enter would answer what's never been read.
    pub(crate) fn ask_about_clashes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.surface.as_ref().is_none_or(|s| !s.is_dialog())
            && let Some((transfer, names)) = self.clashes.pop_front()
        {
            self.open(Surface::Conflict(transfer, names), w, cx);
            cx.notify();
        }
    }

    pub(super) fn resolve_transfer(
        &mut self,
        transfer: Arc<Transfer>,
        conflict: operations::Conflict,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close(w);
        self.run_transfer(transfer, conflict, cx);
    }

    fn run_transfer(
        &mut self,
        transfer: Arc<Transfer>,
        conflict: operations::Conflict,
        cx: &mut Context<Self>,
    ) {
        let cancel = self.cancel.clone();
        let cancelled = move || cancel.load(std::sync::atomic::Ordering::Acquire);
        match (*transfer).clone() {
            Transfer::Paste(files, parent) => {
                self.pending_cut = files.cut.then(|| files.clone());
                let title = transfer_title(files.cut, files.items.len(), &parent);
                self.operation(
                    title,
                    move || {
                        operations::paste_files(
                            &files.items,
                            &parent,
                            files.cut,
                            conflict,
                            cancelled,
                        )
                    },
                    cx,
                );
            }
            Transfer::Import(paths, path, inode) => {
                let count = paths.len();
                let title = transfer_title(false, count, &path);
                self.operation_with_feedback(
                    title,
                    Some(format!("Copied {}", properties::items(count))),
                    move || operations::import_files(&paths, &path, inode, conflict, cancelled),
                    cx,
                );
            }
            Transfer::Drop(drag, target) => {
                let verb = if drag.moving { "Moved" } else { "Copied" };
                let count = drag.sources.len();
                let items = properties::items(count);
                let message = format!("{verb} {items} to {}", label(&target.name));
                let title = transfer_title(drag.moving, count, &drag.parent.join(&target.name));
                self.operation_with_feedback(
                    title,
                    Some(message),
                    move || {
                        operations::drop_files(
                            drag.moving,
                            &drag.parent,
                            &target.name,
                            target.inode,
                            &drag.sources,
                            conflict,
                            cancelled,
                        )
                    },
                    cx,
                );
            }
        }
    }

    /// Saves what was edited in the quick view: a copy beside the file, or in
    /// its place, the file as it was then in the Trash.
    pub(super) fn save_edit(&mut self, copy: bool, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(Surface::QuickLook(entry)), Some(quick)) =
            (self.surface.clone(), self.quick.clone())
        else {
            return;
        };
        let Some(change) = quick.read(cx).change() else {
            return;
        };
        let trash = match copy {
            true => None,
            false => match self.trash_home.clone() {
                Some(home) => Some(home),
                None => return,
            },
        };
        quick.update(cx, |quick, cx| quick.saving(Some(self.cancel.clone()), cx));
        let path = self.here().path.join(&entry.name);
        let (inode, cancel) = (entry.inode, self.cancel.clone());
        let (saved, hears) = async_channel::bounded(1);
        let original = path.clone();
        self.operation_with_feedback(
            format!("Saving {}", label(&entry.name)),
            Some(if copy { "Copy saved" } else { "Saved" }.into()),
            move || {
                let name = edited::save(&path, inode, trash.as_deref(), |from, to| {
                    let Some(part) = change.part else {
                        edited::edit_picture(from, to, change.turn, change.crop)?;
                        return match cancel.load(std::sync::atomic::Ordering::Acquire) {
                            true => Err(std::io::ErrorKind::Interrupted.into()),
                            false => Ok(()),
                        };
                    };
                    let size = from.metadata()?.len() as f64;
                    trim::save(from, to, &part, |share| {
                        jellyfiche_core::progress::reached((size * f64::from(share)) as u64);
                        !cancel.load(std::sync::atomic::Ordering::Acquire)
                    })
                })?;
                let path = path.with_file_name(name);
                if let Ok(meta) = std::fs::symlink_metadata(&path) {
                    let _ = saved.try_send((path, meta));
                }
                Ok(())
            },
            cx,
        );
        cx.spawn_in(w, async move |this, cx| {
            let saved = hears.recv().await;
            let _ = this.update_in(cx, |s, w, cx| {
                // Another file, or none, may show by now.
                let still = matches!(&s.surface, Some(Surface::QuickLook(e)) if *e == entry);
                let Some(quick) = s.quick.clone().filter(|_| still) else {
                    return;
                };
                let Ok((path, meta)) = saved else {
                    return quick.update(cx, |quick, cx| quick.saving(None, cx));
                };
                // The view goes to what was saved, where it's one of those
                // that can be stepped through: a copy isn't in a search.
                let listed = s.quick_search.is_none() && !s.here().recent;
                if copy && !listed {
                    return quick.update(cx, |quick, cx| quick.stop_edit(cx));
                }
                let name = match path == original {
                    true => entry.name.clone(),
                    false => path.file_name().unwrap_or_default().to_os_string(),
                };
                let entry = Entry {
                    version: Some(Version::of(&meta)),
                    name,
                    inode: std::os::unix::fs::MetadataExt::ino(&meta),
                    ..entry
                };
                if let Some(saved) = s.quick_search.as_mut()
                    && let Some(hit) = saved.index.and_then(|at| saved.hits.get_mut(at))
                {
                    hit.inode = entry.inode;
                }
                if listed {
                    s.here_mut().focus = Some(entry.name.clone());
                }
                s.surface = Some(Surface::QuickLook(entry.clone()));
                s.show_quick(entry, 0, false, w, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Copies or moves what a job left out once more.
    pub(super) fn retry_skipped(
        &mut self,
        skipped: Arc<[jellyfiche_core::progress::Skipped]>,
        cx: &mut Context<Self>,
    ) {
        let cancel = self.cancel.clone();
        let cancelled = move || cancel.load(std::sync::atomic::Ordering::Acquire);
        let moving = skipped
            .iter()
            .any(|item| item.doing == jellyfiche_core::progress::Doing::Moving);
        let count = skipped.len();
        let skipped_items = format!(
            "{} skipped {}",
            properties::grouped(count as u64),
            crate::names::items_word(count)
        );
        let (doing, done) = match moving {
            true => ("Moving", "Moved"),
            false => ("Copying", "Copied"),
        };
        self.operation_with_feedback(
            format!("{doing} {skipped_items}"),
            Some(format!("{done} {}", properties::items(count))),
            move || operations::retry(&skipped, cancelled),
            cx,
        );
    }

    pub(super) fn empty_trash(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.is_trash(&self.here().path) {
            return;
        }
        let path = self.here().path.clone();
        let home = self.trash_home.clone();
        let epoch = self.epoch;
        let handle = w.window_handle();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    trash::plan_empty(
                        &path,
                        home.as_deref()
                            .ok_or_else(|| std::io::Error::other("Trash unavailable"))?,
                    )
                })
                .await;
            let _ = handle.update(cx, |_, w, cx| {
                let _ = this.update(cx, |s, cx| {
                    if s.epoch != epoch || s.surface.is_some() {
                        return;
                    }
                    let surface = match result {
                        Ok(plan) if !plan.entries.is_empty() => Surface::EmptyTrash(Arc::new(plan)),
                        Ok(_) => Surface::Notice("Trash is already empty".into()),
                        Err(e) => Surface::Notice(e.to_string()),
                    };
                    s.open(surface, w, cx);
                });
            });
        })
        .detach();
    }

    pub(super) fn confirm_empty_trash(
        &mut self,
        plan: Arc<trash::EmptyPlan>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(home) = self.trash_home.clone() else {
            return;
        };
        let cancel = self.cancel.clone();
        self.close(w);
        self.operation_with_feedback(
            "Emptying Trash".into(),
            Some("Trash emptied".into()),
            move || {
                trash::empty(&plan, &home, || {
                    cancel.load(std::sync::atomic::Ordering::Acquire)
                })
            },
            cx,
        );
    }

    pub(super) fn show_trash(&mut self, cx: &mut Context<Self>) {
        let path = self.here().path.clone();
        let epoch = self.epoch;
        let home = self.trash_home.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { trash::files_for(&path, home.as_deref()) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.epoch != epoch || s.surface.is_some() {
                    return;
                }
                match result {
                    Ok(path) => s.go(path, Navigation::Open, cx),
                    Err(e) => s.trouble = Some(e.to_string()),
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(super) fn trash_or_restore(
        &mut self,
        restoring: bool,
        items: Option<Arc<[(OsString, u64)]>>,
        cx: &mut Context<Self>,
    ) {
        let in_trash = self.is_trash(&self.here().path);
        if restoring != in_trash {
            return;
        }
        let items: Vec<_> = if let Some(items) = items {
            items.to_vec()
        } else if self.here().selected.is_empty() {
            self.keyed_item()
                .map(|e| (e.name, e.inode))
                .into_iter()
                .collect()
        } else {
            self.here()
                .selected
                .iter()
                .map(|(n, i)| (n.clone(), *i))
                .collect()
        };
        if items.is_empty() {
            return;
        }
        let path = self.here().path.clone();
        let cancel = self.cancel.clone();
        let home = self.trash_home.clone();
        let subject = if items.len() == 1 {
            label(&items[0].0)
        } else {
            properties::items(items.len())
        };
        let message = if restoring {
            format!("Restored {subject}")
        } else {
            format!("Moved {subject} to Trash")
        };
        if !restoring {
            self.trash_animation_path = Some(path.clone());
        }
        let title = if restoring {
            format!("Restoring {subject}")
        } else {
            format!("Moving {subject} to Trash")
        };
        self.operation_with_feedback(
            title,
            Some(message),
            move || {
                let home =
                    home.ok_or_else(|| std::io::Error::other("Home data directory unavailable"))?;
                let count = items.len();
                for (i, (name, inode)) in items.into_iter().enumerate() {
                    crate::progress::step(i, count);
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        return Err(std::io::Error::other(format!(
                            "Cancelled after {i} of {count} items"
                        )));
                    }
                    let result = if restoring {
                        trash::restore(&path, &name, inode, &home)
                    } else {
                        trash::put(&path, &name, inode, &home).map(|_| ())
                    };
                    result.map_err(|e| {
                        std::io::Error::other(format!(
                            "Completed {i} of {count} items. {}: {e}",
                            crate::names::label(&name)
                        ))
                    })?;
                }
                Ok(())
            },
            cx,
        )
    }

    /// Opens the rename of the chosen items, in the order the folder shows
    /// them, starting with find and replace.
    pub(crate) fn open_batch_rename(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let parent = self.here().path.clone();
        let items: Vec<_> = self
            .order
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|e| self.here().selected.get(&e.name) == Some(&e.inode))
            .map(|e| batch_rename::Item {
                name: e.name.clone(),
                inode: e.inode,
                directory: e.directory && !e.link,
                // Read next (`read_batch_dates`).
                modified: 0,
            })
            .collect();
        if items.len() < 2 {
            return;
        }
        let field = |text: &str, cx: &mut Context<Self>| {
            let text = text.to_owned();
            let end = text.len();
            cx.new(|cx| fields::new_field(text, end, false, cx))
        };
        let (find, with) = (field("", cx), field("", cx));
        let template = field(batch_rename::NAME, cx);
        let watch =
            |f: &Entity<TextInput>, cx: &mut Context<Self>| cx.observe(f, |_, _, cx| cx.notify());
        let _watch = [watch(&find, cx), watch(&with, cx), watch(&template, cx)];
        self.batch = Some(BatchRename {
            items,
            dated: false,
            pattern: false,
            order: batch_rename::Order::Shown,
            find,
            with,
            template,
            _watch,
        });
        self.open(Surface::BatchRename, w, cx);
        self.read_batch_dates(parent, cx);
        if let Some(batch) = &self.batch {
            let field = batch.primary().clone();
            field.read(cx).focus_handle(cx).focus(w);
            self.field = Some(field);
        }
    }

    /// When each was modified, for a name or an order made of that.
    fn read_batch_dates(&mut self, parent: PathBuf, cx: &mut Context<Self>) {
        use std::os::unix::fs::MetadataExt;
        let Some(batch) = &self.batch else { return };
        let names: Vec<_> = batch.items.iter().map(|item| item.name.clone()).collect();
        let read = cx.background_executor().spawn(async move {
            let when = |name: OsString| {
                let about = std::fs::symlink_metadata(parent.join(&name));
                (name, about.map_or(0, |about| about.mtime()))
            };
            let read = names.into_iter().map(when);
            read.collect::<std::collections::HashMap<_, _>>()
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |s, cx| {
                // Not another's, opened since.
                if let Some(batch) = &mut s.batch
                    && batch.items.iter().all(|item| read.contains_key(&item.name))
                {
                    for item in &mut batch.items {
                        item.modified = read[&item.name];
                    }
                    batch.dated = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The new names and why they can't be used, if they can't.
    pub(crate) fn batch_plan(&self, cx: &App) -> Option<(Vec<OsString>, Option<String>)> {
        let batch = self.batch.as_ref()?;
        let names = batch_rename::plan(&batch.items, &batch.rule(cx));
        let renamed: std::collections::HashSet<_> =
            batch.items.iter().map(|item| &item.name).collect();
        let others: std::collections::HashSet<OsString> = self
            .entries
            .iter()
            .filter(|e| !renamed.contains(&e.name))
            .map(|e| e.name.clone())
            .collect();
        let problem = batch_rename::problem(&batch.items, &names, &others);
        Some((names, problem))
    }

    fn apply_batch_rename(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((names, problem)) = self.batch_plan(cx) else {
            return;
        };
        let Some(batch) = &self.batch else { return };
        if problem.is_some() || batch.awaits_dates(cx) {
            return;
        }
        let items = batch.items.clone();
        let changed = items
            .iter()
            .zip(&names)
            .filter(|(i, n)| &i.name != *n)
            .count();
        self.close(w);
        if changed == 0 {
            return;
        }
        // The renamed items come back selected.
        self.here_mut().select_on_load = names.clone();
        let parent = self.here().path.clone();
        let cancel = self.cancel.clone();
        let changed = properties::items(changed);
        self.operation_with_feedback(
            format!("Renaming {changed}"),
            Some(format!("Renamed {changed}")),
            move || {
                batch_rename::apply(&parent, &items, &names, || {
                    cancel.load(std::sync::atomic::Ordering::Acquire)
                })
            },
            cx,
        );
    }

    pub(super) fn apply_field(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.surface, Some(Surface::BatchRename)) {
            self.apply_batch_rename(w, cx);
            return;
        }
        if matches!(self.surface, Some(Surface::Login)) {
            if let Some(form) = &self.login {
                let login = crate::network::Login {
                    user: form.user.read(cx).text().to_string(),
                    password: form.password.read(cx).text().to_string(),
                };
                let uri = form.uri.clone();
                self.dispatch(Cmd::ConnectTo(uri, Some(login), None), w, cx);
            }
            return;
        }
        let Some(field) = &self.field else { return };
        if field.read(cx).is_composing() {
            return;
        }
        let v = field.read(cx).text().to_string();
        if matches!(
            self.surface,
            Some(
                Surface::Rename(_) | Surface::NewFolder | Surface::NewFile | Surface::Compress(..)
            )
        ) {
            let error = if v.is_empty() {
                Some("Enter a name.")
            } else if v == "." || v == ".." || v.contains(['/', '\0']) {
                Some("Choose a single name without a slash or a reserved directory name.")
            } else {
                None
            };
            if let Some(text) = error {
                self.name_error = Some(text.into());
                cx.notify();
                return;
            }
        }
        match self.surface.clone() {
            // A network address connects, then opens where it's browsed.
            Some(Surface::Location) if crate::network::is_address(&v) => {
                self.dispatch(Cmd::ConnectTo(v, None, None), w, cx)
            }
            Some(Surface::Location) => {
                let Some(path) = jellyfiche_core::navigation::resolve_local(
                    &v,
                    &outside::shown(&self.here().path),
                    &self.home,
                ) else {
                    return;
                };
                self.close(w);
                self.go(path, Navigation::Open, cx)
            }
            Some(Surface::Rename(e)) if e.name == std::ffi::OsStr::new(&v) => self.close(w),
            Some(Surface::Rename(e)) => {
                let parent = self.here().path.clone();
                self.close(w);
                self.operation(
                    "Renaming".into(),
                    move || operations::rename(&parent, &e.name, e.inode, v.as_ref()),
                    cx,
                )
            }
            Some(Surface::Compress(items, format)) => {
                let path = self.here().path.clone();
                let name = if v.ends_with(format.extension()) {
                    v
                } else {
                    format!("{v}{}", format.extension())
                };
                let cancel = self.cancel.clone();
                self.close(w);
                self.operation_with_feedback(
                    format!("Compressing {name}"),
                    Some(format!("Created {name}")),
                    move || {
                        archive::create(&path, &items, std::ffi::OsStr::new(&name), format, || {
                            cancel.load(std::sync::atomic::Ordering::Acquire)
                        })
                    },
                    cx,
                );
            }
            Some(Surface::NewFile) => {
                let path = self.here().path.clone();
                self.pending_created = Some(path.join(&v));
                self.close(w);
                self.operation(
                    "Creating file".into(),
                    move || operations::empty_file(&path, v.as_ref()),
                    cx,
                )
            }
            Some(Surface::NewFolder) => {
                let path = self.here().path.clone();
                self.pending_created = Some(path.join(&v));
                self.close(w);
                self.operation(
                    "Creating folder".into(),
                    move || operations::mkdir(&path, v.as_ref()),
                    cx,
                )
            }
            Some(Surface::ArchivePassword(path, inode)) if !v.is_empty() => {
                self.close(w);
                self.extract_archive(path, inode, Some(v), w, cx);
            }
            Some(Surface::Unlock(id)) if !v.is_empty() && !self.unlocking => {
                self.unlocking = true;
                self.name_error = None;
                cx.notify();
                cx.spawn_in(w, async move |this, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(drives::unlock(id.clone(), v))
                        .await;
                    let _ = this.update_in(cx, |s, w, cx| {
                        s.unlocking = false;
                        // Only act if the dialog is still this one.
                        if !matches!(&s.surface, Some(Surface::Unlock(open)) if *open == id) {
                            return;
                        }
                        match result {
                            Ok(path) => {
                                s.close(w);
                                s.go(path, Navigation::Open, cx)
                            }
                            Err(e) => {
                                s.name_error = Some(drives::describe(&e));
                                if let Some(field) = &s.field {
                                    field.update(cx, |f, cx| f.select_all(cx));
                                }
                            }
                        }
                        cx.notify()
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    pub(super) fn copy_to_clipboard(
        &mut self,
        target: Option<Entry>,
        cut: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = if let Some(e) = target {
            vec![(self.here().path.join(e.name), Some(e.inode))]
        } else if self.here().recent {
            self.picked_paths()
                .into_iter()
                .map(|(path, inode)| (path, Some(inode)))
                .collect()
        } else if matches!(self.surface, Some(Surface::Search)) && !self.chosen_results().is_empty()
        {
            self.chosen_results()
                .into_iter()
                .map(|(path, inode)| (path, Some(inode)))
                .collect()
        } else if matches!(self.surface, Some(Surface::Search)) && self.result_index.is_some() {
            self.result_index
                .and_then(|i| self.search_hits.get(i))
                .map(|e| vec![(self.here().path.join(&e.path), Some(e.inode))])
                .unwrap_or_default()
        } else if !self.here().selected.is_empty() {
            self.entries
                .iter()
                .filter(|e| self.here().selected.get(&e.name) == Some(&e.inode))
                .map(|e| (self.here().path.join(&e.name), Some(e.inode)))
                .collect()
        } else {
            self.keyed_item()
                .map(|e| vec![(self.here().path.join(e.name), Some(e.inode))])
                .unwrap_or_default()
        };
        // Nothing focused or selected (for example an empty folder): leave the
        // clipboard alone rather than reporting the selection limit.
        if items.is_empty() {
            return;
        }
        let files = file_clipboard::Files { items, cut };
        match files.clipboard() {
            Ok(item) => {
                cx.write_to_clipboard(item);
                self.cut_paths = match cut {
                    true => files.items.iter().map(|(path, _)| path.clone()).collect(),
                    false => Default::default(),
                };
                self.copy = Some(files);
            }
            Err(e) => self.open(Surface::Notice(e.to_string()), w, cx),
        }
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        if !self.busy && undo::can_undo(&self.undo_history) {
            let history = self.undo_history.clone();
            self.operation_with_feedback(
                "Undoing".into(),
                Some("Undone".into()),
                move || undo::run(&history),
                cx,
            );
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        if !self.busy && undo::can_redo(&self.undo_history) {
            let history = self.undo_history.clone();
            self.operation_with_feedback(
                "Redoing".into(),
                Some("Redone".into()),
                move || undo::redo(&history),
                cx,
            );
        }
    }

    pub(super) fn paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let mut read = cx.read_from_clipboard_async();
        let parent = self.here().path.clone();
        if let Some(item) = file_clipboard::ready(&mut read) {
            self.paste_item(item, parent, w, cx);
            return;
        }
        // Keep the original destination if the user navigates while the
        // other app writes its selection. Never paste into the new folder.
        cx.spawn_in(w, async move |this, cx| {
            let item = read.await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.paste_item(item, parent, w, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn paste_item(
        &mut self,
        item: Option<ClipboardItem>,
        parent: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = item
            .ok_or_else(|| std::io::Error::other("Clipboard is empty"))
            .and_then(|v| file_clipboard::payload(&v));
        match files {
            Ok(file_clipboard::Payload::Files(mut files)) => {
                if let Some(local) = &self.copy
                    && local.same_payload(&files)
                {
                    files = local.clone();
                }
                self.begin_transfer(Transfer::Paste(files, parent), w, cx);
            }
            Ok(file_clipboard::Payload::Data {
                bytes,
                extension,
                stem,
            }) => {
                let cancel = self.cancel.clone();
                self.pending_cut = None;
                self.operation_with_feedback(
                    "Pasting".into(),
                    Some(format!("Pasted {extension} file")),
                    move || {
                        operations::paste_data(&parent, &bytes, stem, extension, || {
                            cancel.load(std::sync::atomic::Ordering::Acquire)
                        })
                    },
                    cx,
                );
            }
            Err(e) => self.open(Surface::Notice(e.to_string()), w, cx),
        }
    }
}

/// Whether two folders are on the same drive, where a drag moves.
fn same_drive(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // Phones and shares are all under one mount, /run/user/1000/gvfs, each a
    // folder of it.
    let gvfs = jellyfiche_core::watch::gvfs;
    if gvfs(a) || gvfs(b) {
        let place = |path: &Path| path.components().take(6).collect::<PathBuf>();
        return gvfs(a) && gvfs(b) && place(a) == place(b);
    }
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev(),
        _ => false,
    }
}

/// "Copying 3 items to Projects": what the progress pill says a transfer does.
fn transfer_title(moving: bool, count: usize, dest: &std::path::Path) -> String {
    let verb = if moving { "Moving" } else { "Copying" };
    let items = properties::items(count);
    let place = dest
        .file_name()
        .map_or_else(|| outside::shown(dest).display().to_string(), label);
    format!("{verb} {items} to {place}")
}

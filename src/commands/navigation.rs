//! Navigation, search, sorting and selection commands.
use crate::*;

impl Browser {
    /// Whether a place is opened in a while, not at once.
    pub(super) fn opens_late(&self, cmd: &Cmd) -> bool {
        match cmd {
            Cmd::ShowTrash | Cmd::OpenDevice(_) => true,
            Cmd::Drive(id) => {
                let mut drives = self.drives.iter();
                drives.any(|drive| drive.id == *id && drive.mount.is_none())
            }
            _ => false,
        }
    }
    pub(super) fn open_drive(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drive) = self.drives.iter().find(|d| d.id == id).cloned() else {
            return;
        };
        if let Some(path) = drive.mount {
            self.close(w);
            self.focus.focus(w);
            self.go(path, Navigation::Open, cx)
        } else if drive.locked {
            self.open(Surface::Unlock(id), w, cx);
        } else if drive.state == "No filesystem" {
            self.open(
                Surface::Notice(format!(
                    "{} has no filesystem Jellyfiche can open. Use Disks to format it.",
                    drive.name
                )),
                w,
                cx,
            );
        } else {
            self.close(w);
            self.focus.focus(w);
            let message = format!("Mounting {}…", drive.name);
            self.drive_action(message, drive.name, drives::mount(id), cx);
        }
    }

    /// Runs a mount or unlock in the background, then opens the result.
    pub(super) fn drive_action(
        &mut self,
        message: String,
        name: String,
        action: impl std::future::Future<Output = zbus::Result<PathBuf>> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.say(message, cx);
        let from = self.standing();
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(action).await;
            let _ = this.update(cx, |s, cx| {
                s.dismiss_notice(cx);
                match result {
                    Ok(path) => s.arrived(path, &name, &from, cx),
                    Err(e) => s.trouble = Some(drives::describe(&e)),
                }
                cx.notify()
            });
        })
        .detach();
    }

    /// Attaches and mounts the disk image at `path`, then opens it; an
    /// encrypted one asks for its passphrase first, as a locked drive does.
    pub(crate) fn open_image(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().map(label).unwrap_or_default();
        self.say(format!("Mounting {name}…"), cx);
        let from = self.standing();
        cx.spawn_in(w, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(drives::mount_image(path))
                .await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.dismiss_notice(cx);
                match result {
                    Ok(drives::ImageOpened::Mounted(path)) => s.arrived(path, &name, &from, cx),
                    // Something else is being done: it's asked when it's
                    // opened again.
                    Ok(drives::ImageOpened::Locked(_)) if s.surface.is_some() => {
                        s.flash(format!("{name} needs its passphrase"), cx)
                    }
                    Ok(drives::ImageOpened::Locked(id)) => s.open(Surface::Unlock(id), w, cx),
                    Err(e) => s.trouble = Some(drives::describe(&e)),
                }
                cx.notify()
            });
        })
        .detach();
    }

    /// Every tab and pane that's in one of `places` goes home, as an open
    /// folder keeps a drive busy.
    pub(crate) fn leave_places(&mut self, places: &[PathBuf], cx: &mut Context<Self>) {
        self.leave_places_here(places, cx);
        if let Some(other) = self.other_pane() {
            other.update(cx, |other, cx| other.leave_places_here(places, cx));
        }
    }
    fn leave_places_here(&mut self, places: &[PathBuf], cx: &mut Context<Self>) {
        let inside = |path: &Path| places.iter().any(|place| path.starts_with(place));
        let home = self.home.clone();
        self.leave_behind(places);
        if inside(&self.here().path) {
            self.go(home, Navigation::Open, cx);
        }
    }

    pub(super) fn eject_drive(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(drive) = self.drives.iter().find(|d| d.id == id).cloned() else {
            return;
        };
        // Leave the drive first: an open folder keeps it busy.
        // An internal disk's volume leaves alone; a removable drive whole.
        let mounts: Vec<_> = self
            .drives
            .iter()
            .filter(|d| {
                if drive.internal {
                    d.id == drive.id
                } else {
                    d.drive == drive.drive
                }
            })
            .filter_map(|d| d.mount.clone())
            .collect();
        self.leave_places(&mounts, cx);
        self.close(w);
        self.say(
            format!(
                "{} {}…",
                if drive.internal {
                    "Unmounting"
                } else {
                    "Ejecting"
                },
                drive.name
            ),
            cx,
        );
        let name = drive.name.clone();
        let internal = drive.internal;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if internal {
                        drives::unmount(drive.id).await
                    } else {
                        drives::eject(drive.drive).await
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(()) if internal => s.flash(format!("{name} unmounted"), cx),
                    Ok(()) => s.flash(format!("{name} can be safely removed"), cx),
                    Err(e) => {
                        s.dismiss_notice(cx);
                        s.trouble = Some(drives::describe(&e));
                    }
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(super) fn search_command(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.surface, Some(Surface::Search)) && !self.search_recursive {
            self.search_recursive = true;
            self.start_search(self.search_text.clone(), cx);
            if let Some(field) = &self.field {
                field.read(cx).focus_handle(cx).focus(w);
            }
        } else if matches!(self.surface, Some(Surface::Search)) {
            if let Some(field) = &self.field {
                let focus = field.read(cx).focus_handle(cx);
                if focus.is_focused(w) {
                    self.close(w);
                } else {
                    focus.focus(w);
                }
            }
        } else {
            self.search_recursive = true;
            self.open(Surface::Search, w, cx);
        }
    }

    pub(super) fn toggle_hidden(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let hidden = !self.here().hidden;
        let mut prefs = self.preferences.clone();
        prefs.show_hidden = hidden;
        if cfg!(test) && self.settings_path.is_none() {
            self.preferences = prefs;
        } else {
            self.save_preferences(prefs, w, cx);
        }
        if self.preferences.show_hidden == hidden {
            self.here_mut().hidden = hidden;
            // In place, so hidden items fold away or fade in and the rest
            // glide to their new places, instead of the view starting over.
            self.reconcile(false);
        }
    }

    pub(super) fn activate(&mut self, e: Entry, w: &mut Window, cx: &mut Context<Self>) {
        self.here_mut().focus = Some(e.name.clone());
        if e.directory {
            self.go(self.here().path.join(e.name), Navigation::Open, cx)
        } else if e.link {
            let p = self.here().path.join(&e.name);
            let epoch = self.epoch;
            cx.spawn_in(w, async move |this, cx| {
                let dir = cx
                    .background_executor()
                    .spawn(async move { p.is_dir() })
                    .await;
                let _ = this.update_in(cx, |s, w, cx| {
                    if epoch == s.epoch && s.surface.is_none() {
                        if dir {
                            s.go(s.here().path.join(e.name), Navigation::Open, cx)
                        } else {
                            s.launch(e, false, w, cx)
                        }
                        cx.notify()
                    }
                });
            })
            .detach()
        } else {
            self.activate_file(self.here().path.join(e.name), e.inode, w, cx)
        }
    }

    pub(super) fn select_range(&mut self, e: Entry) {
        self.here_mut().automatic_selection = None;
        let a = self.here().anchor.as_ref().or(self.here().focus.as_ref());
        let start = a.and_then(|name| self.visible_position(name));
        let end = self.visible_position(&e.name);
        if let Some(end) = end {
            let start = start.unwrap_or(end);
            let names = jellyfiche_core::selection::range(&self.order, start, end)
                .iter()
                .map(|&i| (self.entries[i].name.clone(), self.entries[i].inode))
                .collect();
            let anchor = self.entries[self.order[start]].name.clone();
            let tab = self.here_mut();
            tab.focus_position = end;
            tab.selected = names;
            tab.anchor = Some(anchor);
            tab.focus = Some(e.name)
        }
    }

    pub(super) fn update_directory_sort(
        &mut self,
        change: impl FnOnce(&mut preferences::SortOrder),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut order = preferences::SortOrder {
            key: self.here().sort,
            reversed: self.here().reversed,
        };
        change(&mut order);
        let mut prefs = self.preferences.clone();
        match prefs.set_directory(self.here().path.clone(), order) {
            Ok(()) => self.save_preferences(prefs, w, cx),
            Err(e) => self.open(Surface::Notice(e.to_string()), w, cx),
        }
    }
}

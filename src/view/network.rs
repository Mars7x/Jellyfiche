//! Network locations: the sidebar's Network section, and connecting,
//! logging in and disconnecting; and phones and cameras, which GVfs mounts
//! the same way.
use super::*;
use crate::network::{self as net, Mounted};

impl Browser {
    /// Reads the network locations mounted now, off the window's thread.
    pub(crate) fn refresh_shares(&mut self, cx: &mut Context<Self>) {
        let Some(gio) = self.gio.clone() else { return };
        cx.spawn(async move |this, cx| {
            let shares = cx
                .background_executor()
                .spawn(async move { net::shares(&gio) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.shares != shares {
                    s.shares = shares;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Reads the phones and cameras plugged in now, off the window's thread.
    pub(crate) fn refresh_devices(&mut self, cx: &mut Context<Self>) {
        let Some(gio) = self.gio.clone() else { return };
        cx.spawn(async move |this, cx| {
            let devices = cx
                .background_executor()
                .spawn(async move { net::devices(&gio) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.devices != devices {
                    crate::network::remember_devices(&devices);
                    s.devices = devices;
                    // A folder opened before its phone was known (Jellyfiche
                    // started in it) gets its apps' names now.
                    if s.app_folders.is_empty() {
                        s.load_app_folders(cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Reads the phones and cameras now, and again whenever GVfs says a
    /// volume or mount came or went (`gio mount -o`, which prints a line for
    /// each), so one plugged in shows at once. It ends with the window.
    pub(crate) fn watch_devices(&mut self, cx: &mut Context<Self>) {
        // Those found last, still mounted, at once; GVfs is asked meanwhile.
        self.devices = crate::network::remembered_devices();
        self.refresh_devices(cx);
        let Some(gio) = self.gio.clone() else { return };
        let (tx, rx) = async_channel::bounded::<()>(1);
        self.device_watch = Some(net::DeviceWatch::start(gio, move || {
            let _ = tx.try_send(());
        }));
        cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                // A phone comes as several events in a burst (its volumes,
                // then their mounts): read once they've settled.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                while rx.try_recv().is_ok() {}
                if this.update(cx, |s, cx| s.refresh_devices(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Opens the phone or camera at `uri`, mounting it first if it isn't.
    pub(crate) fn open_device(&mut self, uri: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(device) = self.devices.iter().find(|d| d.uri == uri).cloned() else {
            return;
        };
        if let Some(path) = device.opens_at() {
            self.go(path, Navigation::Open, cx);
            return;
        }
        let Some(gio) = self.gio.clone() else { return };
        self.say(format!("Opening {}…", device.name), cx);
        let from = self.standing();
        let handle = w.window_handle();
        cx.spawn(async move |this, cx| {
            let target = uri.clone();
            let result = cx
                .background_executor()
                .spawn(async move { net::mount(&gio, &target, None, None) })
                .await;
            let _ = handle.update(cx, |_, w, cx| {
                let _ = this.update(cx, |s, cx| {
                    s.refresh_devices(cx);
                    s.dismiss_notice(cx);
                    match result {
                        Ok(Mounted::At(path)) => {
                            let at = match device.folder {
                                Some(folder) => path.join(folder),
                                None => path,
                            };
                            s.arrived(at, &device.name, &from, cx)
                        }
                        // Something else is being done: it's not closed.
                        Ok(_) if s.surface.is_some() => {
                            s.flash(format!("Couldn't open {}", device.name), cx)
                        }
                        Err(e) if s.surface.is_some() => {
                            s.failed(&format!("Couldn't open {}", device.name), e.to_string(), cx)
                        }
                        // A phone asks on its own screen, never Jellyfiche's: on an
                        // iPhone "Trust This Computer?", on Android whether to
                        // allow access to its files.
                        Ok(Mounted::NeedsLogin | Mounted::Question(..)) => s.open(
                            Surface::Notice(format!(
                                "Couldn't open {}. Unlock it and allow access on its screen, then try again.",
                                device.name
                            )),
                            w,
                            cx,
                        ),
                        Err(e) => s.open(
                            Surface::Notice(format!(
                                "Couldn't open {} — {e}. Unlock it and allow access on its screen, then try again.",
                                device.name
                            )),
                            w,
                            cx,
                        ),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// On an iPhone's "Documents" (its `afc` mount's top), reads each app
    /// folder's name from GVfs and its icon from where GVfs keeps it
    /// (libimobiledevice's cache, `~/.cache/libimobiledevice/icons`), off the
    /// window's thread; anywhere else, there are none.
    pub(crate) fn load_app_folders(&mut self, cx: &mut Context<Self>) {
        self.app_folders.clear();
        let here = self.here().path.clone();
        if let Some(kept) = self.app_folders_kept.get(&here) {
            self.app_folders = kept.clone();
            return;
        }
        let Some(uri) = self
            .devices
            .iter()
            .find(|d| d.uri.starts_with("afc://") && d.path.as_ref() == Some(&here))
            .map(|d| d.uri.clone())
        else {
            return;
        };
        let Some(gio) = self.gio.clone() else { return };
        let icons =
            jellyfiche_core::dirs::cache_dir().map(|cache| cache.join("libimobiledevice/icons"));
        // The pixels each is drawn at (`tiles::paint_frame`): 56 points on a
        // grid tile, 14 on a list row, at the zoom and the display's scale.
        let pixels = |points: f32| (points * self.display_scale).round().max(1.) as u32;
        let sizes = (pixels(56. * self.zoom()), pixels(14. * self.list_zoom()));
        cx.spawn(async move |this, cx| {
            // The names first, at once; then each icon as it's read.
            let names = cx
                .background_executor()
                .spawn(async move { net::display_names(&gio, &uri) })
                .await;
            let shown = this
                .update(cx, |s, cx| {
                    let shown = s.here().path == here && !names.is_empty();
                    if shown {
                        s.app_folders = names
                            .iter()
                            .map(|(folder, name)| {
                                let folder_name = crate::AppFolder {
                                    name: name.clone(),
                                    icon: None,
                                    small: None,
                                };
                                (folder.clone(), folder_name)
                            })
                            .collect();
                        s.app_folders_kept
                            .insert(here.clone(), s.app_folders.clone());
                        cx.notify();
                    }
                    shown
                })
                .unwrap_or(false);
            let Some(icons) = icons.filter(|_| shown) else {
                return;
            };
            // Each read at once, in its own worker; shown as each comes.
            let reading: Vec<_> = names
                .into_iter()
                .map(|(folder, _)| {
                    let mut file = folder.clone();
                    file.push(".png");
                    let file = icons.join(file);
                    let task = cx.background_executor().spawn(async move {
                        let picture = file
                            .is_file()
                            .then(|| crate::media::decode(&file, || false).ok())
                            .flatten()?;
                        let shrunk = |side: u32| {
                            let fitted = image::imageops::resize(
                                &picture,
                                side,
                                side,
                                image::imageops::FilterType::Lanczos3,
                            );
                            std::sync::Arc::new(skaera::RenderImage::new([image::Frame::new(
                                fitted,
                            )]))
                        };
                        Some((shrunk(sizes.0), shrunk(sizes.1)))
                    });
                    (folder, task)
                })
                .collect();
            for (folder, task) in reading {
                let icon = task.await;
                let Some((icon, small)) = icon else { continue };
                let still = this.update(cx, |s, cx| {
                    // Kept even once the folder's left, so coming back has
                    // every icon; shown while it's open.
                    if let Some(app) = s
                        .app_folders_kept
                        .get_mut(&here)
                        .and_then(|kept| kept.get_mut(&folder))
                    {
                        app.icon = Some(icon.clone());
                        app.small = Some(small.clone());
                    }
                    if s.here().path == here
                        && let Some(app) = s.app_folders.get_mut(&folder)
                    {
                        app.icon = Some(icon);
                        app.small = Some(small);
                        cx.notify();
                    }
                    true
                });
                if !matches!(still, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Where the phone or camera at `uri` opens, if it's mounted.
    pub(crate) fn device_path(&self, uri: &str) -> Option<std::path::PathBuf> {
        self.devices
            .iter()
            .find(|d| d.uri == uri)
            .and_then(|d| d.opens_at())
    }

    pub(crate) fn device_choices(&self, device: &net::Device) -> Vec<(String, Cmd)> {
        if device.opens_at().is_some() {
            vec![("Unmount".into(), Cmd::Disconnect(device.uri.clone()))]
        } else {
            vec![("Mount".into(), Cmd::OpenDevice(device.uri.clone()))]
        }
    }

    /// Mounts `uri` and opens it; a server that wants a login or an answer
    /// asks for it first.
    pub(crate) fn connect(
        &mut self,
        uri: String,
        login: Option<net::Login>,
        choice: Option<net::Choice>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(gio) = self.gio.clone() else {
            self.open(
                Surface::Notice("Network locations need GNOME's gio.".into()),
                w,
                cx,
            );
            return;
        };
        let (uri, given) = net::without_password(&uri);
        let login = login.or(given);
        self.say(format!("Connecting to {uri}…"), cx);
        // Its own dialog closes for what comes; another's left alone.
        let asked = self.surface.as_ref().map(std::mem::discriminant);
        let from = self.standing();
        let handle = w.window_handle();
        cx.spawn(async move |this, cx| {
            let (target, given) = (uri.clone(), login.clone());
            let result = cx
                .background_executor()
                .spawn(async move { net::mount(&gio, &target, given.as_ref(), choice.as_ref()) })
                .await;
            let _ = handle.update(cx, |_, w, cx| {
                let _ = this.update(cx, |s, cx| {
                    s.dismiss_notice(cx);
                    if s.surface.as_ref().map(std::mem::discriminant) == asked {
                        s.close(w);
                    }
                    let name = uri.clone();
                    match result {
                        Ok(Mounted::At(path)) => {
                            s.refresh_shares(cx);
                            s.arrived(path, &name, &from, cx);
                        }
                        // Something else is being done: it's asked again
                        // when it's opened again.
                        Ok(_) if s.surface.is_some() => {
                            s.flash(format!("{name} needs you to sign in"), cx)
                        }
                        Err(e) if s.surface.is_some() => {
                            s.failed("Couldn't connect", e.to_string(), cx)
                        }
                        Ok(Mounted::NeedsLogin) => s.open_login(uri, login.is_some(), w, cx),
                        Ok(Mounted::Question(text, choices)) => {
                            s.open(Surface::Question(uri, login, text, choices.into()), w, cx)
                        }
                        Err(e) => s.open(
                            Surface::Notice(format!("Couldn't connect to {uri} — {e}")),
                            w,
                            cx,
                        ),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Asks who is connecting to `uri`; `refused` when a login was turned
    /// down. The user named in the address starts filled in.
    fn open_login(&mut self, uri: String, refused: bool, w: &mut Window, cx: &mut Context<Self>) {
        let named = url::Url::parse(&uri)
            .ok()
            .map(|u| u.username().to_owned())
            .filter(|u| !u.is_empty());
        let user = named.clone().unwrap_or_else(|| {
            self.login
                .as_ref()
                .filter(|l| l.uri == uri)
                .map(|l| l.user.read(cx).text().to_string())
                .unwrap_or_default()
        });
        let end = user.len();
        let user = cx.new(|cx| fields::new_field(user, end, false, cx));
        let password = cx.new(|cx| fields::new_field(String::new(), 0, true, cx));
        let starts = if end > 0 { &password } else { &user }.clone();
        self.login = Some(LoginForm {
            uri,
            user,
            password,
            refused,
        });
        self.open(Surface::Login, w, cx);
        starts.read(cx).focus_handle(cx).focus(w);
        self.field = Some(starts);
    }

    /// Disconnects `uri`; a view showing it goes Home.
    pub(crate) fn disconnect(&mut self, uri: String, cx: &mut Context<Self>) {
        let Some(gio) = self.gio.clone() else { return };
        let device = self.devices.iter().any(|d| d.uri == uri);
        let inside = self
            .shares
            .iter()
            .find(|s| s.uri == uri)
            .map(|s| &s.path)
            .or_else(|| {
                self.devices
                    .iter()
                    .find(|d| d.uri == uri)
                    .and_then(|d| d.path.as_ref())
            })
            .cloned();
        if let Some(path) = inside {
            self.leave_places(&[path], cx);
        }
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { net::unmount(&gio, &uri) })
                .await;
            let _ = this.update(cx, |s, cx| {
                match result {
                    Ok(()) if device => s.flash("Unmounted".into(), cx),
                    Ok(()) => s.flash("Disconnected".into(), cx),
                    Err(e) => s.failed("Couldn't disconnect", e.to_string(), cx),
                }
                s.refresh_shares(cx);
                s.refresh_devices(cx);
            });
        })
        .detach();
    }

    pub(crate) fn share_choices(&self, share: &net::Share) -> Vec<(String, Cmd)> {
        vec![
            ("Copy address".into(), Cmd::CopyText(share.uri.clone())),
            ("Disconnect".into(), Cmd::Disconnect(share.uri.clone())),
        ]
    }

    /// The login dialog's fields.
    pub(super) fn login_body(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let Some(form) = &self.login else {
            return div();
        };
        let style = dialog_style();
        let user = skaera::widgets::Entry::new("login-user", form.user.clone())
            .label("User")
            .touch(self.touch)
            .focus_ring(&self.ring)
            .build(&style, cx);
        let password = PasswordEntry::new("login-password", form.password.clone())
            .label("Password")
            .touch(self.touch)
            .focus_ring(&self.ring)
            .build(&style, w, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_M))
            .child(user)
            .child(password)
            .when(form.refused, |el| {
                el.child(
                    div()
                        .id("login-refused")
                        .debug_selector(|| "login-refused".into())
                        .role(skaera::Role::Alert)
                        .aria_live(skaera::Live::Assertive)
                        .aria_label("That user and password weren't accepted.")
                        .text_color(rgb(ERROR()))
                        .text_size(skaera::widgets::text::BODY.px())
                        .child("That user and password weren't accepted."),
                )
            })
    }
}

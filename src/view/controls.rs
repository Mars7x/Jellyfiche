//! Buttons and controls shared by the header, sidebar and dialogs.
use super::*;
use skaera::widgets::window::{ButtonLayout, Look, WindowButton};
use skaera::widgets::{Button, ButtonRole, ButtonSize, PathBar, PathSegment};

/// Where GNOME puts the window buttons: the widgets' global, followed from
/// the desktop (`skaera::widgets::desktop::follow_window_settings`); Close at the
/// end until it's read, and in tests.
pub(crate) fn window_buttons(cx: &App) -> ButtonLayout {
    cx.try_global::<ButtonLayout>().cloned().unwrap_or_default()
}

impl Browser {
    pub(crate) fn directory_has_focus(&self, w: &Window) -> bool {
        self.keyboard && self.surface.is_none() && self.focus.is_focused(w)
    }

    /// Whether the window shows as active, for its buttons. A file drag takes
    /// the keyboard but leaves the window in use, so it doesn't dim them.
    pub(crate) fn looks_active(&self, w: &Window) -> bool {
        w.is_window_active() || self.drag_files.is_some()
    }

    /// The window buttons on one side (`right` or left) that the compositor
    /// allows, in the desktop's order.
    pub(super) fn csd_buttons(
        &self,
        right: bool,
        caps: &WindowControls,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let layout = window_buttons(cx);
        let side = if right { &layout.end } else { &layout.start };
        side.iter()
            .filter(|b| b.allowed(caps))
            .map(|&b| self.csd_button(b, w, cx))
            .collect()
    }
    pub(super) fn csd_button(
        &self,
        button: WindowButton,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cmd = match button {
            WindowButton::Minimize => Cmd::MinimizeWindow,
            WindowButton::Maximize => Cmd::MaximizeWindow,
            WindowButton::Close => Cmd::CloseWindow,
        };
        let key = cmd.clone();
        skaera::widgets::window::window_button(
            button,
            w.is_maximized(),
            Look {
                touch: self.touch,
                lit: self.looks_active(w),
                still: false,
            },
            cx.global::<skaera::widgets::Style>(),
        )
        // A press on a window button never moves the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .map(|el| {
            if button == WindowButton::Close {
                el.tab_index(-1)
            } else {
                self.ring.control(el, button.id().into(), 24., cx)
            }
        })
        .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
            if matches!(e.keystroke.key.as_str(), "enter" | "space")
                && !e.keystroke.modifiers.modified()
            {
                cx.stop_propagation();
                w.prevent_default();
                if !e.is_held {
                    s.dispatch(key.clone(), w, cx)
                }
            }
        }))
        .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            if !e.is_keyboard() && e.standard_click() && !moved_click(e) {
                s.dispatch(cmd.clone(), w, cx)
            }
        }))
        .into_any_element()
    }

    /// Whether drive `id` shows dimmed: it isn't mounted, so it reads as
    /// present but not open. It brightens on hover like any control.
    pub(crate) fn drive_dimmed(&self, id: &str) -> bool {
        self.drives.iter().any(|d| d.id == id && d.mount.is_none())
    }

    /// The location as the shared path bar: the folders on the way, each
    /// opening its folder, the folder shown last. Anywhere that isn't a
    /// folder on the way, the folder shown included, opens the location to
    /// type in (`cmd`), as Enter does with the bar focused. The bar and its
    /// folders also move the window, from a press, as header controls do.
    pub(super) fn breadcrumb(
        &self,
        id: &'static str,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key = cmd.clone();
        let own = self.ring.handle(id.into(), cx);
        let crumbs = self.crumbs();
        let last = crumbs.len().saturating_sub(1);
        let paths: Vec<PathBuf> = crumbs.iter().map(|crumb| crumb.path.clone()).collect();
        let style = cx.global::<skaera::widgets::Style>().clone();
        let mut opens: Vec<_> = paths
            .into_iter()
            .map(|path| {
                Some(cx.listener(move |s, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    if e.is_keyboard() || e.standard_click() && !moved_click(e) {
                        s.dispatch(Cmd::Go(path.clone()), w, cx)
                    }
                }))
            })
            .collect();
        let bar = crumbs
            .into_iter()
            .fold(
                PathBar::new(id).label("Location").touch(self.touch),
                |bar, crumb| {
                    let segment = PathSegment::new(crumb.label);
                    bar.segment(match crumb.icon {
                        Some(name) => segment.icon(name),
                        None => segment,
                    })
                },
            )
            .build_with(&style, |i, segment| {
                let segment = segment.debug_selector(move || {
                    if i == last {
                        "crumb-current".into()
                    } else {
                        format!("crumb-{i}")
                    }
                });
                match opens[i].take().filter(|_| i != last) {
                    // Its own control: the bar behind doesn't light up under it.
                    Some(open) => segment.occlude().on_click(open),
                    // The folder shown is the bar's: a click on it opens the
                    // location to type in, as the bar's own does, and the
                    // bar's focus speaks for it.
                    None => segment.tab_index(-1),
                }
            });
        bar.cursor(CursorStyle::Arrow)
            .debug_selector(move || id.to_owned())
            .map(|el| self.ring.control(el, id.into(), RADIUS_BUTTON, cx))
            // A folder on the way with the focus answers its own.
            .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space")
                    && !e.keystroke.modifiers.modified()
                    && own.is_focused(w)
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    if !e.is_held {
                        s.dispatch(key.clone(), w, cx)
                    }
                }
            }))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if !e.is_keyboard() && e.standard_click() && !moved_click(e) {
                    s.dispatch(cmd.clone(), w, cx)
                }
            }))
    }

    /// The location as the folders on the way to the one shown, ending with
    /// it. Within home, it starts there, as a house; on a mounted drive,
    /// from the drive; otherwise from the filesystem's root.
    pub(crate) fn crumbs(&self) -> Vec<Crumb> {
        if self.here().recent {
            return vec![Crumb {
                label: "Recent".into(),
                icon: Some("clock"),
                path: self.here().path.clone(),
            }];
        }
        let path = &self.here().path;
        let drives = self.drives.iter().filter_map(|drive| {
            drive
                .mount
                .as_deref()
                .filter(|mount| *mount != std::path::Path::new("/"))
                .map(|mount| (mount, drive))
        });
        // A phone or camera, mounted, starts from itself too, not from
        // GVfs's folder under /run.
        let devices = self
            .devices
            .iter()
            .filter_map(|device| device.path.as_deref().map(|path| (path, device)));
        let home_trash = self.trash_home.as_ref().map(|trash| trash.join("files"));
        let trash_roots = self.trash_view.iter().chain(&home_trash);
        let roots = std::iter::once(self.home.as_path())
            .chain(trash_roots.clone().map(std::path::PathBuf::as_path))
            .chain(drives.clone().map(|(mount, _)| mount))
            .chain(devices.clone().map(|(path, _)| path));
        jellyfiche_core::navigation::breadcrumb_paths(path, roots)
            .into_iter()
            .enumerate()
            .map(|(index, path)| {
                let (label, icon) = if index == 0 && trash_roots.clone().any(|root| root == &path) {
                    ("Trash".into(), Some("trash-2"))
                } else if index == 0
                    && let Some((_, drive)) = drives.clone().find(|(mount, _)| *mount == path)
                {
                    (drive.name.clone(), Some(drive.icon))
                } else if index == 0
                    && let Some((_, device)) = devices.clone().find(|(at, _)| *at == path)
                {
                    let icon = if device.camera {
                        "camera"
                    } else {
                        "smartphone"
                    };
                    (device.name.clone(), Some(icon))
                } else if index == 0 && path == self.home {
                    ("Home".into(), Some("house"))
                } else {
                    (label(path.file_name().unwrap_or(path.as_os_str())), None)
                };
                Crumb { label, icon, path }
            })
            .collect()
    }

    /// A header or bar button: an icon alone (its tooltip saying what it
    /// does, and its keys) or with its label, flat; the empty Trash bar's
    /// action filled. Sort and the main menu open their menus on the press.
    pub(super) fn control(
        &self,
        id: &'static str,
        name: &'static str,
        text: Option<String>,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let menu_button = matches!(cmd, Cmd::SortMenu | Cmd::Menu);
        // With nowhere to go, Back and Forward are faded, and no stop for
        // the keyboard.
        let disabled = matches!(cmd, Cmd::Back | Cmd::Forward) && !self.can_step(id);
        // The empty Trash bar's action is a filled button; the header's are
        // flat.
        let role = (id == "empty-trash-action").then_some(ButtonRole::Neutral);
        let selected =
            matches!(cmd, Cmd::ToggleSearch) && matches!(self.surface, Some(Surface::Search));
        // A menu button is lit, and says so, while its menu is open, its
        // tooltip kept from under it.
        let menu_open = match cmd {
            Cmd::SortMenu | Cmd::Menu => Some(self.menu_button_open(id)),
            _ => None,
        };
        let keep_open = matches!(cmd, Cmd::ToggleSearch | Cmd::Apply);
        let style = cx.global::<skaera::widgets::Style>();
        let label = text.clone();
        match role {
            Some(role) => Button::new(id)
                .role(role)
                .touch(self.touch)
                .when_some(label, |button, label| button.label(label))
                .build(style),
            None => Button::new(id)
                .flat()
                .disabled(disabled)
                .size(if label.is_some() {
                    ButtonSize::Medium
                } else {
                    ButtonSize::Icon
                })
                .icon(name)
                .chosen(selected)
                .when_some(menu_open, |button, open| {
                    button.popup(skaera::HasPopup::Menu, open)
                })
                .touch(self.touch)
                .map(|button| match label {
                    Some(label) => button.label(label),
                    // An icon alone says what it does, and its keys, on hover
                    // and focus.
                    None => button
                        .label(icon_label(id))
                        .when_some(icon_keys(id), Button::shortcut),
                })
                .build(style),
        }
        // What a screen reader says: what the control is (a button, the
        // search toggle), its state, and its text or, for an icon alone,
        // what it does.
        // (A button with a toggled state is a toggle button.)
        .role(skaera::Role::Button)
        .when(matches!(cmd, Cmd::ToggleSearch), |el| {
            el.aria_toggled(if selected {
                skaera::Toggled::True
            } else {
                skaera::Toggled::False
            })
        })
        .aria_label(text.clone().unwrap_or_else(|| icon_label(id).to_owned()))
        .flex_none()
        .debug_selector(|| id.to_owned())
        .map(|el| {
            if disabled {
                return el;
            }
            self.control_presses(el, id, menu_button, keep_open, cmd, cx)
        })
        .into_any_element()
    }

    /// Whether the menu that opens from the button `id` is open.
    pub(super) fn menu_button_open(&self, id: &str) -> bool {
        self.menu_shown()
            .is_some_and(|menu| matches!(menu.at, crate::MenuAt::Button(button) if button == id))
    }

    /// Put in a menu button, notes where it is, for its menu to open from;
    /// it paints nothing.
    pub(super) fn menu_place(&self, id: &'static str) -> impl IntoElement + use<> {
        let buttons = self.menu_buttons.clone();
        canvas(
            move |bounds, _, _| {
                buttons.borrow_mut().insert(id, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// What a header button does with a press: `cmd`, closing what else is
    /// open unless it's to `keep_open`.
    fn control_presses(
        &self,
        el: Stateful<Div>,
        id: &'static str,
        menu_button: bool,
        keep_open: bool,
        cmd: Cmd,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let keyboard_cmd = cmd.clone();
        el.when(menu_button, |el| {
            let cmd = cmd.clone();
            el.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                    // Menu buttons open on the press.
                    cx.stop_propagation();
                    s.keyboard = false;
                    s.close(w);
                    s.focus.focus(w);
                    w.prevent_default();
                    s.dispatch(cmd.clone(), w, cx);
                }),
            )
        })
        .when(menu_button, |el| el.child(self.menu_place(id)))
        .map(|el| self.ring.control(el, id.into(), RADIUS_BUTTON, cx))
        .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
            if matches!(e.keystroke.key.as_str(), "space" | "enter")
                && !e.keystroke.modifiers.modified()
            {
                cx.stop_propagation();
                w.prevent_default();
                if !e.is_held {
                    if !keep_open {
                        this.close(w);
                    }
                    this.dispatch(keyboard_cmd.clone(), w, cx)
                }
            }
        }))
        .gap(px(SPACE_S))
        .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            if !menu_button && !e.is_keyboard() && e.standard_click() && !moved_click(e) {
                this.keyboard = false;
                if !keep_open {
                    this.close(w);
                    // Pressed with the pointer, the keyboard stays with the
                    // files.
                    this.focus.focus(w);
                }
                this.dispatch(cmd.clone(), w, cx)
            }
        }))
    }
}

/// What a header button showing an icon alone does, by its id: its name for
/// screen readers and in its tooltip.
fn icon_label(id: &'static str) -> &'static str {
    match id {
        "back" => "Back",
        "forward" => "Forward",
        "sort" => "Sort",
        "actions" => "Menu",
        "search" => "Search",
        other => other,
    }
}

/// The keys that do what a header button showing an icon alone does.
fn icon_keys(id: &'static str) -> Option<&'static str> {
    match id {
        "back" => Some("alt-left"),
        "forward" => Some("alt-right"),
        "search" => Some("ctrl-f"),
        _ => None,
    }
}

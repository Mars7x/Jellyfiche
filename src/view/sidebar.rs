//! The Places sidebar, on the shared [`Sidebar`].
use super::*;
use skaera::FocusDirection;
use skaera::widgets::collections::{drop_highlight_at, spring_fill};
use skaera::widgets::{Sidebar, SidebarItem, SidebarSection};

/// A place's row, and what Jellyfiche puts on it once the sidebar has built it:
/// its drag springs, menu, focus ring and keys.
type PlaceRow = (SidebarItem, Decorate);
type Decorate = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

/// The rows gathered for a sidebar, and each one's finishing touches by its
/// element id.
#[derive(Default)]
struct PlaceRows {
    decorations: HashMap<ElementId, Decorate>,
}

impl PlaceRows {
    fn add(&mut self, (item, decorate): PlaceRow) -> SidebarItem {
        self.decorations.insert(item.id().clone(), decorate);
        item
    }
}

/// A suffix that's there or not.
trait SuffixSome {
    fn suffix_some(self, suffix: Option<String>) -> Self;
}

impl SuffixSome for SidebarItem {
    fn suffix_some(self, suffix: Option<String>) -> Self {
        match suffix {
            Some(suffix) => self.suffix(suffix),
            None => self,
        }
    }
}

impl Browser {
    pub(super) fn sidebar(&self, corner: Pixels, w: &mut Window, cx: &mut Context<Self>) -> Div {
        // Scrolled, the places pass under the header with the edge every
        // header has, easing in and out as the file view's does.
        let edge = {
            let depth = -f32::from(self.sidebar_scroll.handle.offset().y);
            let mut fade = self.sidebar_edge.borrow_mut();
            fade.retarget(header_edge(depth), self.animations);
            let (strength, moving) = fade.sample();
            if moving {
                w.request_animation_frame();
            }
            strength
        };
        // As tall as the room it's given, beside the folders.
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .w(px(SIDEBAR_W))
            .rounded_l(corner)
            .bg(rgb(SIDEBAR()))
            .flex()
            .flex_col()
            .child(
                // As every sidebar: Skaera's toolbar view, its header on top
                // casting the edge every header has over the places.
                toolbar_view("sidebar")
                    .top_shadow(EdgeShadow::Strength(edge))
                    .top_bar(
                        // The sidebar's full width, so the bar meets the page's and
                        // a drag anywhere along the top moves the window. The app's
                        // name, centred, as every sidebar's header has it.
                        // The app's name centred, the main menu (☰) at its
                        // end, as Cubby's sidebar has them: a space as wide
                        // at its start keeps the name on the bar's middle.
                        self.header_bar("places-title")
                            .child(
                                div().flex_none().size(px(
                                    skaera::widgets::style::size::control_height(self.touch),
                                )),
                            )
                            .child(div().flex_1().min_w_0().flex().justify_center().child(
                                skaera::widgets::navigation::page_title(
                                    "sidebar-title",
                                    "Jellyfiche",
                                    &skaera::widgets::Style::current(),
                                ),
                            ))
                            .child(self.control("actions", "open-menu", None, Cmd::Menu, cx)),
                    )
                    .content(
                        // The places with their scrollbar, which runs beside them in
                        // the sidebar's right-hand margin. No margin below: the
                        // places run to the bottom edge, so a row scrolling out of
                        // view isn't clipped short of it.
                        div()
                            .mx(px(SPACE_M))
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(
                                self.sidebar_scroll
                                    .attach(div().id("place-list"))
                                    .debug_selector(|| "place-list".into())
                                    .can_drop(|value, _, _| {
                                        value.is::<ExternalPaths>() || value.is::<(u64, Entry)>()
                                    })
                                    .on_drag_move::<ExternalPaths>(cx.listener(
                                        |s, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                                            let inside =
                                                event.bounds.contains(&event.event.position);
                                            if s.drop_on_places != inside {
                                                s.over_places(inside, cx);
                                            }
                                        },
                                    ))
                                    .on_drag_move::<(u64, Entry)>(cx.listener(
                                        |s, event: &DragMoveEvent<(u64, Entry)>, _, cx| {
                                            let inside =
                                                event.bounds.contains(&event.event.position);
                                            if s.drop_on_places != inside {
                                                s.over_places(inside, cx);
                                            }
                                        },
                                    ))
                                    .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                                        cx.stop_propagation();
                                        s.drop_in_sidebar(paths.paths().to_vec(), w, cx);
                                    }))
                                    .on_drop(cx.listener(|s, _: &(u64, Entry), w, cx| {
                                        cx.stop_propagation();
                                        let paths = s.dragged_paths(cx);
                                        s.drop_in_sidebar(paths, w, cx);
                                    }))
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    // The places keep their distance from the header inside
                                    // the list, so its edge falls where the file view's does.
                                    .child(div().id("places-start").flex_none().h(px(4.)))
                                    .child(self.place_list(true, &|_| None, cx))
                                    // The last place keeps its distance from the bottom edge
                                    // once scrolled to the end.
                                    .child(div().id("places-end").flex_none().h(px(8.))),
                            )
                            .children(self.sidebar_scroll.scrollbar(10., "sidebar-scrollbar")),
                    )
                    .build(&skaera::widgets::Style::current())
                    .flex_1()
                    .min_h_0(),
            )
    }

    /// The places, on the shared sidebar: Home, Recent (where `recent`),
    /// the folders and bookmarks, Storage, the drives and network
    /// locations, in their sections. The sidebar lists them, and Browse's
    /// first page at phone width, with each one's free space (`free`) at
    /// its end.
    pub(super) fn place_list(
        &self,
        recent: bool,
        free: &dyn Fn(&Path) -> Option<String>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut rows = PlaceRows::default();
        // Home and Recent, then the folders under "Folders", then the
        // bookmarks under "Bookmarks", as GNOME's Files has them.
        let mut start = SidebarSection::new().item(rows.add(self.place_row(
            "home",
            "house",
            "Home".into(),
            Cmd::Go(self.home.clone()),
            None,
            cx,
        )));
        if recent && self.recent_shown() {
            start = start.item(rows.add(self.place_row(
                "recent",
                "clock",
                "Recent".into(),
                Cmd::ShowRecent,
                None,
                cx,
            )));
        }
        let mut folders = SidebarSection::titled("Folders");
        let mut bookmarks = SidebarSection::titled("Bookmarks");
        for p in &self.places {
            let row = rows.add(self.place_row(
                "place-destination",
                p.icon,
                p.name.clone(),
                Cmd::Go(p.path.clone()),
                Some(self.place_choices(&p.path)),
                cx,
            ));
            if p.bookmark {
                bookmarks = bookmarks.item(row);
            } else {
                folders = folders.item(row);
            }
        }
        let storage = SidebarSection::titled("Storage")
            .item(rows.add(self.place_row(
                "trash",
                "trash-2",
                "Trash".into(),
                Cmd::ShowTrash,
                None,
                cx,
            )))
            .item(
                rows.add(self.place_row(
                    "root",
                    "hard-drive",
                    "Filesystem".into(),
                    Cmd::Go("/".into()),
                    None,
                    cx,
                ))
                .suffix_some(free(Path::new("/"))),
            );
        let mut drives = SidebarSection::titled("Drives");
        for d in &self.drives {
            // The name alone, as GNOME shows it: its state shows in its icon
            // and menu, and the label didn't fit.
            let detail = if self.drive_dimmed(&d.id) {
                (self.browse_root && self.phone).then(|| "Not mounted".to_string())
            } else {
                d.mount.as_deref().and_then(free)
            };
            drives = drives.item(
                rows.add(self.place_row(
                    "drive",
                    if d.locked { "lock" } else { d.icon },
                    d.name.clone(),
                    Cmd::Drive(d.id.clone()),
                    Some(self.drive_choices(&d.id)),
                    cx,
                ))
                .suffix_some(detail),
            );
        }
        // Phones and cameras with the drives: what's plugged in, together.
        // Each opens through its address, mounted or not, so it's one row
        // (its own, keyed by that address) whether or not it's mounted.
        for device in &self.devices {
            drives = drives.item(rows.add(self.place_row(
                "device",
                if device.camera {
                    "camera"
                } else {
                    "smartphone"
                },
                device.name.clone(),
                Cmd::OpenDevice(device.uri.clone()),
                Some(self.device_choices(device)),
                cx,
            )));
        }
        let mut network = SidebarSection::titled("Network");
        for share in &self.shares {
            network = network.item(rows.add(self.place_row(
                "share",
                "server",
                share.name.clone(),
                Cmd::Go(share.path.clone()),
                Some(self.share_choices(share)),
                cx,
            )));
        }
        let style = cx.global::<skaera::widgets::Style>().clone();
        let sidebar = [start, folders, bookmarks, storage, drives, network]
            .into_iter()
            .filter(|section| !section.is_empty())
            .fold(
                Sidebar::new("places").label("Places").touch(self.touch),
                Sidebar::section,
            );
        let mut decorations = rows.decorations;
        sidebar.build_with(&style, |id, row| match decorations.remove(id) {
            Some(decorate) => decorate(row),
            None => row,
        })
    }

    /// A place's row: the shared sidebar's, with Jellyfiche's own handling put on
    /// it once it's built (`PlaceRow::1`). `id` is its debug selector (and
    /// what it's called, for its focus ring, where nothing names it
    /// better); `menu` what a right-click on it offers.
    fn place_row(
        &self,
        id: &'static str,
        icon_name: &'static str,
        label: String,
        cmd: Cmd,
        menu: Option<Vec<(String, Cmd)>>,
        cx: &mut Context<Self>,
    ) -> PlaceRow {
        let unmounted = matches!(&cmd, Cmd::Drive(id) if self.drive_dimmed(id));
        // The folder a place opens, for a drag resting on it: Home, the
        // folders, the filesystem and mounted drives (not Trash or Recent,
        // which take no drops).
        let spring = match &cmd {
            Cmd::Go(path) => Some(path.clone()),
            Cmd::Drive(id) => self
                .drives
                .iter()
                .find(|d| &d.id == id)
                .and_then(|d| d.mount.clone()),
            Cmd::OpenDevice(uri) => self.device_path(uri),
            _ => None,
        };
        // Split, places mark where the pane in use is.
        let shown = match self.pane.as_ref().filter(|_| self.pane_active) {
            Some(pane) => pane.read(cx),
            None => self,
        };
        // Browse's list at phone width is where a place is chosen: none is
        // marked as the one you're in.
        let choosing = self.phone && (self.browse_root || self.swipe.uncovered() > 0.);
        let marks = |here: &Path, recent: bool| {
            !choosing
                && match &cmd {
                    Cmd::Drive(id) => self
                        .drives
                        .iter()
                        .any(|d| &d.id == id && d.mount.as_deref() == Some(here)),
                    Cmd::Go(p) => p == here && !recent,
                    Cmd::OpenDevice(uri) => {
                        self.device_path(uri).as_deref() == Some(here) && !recent
                    }
                    Cmd::ShowTrash => shown.in_trash(here) && !recent,
                    Cmd::ShowRecent => recent,
                    _ => false,
                }
        };
        let selected = marks(&shown.here().path, shown.here().recent);
        // Swiping to another place, the mark goes over with the fingers.
        let swiped = shown.swiping_to().and_then(|(to, part)| {
            match (selected, marks(&to.path, to.recent)) {
                (true, false) => Some(1. - part),
                (false, true) => Some(part),
                _ => None,
            }
        });
        // Named for its focus ring as before, so the ring stays put as the
        // sidebar is drawn again.
        let row_id = match &cmd {
            Cmd::Go(path) if id == "place-destination" => ElementId::Path(path.clone().into()),
            // Its folder may be pinned too, under its path.
            Cmd::Go(path) if id == "share" => {
                SharedString::from(format!("share-{}", path.display())).into()
            }
            Cmd::Drive(id) => SharedString::from(id.clone()).into(),
            // Each phone or camera by its address: two (an iPhone's photos
            // and its documents) named alike lit and moved together.
            Cmd::OpenDevice(uri) => SharedString::from(uri.clone()).into(),
            _ => id.into(),
        };
        // Ringed as it would take the drop, as a folder's tile is.
        let ring = spring
            .as_ref()
            .map_or(0., |path| self.drop_target.ring(&path.clone().into()));
        let folder = spring.clone();
        let tab_of = spring.clone();
        let spring = spring.map(|path| SpringTarget::Place(path, row_id.clone()));
        let countdown = spring.as_ref().and_then(|target| self.countdown_on(target));
        let handle = self.ring.handle(row_id.clone(), cx);
        let marker = self.ring.marker(
            row_id.clone(),
            skaera::widgets::style::radius::ROW,
            Some(handle.clone()),
        );
        let item = SidebarItem::new(row_id.clone(), label)
            .icon(icon_name)
            .selected(selected)
            .swiped(swiped)
            .dimmed(unmounted);
        // What a drag over it says goes behind its icon and name.
        let item = if countdown.is_some() || ring > 0. {
            let style = skaera::widgets::Style::current();
            // A sidebar row's corners (Skaera's).
            let radius = skaera::widgets::style::radius::ROW;
            item.under(
                div()
                    .size_full()
                    // Filling as the drag rests on it, before it opens.
                    .when_some(countdown, |el, (fill, lit)| {
                        el.child(spring_fill(fill, lit, radius, &style))
                    })
                    .when(ring > 0., |el| {
                        el.child(
                            drop_highlight_at(ring, radius, &style)
                                .debug_selector(|| "drop-ring".into()),
                        )
                    }),
            )
        } else {
            item
        };
        // A drag over any place is over that, not the list around them,
        // which pins; resting on a folder's it opens it, the drag going on.
        let over = std::rc::Rc::new({
            let id = row_id.clone();
            move |s: &mut Self,
                  at: Bounds<Pixels>,
                  inside,
                  w: &mut Window,
                  cx: &mut Context<Self>| {
                s.drag_over_place(&id, folder.as_deref(), at, inside, cx);
                if let Some(spring) = &spring {
                    s.spring_rest(spring, inside, w, cx);
                }
            }
        });
        let own = over.clone();
        let external = cx.listener(move |s, e: &DragMoveEvent<ExternalPaths>, w, cx| {
            over(s, e.bounds, e.bounds.contains(&e.event.position), w, cx)
        });
        let own = cx.listener(move |s, e: &DragMoveEvent<(u64, Entry)>, w, cx| {
            own(s, e.bounds, e.bounds.contains(&e.event.position), w, cx)
        });
        let bounds = self.place_bounds.clone();
        let drawn_for = handle.clone();
        let place_menu = menu.clone();
        let right_click = menu.map(|choices| {
            cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                s.choice_menu(choices.clone(), ev.position, cx);
            })
        });
        let press = |_: &MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
        let keys = {
            let cmd = cmd.clone();
            cx.listener(move |this, e: &KeyDownEvent, w, cx| {
                let (key, m) = (e.keystroke.key.as_str(), e.keystroke.modifiers);
                // The place's menu, and Properties, as a file's.
                if key == "menu" || key == "m" && m.control && !m.shift {
                    cx.stop_propagation();
                    if !e.is_held
                        && let Some(choices) = place_menu.clone()
                    {
                        this.choice_menu(choices, this.place_bounds.get().center(), cx);
                    }
                    return;
                }
                if key == "enter" && m.alt && !m.control && !m.shift {
                    cx.stop_propagation();
                    let properties = place_menu.iter().flatten();
                    if let Some((_, cmd)) = properties
                        .into_iter()
                        .find(|(_, cmd)| matches!(cmd, Cmd::Inspect(_)))
                        && !e.is_held
                    {
                        this.dispatch(cmd.clone(), w, cx);
                    }
                    return;
                }
                // Right goes to the files.
                if key == "right" && !m.modified() && !this.on_places() {
                    cx.stop_propagation();
                    match this.pane.clone().filter(|_| this.pane_active) {
                        Some(pane) => pane.update(cx, |pane, _| {
                            pane.keyboard = true;
                            w.focus_by_arrow(&pane.focus, FocusDirection::Right)
                        }),
                        None => w.focus_by_arrow(&this.focus, FocusDirection::Right),
                    }
                    cx.notify();
                    return;
                }
                if matches!(key, "space" | "enter") && !m.modified() {
                    cx.stop_propagation();
                    w.prevent_default();
                    if !e.is_held {
                        this.close(w);
                        this.dispatch(cmd.clone(), w, cx)
                    }
                }
            })
        };
        let click = cx.listener(move |this, e: &ClickEvent, w, cx| {
            cx.stop_propagation();
            if !e.is_keyboard() && e.standard_click() && !moved_click(e) {
                this.keyboard = false;
                this.close(w);
                this.dispatch(cmd.clone(), w, cx)
            }
        });
        // A folder's opens in a tab with the middle button, as a folder does.
        let middle = cx.listener(move |this, _: &MouseUpEvent, w, cx| {
            if let Some(path) = tab_of.clone() {
                cx.stop_propagation();
                this.dispatch(Cmd::OpenTab(path), w, cx);
            }
        });
        let decorate = move |row: Stateful<Div>| {
            row.debug_selector(move || id.to_owned())
                .on_drag_move::<ExternalPaths>(external)
                .on_drag_move::<(u64, Entry)>(own)
                .when_some(right_click, |el, menu| {
                    el.on_mouse_down(MouseButton::Right, menu)
                })
                .on_mouse_down(MouseButton::Left, press)
                .on_mouse_up(MouseButton::Middle, middle)
                .track_focus(&handle)
                .child(marker)
                .child(
                    canvas(
                        move |at, w, _| {
                            if drawn_for.is_focused(w) {
                                bounds.set(at);
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .on_key_down(keys)
                .on_click(click)
        };
        (item, Box::new(decorate))
    }

    /// What a place's right-click menu offers; pinned folders can be unpinned.
    pub(crate) fn place_choices(&self, path: &Path) -> Vec<(String, Cmd)> {
        let mut rows = Vec::new();
        if !self.phone {
            rows.push((
                "Open in new tab".to_string(),
                Cmd::OpenTab(path.to_path_buf()),
            ));
        }
        rows.push((
            "Open terminal here".to_string(),
            Cmd::OpenTerminal(path.to_path_buf()),
        ));
        if let Some(entry) = properties_entry(path) {
            rows.push(("Properties".into(), Cmd::Inspect(entry)));
        }
        if self.places.iter().any(|p| p.bookmark && p.path == path) {
            rows.push(("Unpin from sidebar".into(), Cmd::Unpin(path.to_path_buf())));
        }
        rows
    }

    /// What a drive's right-click menu offers: mount it, or unlock it; once
    /// it is, what can be done there, and eject.
    pub(crate) fn drive_choices(&self, id: &str) -> Vec<(String, Cmd)> {
        let Some(d) = self.drives.iter().find(|d| d.id == id) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        if let Some(mount) = &d.mount {
            rows.push((
                "Open terminal here".into(),
                Cmd::OpenTerminal(mount.clone()),
            ));
            if let Some(entry) = properties_entry(mount) {
                rows.push(("Properties".into(), Cmd::Inspect(entry)));
            }
            // An internal disk's volume unmounts; the disk stays put.
            let leave = if d.internal { "Unmount" } else { "Eject" };
            rows.push((leave.into(), Cmd::Eject(d.id.clone())));
        } else {
            let open = if d.locked { "Unlock…" } else { "Mount" };
            rows.push((open.into(), Cmd::Drive(d.id.clone())));
        }
        rows
    }
}
/// An entry Properties can open for a sidebar folder. It is named by its full
/// path, which Properties joins onto the current folder unchanged.
fn properties_entry(path: &Path) -> Option<Entry> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(path).ok()?;
    Some(Entry {
        name: path.as_os_str().to_os_string(),
        inode: meta.ino(),
        directory: meta.is_dir(),
        link: meta.is_symlink(),
        version: None,
    })
}

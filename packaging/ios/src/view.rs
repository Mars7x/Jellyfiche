use super::*;
#[allow(dead_code)]
#[path = "../../../src/view/common.rs"]
mod common;
use crate::design::*;
pub(crate) use common::{Scroll, caption, kind, properties_title, type_label};
use jellyfiche_core::file_types;
use skaera::widgets::{
    self, AlertDialog, Button, Entry, Menu, MenuButton, MenuItem, ResponseAppearance,
};
use skaera::{Div, MouseButton, Stateful, WeakEntity, Window, div, px, uniform_list};

pub(super) use common::MenuAt;
pub(super) struct FileMenu {
    rows: Vec<(ChoiceLabel, Cmd)>,
    at: MenuAt,
    open: bool,
}

type Owner = WeakEntity<Browser>;
use jellyfiche_core::catalog::Entry as FileEntry;

/// Grid, list and Quick Look all use this immutable ordering. Only Recent
/// needs a snapshot of its locations, as opening a file changes its order.
pub(super) struct Files {
    order: Vec<usize>,
    source: FilesFrom,
}
enum FilesFrom {
    Folder(Place, Rc<Listing>),
    Recent(Vec<Place>),
}
impl Files {
    pub(super) fn entry(&self, at: usize) -> Option<FileEntry> {
        let index = *self.order.get(at)?;
        match &self.source {
            FilesFrom::Folder(_, listing) => listing.entries.get(index).cloned(),
            FilesFrom::Recent(items) => Some(FileEntry {
                name: items.get(index)?.relative.file_name()?.to_owned(),
                inode: 0,
                directory: false,
                link: false,
                version: None,
            }),
        }
    }
    pub(super) fn item(&self, at: usize) -> Option<(Place, FileEntry)> {
        let entry = self.entry(at)?;
        let place = match &self.source {
            FilesFrom::Folder(parent, _) => parent.child(&entry.name).ok()?,
            FilesFrom::Recent(items) => items.get(self.order[at])?.clone(),
        };
        Some((place, entry))
    }
    #[cfg(target_abi = "sim")]
    pub(super) fn position(&self, name: &str) -> Option<usize> {
        self.order
            .iter()
            .enumerate()
            .position(|(at, _)| self.entry(at).is_some_and(|e| e.name == name))
    }
}
fn action(
    owner: &Owner,
    id: &'static str,
    label: &'static str,
    run: impl Fn(&mut Browser, &mut Context<Browser>) + 'static,
) -> MenuItem {
    let owner = owner.clone();
    MenuItem::new(id, label).on_activate(move |_, cx| {
        let _ = owner.update(cx, |s, cx| {
            if !s.busy {
                run(s, cx);
                cx.notify()
            }
        });
    })
}

impl Browser {
    fn menu(&self, owner: &Owner) -> Menu {
        let app = Menu::new()
            .item(
                action(owner, "about", "About Jellyfiche", |s, cx| {
                    s.show_panel(panels::Panel::About, cx)
                })
                .icon("info"),
            )
            .item(
                action(owner, "settings", "Settings", |s, cx| {
                    s.show_panel(panels::Panel::Settings, cx)
                })
                .icon("settings"),
            );
        self.file_menu(owner).section(None::<&str>, app)
    }
    fn file_menu(&self, owner: &Owner) -> Menu {
        let layout = action(
            owner,
            "layout",
            if self.library.list {
                "Grid view"
            } else {
                "List view"
            },
            |s, _| {
                s.library.list = !s.library.list;
                s.scroll = Default::default();
                s.other_scroll = Default::default();
                s.save();
            },
        )
        .icon(if self.library.list {
            "grid-2x2"
        } else {
            "list"
        });
        let mut m = Menu::new().item(layout);
        if self.recent {
            if self.library.recent.is_empty() {
                return m;
            }
            return m.item(action(owner, "clear", "Clear Recent", |s, _| {
                s.library.recent.clear();
                s.save()
            }));
        }
        if let Some(folder) = &self.folder {
            use jellyfiche_core::sorting::Sort;
            let mut order = Menu::new();
            for sort in [Sort::Name, Sort::Date, Sort::Size, Sort::Type] {
                let weak = owner.clone();
                order = order.item(
                    MenuItem::radio(sort.label(), sort.label(), self.library.sort == sort)
                        .on_activate(move |_, cx| {
                            let _ = weak.update(cx, |s, cx| {
                                if !s.busy {
                                    s.library.sort = sort;
                                    s.save();
                                    s.refresh(cx);
                                }
                            });
                        }),
                );
            }
            let weak = owner.clone();
            order = order.item(
                MenuItem::check("reverse", "Reverse order", self.library.reversed).on_activate(
                    move |_, cx| {
                        let _ = weak.update(cx, |s, cx| {
                            if !s.busy {
                                s.library.reversed = !s.library.reversed;
                                s.save();
                                s.refresh(cx);
                            }
                        });
                    },
                ),
            );
            m = m
                .submenu(MenuItem::new("sort", "Sort by"), order)
                .item(action(owner, "new", "New Folder", |s, cx| {
                    s.begin(Edit::Create, cx)
                }))
                .item(action(owner, "refresh", "Refresh", Browser::refresh))
                .item(action(
                    owner,
                    "hidden",
                    if self.library.hidden {
                        "Hide Hidden Files"
                    } else {
                        "Show Hidden Files"
                    },
                    |s, cx| {
                        s.library.hidden = !s.library.hidden;
                        s.adjacent.clear();
                        s.save();
                        s.refresh(cx)
                    },
                ));
            if self.clipboard.is_some() {
                m = m.item(action(owner, "paste", "Paste", |s, cx| {
                    if let Err(e) = s.paste(cx) {
                        s.message = Some(e.to_string())
                    }
                }));
            }
            let fav = self.library.favorites.contains(folder);
            m = m.item(action(
                owner,
                "star",
                if fav {
                    "Remove Favourite"
                } else {
                    "Add to Favourites"
                },
                |s, _| {
                    if let Some(p) = s.folder.clone() {
                        if s.library.favorites.contains(&p) {
                            s.library.favorites.retain(|v| v != &p)
                        } else {
                            s.library.favorites.push(p)
                        }
                        s.save();
                    }
                },
            ));
        } else {
            let mut remove = Menu::new();
            for g in &self.library.grants {
                let id = g.id;
                let weak = owner.clone();
                remove = remove.item(
                    MenuItem::new(format!("forget-{id}"), g.name.clone()).on_activate(
                        move |_, cx| {
                            let _ = weak.update(cx, |s, cx| {
                                if s.busy {
                                    return;
                                }
                                s.library.forget(id);
                                s.parents
                                    .retain(|p| p.as_ref().is_none_or(|p| p.root != id));
                                s.adjacent.retain(|(p, _)| p.root != id);
                                if s.clipboard.as_ref().is_some_and(|(p, _)| p.root == id) {
                                    s.clipboard = None
                                }
                                s.save();
                                cx.notify()
                            });
                        },
                    ),
                )
            }
            // Import and folder access already have rows on Browse.
            if !remove.is_empty() {
                m = m.submenu(
                    MenuItem::new("locations", "Remove from Browse").icon("folder"),
                    remove,
                );
            }
            return m;
        }
        m.item(action(owner, "import", "Import Files", |s, cx| {
            s.import(false, cx)
        }))
        .item(action(owner, "photos", "Import from Photos", |s, cx| {
            s.import(true, cx)
        }))
    }

    fn places(
        &self,
        query: &str,
        width: f32,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut page =
            widgets::PreferencesPage::new("browse-page", width).track_scroll(&self.browse_scroll);
        let locations = std::iter::once(Place::default())
            .chain(self.library.grants.iter().map(|g| Place {
                root: g.id,
                ..Default::default()
            }))
            .collect::<Vec<_>>();
        let mut n = 0usize;
        for (title, places) in [
            ("Favourites", &self.library.favorites),
            ("Locations", &locations),
        ] {
            let mut group = widgets::PreferencesGroup::new().heading(title);
            let mut matches = 0;
            for place in places {
                let name = self.library.title(place);
                if !name.to_lowercase().contains(query) {
                    continue;
                }
                let icon = if place == &Place::default() {
                    "phone"
                } else {
                    "folder"
                };
                let p = place.clone();
                group = group.row(
                    div()
                        .id(("place", n))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .h(px(52.))
                        .active(|a| a.bg(style.inset))
                        .role(skaera::Role::Button)
                        .aria_label(name.clone())
                        .child(widgets::icon(icon, 21.).text_color(style.accent))
                        .child(filename_caption(name, true, None, 0.))
                        .child(design::icon("go-next", 16.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.navigate(p.clone(), Navigation::Open, cx)
                        })),
                );
                n += 1;
                matches += 1;
            }
            if title == "Locations" && query.is_empty() {
                group = group.row(
                    div()
                        .id("browse-files")
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .h(px(52.))
                        .active(|a| a.bg(style.inset))
                        .role(skaera::Role::Button)
                        .aria_label("Add Locations")
                        .child(widgets::icon("folder", 21.).text_color(style.accent))
                        .child(div().flex_1().child("Add Locations"))
                        .child(design::icon("go-next", 16.))
                        .on_click(cx.listener(|s, _, _, cx| s.add(cx))),
                );
                matches += 1;
            }
            if matches > 0 {
                page = page.group(group)
            }
        }
        if !query.is_empty() {
            if n == 0 {
                page = page.child(div().child("No matching locations"));
            }
            return page.build(style);
        }
        let row = |id: &'static str,
                   label: &'static str,
                   symbol: &'static str,
                   do_it: fn(&mut Browser, &mut Context<Self>)| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(52.))
                .active(|a| a.bg(style.inset))
                .role(skaera::Role::Button)
                .aria_label(label)
                .child(widgets::icon(symbol, 21.).text_color(style.accent))
                .child(label)
                .on_click(cx.listener(move |s, _, _, cx| do_it(s, cx)))
        };
        page.group(
            widgets::PreferencesGroup::new()
                .heading("Actions")
                .row(row(
                    "import-photos",
                    "Import from Photos",
                    "image",
                    |s, cx| s.import(true, cx),
                ))
                .row(row("import-files", "Import Files", "file", |s, cx| {
                    s.import(false, cx)
                })),
        )
        .build(style)
    }

    #[cfg(target_abi = "sim")]
    pub(super) fn visible(&self, cx: &App) -> Option<Rc<Files>> {
        let query = names::wanted(&self.search.read(cx).text());
        Self::ordered(
            self.recent.then_some(&self.library.recent),
            self.folder.as_ref(),
            self.listing.as_ref(),
            &query,
        )
    }
    fn ordered(
        recent: Option<&Vec<Place>>,
        folder: Option<&Place>,
        listing: Option<&Rc<Listing>>,
        query: &str,
    ) -> Option<Rc<Files>> {
        let mut order = vec![];
        let mut cache = names::MatchCache::default();
        let source = if let Some(items) = recent {
            names::update_matches(
                &mut cache,
                &mut order,
                items.len(),
                |i| items[i].relative.file_name().unwrap_or_default(),
                None,
                query,
            );
            FilesFrom::Recent(items.clone())
        } else {
            let listing = listing?;
            let entries = &listing.entries;
            names::update_matches(
                &mut cache,
                &mut order,
                entries.len(),
                |i| &entries[i].name,
                None,
                query,
            );
            FilesFrom::Folder(folder?.clone(), listing.clone())
        };
        Some(Rc::new(Files { source, order }))
    }
    fn content(
        &self,
        page: &Page<'_>,
        w: &mut Window,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> skaera::AnyElement {
        let query = if page.passive {
            String::new()
        } else {
            names::wanted(&self.search.read(cx).text())
        };
        let Some(files) = Self::ordered(
            page.recent.then_some(&self.library.recent),
            page.folder,
            page.listing,
            &query,
        ) else {
            if page.folder.is_some() {
                return div().flex_1().into_any_element();
            }
            return self
                .places(&query, f32::from(w.viewport_size().width), style, cx)
                .into_any_element();
        };
        let order = &files.order;
        if order.is_empty() {
            let label = if !query.is_empty() {
                "No matching files"
            } else if page.recent {
                "No recent files"
            } else {
                "This folder is empty"
            };
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .justify_center()
                .items_center()
                .gap(px(14.))
                .text_color(style.muted)
                .child(icon(if self.recent { "clock" } else { "folder" }, 42.))
                .child(label)
                .pb(px(80.))
                .into_any_element();
        }
        let width = f32::from(w.viewport_size().width);
        let list = self.library.list;
        let zoom = if list {
            1.
        } else {
            BASE_ZOOM * tile_fit(width, TILE * BASE_ZOOM)
        };
        let cols = if list {
            1
        } else {
            window_cols(width, TILE * zoom)
        };
        let lane = lane_width(width - 2. * MARGIN, cols);
        let owner = cx.entity().downgrade();
        let rows = order.len().div_ceil(cols);
        let handle = page.scroll.clone();
        let body = uniform_list("files", rows + 1, move |range, window, cx| {
            range
                .map(|r| {
                    if r == rows {
                        return div().h(px(94.));
                    }
                    let mut row = div().flex().gap(px(GAP)).px(px(MARGIN)).h(px(if list {
                        58.
                    } else {
                        frame_size(false, zoom).1 + 49.
                    }));
                    for at in r * cols..((r + 1) * cols).min(files.order.len()) {
                        if let Some((place, entry)) = files.item(at) {
                            row = row.child(motion::turn_tile(
                                at,
                                cols,
                                tile(
                                    window,
                                    cx,
                                    &owner,
                                    files.clone(),
                                    at,
                                    place,
                                    entry,
                                    list,
                                    zoom,
                                    lane,
                                ),
                            ));
                        }
                    }
                    row
                })
                .collect()
        })
        .track_scroll(handle.clone())
        .size_full();
        div()
            .relative()
            .min_h_0()
            .flex_1()
            .child(body)
            .when(!page.passive, |d| {
                d.children(self.bar.overlay(handle, "file-scrollbar", style))
            })
            .into_any_element()
    }

    pub(super) fn file_action(&mut self, id: &str, p: Place, inode: u64, cx: &mut Context<Self>) {
        match id {
            "copy" | "move" => self.clipboard = Some((p, id == "move")),
            "rename" => self.begin(Edit::Rename(p), cx),
            "delete" => self.begin(Edit::Delete(p, inode), cx),
            "forget" => {
                self.library.recent.retain(|v| v != &p);
                self.save();
            }
            _ => {}
        }
    }
    pub(crate) fn close_menu(&mut self) {
        if let Some(menu) = &mut self.selected {
            menu.open = false;
        }
    }
    pub(super) fn menu_shown(&self) -> Option<&FileMenu> {
        self.selected.as_ref().filter(|m| m.open)
    }
    pub(super) fn choice_menu(
        &mut self,
        choices: Vec<(String, Cmd)>,
        point: skaera::Point<skaera::Pixels>,
        cx: &mut Context<Self>,
    ) {
        let rows = choices
            .into_iter()
            .map(|(name, cmd)| {
                (
                    ChoiceLabel {
                        name,
                        symbol: "copy",
                        shortcut: "",
                        separator: false,
                        selected: false,
                        checked: false,
                    },
                    cmd,
                )
            })
            .collect();
        self.selected = Some(FileMenu {
            rows,
            at: MenuAt::asked_at(point, cx),
            open: true,
        });
        cx.notify();
    }
    pub(super) fn show_actions(
        &mut self,
        place: Place,
        inode: u64,
        at: MenuAt,
        cx: &mut Context<Self>,
    ) {
        let mut actions = vec![("copy", "Copy", "copy", false)];
        if !self.recent {
            actions.extend([
                ("move", "Move", "swap", false),
                ("rename", "Rename", "pencil", false),
                ("delete", "Delete", "trash-2", true),
            ]);
        } else if !matches!(at, MenuAt::Button(_)) {
            actions.push(("forget", "Remove from Recent", "clock", true));
        }
        let rows = actions
            .into_iter()
            .map(|(id, name, symbol, separator)| {
                (
                    ChoiceLabel {
                        name: name.into(),
                        symbol,
                        separator,
                        shortcut: "",
                        selected: false,
                        checked: false,
                    },
                    Cmd::File(id, place.clone(), inode),
                )
            })
            .collect();
        self.selected = Some(FileMenu {
            rows,
            at,
            open: true,
        });
        cx.notify();
    }
    fn actions(&self, target: &FileMenu, cx: &Context<Self>) -> widgets::PopoverMenu {
        let menu = common::choice_menu(target.rows.clone(), |row, _, cmd| {
            let me = cx.weak_entity();
            row.destructive(matches!(cmd, Cmd::File("delete", ..)))
                .on_activate(move |w, cx| {
                    let _ = me.update(cx, |s, cx| s.dispatch(cmd.clone(), w, cx));
                })
        });
        self.action_popover(menu, target.at, target.open, cx)
    }

    fn dialog(&self, edit: Edit, style: &Style, cx: &mut Context<Self>) -> AlertDialog {
        let (heading, verb, look) = match &edit {
            Edit::Create => (
                "New Folder".to_owned(),
                "Create",
                ResponseAppearance::Suggested,
            ),
            Edit::Rename(_) => ("Rename".into(), "Rename", ResponseAppearance::Suggested),
            Edit::Delete(p, _) => (
                format!("Delete “{}”?", p.name()),
                "Delete",
                ResponseAppearance::Destructive,
            ),
        };
        let me = cx.entity().downgrade();
        let close = me.clone();
        let mut dialog = AlertDialog::new("file-edit", heading)
            .touch(true)
            .sheet(true)
            .response("cancel", "Cancel", ResponseAppearance::Default)
            .response("done", verb, look)
            .close_response("cancel")
            .on_close(move |_, cx| {
                let _ = close.update(cx, |s, cx| {
                    s.edit = None;
                    cx.notify()
                });
            })
            .on_response(move |id, _, cx| {
                let _ = me.update(cx, |s, cx| {
                    if id == "done" {
                        if let Err(e) = s.confirm(cx) {
                            s.message = Some(e.to_string())
                        }
                    } else {
                        s.edit = None
                    }
                    cx.notify()
                });
            });
        if matches!(edit, Edit::Delete(..)) {
            dialog = dialog.body("This permanently deletes the item.")
        } else {
            dialog = dialog.extra_child(Entry::new("name", self.field.clone()).build(style, cx))
        }
        dialog
    }
}

// The virtual list retains a job and its result only while the tile is present.
// A refresh gives even an in-place edit a new thumbnail identity.
struct Thumbnail {
    image: Option<std::sync::Arc<skaera::RenderImage>>,
    _load: skaera::Task<()>,
}

fn thumbnail(
    window: &mut Window,
    cx: &mut App,
    owner: &Owner,
    files: &Files,
    place: &Place,
    key: &str,
) -> Option<std::sync::Arc<skaera::RenderImage>> {
    let kind = match file_types::icon(key) {
        _ if key == "PDF" => media::Kind::Pdf,
        "image" => media::Kind::Image,
        "video" => media::Kind::Video,
        _ => return None,
    };
    let stamp = match &files.source {
        FilesFrom::Folder(_, listing) => Some(listing.scanned),
        FilesFrom::Recent(_) => None,
    };
    let id = skaera::SharedString::from(format!(
        "thumb:{stamp:?}:{}:{:?}",
        place.root, place.relative
    ));
    let browser = owner.upgrade()?;
    let state = window.use_keyed_state::<Thumbnail>(id, cx, |_, cx| {
        let source = Source::new(place, &browser.read(cx).library);
        let task = cx.background_spawn(async move { media::thumbnail(source?, kind) });
        Thumbnail {
            image: None,
            _load: cx.spawn(async move |this, cx| {
                if let Ok(image) = task.await {
                    let _ = this.update(cx, |tile, cx| {
                        tile.image = Some(std::sync::Arc::new(image));
                        cx.notify();
                    });
                }
            }),
        }
    });
    let image = state.read(cx).image.clone();
    #[cfg(target_abi = "sim")]
    if image.is_some() && std::env::args().any(|arg| arg == "--documents") {
        eprintln!("Thumbnail ready {key}");
    }
    image
}

fn tile(
    window: &mut Window,
    cx: &mut App,
    owner: &Owner,
    files: Rc<Files>,
    at: usize,
    place: Place,
    entry: FileEntry,
    list: bool,
    zoom: f32,
    lane: f32,
) -> widgets::Lift {
    let (i, dir, inode, link) = (files.order[at], entry.directory, entry.inode, entry.link);
    let name = caption(&entry, true);
    let key = type_label(&entry);
    let (width, height, radius) = frame_size(list, zoom);
    let mut art = div().relative().flex_none().w(px(width)).h(px(height));
    let image = if dir || link {
        None
    } else {
        thumbnail(window, cx, owner, &files, &place, &key)
    };
    if dir {
        art = art.child(folder_art(accent_palette()));
    } else {
        art = art
            .rounded(px(radius))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center();
        if let Some(image) = image.clone() {
            art = art.child(
                skaera::img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(skaera::ObjectFit::Cover),
            );
            if kind(&entry) == "video" || key == "TS" {
                art = art.child(video_marker(if list { 16. * zoom } else { 40. * zoom }));
            }
        } else if file_types::archive_art(&entry.name) {
            art = art.child(archive_art(accent_palette(), None));
        } else {
            art = art.bg(fallback_tint(&key)).child(common::file_icon(
                &entry,
                list,
                width,
                Default::default(),
            ));
        }
        if !list {
            art = art.child(common::badge(key));
        }
    }
    if !dir && let Some(browser) = owner.upgrade() {
        let browser = browser.read(cx);
        let frames = browser.frames.clone();
        let location = place.clone();
        let hidden = browser
            .quick
            .as_ref()
            .is_some_and(|v| v.read(cx).has_picture_of(&entry.name))
            && browser.current_preview().as_ref() == Some(&place);
        art = art.when(hidden, |a| a.opacity(0.)).child(
            skaera::canvas(
                move |bounds, _, _| {
                    frames.borrow_mut().insert(
                        location.clone(),
                        preview::Frame {
                            origin: quick::Origin { bounds, radius },
                            image: image.clone(),
                        },
                    );
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    }
    let suffix = common::caption_suffix(&entry, true);
    let current = owner.clone();
    let p = place.clone();
    let mut cell = div()
        .id(("item", i))
        .w(px(lane))
        .h_full()
        .flex()
        .items_center()
        .gap(px(if list { 12. } else { 7. }))
        .rounded(px(file_radius(list)))
        .when(!list, |d| d.flex_col().justify_center())
        .active(|a| a.bg(Style::current().inset))
        .role(skaera::Role::Button)
        .aria_label(name.clone())
        .child(art)
        .child(filename_caption(name, list, suffix, width))
        .on_click(move |_, _, cx| {
            let _ = current.update(cx, |s, cx| {
                if link {
                    s.message = Some("Open the original item instead of its link".into());
                    cx.notify()
                } else if dir {
                    s.navigate(p.clone(), Navigation::Open, cx)
                } else {
                    s.open(files.clone(), at, cx)
                }
            });
        });
    let me = owner.clone();
    let target = place.clone();
    cell = cell.on_mouse_down(MouseButton::Right, move |event, _, cx| {
        let _ = me.update(cx, |s, cx| {
            if s.busy {
                return;
            }
            s.show_actions(
                target.clone(),
                inode,
                MenuAt::asked_at(event.position, cx),
                cx,
            );
        });
        cx.stop_propagation();
    });
    let open = owner
        .upgrade()
        .is_some_and(|b| b.read(cx).menu_shown().is_some());
    let path = PathBuf::from(place.root.to_string()).join(&place.relative);
    common::lift_item(skaera::ElementId::Path(path.into()), cell, list, open)
}

struct Page<'a> {
    folder: Option<&'a Place>,
    listing: Option<&'a Rc<Listing>>,
    recent: bool,
    scroll: &'a UniformListScrollHandle,
    passive: bool,
}

impl Browser {
    fn browser_page(&self, page: Page<'_>, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let style = cx.global::<Style>().clone();
        let owner = cx.entity().downgrade();
        let folder = page.folder;
        let title = if page.recent {
            "Recent".into()
        } else {
            folder
                .map(|p| self.library.title(p))
                .unwrap_or_else(|| "Browse".into())
        };
        let back = folder.map(|_| {
            phone::back(true, &style).on_click(cx.listener(|s, _, _, cx| s.travel(false, cx)))
        });
        let menu = MenuButton::new(if page.passive {
            "adjacent-menu"
        } else {
            "main-menu"
        })
        .icon(if folder.is_some() {
            "arrow-down-up"
        } else {
            "open-menu"
        })
        .touch(true)
        .mobile_header()
        .min_width(252.)
        .label("Options")
        .menu(if page.passive {
            Menu::new()
        } else {
            self.menu(&owner)
        })
        .build(&style, w, cx);
        let header = phone::header(
            div()
                .id("phone-header")
                .flex()
                .items_center()
                .h(px(header_height(true)))
                .flex_none()
                .px(px(MARGIN)),
            back.into_iter().map(|b| b.into_any_element()).collect(),
            title,
            vec![menu.into_any_element()],
            &style,
        );
        let mut body = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(style.main)
            .text_color(style.text)
            .font_family(style.font.clone())
            .text_size(px(15.))
            .child(header)
            .child(
                div()
                    .flex_none()
                    .px(px(MARGIN))
                    .py(px(5.))
                    .child(if page.passive {
                        widgets::SearchEntry::new("page-search-rest", self.rest_search.clone())
                            .passive(true)
                            .touch(true)
                            .build(&style, cx)
                            .into_any_element()
                    } else {
                        phone::search(self.search.clone(), true, &style, cx)
                    }),
            );
        if let Some((p, moving)) = &self.clipboard {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .px(px(MARGIN))
                    .child(filename_caption(p.name(), true, None, 0.))
                    .when(folder.is_some(), |d| {
                        d.child(
                            Button::new("paste-here")
                                .label(if *moving { "Move Here" } else { "Paste" })
                                .touch(true)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    if !s.busy
                                        && let Err(e) = s.paste(cx)
                                    {
                                        s.message = Some(e.to_string());
                                        cx.notify()
                                    }
                                }))
                                .build(&style),
                        )
                    })
                    .child(
                        Button::new("cancel-transfer")
                            .label("Cancel")
                            .touch(true)
                            .flat()
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.clipboard = None;
                                cx.notify()
                            }))
                            .build(&style),
                    ),
            );
        }

        let layer = div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.content(&page, w, &style, cx));
        let pane = div().relative().flex_1().min_h_0().overflow_hidden();
        body.child(if page.passive {
            pane.child(layer)
        } else {
            pane.child(phone::tab_content(
                self.tab_turns,
                page.recent,
                style.main,
                layer,
            ))
        })
    }

    fn neighbor(
        &self,
        visit: &Visit<UniformListScrollHandle, Option<Place>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let folder = visit.location.as_ref();
        let listing = folder.and_then(|p| {
            self.adjacent
                .iter()
                .find(|(loc, _)| loc == p)
                .map(|(_, l)| l)
        });
        div().size_full().child(
            div().id("adjacent-page").size_full().child(
                motion::layer(self.browser_page(
                    Page {
                        folder,
                        listing,
                        scroll: &visit.restore,
                        passive: true,
                        recent: false,
                    },
                    w,
                    cx,
                ))
                .inert(true),
            ),
        )
    }
}

impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = cx.global::<Style>().clone();
        self.update_preview(w, cx);
        // Keep the list mounted beneath Quick Look, including its keyed images.
        self.frames.borrow_mut().clear();
        let owner = cx.weak_entity();
        let tabs = phone::tabs(true, self.recent, true, &style, move |recent, _, cx| {
            let _ = owner.update(cx, |s, cx| s.tab(recent, cx));
        });
        let current = self.browser_page(
            Page {
                folder: self.folder.as_ref().filter(|_| !self.recent),
                listing: self.listing.as_ref(),
                scroll: &self.scroll,
                passive: false,
                recent: self.recent,
            },
            w,
            cx,
        );
        let enabled = !self.recent
            && !self.busy
            && self.panels.current.is_none()
            && self.quick.is_none()
            && self.edit.is_none()
            && self.menu_shown().is_none();
        let back = enabled && self.parents.previous().is_some();
        let forward = enabled && self.parents.next().is_some();
        let under = self
            .parents
            .previous()
            .filter(|_| !self.recent && self.swipe.uncovered() > 0.)
            .map(|v| self.neighbor(v, w, cx));
        let over = self
            .parents
            .next()
            .filter(|_| !self.recent && self.swipe.covered() > 0.)
            .map(|v| self.neighbor(v, w, cx));
        let go = |forward| {
            let owner = cx.weak_entity();
            move |_: &mut Window, cx: &mut App| {
                let _ = owner.update(cx, |s, cx| s.travel(forward, cx));
            }
        };
        let depth = self.parents.back_len();
        let content = phone::navigation(
            format!("folder-{depth}"),
            current,
            &self.swipe,
            depth,
            back,
            forward,
            under,
            over,
            go(false),
            go(true),
        )
        .touch(true)
        .window_buttons(false, false)
        .leaving(div().size_full().bg(style.main));
        let mut page = div().size_full().relative().flex().flex_col().child(
            toolbar_view("phone-view")
                .content(content)
                .floating_bar(div().w_full().child(tabs)),
        );
        if let Some(note) = self.message.clone() {
            page = page.child(
                div()
                    .absolute()
                    .bottom(px(96.))
                    .left(px(16.))
                    .right(px(16.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id("notice")
                            .occlude()
                            .bg(style.surface)
                            .text_color(style.text)
                            .rounded(px(widgets::style::radius::STRIP))
                            .px(px(16.))
                            .py(px(10.))
                            .child(note)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.message = None;
                                cx.notify()
                            })),
                    ),
            );
        }
        if let Some(panel) = self.panel(w, cx) {
            page = page.child(panel);
        }
        if self.quick.is_some() {
            page = page.child(self.preview_layer(cx).absolute().inset_0());
        }
        if let Some(target) = &self.selected {
            page = page.child(self.actions(target, cx))
        }
        if let Some(edit) = self.edit.clone() {
            page = page.child(self.dialog(edit, &style, cx))
        }
        page
    }
}

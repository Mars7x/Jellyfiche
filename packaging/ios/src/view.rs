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
    fn local(&self) -> Option<&PathBuf> {
        match &self.source {
            FilesFrom::Folder(parent, listing) if parent.root == 0 => Some(&listing.grant.path),
            _ => None,
        }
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
        let mut m = Menu::new();
        if self.recent || self.folder.is_some() {
            m = m.item(action(
                owner,
                "layout",
                if self.library.list {
                    "Grid View"
                } else {
                    "List View"
                },
                |s, _| {
                    s.library.list = !s.library.list;
                    s.scroll = Default::default();
                    s.save();
                },
            ));
        }
        if self.recent {
            return m.item(action(owner, "clear", "Clear Recent", |s, _| {
                s.library.recent.clear();
                s.save()
            }));
        }
        if let Some(folder) = &self.folder {
            m = m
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
            m = m.item(action(owner, "add", "Add Location", Browser::add));
            for g in &self.library.grants {
                let id = g.id;
                let weak = owner.clone();
                m = m.item(
                    MenuItem::new(
                        format!("forget-{id}"),
                        format!("Remove {} from Browse", g.name),
                    )
                    .on_activate(move |_, cx| {
                        let _ = weak.update(cx, |s, cx| {
                            s.library.forget(id);
                            if s.clipboard.as_ref().is_some_and(|(p, _)| p.root == id) {
                                s.clipboard = None
                            }
                            s.save();
                            cx.notify()
                        });
                    }),
                )
            }
        }
        m.item(action(owner, "import", "Import Files", |s, cx| {
            s.import(false, cx)
        }))
        .item(action(owner, "photos", "Import from Photos", |s, cx| {
            s.import(true, cx)
        }))
    }

    fn places(&self, style: &Style, cx: &mut Context<Self>) -> Stateful<Div> {
        let query = names::wanted(&self.search.read(cx).text());
        let mut page = div()
            .id("browse-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(MARGIN))
            .pb(px(100.));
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
            let mut group = div().bg(style.inset).rounded(px(16.)).overflow_hidden();
            let mut matches = 0;
            for place in places {
                let name = self.library.title(place);
                if !name.to_lowercase().contains(&query) {
                    continue;
                }
                let icon = if place == &Place::default() {
                    "phone"
                } else {
                    "folder"
                };
                let p = place.clone();
                group = group.child(
                    div()
                        .id(("place", n))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .h(px(52.))
                        .px(px(14.))
                        .active(|a| a.bg(style.sidebar))
                        .role(skaera::Role::Button)
                        .aria_label(name.clone())
                        .child(widgets::icon(icon, 21.).text_color(style.accent))
                        .child(filename_caption(name, true, None, 0.))
                        .child(design::icon("go-next", 16.))
                        .on_click(cx.listener(move |s, _, _, cx| s.navigate(p.clone(), false, cx))),
                );
                n += 1;
                matches += 1;
            }
            if matches > 0 {
                page = page.child(sidebar_heading(title)).child(group)
            }
        }
        if !query.is_empty() {
            return page.when(n == 0, |d| d.child("No matching locations"));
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
                .px(px(14.))
                .active(|a| a.bg(style.sidebar))
                .role(skaera::Role::Button)
                .aria_label(label)
                .child(widgets::icon(symbol, 21.).text_color(style.accent))
                .child(label)
                .on_click(cx.listener(move |s, _, _, cx| do_it(s, cx)))
        };
        page.child(sidebar_heading("Actions")).child(
            div()
                .bg(style.inset)
                .rounded(px(16.))
                .overflow_hidden()
                .child(row(
                    "add-location",
                    "Add Location",
                    "list-add",
                    Browser::add,
                ))
                .child(row(
                    "import-photos",
                    "Import from Photos",
                    "image",
                    |s, cx| s.import(true, cx),
                ))
                .child(row("import-files", "Import Files", "file", |s, cx| {
                    s.import(false, cx)
                })),
        )
    }

    pub(super) fn visible(&self, cx: &App) -> Option<Rc<Files>> {
        let query = names::wanted(&self.search.read(cx).text());
        let mut order = vec![];
        let mut cache = names::MatchCache::default();
        let source = if self.recent {
            let items = &self.library.recent;
            names::update_matches(
                &mut cache,
                &mut order,
                items.len(),
                |i| items[i].relative.file_name().unwrap_or_default(),
                None,
                &query,
            );
            FilesFrom::Recent(items.clone())
        } else {
            let listing = self.listing.as_ref()?;
            let entries = &listing.entries;
            names::update_matches(
                &mut cache,
                &mut order,
                entries.len(),
                |i| &entries[i].name,
                None,
                &query,
            );
            FilesFrom::Folder(self.folder.clone()?, listing.clone())
        };
        Some(Rc::new(Files { source, order }))
    }
    fn content(&self, w: &mut Window, style: &Style, cx: &mut Context<Self>) -> skaera::AnyElement {
        let query = names::wanted(&self.search.read(cx).text());
        let Some(files) = self.visible(cx) else {
            return self.places(style, cx).into_any_element();
        };
        let order = &files.order;
        if order.is_empty() {
            let label = if !query.is_empty() {
                "No matching files"
            } else if self.recent {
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
        let handle = self.scroll.clone();
        let body = uniform_list("files", rows + 1, move |range, _, _| {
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
                            row = row.child(tile(
                                &owner,
                                files.clone(),
                                at,
                                place,
                                entry,
                                list,
                                zoom,
                                lane,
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
            .children(self.bar.overlay(handle, "file-scrollbar", style))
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
    fn actions(&self, p: &Place, inode: u64, cx: &mut Context<Self>) -> AlertDialog {
        let me = cx.entity().downgrade();
        let close = me.clone();
        let mut dialog = AlertDialog::new("file-actions", p.name())
            .touch(true)
            .sheet(true)
            .on_close(move |_, cx| {
                let _ = close.update(cx, |s, cx| {
                    s.selected = None;
                    cx.notify()
                });
            })
            .on_response(move |id, _, cx| {
                let _ = me.update(cx, |s, cx| {
                    let Some((p, _)) = s.selected.take() else {
                        return;
                    };
                    s.file_action(id.as_str(), p, inode, cx);
                    cx.notify()
                });
            });
        dialog = dialog.response("copy", "Copy", ResponseAppearance::Default);
        if self.recent {
            dialog = dialog.response("forget", "Remove from Recent", ResponseAppearance::Default);
        } else {
            dialog = dialog
                .response("move", "Move", ResponseAppearance::Default)
                .response("rename", "Rename", ResponseAppearance::Default)
                .response("delete", "Delete", ResponseAppearance::Destructive);
        }
        dialog
            .response("cancel", "Cancel", ResponseAppearance::Default)
            .close_response("cancel")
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

fn tile(
    owner: &Owner,
    files: Rc<Files>,
    at: usize,
    place: Place,
    entry: FileEntry,
    list: bool,
    zoom: f32,
    lane: f32,
) -> Stateful<Div> {
    let (i, dir, inode, link) = (files.order[at], entry.directory, entry.inode, entry.link);
    let name = caption(&entry, true);
    let key = type_label(&entry);
    let (width, height, radius) = frame_size(list, zoom);
    let mut art = div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(radius))
        .overflow_hidden();
    if dir {
        art = art.child(folder_art(accent_palette()));
    } else {
        art = art.flex().items_center().justify_center();
        if file_types::archive_art(&entry.name) {
            art = art.child(archive_art(accent_palette(), None));
        } else {
            art = art.bg(fallback_tint(&key)).child(common::file_icon(
                &entry,
                list,
                width,
                Default::default(),
            ));
        }
        if !link
            && media::supported(&key)
            && let Some(dir) = files.local()
        {
            art = art.child(
                skaera::img(dir.join(&entry.name))
                    .absolute()
                    .size_full()
                    .object_fit(skaera::ObjectFit::Cover),
            )
        }
        if !list {
            art = art.child(common::badge(key));
        }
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
                    s.navigate(p.clone(), false, cx)
                } else {
                    s.open(files.clone(), at, cx)
                }
            });
        });
    let me = owner.clone();
    let target = place.clone();
    cell = cell.on_mouse_down(MouseButton::Right, move |_, _, cx| {
        let _ = me.update(cx, |s, cx| {
            if s.busy {
                return;
            }
            s.selected = Some((target.clone(), inode));
            cx.notify()
        });
        cx.stop_propagation();
    });
    cell
}

impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = cx.global::<Style>().clone();
        self.update_preview(w, cx);
        if let Some(pic) = &self.quick
            && !pic.read(cx).is_closing()
        {
            return self.preview_layer(cx);
        }
        let owner = cx.entity().downgrade();
        let folder = self.folder.as_ref().filter(|_| !self.recent);
        let title = if self.recent {
            "Recent".into()
        } else {
            folder
                .map(|p| self.library.title(p))
                .unwrap_or_else(|| "Browse".into())
        };
        let back = folder
            .map(|_| phone::back(true, &style).on_click(cx.listener(|s, _, _, cx| s.back(cx))));
        let menu = MenuButton::new("main-menu")
            .icon(if folder.is_some() {
                "arrow-down-up"
            } else {
                "open-menu"
            })
            .mobile_header()
            .touch(true)
            .label("Options")
            .menu(self.menu(&owner))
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
        let tabs = phone::tabs(true, self.recent, true, &style, move |recent, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.busy {
                    return;
                }
                if s.recent == recent && !recent {
                    s.folder = None;
                    s.parents = Default::default();
                    s.listing = None
                }
                s.recent = recent;
                s.clear_search(cx);
                cx.notify()
            });
        });
        let mut page = div()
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
                    .child(phone::search(self.search.clone(), true, &style, cx)),
            );
        if self.busy || self.message.is_some() {
            let note = self.message.clone().unwrap_or_else(|| "Working…".into());
            page = page.child(
                div()
                    .id("notice")
                    .px(px(16.))
                    .py(px(10.))
                    .text_size(px(13.))
                    .child(note)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.message = None;
                        cx.notify()
                    })),
            )
        }
        if let Some((p, moving)) = &self.clipboard {
            page = page.child(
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

        let content = page.child(self.content(w, &style, cx));
        let mut page = div().size_full().relative().flex().flex_col().child(
            toolbar_view("phone-view")
                .content(content)
                .floating_bar(div().w_full().child(tabs)),
        );
        if self.quick.is_some() {
            page = page.child(self.preview_layer(cx).absolute().inset_0());
        }
        if let Some((p, inode)) = &self.selected {
            page = page.child(self.actions(p, *inode, cx))
        }
        if let Some(edit) = self.edit.clone() {
            page = page.child(self.dialog(edit, &style, cx))
        }
        page
    }
}

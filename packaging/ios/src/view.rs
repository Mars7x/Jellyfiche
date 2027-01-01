use super::*;
use crate::design::*;
use jellyfiche_core::file_types;
use skaera::widgets::{
    self, AlertDialog, Button, Entry, Menu, MenuButton, MenuItem, ResponseAppearance, SearchEntry,
    navigation::page_title,
};
use skaera::{Div, MouseButton, Stateful, WeakEntity, Window, div, px, uniform_list};

type Owner = WeakEntity<Browser>;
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
        let query = self.search.read(cx).text().to_lowercase();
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

    fn content(&self, w: &mut Window, style: &Style, cx: &mut Context<Self>) -> skaera::AnyElement {
        let query = self.search.read(cx).text().to_lowercase();
        let folder = self.folder.clone().unwrap_or_default();
        let listing = self.listing.clone();
        let recent = self.recent.then(|| self.library.recent.clone());
        let order: Vec<usize> = if let Some(items) = &recent {
            items
                .iter()
                .enumerate()
                .filter(|(_, p)| p.name().to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect()
        } else if let Some(list) = &listing {
            list.entries
                .iter()
                .enumerate()
                .filter(|(_, e)| query.is_empty() || names::matches_query(&e.name, &query))
                .map(|(i, _)| i)
                .collect()
        } else {
            return self.places(style, cx).into_any_element();
        };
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
                    for &i in order.iter().skip(r * cols).take(cols) {
                        let (p, dir, inode, link) = if let Some(items) = &recent {
                            (items[i].clone(), false, 0, false)
                        } else {
                            let entry = &listing.as_ref().unwrap().entries[i];
                            let Ok(p) = folder.child(&entry.name) else {
                                continue;
                            };
                            (p, entry.directory, entry.inode, entry.link)
                        };
                        row = row.child(tile(
                            &owner,
                            p,
                            i,
                            dir,
                            inode,
                            link,
                            list,
                            zoom,
                            lane,
                            listing
                                .as_ref()
                                .filter(|_| recent.is_none() && folder.root == 0)
                                .map(|l| &l.grant.path),
                        ));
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
                    match id.as_str() {
                        "copy" | "move" => s.clipboard = Some((p, id == "move")),
                        "rename" => s.begin(Edit::Rename(p), cx),
                        "delete" => s.begin(Edit::Delete(p, inode), cx),
                        "forget" => {
                            s.library.recent.retain(|v| v != &p);
                            s.save();
                        }
                        _ => {}
                    }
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
    place: Place,
    i: usize,
    dir: bool,
    inode: u64,
    link: bool,
    list: bool,
    zoom: f32,
    lane: f32,
    local: Option<&PathBuf>,
) -> Stateful<Div> {
    let name = place.name();
    let key = file_types::type_key(name.as_ref());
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
        let (fill, ink) = fallback_colours(&key);
        art = art.bg(fill).flex().items_center().justify_center().child(
            widgets::icon(file_types::icon(&key), if list { 17. } else { 32. }).text_color(ink),
        );
        if !link
            && quick::supported(&key)
            && let Some(dir) = local
        {
            art = art.child(
                skaera::img(dir.join(&name))
                    .absolute()
                    .size_full()
                    .object_fit(skaera::ObjectFit::Cover),
            )
        }
        if !list {
            art = art.child(
                div()
                    .absolute()
                    .bottom(px(7.))
                    .left(px(7.))
                    .child(frame_tag(key)),
            )
        }
    }
    let suffix = file_types::extension(name.as_ref()).map(|x| format!(".{}", names::label(x)));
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
                    s.open(p.clone(), cx)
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
        if let Some(pic) = &mut self.quick {
            return pic.render(w, cx);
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
        let header = div()
            .flex()
            .items_center()
            .h(px(header_height(true)))
            .flex_none()
            .px(px(MARGIN))
            .child(div().w(px(48.)).children(back))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_center()
                    .child(page_title("page-title", title, &style)),
            )
            .child(div().w(px(48.)).child(menu));
        let tabs = phone::tabs(true, self.recent, true, &style, move |recent, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.busy {
                    return;
                }
                if s.recent == recent && !recent {
                    s.folder = None;
                    s.parents.clear();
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
                    .child(SearchEntry::new("search", self.search.clone()).build(&style, cx)),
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
        if let Some((p, inode)) = &self.selected {
            page = page.child(self.actions(p, *inode, cx))
        }
        if let Some(edit) = self.edit.clone() {
            page = page.child(self.dialog(edit, &style, cx))
        }
        page
    }
}

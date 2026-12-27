//! Grid tiles and their pictures: previews, folders and incoming items.
use super::*;

/// The items replacing one here, by its name.
pub(crate) type Replacing = HashMap<OsString, crate::progress::Item>;

impl Browser {
    /// What a preview of folder `name`, here, is listed for: whether hidden
    /// files show, and the folder's own sort order.
    pub(crate) fn folder_basis(&self, name: &std::ffi::OsStr) -> crate::FolderBasis {
        crate::FolderBasis {
            hidden: self.here().hidden,
            order: self
                .preferences
                .for_location(&self.here().path.join(name), false),
        }
    }

    /// Refreshes a folder's preview in place, the old one staying on screen
    /// until the new one replaces it: when it's a few seconds old, or was made
    /// for hidden files or a sort order that has since changed.
    pub(super) fn refresh_cached_folder(&mut self, e: &Entry) {
        let Some(Preview::Folder(_, when, made_for, _)) = self.previews.get(&e.name) else {
            return;
        };
        let basis = self.folder_basis(&e.name);
        if (when.elapsed() > std::time::Duration::from_secs(3) || *made_for != basis)
            && !self.folder_refresh.contains(&e.name)
            && self.jobs.preview(
                self.preview_epoch,
                self.here().path.clone(),
                self.here().hidden,
                basis.order,
                e.clone(),
                false,
            )
        {
            self.folder_refresh.insert(e.name.clone());
        }
    }

    /// Lists a folder again for its preview now, the old preview staying on
    /// screen until the new one eases in.
    pub(crate) fn refresh_folder_now(&mut self, e: &Entry) {
        if !self.folder_refresh.contains(&e.name)
            && self.jobs.preview(
                self.preview_epoch,
                self.here().path.clone(),
                self.here().hidden,
                self.folder_basis(&e.name).order,
                e.clone(),
                false,
            )
        {
            self.folder_refresh.insert(e.name.clone());
        }
    }

    /// Whether tiles show larger than the standard rendition can fill: it
    /// is twice the frame, so beyond 2 device pixels per point.
    pub(super) fn wants_sharp(&self) -> bool {
        !self.here().list
            && jellyfiche_core::media::Rendition::for_thumbnail_scale(
                self.zoom() * self.display_scale,
            ) == jellyfiche_core::media::Rendition::SharpThumbnail
    }

    /// Keeps the previews of `shown`, what's being drawn, before any of it
    /// is: none of theirs (a folder's miniatures included) is evicted to make
    /// room this frame, and work queued for anything else, scrolled away
    /// since, is dropped. The file view and Recent each call it with the
    /// items they draw, then request those items' previews.
    pub(super) fn keep_previews(&mut self, shown: impl IntoIterator<Item = OsString>) {
        self.protected_previews.clear();
        for name in shown {
            if let Some(Preview::Folder(children, ..)) = self.previews.get(&name) {
                for child in children {
                    self.protected_previews
                        .insert(Path::new(&name).join(&child.name).into_os_string());
                }
            }
            self.protected_previews.insert(name);
        }
        for name in self.jobs.prune_previews(&self.protected_previews) {
            if matches!(self.previews.get(&name), Some(Preview::Pending(_))) {
                self.previews.remove(&name);
                self.touched.remove(&name);
            }
            self.folder_refresh.remove(&name);
        }
    }

    /// The previews `e`'s frame shows: its own, and for a folder, those of
    /// the pictures in its miniatures. The file view and Recent both draw
    /// frames this way.
    pub(super) fn request_previews(&mut self, e: &Entry, cx: &mut Context<Self>) {
        self.request_preview(e, cx);
        if let Some(Preview::Folder(children, ..)) = self.previews.get(&e.name) {
            let children: Vec<_> = children
                .iter()
                .filter(|child| {
                    !child.directory
                        && crate::file_types::has_thumbnail(&crate::file_types::type_key(
                            &child.name,
                        ))
                })
                .cloned()
                .collect();
            for mut child in children {
                child.name = Path::new(&e.name).join(child.name).into_os_string();
                self.request_preview(&child, cx);
            }
        }
    }

    fn request_preview(&mut self, e: &Entry, cx: &mut Context<Self>) {
        // Folder miniatures still list their contents as type icons.
        let key = crate::file_types::type_key(&e.name);
        let eligible = e.directory
            || !self.preferences.hide_thumbnails
                && !e.link
                && crate::file_types::may_have_thumbnail(&key)
                && (!self.on_gvfs || gvfs_preview(e, &key));
        if !eligible {
            return;
        }
        self.clock += 1;
        // Shown larger than its standard rendition can fill, a picture gets
        // a sharp version, made while the standard one stays on screen.
        if let Some(Preview::Image(image)) = self.previews.get(&e.name)
            && !image.sharp
            && !self.on_gvfs
            && self.wants_sharp()
            && !crate::file_types::centred_art(&crate::file_types::type_key(&e.name))
            && !self.sharpening.contains(&e.name)
            && self.jobs.preview(
                self.preview_epoch,
                self.here().path.clone(),
                self.here().hidden,
                Default::default(),
                e.clone(),
                true,
            )
        {
            self.sharpening.insert(e.name.clone());
        }
        if self.previews.contains_key(&e.name) {
            self.refresh_cached_folder(e);
            if let Some(touched) = self.touched.get_mut(&e.name) {
                *touched = self.clock;
            }
            return;
        }
        if !self.resident.is_empty()
            && let Some(r) = self.resident.remove(&self.preview_dir.join(&e.name))
        {
            let folder_valid = match &r.preview {
                Preview::Folder(_, _, basis, _) => *basis == self.folder_basis(&e.name),
                _ => true,
            };
            if Some(r.version) == e.version && folder_valid {
                self.previews.insert(e.name.clone(), r.preview);
                self.versions.insert(e.name.clone(), r.version);
                self.touched.insert(e.name.clone(), self.clock);
                self.refresh_cached_folder(e);
                return;
            }
            if let Preview::Image(img) = r.preview {
                img.release(cx);
            }
        }
        // A sharp version reads the whole file again: not on GVfs.
        let sharp = self.wants_sharp()
            && !self.on_gvfs
            && !crate::file_types::centred_art(&crate::file_types::type_key(&e.name));
        let pending = Preview::pending(sharp);
        loop {
            let pixel_bytes: usize = self
                .previews
                .values()
                .map(Preview::reserved_bytes)
                .sum::<usize>()
                + self
                    .resident
                    .values()
                    .map(|r| r.preview.reserved_bytes())
                    .sum::<usize>();
            if pixel_bytes + pending.reserved_bytes() <= jobs::PREVIEW_BYTES
                && self.previews.len() + self.resident.len() < 512
            {
                break;
            }
            if !self.evict_cold(cx) {
                return;
            }
        }
        if self.jobs.preview(
            self.preview_epoch,
            self.here().path.clone(),
            self.here().hidden,
            self.folder_basis(&e.name).order,
            e.clone(),
            sharp,
        ) {
            self.previews.insert(e.name.clone(), pending);
            self.touched.insert(e.name.clone(), self.clock);
        }
    }

    /// Whether a file's picture is out of its place, in the quick view.
    pub(super) fn in_quick_view(&self, name: &std::ffi::OsStr, cx: &App) -> bool {
        let quick = self.quick.as_ref();
        quick.is_some_and(|quick| quick.read(cx).has_picture_of(name))
    }

    pub(super) fn frame(
        &mut self,
        e: &Entry,
        list: bool,
        fade: Option<(u32, f32)>,
        cx: &mut Context<Self>,
    ) -> Div {
        self.request_previews(e, cx);
        let scale = self
            .file_press
            .as_ref()
            .filter(|press| press.path == self.here().path.join(&e.name) && press.inode == e.inode)
            .map(|press| press.sample().0)
            .unwrap_or(1.)
            // A folder taking a drop bounces. (A drag over it rings it, on
            // its tile: it doesn't lift.)
            * self.drop_target.gulp(&e.name);
        let zoom = self.zoom();
        let (width, height, _radius) = frame_size(list, if list { self.list_zoom() } else { zoom });
        // Dragged away, its tile stays, faded, until the drop: faded as one
        // piece into what it sits on, as a cut item is. With opacity, each
        // layer showed through the next, the folder's back and emblem
        // through its front.
        let fade = match (fade, self.left_behind(&e.name)) {
            (Some((backdrop, shown)), Some(away)) => Some((backdrop, shown * away)),
            (None, Some(away)) => Some((self.behind(&e.name), away)),
            (fade, None) => fade,
        };
        let bounds = self.frame_bounds.clone();
        let name = e.name.clone();
        // A slot of the frame's resting size: a press shrinks the frame inside
        // it, so the slot itself never moves and is drawn on whole device
        // pixels. Left where the grid and scrolling put it, edges falling
        // halfway across a pixel drew as faint dark lines.
        let slot = div()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .relative()
            .child(
                self.paint_frame(e, list, scale, fade)
                    .when(self.in_quick_view(&e.name, cx), |frame| frame.opacity(0.)),
            )
            .child(
                canvas(
                    move |rect, _, _| {
                        bounds.borrow_mut().insert(name.clone(), rect);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        div().flex_none().child(snapped(slot))
    }

    /// The icon a standard folder (Downloads, Pictures and the rest) shows,
    /// the sidebar's own.
    pub(crate) fn folder_emblem(&self, path: &Path) -> Option<&'static str> {
        self.found_places
            .iter()
            .find(|p| p.standard.is_some() && p.path == path)
            .map(|p| p.icon)
    }

    /// A file's frame; `fade`, a backdrop and how much shows, fades it as a
    /// whole into that backdrop, as a cut item or an incoming one is.
    pub(super) fn paint_frame(
        &self,
        e: &Entry,
        list: bool,
        scale: f32,
        fade: Option<(u32, f32)>,
    ) -> Div {
        let zoom = if list { self.list_zoom() } else { self.zoom() };
        let scale = scale * zoom;
        let palette = match fade {
            Some((backdrop, shown)) => faded_palette(accent_palette(), backdrop, shown),
            None => accent_palette(),
        };
        // An iPhone app's folder: Jellyfiche's folder, empty, with the app's icon
        // where a folder's emblem goes, rather than its contents.
        if e.directory
            && let Some(icon) = self.app_folders.get(&e.name).and_then(|a| {
                if list {
                    a.small.clone()
                } else {
                    a.icon.clone()
                }
            })
        {
            let (w, _, _) = frame_size(list, zoom);
            let folder_scale = w * scale / zoom / 144.;
            let side = (56. * folder_scale).round();
            let top = folder_point(FOLDER_BODY_TOP, folder_scale, Some(zoom));
            return Self::paint_cached_frame(
                e,
                list,
                scale,
                &HashMap::new(),
                true,
                None,
                palette,
                Some(zoom),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .pt(px(top))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        // An iOS icon's corners: about 22.5% of its side.
                        img(icon)
                            .size(px(side))
                            .rounded(px(side * 0.225))
                            .overflow_hidden(),
                    ),
            );
        }
        let emblem = self.folder_emblem(&self.here().path.join(&e.name));
        Self::paint_cached_frame(
            e,
            list,
            scale,
            &self.previews,
            true,
            emblem,
            palette,
            Some(zoom),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_cached_frame(
        e: &Entry,
        list: bool,
        scale: f32,
        previews: &HashMap<OsString, Preview>,
        show_badge: bool,
        emblem: Option<&'static str>,
        palette: &'static FolderPalette,
        rest: Option<f32>,
    ) -> Div {
        // At rest, whole points; a press scales the resting frame, and the
        // icons on it with it.
        let press = rest.map_or(1., |rest| scale / rest);
        let (w, h, r) = match rest {
            Some(rest) => {
                let (w, h, r) = frame_size(list, rest);
                let press = scale / rest;
                (w * press, h * press, r * press)
            }
            None => {
                let (w, h, r) = if list {
                    (36., 29.25, 4.5)
                } else {
                    (144., 117., 18.)
                };
                (w * scale, h * scale, r * scale)
            }
        };
        // No background of its own: a file's type colour fills it until its
        // picture has faded in, and anything under a picture showed as a
        // line wherever the picture's whole-pixel edge fell inside it.
        // Its centre, which a press scales it about, for its icons.
        let centre: FrameCentre = Default::default();
        // Records the frame's centre as it's laid out. Every frame drawn
        // here carries it, a folder's too: without it, a folder's emblem
        // scaled about its own centre and jumped a pixel as a press began
        // and ended.
        let measured = |el: Div| {
            let measure = centre.clone();
            el.child(
                canvas(
                    move |b, _, _| measure.set(Some(b.center())),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
        };
        let mut frame = measured(
            div()
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(px(r))
                .overflow_hidden()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .relative(),
        );
        let preview = previews.get(&e.name);
        if e.directory {
            let scale = w / 144.;
            let full_now =
                matches!(preview, Some(Preview::Folder(children, ..)) if !children.is_empty());
            // Contents that changed ease from the tray's old layout to the
            // new one, files it didn't show before fading in.
            let change = match preview {
                Some(Preview::Folder(_, _, _, Some(change))) => {
                    Some((change, change.progress().0)).filter(|(_, p)| *p < 1.)
                }
                _ => None,
            };
            // How full the folder looks, 0 to 1: it moves between the two as
            // a folder gains its first item or loses its last, its contents
            // fading in or out and a standard folder's icon passing between
            // its centre and its band.
            let fill = match change {
                Some((c, p)) if full_now && c.from.is_empty() => p,
                Some((c, p)) if !full_now && !c.from.is_empty() => 1. - p,
                _ if full_now => 1.,
                _ => 0.,
            };
            frame = measured(
                div()
                    .w(px(w))
                    .h(px(h))
                    .flex_none()
                    .relative()
                    .debug_selector(|| "folder-silhouette".into())
                    .child(folder_art(palette)),
            );
            let q = |v: f32| folder_point(v, scale, rest);
            // A standard folder's icon: centred and muted on an empty
            // folder; with contents, on a band along the folder's bottom,
            // the contents' miniatures fitted above it.
            if fill < 1. {
                frame = frame.when_some(emblem, |f, symbol| {
                    f.child(
                        div()
                            .debug_selector(|| "folder-emblem".into())
                            .absolute()
                            .inset_0()
                            .pt(px(q(FOLDER_BODY_TOP)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(1. - fill)
                            .child(
                                frame_icon(symbol, 40. * scale, press, centre.clone())
                                    .text_color(rgb(palette.emblem)),
                            ),
                    )
                });
            }
            if fill == 0. {
                return frame;
            }
            // Emptying, the tray keeps its old layout as it fades.
            let count = match (preview, change) {
                (Some(Preview::Folder(v, ..)), _) if !v.is_empty() => v.len().min(6),
                (_, Some((c, _))) => c.from.len().min(6),
                _ => 0,
            };
            let mut tray = Tray::fit(count, emblem.is_some(), scale, rest);
            if let Some((change, p)) = change {
                let from = change.from.len().min(6);
                tray = if from == 0 {
                    tray
                } else {
                    Tray::fit(from, emblem.is_some(), scale, rest).towards(tray, p)
                };
            }
            let Tray {
                cell: cell_edge,
                gap: cell_gap,
                pad: tray_pad,
                left: tray_left,
                top: tray_top,
                width: tray_w,
                height: tray_h,
                radius: cell_radius,
            } = tray;
            let frame = frame.when_some(emblem, |f, symbol| {
                f.child(
                    div()
                        .debug_selector(|| "folder-emblem".into())
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(q(117. - FOLDER_BAND_HEIGHT)))
                        .h(px(q(117.) - q(117. - FOLDER_BAND_HEIGHT)))
                        .rounded_b(px(16. * scale))
                        .opacity(fill)
                        .bg(rgb(palette.band))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            frame_icon(symbol, FOLDER_BAND_EDGE * scale, press, centre.clone())
                                .text_color(rgb(palette.band_emblem)),
                        ),
                )
            });
            let tray_name = format!("folder-tray-{}", label(&e.name));
            let mut grid = div()
                .debug_selector(move || tray_name)
                .flex()
                .flex_col()
                .gap(px(cell_gap))
                .p(px(tray_pad))
                .absolute()
                .left(px(tray_left))
                .top(px(tray_top))
                .w(px(tray_w))
                .h(px(tray_h))
                .rounded(px(cell_radius + tray_pad))
                .overflow_hidden()
                // The contents sit straight on the body. A set that wasn't
                // there fades in whole, and one whose folder emptied fades
                // out.
                .opacity(fill);
            for row in 0..count.div_ceil(3) {
                let mut line = div().flex().gap(px(cell_gap));
                for col in 0..3 {
                    let Some(Preview::Folder(v, ..)) = preview else {
                        break;
                    };
                    let Some(child) = v.get(3 * row + col) else {
                        break;
                    };
                    let mut cell = div()
                        .size(px(cell_edge))
                        .rounded(px(cell_radius))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(
                            change.filter(|(c, _)| !c.from.contains(&child.name)),
                            |cell, (_, p)| cell.opacity(p),
                        );
                    {
                        let key = Path::new(&e.name).join(&child.name);
                        // Everything without a picture takes the folder's own
                        // colours, so the pictures are what stands out.
                        let (fill, ink) = (rgb(palette.cell), rgb(palette.emblem));
                        let preview = previews.get(key.as_os_str());
                        let glyph = frame_icon(
                            kind(child),
                            FOLDER_GLYPH_EDGE * scale,
                            press,
                            centre.clone(),
                        )
                        .text_color(ink);
                        // Bare, or fading out over its picture: under one
                        // that's there its fill showed as a line around it.
                        let bare = |cell: Div| cell.bg(fill).child(glyph);
                        if let Some(Preview::Image(p)) = preview {
                            let key = crate::file_types::type_key(&child.name);
                            let artwork = if crate::file_types::centred_art(&key) {
                                div()
                                    .size_full()
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        img(p.miniature.clone())
                                            .absolute()
                                            .inset_0()
                                            .size_full()
                                            .rounded(px(cell_radius))
                                            .object_fit(ObjectFit::Fill),
                                    )
                                    .child(
                                        img(p.original.clone())
                                            .size(px(cell_edge * 0.75))
                                            .object_fit(ObjectFit::Contain),
                                    )
                                    .into_any_element()
                            } else {
                                img(p.miniature.clone())
                                    .size_full()
                                    .rounded(px(cell_radius))
                                    .object_fit(ObjectFit::Fill)
                                    .into_any_element()
                            };
                            cell = cell.relative().child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(palette.pictures)
                                    .child(artwork),
                            );
                            if let Some(phase) = p.covered() {
                                cell = cell.child(phase.fading(bare(cover(cell_radius))));
                            }
                        } else {
                            cell = bare(cell);
                        }
                    }
                    line = line.child(cell)
                }
                grid = grid.child(line)
            }
            frame.child(grid)
        } else {
            let extension = type_label(e);
            let (_, ink) = fallback_colours(&extension);
            let fill = fallback_tint(&extension);
            // An archive without a picture is drawn as one, as folders are,
            // with its type pill.
            let pictured = matches!(preview, Some(Preview::Image(_)));
            if !pictured && crate::file_types::archive_art(&e.name) {
                frame = frame
                    .relative()
                    .debug_selector(|| "archive-art".into())
                    .child(archive_art(palette, rest));
                return frame.when(!list && show_badge, |el| {
                    el.child(
                        frame_tag(extension)
                            .absolute()
                            .bottom(px(PILL_INSET))
                            .left(px(PILL_INSET))
                            .opacity(palette.pictures),
                    )
                });
            }
            // A small frame of its own, a message's picture or a row
            // dragged, has the list's icon: the grid's filled it.
            let icon = if list || w < 72. { 16. } else { 32. };
            let icon = frame_icon(kind(e), icon, 1., centre.clone())
                .debug_selector(|| "file-icon".into())
                .text_color(ink);
            // Its type's fill and icon: alone, or fading out over its picture
            // as that comes. Left under one that's there, the fill showed as
            // a thin line around the picture's antialiased rounded edge.
            let bare = |frame: Div| frame.bg(fill).child(icon);
            let mut fading = None;
            if let Some(Preview::Image(p)) = preview {
                let artwork = if crate::file_types::centred_art(&extension) {
                    // The icon whole, over its own glow filling the tile.
                    let icon = if extension == "SVG" {
                        img(p.original.clone()).w(px(w * 0.68)).h(px(h * 0.68))
                    } else {
                        img(p.original.clone()).size(px(if list { 28. } else { 72. } * scale))
                    };
                    div()
                        .size_full()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            img(p.tile.clone())
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(r))
                                .object_fit(ObjectFit::Fill),
                        )
                        .child(icon.object_fit(ObjectFit::Contain))
                        .into_any_element()
                } else {
                    img(p.tile.clone())
                        .size_full()
                        .rounded(px(r))
                        .object_fit(ObjectFit::Fill)
                        .into_any_element()
                };
                frame = frame.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(artwork),
                );
                fading = p.covered().map(|phase| phase.fading(bare(cover(r))));
            } else {
                frame = bare(frame);
            }
            // A `.ts` that has a picture is a recording.
            let key = crate::file_types::type_key(&e.name);
            let film = !e.link && (kind(e) == "video" || key == "TS");
            frame
                .relative()
                .when(film && pictured, |el| {
                    el.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(video_marker(if list { 16. * scale } else { 40. * scale })),
                    )
                })
                .children(fading)
                .when(!list && show_badge, |el| {
                    el.child(
                        frame_tag(extension)
                            .absolute()
                            .bottom(px(PILL_INSET))
                            .left(px(PILL_INSET)),
                    )
                })
                // A file fades with the folders' palette, as one piece: its
                // picture is a single layer.
                .when(palette.pictures < 1., |el| el.opacity(palette.pictures))
        }
    }

    pub(super) fn result_tile(
        &mut self,
        pos: usize,
        list: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hit = self.search_hits[pos].clone();
        let identity = self.here().path.join(&hit.path);
        let parent = hit.path.parent().unwrap_or(Path::new(""));
        let e = Entry {
            name: hit.path.file_name().unwrap_or_default().into(),
            inode: hit.inode,
            directory: hit.directory,
            link: hit.link,
            version: None,
        };
        let name = caption(&e, self.show_extensions);
        let name_suffix = caption_suffix(&e, self.show_extensions);
        let format = (list && !e.directory).then(|| type_label(&e));
        let mut preview = e;
        preview.name = hit.path.clone().into_os_string();
        let cut = self.is_cut(&identity);
        let frame = self.frame(
            &preview,
            list,
            cut.then(|| (self.behind(&preview.name), CUT_PREVIEW_OPACITY)),
            cx,
        );
        let directory = if parent.as_os_str().is_empty() {
            "This folder".into()
        } else {
            label(parent.as_os_str())
        };
        let text = div()
            .min_w_0()
            .max_w_full()
            .when(list, |el| el.flex_1())
            .when(!list, |el| {
                el.w(px(144. * self.zoom())).flex_none().text_center()
            })
            .flex()
            .flex_col()
            .text_size(skaera::widgets::text::SECONDARY.px())
            .line_height(px(CAPTION_LINE))
            .child(filename_caption(
                name,
                true,
                name_suffix,
                144. * self.zoom(),
            ))
            .child(
                div()
                    .truncate()
                    .text_color(rgb(MUTED()))
                    .font_weight(FontWeight::NORMAL)
                    .child(directory),
            );
        let picked = self.search_selected.contains(ItemIdentity::new(
            self.here().path.join(&hit.path).as_path(),
            hit.inode,
        ));
        let pick_circle = self.pick_circle(&preview, picked, list, cx);
        let (row_circle, pick_circle) = if list {
            (pick_circle, None)
        } else {
            (None, pick_circle)
        };
        let draggable = !self.viewing_trash();
        self.item_surface(
            super::item::ItemView {
                id: ElementId::Path(identity.clone().into()),
                source: super::item::Source::Search(pos),
                entry: preview.clone(),
                highlight: identity.clone().into_os_string(),
                list,
                draggable,
            },
            cx,
        )
        .debug_selector(move || format!("search-hit-{pos}"))
        .flex()
        .items_center()
        .gap(px(8.))
        .when(list, |v| v.w_full().h(px(self.list_row())).px(px(8.)))
        .when(!list, |v| {
            v.flex_col()
                .w(px(self.tile_size()))
                .h(px(self.tile_size()))
                .justify_center()
        })
        .when(self.result_index == Some(pos), |v| {
            v.when(self.keyboard, |el| {
                el.child(self.ring.marker(
                    ElementId::Path(identity.clone().into()),
                    file_radius(list),
                    None,
                ))
            })
        })
        .can_drop(|value, _, _| value.is::<ExternalPaths>() || value.is::<(u64, Entry)>())
        .on_drop(cx.listener({
            let target = preview.clone();
            move |s, paths: &ExternalPaths, w, cx| {
                cx.stop_propagation();
                if !target.directory
                    || target.link
                    || paths
                        .paths()
                        .iter()
                        .any(|p| p == &s.here().path.join(&target.name))
                {
                    s.cancel_file_drop(w, cx);
                } else {
                    s.dispatch(
                        Cmd::ImportFiles(paths.paths().to_vec(), Some(target.clone())),
                        w,
                        cx,
                    );
                }
            }
        }))
        .on_drop(cx.listener({
            let target = preview.clone();
            move |s, _: &(u64, Entry), w, cx| {
                cx.stop_propagation();
                if !target.directory || target.link {
                    s.cancel_file_drop(w, cx);
                    return;
                }
                // Left in place, so the import knows it for Jellyfiche's own drag.
                if let Some(drag) = &s.drag_files {
                    let paths: Vec<_> = drag
                        .sources
                        .iter()
                        .map(|(name, _)| drag.parent.join(name))
                        .collect();
                    if paths.iter().any(|p| p == &s.here().path.join(&target.name)) {
                        s.cancel_file_drop(w, cx);
                    } else {
                        s.dispatch(Cmd::ImportFiles(paths, Some(target.clone())), w, cx);
                    }
                }
            }
        }))
        .children(row_circle)
        .child(frame.relative().children(pick_circle))
        .child(text)
        .when_some(format, |v, t| v.child(type_tag(&t, TAG_MOST)))
        .into_any_element()
    }

    /// Items the running jobs are still bringing into this folder: those that
    /// are new to it, each shown in place, dimmed, filling as it copies; and
    /// by its name, any that has begun to replace one here, whose tile shows
    /// its progress instead. Asked once a frame, as there may be thousands.
    pub(crate) fn arriving(&self) -> (Vec<crate::progress::Item>, Replacing) {
        let here = &self.here().path;
        let (mut new, mut replacing) = (Vec::new(), Replacing::new());
        let mut there = None;
        for job in self.visible_jobs() {
            let Ok(p) = job.progress.lock() else {
                continue;
            };
            for item in &p.items {
                // The same bytes, as they nearly always are, are quicker
                // told than the same path.
                let into_here = || item.dir.as_os_str() == here.as_os_str() || &item.dir == here;
                if item.finished || item.name.is_empty() || !into_here() {
                    continue;
                }
                let there = there.get_or_insert_with(|| {
                    let names = self.entries.iter().map(|e| &e.name);
                    names.collect::<std::collections::HashSet<_>>()
                });
                if !there.contains(&item.name) {
                    new.push(item.clone());
                } else if item.done > 0 {
                    replacing
                        .entry(item.name.clone())
                        .or_insert_with(|| item.clone());
                }
            }
        }
        (new, replacing)
    }

    /// Whether the item at `path` has been cut, to be moved.
    fn is_cut(&self, path: &Path) -> bool {
        self.copy.as_ref().is_some_and(|files| files.cut) && self.cut_paths.contains(path)
    }

    /// A tile for an item on its way in: the type frame dimmed, a bar over it
    /// in the grid or beside it in the list, and the copied amount in the list.
    pub(crate) fn incoming_tile(
        &mut self,
        item: crate::progress::Item,
        w: &mut Window,
    ) -> AnyElement {
        let list = self.here().list;
        let entry = Entry {
            name: item.name.clone(),
            inode: 0,
            directory: item.directory,
            link: false,
            version: None,
        };
        let key = (item.dir.clone(), item.name.clone());
        let (shown, moving) = self
            .job_items
            .entry(key)
            .or_default()
            .step(item.fraction(), self.animations);
        if moving {
            w.request_animation_frame();
        }
        let name = caption(&entry, self.show_extensions);
        let full_name = item.name.to_string_lossy().into_owned();
        let frame = self.paint_frame(&entry, list, 1., Some((MAIN(), 0.45)));
        let waiting = item.done == 0 && item.total > 0;
        let tile = div()
            .id(ElementId::Name(format!("incoming-{full_name}").into()))
            .debug_selector(move || format!("incoming-{full_name}"))
            .rounded(px(file_radius(list)))
            .flex()
            .items_center()
            .gap(px(8.));
        if list {
            let (show_size, show_date) = self.list_columns();
            let amount = if item.total == 0 {
                String::new()
            } else if waiting {
                "Waiting".into()
            } else {
                format!(
                    "{} of {}",
                    crate::properties::human_size(item.done.min(item.total)),
                    crate::properties::human_size(item.total)
                )
            };
            tile.w_full()
                .h(px(self.list_row()))
                .px(px(8.))
                .child(frame)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(skaera::widgets::text::BODY.px())
                        .text_color(rgb(MUTED()))
                        .font_weight(FontWeight::NORMAL)
                        .child(name),
                )
                .when(show_date, |el| {
                    el.child(
                        div().w(px(LIST_DATE_W + LIST_SIZE_W)).flex_none().child(
                            skaera::widgets::ProgressBar::new(shown)
                                .build(&skaera::widgets::Style::current()),
                        ),
                    )
                })
                .when(show_size && !show_date, |el| {
                    el.child(
                        div().w(px(LIST_SIZE_W)).flex_none().child(
                            skaera::widgets::ProgressBar::new(shown)
                                .build(&skaera::widgets::Style::current()),
                        ),
                    )
                })
                .child(
                    div()
                        .w(px(LIST_TYPE_W))
                        .flex_none()
                        .truncate()
                        .text_right()
                        .text_size(skaera::widgets::text::SECONDARY.px())
                        .text_color(rgb(MUTED()))
                        .font_weight(FontWeight::NORMAL)
                        .child(amount),
                )
                .into_any_element()
        } else {
            let zoom = self.zoom();
            let (width, height, _) = frame_size(false, zoom);
            // An archive being made or extracted shows its zip closing or
            // opening as it goes, in place of the dimmed tile and bar.
            let body = match item.zip {
                Some(zip) => div()
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .debug_selector(|| "zipping".into())
                    .child(zipping_art(
                        accent_palette(),
                        Some(zoom),
                        shown,
                        zip == crate::progress::Zip::Opening,
                    )),
                None => div()
                    .relative()
                    .w(px(width))
                    .h(px(height))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(frame)
                    .child(
                        div()
                            .absolute()
                            .left(px(24. * zoom))
                            .right(px(24. * zoom))
                            .bottom(px(16. * zoom))
                            .child(
                                skaera::widgets::ProgressBar::new(shown)
                                    .build(&skaera::widgets::Style::current()),
                            ),
                    ),
            };
            tile.flex_col()
                .w(px(self.tile_size()))
                .h(px(self.tile_size()))
                .justify_center()
                .child(body)
                .child(
                    div()
                        .text_color(rgb(MUTED()))
                        .font_weight(FontWeight::NORMAL)
                        .child(filename_caption(name, false, None, 144. * zoom)),
                )
                .into_any_element()
        }
    }

    /// Everything a tile in the grid is drawn from that can change as the
    /// folder's scrolled, to paint it from a recording while it doesn't
    /// (`skaera::kept`). `None` where it's always drawn itself: in a list,
    /// under the keyboard, and while anything but the scrolling goes on.
    pub(crate) fn tile_look(
        &self,
        e: &Entry,
        selected: bool,
        directory_focused: bool,
    ) -> Option<TileLook> {
        let still = self.surface.is_none()
            && self.quick.is_none()
            && self.menu_shown().is_none()
            && self.drag_files.is_none()
            && self.drag_visual.is_none()
            && self.file_press.is_none()
            && self.reflow.is_none()
            && self.removing.is_none()
            && self.replacing.is_empty()
            && self.landing.is_none()
            && self.select_shown().0 <= 0.;
        let focused = directory_focused && self.here().focus.as_ref() == Some(&e.name);
        if !still || focused || self.here().list {
            return None;
        }
        let mut pictures = vec![self.picture_look(&e.name)?];
        if let Some(Preview::Folder(children, ..)) = self.previews.get(&e.name) {
            for child in children.iter().take(6) {
                let name = Path::new(&e.name).join(&child.name);
                pictures.push(self.picture_look(name.as_os_str())?);
            }
        }
        Some(TileLook {
            entry: e.clone(),
            selected,
            cut: self.is_cut(&self.here().path.join(&e.name)),
            app: self.app_folders.contains_key(&e.name),
            extensions: self.show_extensions,
            zoom: self.zoom(),
            epoch: (self.epoch, self.preview_epoch),
            colours: (MAIN(), accent_palette().front),
            pictures,
        })
    }
    /// Which picture an item shows; `None` while it's still coming in.
    fn picture_look(&self, name: &std::ffi::OsStr) -> Option<PictureLook> {
        Some(match self.previews.get(name) {
            None => PictureLook::None,
            Some(Preview::Pending(_)) => PictureLook::Pending,
            Some(Preview::Failed(_)) => PictureLook::Failed,
            Some(Preview::Folder(_, listed, _, change)) => {
                if change.as_ref().is_some_and(|change| change.progress().1) {
                    return None;
                }
                PictureLook::Folder(*listed)
            }
            Some(Preview::Image(image)) => {
                if image.covered().is_some() {
                    return None;
                }
                PictureLook::Image(std::sync::Arc::as_ptr(&image.tile) as usize, image.sharp)
            }
        })
    }

    pub(super) fn tile(
        &mut self,
        e: Entry,
        directory_focused: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // An item being replaced shows the copy that will take its place.
        if let Some(item) = self.replacing.get(&e.name).cloned() {
            return self.incoming_tile(item, w);
        }
        if let Some((_, _, motion, names)) = &self.removing
            && names.contains(&e.name)
        {
            let list = self.here().list;
            return div()
                .flex()
                .items_center()
                .gap(px(8.))
                .opacity(motion.sample().0)
                .when(list, |v| v.w_full().h(px(self.list_row())).px(px(8.)))
                .when(!list, |v| {
                    v.flex_col()
                        .w(px(self.tile_size()))
                        .h(px(self.tile_size()))
                        .justify_center()
                })
                .child(self.paint_frame(&e, list, motion.sample().1, None))
                .child(filename_caption(
                    caption(&e, self.show_extensions),
                    list,
                    caption_suffix(&e, self.show_extensions),
                    144. * self.zoom(),
                ))
                .into_any_element();
        }
        let full_name = label(&e.name);
        // An iPhone app's folder goes by the app's name.
        let app = self.app_folders.get(&e.name);
        let name = app.map_or_else(|| caption(&e, self.show_extensions), |a| a.name.clone());
        let name_suffix = caption_suffix(&e, self.show_extensions).filter(|_| app.is_none());
        let id: SharedString = full_name.clone().into();
        let list = self.here().list;
        let selected = self.here().selected.get(&e.name) == Some(&e.inode);
        let focused = directory_focused && self.here().focus.as_ref() == Some(&e.name);
        let ring_id = focused.then(|| ElementId::Path(self.here().path.join(&e.name).into()));
        let epoch = self.epoch;
        let cut = self.is_cut(&self.here().path.join(&e.name));
        // Faded into the tile's highlight, which it sits on.
        let frame = self.frame(
            &e,
            list,
            cut.then(|| (self.behind(&e.name), CUT_PREVIEW_OPACITY)),
            cx,
        );
        let format = (list && !e.directory).then(|| type_label(&e));
        let cells = list.then(|| self.list_cells(&e, format.clone(), cx));
        let draggable = self.surface.is_none() && !self.viewing_trash();
        let target = e.clone();
        let pick_circle = self.pick_circle(&e, selected, list, cx);
        let (row_circle, pick_circle) = if list {
            (pick_circle, None)
        } else {
            (None, pick_circle)
        };
        self.item_surface(
            super::item::ItemView {
                id: id.into(),
                source: super::item::Source::Folder,
                entry: e.clone(),
                highlight: e.name.clone(),
                list,
                draggable,
            },
            cx,
        )
        .debug_selector(move || format!("entry-{full_name}"))
        .flex()
        .items_center()
        .gap(px(8.))
        .when(list, |s| s.w_full().h(px(self.list_row())).px(px(8.)))
        .when(!list, |s| {
            s.flex_col()
                .w(px(self.tile_size()))
                .h(px(self.tile_size()))
                .justify_center()
        })
        .when(draggable && e.directory && !e.link, |v| {
            let entity = cx.weak_entity();
            v.can_drop(move |value, _, cx| {
                value.is::<ExternalPaths>()
                    || (value.is::<(u64, Entry)>()
                        && entity.upgrade().is_some_and(|s| {
                            let s = s.read(cx);
                            s.drag_files
                                .as_ref()
                                .is_some_and(|d| d.epoch == epoch && !d.sources.is_empty())
                                || s.other_dragging(cx)
                        }))
            })
            .on_drop(cx.listener({
                let target = target.clone();
                move |s, paths: &ExternalPaths, w, cx| {
                    cx.stop_propagation();
                    if paths
                        .paths()
                        .iter()
                        .any(|p| p == &s.here().path.join(&target.name))
                    {
                        s.cancel_file_drop(w, cx);
                        return;
                    }
                    s.dispatch(
                        Cmd::ImportFiles(paths.paths().to_vec(), Some(target.clone())),
                        w,
                        cx,
                    );
                }
            }))
            .on_drop(cx.listener(move |s, _: &(u64, Entry), w, cx| {
                cx.stop_propagation();
                // From the other pane, it goes in as its paths would.
                if s.drag_files.is_none() && s.adopt_drag(cx) {
                    let paths = s
                        .drag_files
                        .as_ref()
                        .map(|d| d.sources.iter().map(|(n, _)| d.parent.join(n)).collect());
                    if let Some(paths) = paths {
                        s.dispatch(Cmd::ImportFiles(paths, Some(target.clone())), w, cx);
                    }
                    return;
                }
                if s.drag_files
                    .as_ref()
                    .is_some_and(|d| d.sources.iter().any(|(name, _)| name == &target.name))
                {
                    s.cancel_file_drop(w, cx);
                } else if let Some(drag) = s.drag_files.take() {
                    s.dispatch(Cmd::DropFiles(drag, target.clone()), w, cx)
                }
            }))
        })
        // A file is never a destination. Consume the drop here so it
        // cannot bubble into the directory background and start a copy.
        .when(!e.directory || e.link, |v| {
            v.on_drop(cx.listener(|s, _: &ExternalPaths, w, cx| {
                s.cancel_file_drop(w, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .on_drop(cx.listener(|s, _: &(u64, Entry), w, cx| {
                s.cancel_file_drop(w, cx);
                cx.stop_propagation();
                cx.notify();
            }))
        })
        .children(row_circle)
        .child(frame.relative().children(pick_circle))
        .child(filename_caption(
            name,
            list,
            name_suffix,
            144. * self.zoom(),
        ))
        .when(!list, |el| {
            el.when_some(format.clone(), |el, t| el.child(type_tag(&t, TAG_MOST)))
        })
        .when_some(cells, |el, cells| el.children(cells))
        .when_some(ring_id, |el, id| {
            el.child(self.ring.marker(id, file_radius(list), None))
        })
        .into_any_element()
    }
}

/// Whether a file on a phone, camera or share (GVfs) gets a preview: a
/// photo, a picture or a video (the decoder turns away one too large to
/// fetch: `jellyfiche_core::media`), never a raw photo (tens of megabytes each).
fn gvfs_preview(e: &Entry, key: &str) -> bool {
    matches!(super::kind(e), "image" | "video")
        && !matches!(
            key,
            "DNG" | "CR2" | "CR3" | "NEF" | "ARW" | "RAF" | "ORF" | "RW2"
        )
}
/// What a picture coming in is under until it's there, filling its frame.
fn cover(radius: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .flex()
        .items_center()
        .justify_center()
}

/// What a tile in the grid is drawn from ([`Browser::tile_look`]).
#[derive(Debug, PartialEq)]
pub(crate) struct TileLook {
    entry: Entry,
    selected: bool,
    cut: bool,
    app: bool,
    extensions: bool,
    zoom: f32,
    epoch: (u64, u64),
    colours: (u32, u32),
    /// Its own, then those of what's in it.
    pictures: Vec<PictureLook>,
}
#[derive(Debug, PartialEq)]
enum PictureLook {
    None,
    Pending,
    Failed,
    Folder(std::time::Instant),
    /// Where it is in memory, and whether it's the sharp one.
    Image(usize, bool),
}

#[cfg(test)]
mod tests {
    use super::gvfs_preview;
    use jellyfiche_core::catalog::Entry;

    #[test]
    fn on_a_phone_photos_and_videos_get_previews() {
        let file = |name: &str| Entry {
            version: None,
            name: name.into(),
            inode: 0,
            directory: false,
            link: false,
        };
        let shown = |name: &str| {
            let e = file(name);
            gvfs_preview(&e, &crate::file_types::type_key(&e.name))
        };
        assert!(shown("IMG_0020.JPG"));
        assert!(shown("IMG_0021.HEIC"));
        assert!(shown("screenshot.png"));
        // A video is asked for; the decoder turns away a long one.
        assert!(shown("IMG_0019.MOV"));
        assert!(!shown("IMG_0022.DNG"));
        assert!(!shown("notes.pdf"));
    }
}

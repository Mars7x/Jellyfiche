//! The folder left behind while navigation slides to the next.
use super::*;

impl Browser {
    pub(crate) fn capture_directory(&self) -> DepartingDirectory {
        let scroll = self.here().scroll.0.borrow().base_handle.clone();
        let cols = self.cols.max(1);
        let pitch = self.row_pitch();
        let offset = f32::from(scroll.offset().y);
        let first = ((-offset).max(0.) / pitch).floor() as usize;
        let count = ((f32::from(scroll.bounds().size.height) / pitch).ceil() as usize + 2) * cols;
        let entries: Vec<_> = self
            .order
            .iter()
            .skip(first * cols)
            .take(count.min(256))
            .map(|&i| self.entries[i].clone())
            .collect();
        let mut previews = HashMap::new();
        for entry in &entries {
            if let Some(p) = self.previews.get(&entry.name) {
                if let Preview::Folder(children, ..) = p {
                    for child in children.iter().take(6) {
                        let key = Path::new(&entry.name).join(&child.name).into_os_string();
                        if let Some(p) = self.previews.get(&key) {
                            previews.insert(key, p.clone());
                        }
                    }
                }
                previews.insert(entry.name.clone(), p.clone());
            }
        }
        let selected = entries
            .iter()
            .filter(|e| self.here().selected.get(&e.name) == Some(&e.inode))
            .map(|e| e.name.clone())
            .collect();
        DepartingDirectory {
            path: self.here().path.clone(),
            entries,
            previews,
            cols,
            list: self.here().list,
            width: f32::from(scroll.bounds().size.width),
            top: offset + first as f32 * pitch,
            selected,
        }
    }

    /// The folder left behind, as it was: Skaera's grid or list holding
    /// its items still, the chosen ones filled as they were, taking no
    /// presses or keys. Its rows start where the first was in view.
    pub(super) fn departing_directory_view(
        &self,
        old: &DepartingDirectory,
        w: &mut Window,
        cx: &mut App,
    ) -> Div {
        use skaera::widgets::{GridLayout, GridView, Item, ListView, SelectionMode};
        let (list, cols) = (old.list, old.cols.max(1));
        let lane = lane_width(old.width, cols);
        let (tile, row, zoom) = (self.tile_size(), self.list_row(), self.zoom());
        let show_extensions = self.show_extensions;
        let rows = old.entries.len().div_ceil(if list { 1 } else { cols });
        let pitch = if list { row } else { tile + GAP };
        let layout = if list {
            GridLayout::list(row)
        } else {
            GridLayout {
                columns: cols,
                cell_width: Some(tile),
                cell_height: tile,
                lane,
                column_gap: GAP,
                row_gap: GAP,
            }
        };
        // What each item shows, made once: the closure is the view's.
        let items: std::rc::Rc<[(Entry, Option<&'static str>, bool)]> = old
            .entries
            .iter()
            .map(|e| {
                (
                    e.clone(),
                    self.folder_emblem(&old.path.join(&e.name)),
                    old.selected.contains(&e.name),
                )
            })
            .collect();
        let previews = std::rc::Rc::new(old.previews.clone());
        let item = move |pos: usize, _: &mut Window, _: &mut App| {
            let Some((e, emblem, chosen)) = items.get(pos).cloned() else {
                return Item::new("", div());
            };
            let id = format!("departing-{}", e.name.to_string_lossy());
            let content = div()
                .debug_selector(move || id.clone())
                .flex()
                .items_center()
                .gap(px(8.))
                .when(list, |v| v.w_full().h(px(row)).px(px(8.)))
                .when(!list, |v| {
                    v.flex_col().w(px(tile)).h(px(tile)).justify_center()
                })
                .child(Self::paint_cached_frame(
                    &e,
                    list,
                    1.,
                    &previews,
                    true,
                    emblem,
                    accent_palette(),
                    None,
                ))
                .child(filename_caption(
                    caption(&e, show_extensions),
                    list,
                    caption_suffix(&e, show_extensions),
                    144. * zoom,
                ))
                .when(list && !e.directory, |v| {
                    v.child(type_tag(&type_label(&e), TAG_MOST))
                });
            Item::new(label(&e.name), content).selected(chosen)
        };
        // Its own handle, at its top: the rows are placed where they were by
        // the view's place in the page, not by scrolling.
        let handle = skaera::UniformListScrollHandle::new();
        let style = skaera::widgets::Style::current();
        let count = old.entries.len();
        let view = if list {
            ListView::new("departing", &handle, count, row, item)
                .mode(SelectionMode::None)
                .fill(Some(file_radius(true)))
                .item_presses(false)
                .keys(false)
                .rubber_band(false)
                .build(&style, w, cx)
        } else {
            GridView::new("departing", &handle, count, layout, item)
                .mode(SelectionMode::None)
                .fill(Some(file_radius(false)))
                .item_presses(false)
                .keys(false)
                .rubber_band(false)
                .build(&style, w, cx)
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(rgb(MAIN()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(old.top))
                    .w(px(old.width))
                    .h(px(rows as f32 * pitch))
                    .child(view),
            )
    }
}

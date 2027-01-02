//! List view: its columns, cells and header.
use super::*;

/// An item's size, unless it's a folder, and when it was modified.
fn read_row(path: &Path) -> Option<(Option<u64>, Option<i64>)> {
    use std::os::unix::fs::MetadataExt;
    let about = std::fs::symlink_metadata(path).ok()?;
    let size = (!about.is_dir()).then_some(about.len());
    Some((size, Some(about.mtime())))
}

impl Browser {
    /// Which optional list columns fit the pane: (size, modified).
    pub(crate) fn list_columns(&self) -> (bool, bool) {
        (self.pane_width >= 480., self.pane_width >= 640.)
    }

    /// Size and modification time for a list row, read once per version. A
    /// phone or a share takes its time to say: nothing, until it has.
    pub(crate) fn row_meta(
        &mut self,
        e: &Entry,
        cx: &mut Context<Self>,
    ) -> (Option<u64>, Option<i64>) {
        let key = (e.name.clone(), e.inode, e.version);
        if let Some(meta) = self.row_meta.get(&key) {
            return *meta;
        }
        if self.row_meta.len() > 20_000 {
            self.row_meta.clear();
        }
        let path = self.here().path.join(&e.name);
        if !jellyfiche_core::watch::gvfs(&path) {
            let meta = read_row(&path).unwrap_or_default();
            self.row_meta.insert(key, meta);
            return meta;
        }
        self.row_meta.insert(key.clone(), (None, None));
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { read_row(&path) });
            let Some(read) = read.await else { return };
            let _ = this.update(cx, |s, cx| {
                if let Some(slot) = s.row_meta.get_mut(&key) {
                    *slot = read;
                    cx.notify();
                }
            });
        })
        .detach();
        (None, None)
    }

    /// Something changed here: what's been read of the rows is read again,
    /// and shown once it's known, as a file that's still being written keeps
    /// its name and place.
    pub(crate) fn read_rows_again(&mut self, cx: &mut Context<Self>) {
        if self.row_meta.is_empty() {
            return;
        }
        let listed: std::collections::HashSet<_> =
            self.entries.iter().map(|e| (&e.name, e.inode)).collect();
        self.row_meta
            .retain(|(name, inode, _), _| listed.contains(&(name, *inode)));
        let keys: Vec<_> = self.row_meta.keys().cloned().collect();
        let (folder, path) = (self.here().path.clone(), self.here().path.clone());
        self._rows = Some(cx.spawn(async move |this, cx| {
            let read = cx.background_executor().spawn(async move {
                let read = keys.into_iter().filter_map(|key| {
                    let read = read_row(&folder.join(&key.0))?;
                    Some((key, read))
                });
                read.collect::<Vec<_>>()
            });
            let read = read.await;
            let _ = this.update(cx, |s, cx| {
                if s.here().path != path {
                    return;
                }
                let mut changed = false;
                for (key, now) in read {
                    if let Some(was) = s.row_meta.get_mut(&key).filter(|was| **was != now) {
                        (*was, changed) = (now, true);
                    }
                }
                if changed {
                    cx.notify();
                }
            });
        }));
    }

    /// How many items the folder `e` holds, as GNOME Files shows in its size
    /// column. Counted off the render thread; `None` until the count arrives,
    /// then `Some(None)` if the folder can't be read.
    pub(super) fn folder_count(
        &mut self,
        e: &Entry,
        cx: &mut Context<Self>,
    ) -> Option<Option<u64>> {
        let hidden = self.here().hidden;
        let key = ((e.name.clone(), e.inode, e.version), hidden);
        if let Some(count) = self.folder_counts.get(&key) {
            return *count;
        }
        if self.folder_counts.len() > 20_000 {
            self.folder_counts.clear();
        }
        self.folder_counts.insert(key.clone(), None);
        let path = self.here().path.join(&e.name);
        cx.spawn(async move |this, cx| {
            let count = cx
                .background_executor()
                .spawn(async move {
                    let entries = std::fs::read_dir(path).ok()?;
                    Some(
                        entries
                            .filter_map(Result::ok)
                            .filter(|c| {
                                hidden || !c.file_name().as_encoded_bytes().starts_with(b".")
                            })
                            .count() as u64,
                    )
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(slot) = s.folder_counts.get_mut(&key) {
                    *slot = Some(count);
                    cx.notify();
                }
            });
        })
        .detach();
        None
    }

    /// What the size and modified cells say of `e`, from what's been read of
    /// it already.
    pub(crate) fn cell_texts(&self, e: &Entry) -> (String, String) {
        let key = (e.name.clone(), e.inode, e.version);
        let (size, mtime) = self.row_meta.get(&key).copied().unwrap_or_default();
        let size = if e.directory && !e.link {
            match self.folder_counts.get(&(key, self.here().hidden)) {
                Some(Some(Some(1))) => "1 item".into(),
                Some(Some(Some(n))) => format!("{} items", crate::properties::grouped(*n)),
                Some(Some(None)) => "—".into(),
                _ => String::new(),
            }
        } else {
            size.map_or_else(|| "—".into(), crate::properties::human_size)
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let date = mtime.map_or_else(String::new, |t| crate::properties::short_date(t, now));
        (size, date)
    }

    /// The list view's size, modified and type cells for `e`, read as
    /// needed.
    pub(super) fn list_cells(
        &mut self,
        e: &Entry,
        format: Option<String>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (show_size, show_date) = self.list_columns();
        if show_size || show_date {
            self.row_meta(e, cx);
        }
        if show_size && e.directory && !e.link {
            self.folder_count(e, cx);
        }
        Self::cells((show_size, show_date), self.cell_texts(e), format)
    }

    /// A row's cells: those of size and modified the list has room for, and
    /// the type.
    pub(super) fn cells(
        (show_size, show_date): (bool, bool),
        (size, date): (String, String),
        format: Option<String>,
    ) -> Vec<AnyElement> {
        let cell = |width: f32, text: String, id: &'static str| {
            div()
                .w(px(width))
                .flex_none()
                .truncate()
                .text_size(skaera::widgets::text::SECONDARY.px())
                .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                .font_weight(FontWeight::NORMAL)
                .text_right()
                .debug_selector(move || id.to_owned())
                .child(text)
                .into_any_element()
        };
        let mut cells = Vec::new();
        if show_size {
            cells.push(cell(LIST_SIZE_W, size, "list-size"));
        }
        if show_date {
            cells.push(cell(LIST_DATE_W, date, "list-date"));
        }
        cells.push(
            div()
                .w(px(LIST_TYPE_W))
                .flex_none()
                .flex()
                .justify_end()
                .debug_selector(|| "list-type".into())
                .child(match format {
                    // A long type is cut short to fit its column.
                    Some(t) => type_tag(&t, COLUMN_TAG_MOST).into_any_element(),
                    None => div()
                        .text_size(skaera::widgets::text::SECONDARY.px())
                        .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                        .font_weight(FontWeight::NORMAL)
                        .child("Folder")
                        .into_any_element(),
                })
                .into_any_element(),
        );
        cells
    }

    /// Column titles above the list (Skaera's `ColumnViewHeader`): plain
    /// labels, the sorted one in the text colour with its arrow. Each sorts
    /// by its column, and the sorted one reverses. They line up with the
    /// rows' cells: the name's after a row's picture, the rest at their
    /// cells' ends.
    pub(crate) fn list_header(
        &self,
        (sort, reversed): (crate::sorting::Sort, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::sorting::Sort;
        use skaera::widgets::{Column, ColumnViewHeader, SortOrder};
        let (show_size, show_date) = self.list_columns();
        let mut columns = vec![(Sort::Name, Column::new("column-name", "Name"))];
        if show_size {
            let size = Column::new("column-size", "Size").width(LIST_SIZE_W).end();
            columns.push((Sort::Size, size));
        }
        if show_date {
            let date = Column::new("column-date", "Modified")
                .width(LIST_DATE_W)
                .end();
            columns.push((Sort::Date, date));
        }
        let kind = Column::new("column-type", "Type").width(LIST_TYPE_W).end();
        columns.push((Sort::Type, kind));
        let keys: Vec<Sort> = columns.iter().map(|(key, _)| *key).collect();
        // Names and types go A to Z unless reversed; dates and sizes, newest
        // and largest first.
        let order = match (sort, reversed) {
            (Sort::Date | Sort::Size, false) | (Sort::Name | Sort::Type, true) => {
                SortOrder::Descending
            }
            _ => SortOrder::Ascending,
        };
        let sorted = keys.iter().position(|key| *key == sort);
        let browser = cx.weak_entity();
        // The title's pill has its own room before its words, so the name's
        // words start where a row's name does: after its padding, its
        // selection circle's room and its picture.
        let start = 36. + 8. + self.list_pick_room();
        ColumnViewHeader::new("list-header", columns.into_iter().map(|(_, c)| c))
            .focus_ring(&self.ring)
            .sorted(sorted.map(|at| (at, order)))
            .inset(start, 8.)
            .on_sort(move |index, w, cx| {
                let Some(&key) = keys.get(index) else {
                    return;
                };
                let _ = browser.update(cx, |s, cx| {
                    let cmd = if s.here().sort == key {
                        Cmd::ReverseSort
                    } else {
                        Cmd::Sort(key)
                    };
                    s.dispatch(cmd, w, cx);
                });
            })
            .build(&skaera::widgets::Style::current())
            .into_any_element()
    }
}

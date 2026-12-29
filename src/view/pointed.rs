//! What the pointer is over, and the pill at the page's foot saying what the
//! selected or focused file is: its whole name and its size, a folder's and
//! how much is in it.
use super::*;
use skaera::widgets::ItemStatus;
use skaera::{HitboxBehavior, canvas};
use std::path::Path;

impl Browser {
    /// The pill over the page. It has nothing to say while a drag, a menu or
    /// a dialog is what's going on, a toast is where it would be, nor in selection mode, whose bar is where
    /// it would be.
    pub(super) fn item_status(&mut self, w: &Window, cx: &mut Context<Self>) -> ItemStatus {
        self.files_focused = self.focus.is_focused(w);
        let status = ItemStatus::new("item-status");
        let free = matches!(self.surface, None | Some(Surface::Search));
        // Browse's list is over the folder's files.
        let covered = self.phone && self.browse_root;
        // On a phone a toast is as wide as the page, with its buttons just there.
        let toast = self.phone
            && (self.toasts.read(cx).current().is_some()
                || self.operations.iter().any(|job| job.visible));
        if !free || covered || toast || self.select || cx.has_active_drag() {
            return status.away();
        }
        let Some(entry) = self.told_entry() else {
            return status;
        };
        let name = Path::new(&entry.name).file_name().unwrap_or(&entry.name);
        // As drawn last: it's drawn again if it has moved.
        let at = self.told_at.get();
        let mut status = status.about(name.to_string_lossy().into_owned());
        if let Some(at) = at {
            status = status.clear_of(at);
        }
        if entry.directory && !entry.link {
            self.folder_count(&entry, cx);
        } else {
            self.row_meta(&entry, cx);
        }
        match self.cell_texts(&entry).0 {
            // Not counted yet, or it can't be read.
            size if size.is_empty() || size == "—" => status.detail_coming(),
            size => status.detail(size),
        }
    }

    /// Keeps `hovered` to what the pointer is over as each frame draws it,
    /// laid over item `name`: files scrolling under a still pointer change
    /// what that is with no move to say so.
    pub(super) fn pointer_over(
        &self,
        name: OsString,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let browser = cx.entity().downgrade();
        let drawn = browser.clone();
        let was = self.hovered.as_ref() == Some(&name);
        let on_item = self.pointer_on_item.clone();
        let (item, told_at) = (name.clone(), self.told_at.clone());
        canvas(
            move |bounds, w, cx| {
                let told = drawn.upgrade().is_some_and(|browser| {
                    let told = &browser.read(cx).told;
                    told.as_ref().is_some_and(|e| e.name == item)
                });
                if told && told_at.replace(Some(bounds)) != Some(bounds) {
                    cx.defer(move |cx| {
                        let _ = drawn.update(cx, |_, cx| cx.notify());
                    });
                }
                w.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |_, hitbox, w, cx| {
                let tell = Rc::new(move |over: bool, cx: &mut App| {
                    let _ = browser.update(cx, |s, cx| {
                        if cx.has_active_drag() || (s.hovered.as_ref() == Some(&name)) == over {
                            return;
                        }
                        s.hovered = over.then(|| name.clone());
                        cx.notify();
                    });
                });
                // On the line between two items it's over both (an edge counts
                // as inside), and it's the first's: each taking it from the
                // other would draw the window again for as long as it's there.
                let over = hitbox.is_hovered(w) && !on_item.get();
                on_item.set(on_item.get() || over);
                if over != was {
                    let tell = tell.clone();
                    // Changed after this frame, not in the middle of it.
                    cx.defer(move |cx| tell(over, cx));
                }
                w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    tell(hitbox.is_hovered(w), cx);
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// Drawn after the items: lets go of one that scrolled out from under
    /// the pointer, which isn't drawn any more to say so itself.
    pub(super) fn pointer_left(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let browser = cx.entity().downgrade();
        let on_item = self.pointer_on_item.clone();
        let hovered = self.hovered.is_some();
        canvas(
            |_, _, _| {},
            move |_, _, _, cx| {
                if on_item.take() || !hovered || cx.has_active_drag() {
                    return;
                }
                cx.defer(move |cx| {
                    let _ = browser.update(cx, |s, cx| {
                        s.hovered = None;
                        cx.notify();
                    });
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// The focused item while the keyboard is in use among the files.
    fn keyboards_item(&self) -> Option<OsString> {
        if !self.keyboard || self.here().recent {
            None
        } else if self.showing_results() {
            let hit = self.search_hits.get(self.result_index?)?;
            Some(hit.path.as_os_str().to_owned())
        } else {
            let focused = self.here().focus.clone();
            focused.filter(|_| self.files_focused)
        }
    }

    /// The item the pill is about: the keyboard's, or else the only one
    /// selected. A folder's are named by their names; search results by
    /// their paths, which lead to them from here just as well.
    pub(crate) fn told_entry(&mut self) -> Option<Entry> {
        let selected = || {
            let selected = &self.here().selected;
            let plain = !self.here().recent && !self.showing_results();
            selected
                .keys()
                .next()
                .filter(|_| plain && selected.len() == 1)
        };
        let Some(name) = self.keyboards_item().or_else(|| selected().cloned()) else {
            self.told = None;
            return None;
        };
        let name = &name;
        if self.told.as_ref().is_none_or(|e| e.name != *name) {
            let by_path = |directory, link, inode| Entry {
                version: None,
                name: name.clone(),
                inode,
                directory,
                link,
            };
            self.told_at.set(None);
            self.told = if self.showing_results() {
                let hit = self
                    .search_hits
                    .iter()
                    .find(|hit| hit.path == Path::new(name));
                hit.map(|hit| by_path(hit.directory, hit.link, hit.inode))
            } else {
                self.entries.iter().find(|e| e.name == *name).cloned()
            };
        }
        self.told.clone()
    }
}

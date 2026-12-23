//! What the pointer or the keyboard rests on, said at the page's foot: a
//! file's whole name and its size, a folder's and how much is in it.
use super::*;
use skaera::widgets::HoverStatus;
use skaera::{HitboxBehavior, canvas};
use std::path::Path;

impl Browser {
    /// The pill saying what's under the pointer, over the page. It has
    /// nothing to say while a drag or a menu is what the pointer is for,
    /// nor for a finger, which rests on nothing.
    pub(super) fn hover_status(&mut self, w: &Window, cx: &mut Context<Self>) -> HoverStatus {
        self.files_focused = self.focus.is_focused(w);
        let status = HoverStatus::new("hover-status");
        let free = matches!(self.surface, None | Some(Surface::Search));
        // Browse's list is over the folder's files.
        let covered = self.phone && self.browse_root;
        if !free || covered || self.touch || cx.has_active_drag() {
            return status;
        }
        let Some(entry) = self.pointed_entry() else {
            return status;
        };
        let name = Path::new(&entry.name).file_name().unwrap_or(&entry.name);
        let status = status.about(name.to_string_lossy().into_owned());
        if entry.directory && !entry.link {
            self.folder_count(&entry, cx);
        } else {
            self.row_meta(&entry);
        }
        match self.cell_texts(&entry).0 {
            // Not counted yet, or it can't be read.
            size if size.is_empty() || size == "—" => status,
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
        let moved = browser.clone();
        let was = self.hovered.as_ref() == Some(&name);
        let on_item = self.pointer_on_item.clone();
        canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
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
                let over = hitbox.is_hovered(w);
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
                    let over = hitbox.is_hovered(w);
                    tell(over, cx);
                    if over {
                        let _ = moved.update(cx, |s, cx| {
                            let past = s.keyboards_item();
                            if s.pointed_past != past {
                                s.pointed_past = past;
                                cx.notify();
                            }
                        });
                    }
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
            let path = hit.path.strip_prefix(&self.here().path).ok()?;
            Some(path.as_os_str().to_owned())
        } else {
            let focused = self.here().focus.clone();
            focused.filter(|_| self.files_focused)
        }
    }

    /// The item to speak of: the keyboard's or the one under the pointer,
    /// whichever moved last. A folder's are named by their names;
    /// Recent's and search results by their paths, which lead to them from
    /// here just as well.
    pub(crate) fn pointed_entry(&mut self) -> Option<Entry> {
        let keyboards = self.keyboards_item();
        let name = &if keyboards == self.pointed_past {
            self.hovered.clone()
        } else {
            // It moved on: the pointer has to move again to take over.
            self.pointed_past = None;
            keyboards.or_else(|| self.hovered.clone())
        }?;
        if self.pointed.as_ref().is_none_or(|e| e.name != *name) {
            let by_path = |directory, link, inode| Entry {
                version: None,
                name: name.clone(),
                inode,
                directory,
                link,
            };
            self.pointed = if self.here().recent {
                Some(by_path(false, false, 0))
            } else if self.showing_results() {
                let path = self.here().path.join(name);
                let hit = self.search_hits.iter().find(|hit| hit.path == path);
                hit.map(|hit| by_path(hit.directory, hit.link, hit.inode))
            } else {
                self.entries.iter().find(|e| e.name == *name).cloned()
            };
        }
        self.pointed.clone()
    }
}

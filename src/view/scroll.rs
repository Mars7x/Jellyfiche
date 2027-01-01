//! Scrolling, the overlay scrollbars and keeping items in view.
//!
//! The scrolling itself is Skaera's: its scroll areas ease a mouse wheel's
//! notch over a few frames, let a touchpad through at once and fling on as
//! its fingers lift, and `ScrollHandle::glide_by`/`glide_to` ease a move
//! asked for in code (bringing the keyboard's item into view). Every
//! scrollbar is Skaera's overlay `ScrollBar`. What's left here is Jellyfiche's:
//! Ctrl and the wheel zooming, the rows' pitch at the zoom, and keeping an
//! item in place through a zoom or a new sort.
use super::*;
use skaera::widgets::ScrollBar;
use skaera::widgets::collections::{reveal, reveal_offset};

impl Browser {
    /// The file view's overlay scrollbar, over the rows (below any column
    /// titles: it's laid in the rows' own box). A new folder, or the switch
    /// between it and search results or between grid and list, starts a
    /// new bar, so it doesn't carry the last one's fade over.
    pub(super) fn file_scrollbar(&mut self, results: bool) -> Option<Stateful<Div>> {
        let context = (self.here().path.clone(), results, self.here().list);
        if self.scrollbar_context.as_ref() != Some(&context) {
            self.scrollbar_context = Some(context);
            self.file_bar = ScrollBar::default();
        }
        self.file_bar
            .overlay(
                self.shown_scroll(),
                "file-scrollbar",
                &skaera::widgets::Style::current(),
            )
            .map(|bar| bar.cursor(CursorStyle::Arrow))
    }

    /// The rows' pitch at the current zoom.
    pub(super) fn row_pitch(&self) -> f32 {
        if self.here().list {
            self.list_row()
        } else {
            self.tile_size() + GAP
        }
    }

    /// What a zoom keeps in place: the focused item, else the first one in
    /// view, with how far down the view its row starts.
    pub(crate) fn zoom_anchor(&self) -> Option<(OsString, f32)> {
        let scroll = self.here().scroll.0.borrow().base_handle.clone();
        let offset = f32::from(scroll.offset_now().y);
        let pitch = self.row_pitch();
        let cols = self.cols.max(1);
        let name = self
            .here()
            .focus
            .clone()
            .filter(|name| self.visible_position(name).is_some())
            .or_else(|| {
                let first = ((-offset / pitch).max(0.) as usize) * cols;
                self.order.get(first).map(|&i| self.entries[i].name.clone())
            })?;
        let row = self.visible_position(&name)? / cols;
        Some((name, row as f32 * pitch + offset))
    }

    /// Once a new sort order has landed, scrolls just enough to show the
    /// selected item it moved.
    pub(super) fn follow_sorted_selection(&mut self) {
        if self.reconciling {
            return;
        }
        let Some(name) = self.sort_follow.take() else {
            return;
        };
        if let Some(position) = self.visible_position(&name) {
            self.reveal_row(position / self.cols.max(1), false);
        }
    }

    /// After a zoom has laid the rows out again, scrolls so the anchored item
    /// sits where it was, or as near as the folder allows.
    pub(super) fn settle_zoom_anchor(&mut self) {
        let Some((name, at)) = self.zoom_anchor.take() else {
            return;
        };
        let Some(position) = self.visible_position(&name) else {
            return;
        };
        let scroll = self.here().scroll.0.borrow().base_handle.clone();
        let pitch = self.row_pitch();
        let rows = self.order.len().div_ceil(self.cols.max(1));
        let height = f32::from(scroll.bounds().size.height);
        let range = (rows as f32 * pitch - height).max(0.);
        let top = (position / self.cols.max(1)) as f32 * pitch;
        let to = point(px(0.), px((at - top).clamp(-range, 0.)));
        scroll.set_offset(to);
        // Gliding there from where it is: nowhere. Any glide under way (the
        // keyboard's, a wheel's) would carry it on past.
        scroll.glide_to(to);
    }

    /// Scrolls row `row` of the folder (or of the search results) into
    /// view, eased, clear of selection mode's bar when it's up.
    pub(crate) fn reveal_row(&mut self, row: usize, results: bool) {
        let handle = if results {
            &self.result_scroll
        } else {
            &self.here().scroll
        };
        let scroll = handle.0.borrow().base_handle.clone();
        let top = row as f32 * self.row_pitch();
        let height = if self.here().list {
            self.list_row()
        } else {
            self.tile_size()
        };
        // The bar's room counts as part of the item, so it shows above it.
        let bottom = top + height + self.selection_bar_room();
        if self.animations {
            reveal(&scroll, top, bottom);
        } else if let Some(to) = reveal_offset(&scroll, top, bottom) {
            // With motion off, there at once, not on the next frame.
            let to = point(scroll.offset_now().x, px(to));
            scroll.set_offset(to);
            scroll.glide_to(to);
        }
    }

    /// Whether the view shows search results rather than the folder.
    pub(crate) fn showing_results(&self) -> bool {
        matches!(self.surface, Some(Surface::Search)) && !self.search_text.trim().is_empty()
    }

    /// The scroll handle of what the view shows: the folder or the results.
    pub(crate) fn shown_scroll(&self) -> skaera::ScrollHandle {
        if self.showing_results() {
            &self.result_scroll
        } else {
            &self.here().scroll
        }
        .0
        .borrow()
        .base_handle
        .clone()
    }

    /// The wheel over the file view, before its rows scroll with it: Ctrl
    /// and the wheel zoom the grid instead, one step per notch or per 60
    /// points of touchpad travel; under a menu or dialog it does nothing.
    /// Otherwise the rows scroll themselves, and a restore or a press
    /// waiting to be a click is forgotten.
    pub(super) fn wheel_capture(
        &mut self,
        e: &ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.surface.is_some()
            && !matches!(self.surface, Some(Surface::Search | Surface::Location))
        {
            cx.stop_propagation();
            return;
        }
        let delta = f32::from(e.delta.pixel_delta(w.line_height()).y);
        if delta == 0. {
            return;
        }
        if e.modifiers.control {
            cx.stop_propagation();
            self.zoom_scroll += delta;
            let step = if e.delta.precise() { 60. } else { 1. };
            if self.zoom_scroll.abs() >= step {
                let steps = self.zoom_scroll.signum() as i32;
                self.zoom_scroll = 0.;
                self.dispatch(Cmd::Zoom(steps), w, cx);
            }
            return;
        }
        self.zoom_scroll = 0.;
        self.here_mut().restore_offset = None;
        self.pressed = None;
    }
}

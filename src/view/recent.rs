//! Recent: the files opened lately, from the desktop's shared history. The
//! newest are cards to jump back into, as many as fit up to three; the
//! rest a dated list. Both are Skaera's views (a grid of cards, a list of
//! rows under each day's heading) in a page that scrolls as a whole: the
//! views place, window and fill the items (grey when chosen, lit under
//! the pointer); what's in an item, and how it answers a press, a hold or
//! a drag, is Jellyfiche's, as a tile's is.
use super::*;
use skaera::widgets::{GridLayout, GridView, Item, LazyRows, ListView, SelectionMode, Windowing};

/// How many of the newest items are cards, at most; fewer when the window
/// is too narrow for that many at full size.
const CARDS: usize = 3;
/// How long an item in Recent takes to glide to its new place, or fade in.
const GLIDE_SECONDS: f32 = crate::motion::MOVE_SECONDS;

/// Where Recent's items were drawn, so one whose place changes (a new item
/// arriving before it, or it moving to the front) glides there from where it
/// was, and a new one fades in. Places are counted along the page: the
/// cards, then the list.
///
/// An item that changes shape, a row becoming a card as it moves up or a
/// card becoming a row as it's pushed down, fades in at its new place
/// instead: slid from the old one, it was drawn in its new shape where the
/// other had been, a card where a row was, a row hanging off the page from
/// where a card was.
#[derive(Default)]
pub(crate) struct RecentMotion {
    /// Each item's place, and whether it's a card there, last frame and
    /// this one.
    last: HashMap<PathBuf, (usize, bool)>,
    next: HashMap<PathBuf, (usize, bool)>,
    /// Where each place was drawn last frame, as laid out (without any glide).
    drawn: std::rc::Rc<std::cell::RefCell<HashMap<usize, Point<Pixels>>>>,
    before: HashMap<usize, Point<Pixels>>,
    /// Items on their way: how far from their place they started, when, and
    /// whether they're new, fading in.
    glides: HashMap<PathBuf, (Point<Pixels>, std::time::Instant, bool)>,
}
impl RecentMotion {
    /// An item not drawn this frame, scrolled out of view: its place is
    /// kept, so it doesn't fade in as new when it scrolls back.
    fn note(&mut self, key: PathBuf, place: usize, card: bool) {
        self.next.insert(key, (place, card));
    }
    /// Starting a frame: what was drawn last becomes what things move from.
    fn begin(&mut self) {
        self.last = std::mem::take(&mut self.next);
        self.before = std::mem::take(&mut *self.drawn.borrow_mut());
    }
    /// Starting over, as Recent opens: nothing glides in from before.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
/// A card's padding, and a list row's padding, gap and time column.
const CARD_PADDING: f32 = 12.;
const ROW_PADDING: f32 = 10.;
const ROW_GAP: f32 = 12.;
const DATE_COLUMN: f32 = 96.;
/// The list's pictures: the grid's frame, small, without its pill; a drag
/// grows one to the drag's size as it lifts, as from a list view row.
const ROW_PICTURE: f32 = 52. / 144.;
/// A list row's height, the room between rows, so each chosen row is its own
/// pill, and a day's heading's height.
const ROW_HEIGHT: f32 = 56.;
const ROW_SPACING: f32 = 4.;
const HEADING_HEIGHT: f32 = 36.;
/// Room between the cards and the list's first heading.
const LIST_GAP: f32 = 8.;

/// What Recent's list is made of, top to bottom: each day's heading, then
/// its items' rows (by their index among the items).
#[derive(Clone, Copy, Debug, PartialEq)]
enum ListPiece {
    Heading(crate::recent::Day),
    Row(usize),
}

impl ListPiece {
    /// Its height, the room after a row included. Every piece of a kind is
    /// the same height, so what's in view follows from how far the page has
    /// scrolled.
    fn height(self, zoom: f32) -> f32 {
        match self {
            Self::Heading(_) => HEADING_HEIGHT,
            Self::Row(_) => row_height(zoom) + ROW_SPACING,
        }
    }
}

/// A list row's height at `zoom`, as Ctrl+plus and minus set it for the
/// cards too: at 100%, `ROW_HEIGHT`.
fn row_height(zoom: f32) -> f32 {
    (ROW_HEIGHT * zoom).round()
}

/// The list after the cards: the rest of `items`, newest first, under a
/// heading for each day they fall on.
fn recent_list(items: &[crate::recent::Item], in_cards: usize, now: i64) -> Vec<ListPiece> {
    let mut list = Vec::new();
    let mut day = None;
    for (i, item) in items.iter().enumerate().skip(in_cards) {
        let this = crate::recent::Day::of(item.when, now);
        if day != Some(this) {
            list.push(ListPiece::Heading(this));
            day = Some(this);
        }
        list.push(ListPiece::Row(i));
    }
    list
}

/// Where each piece of the list starts down it.
struct ListLayout {
    tops: Vec<f32>,
    total: f32,
}

impl ListLayout {
    fn new(list: &[ListPiece], zoom: f32) -> Self {
        let mut tops = Vec::with_capacity(list.len());
        let mut y = 0.;
        for piece in list {
            tops.push(y);
            y += piece.height(zoom);
        }
        Self { tops, total: y }
    }

    /// Where piece `index` starts; past the last, the list's end.
    fn top(&self, index: usize) -> f32 {
        self.tops.get(index).copied().unwrap_or(self.total)
    }
}

/// A day's heading in Recent's list.
fn recent_day_heading(day: crate::recent::Day) -> Div {
    div()
        .debug_selector(move || format!("recent-day-{}", day.title()))
        .h(px(HEADING_HEIGHT))
        .flex_none()
        .flex()
        .items_end()
        .pb(px(SPACE_S))
        .text_size(skaera::widgets::text::SECONDARY.px())
        .line_height(px(SECONDARY_LINE))
        .text_color(skaera::widgets::Style::with_current(|s| s.muted))
        .font_weight(FontWeight::SEMIBOLD)
        .child(day.title())
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Browser {
    /// Whether the sidebar offers Recent: always, unless GNOME's file
    /// history is off.
    pub(crate) fn recent_shown(&self) -> bool {
        self.file_history != Some(false)
    }

    /// Shows Recent in the view, the folder it leaves kept in its history
    /// (`history` as for `go`).
    pub(crate) fn show_recent(&mut self, navigation: Navigation, cx: &mut Context<Self>) {
        if self.here().recent {
            self.load_recent(cx);
            return;
        }
        let over_list = self.browse_root;
        let page = self.page_left();
        let tab = self.here_mut();
        let old = tab.visit(false, page);
        let (focus, offset) = (old.restore.focus.clone(), old.restore.offset);
        let path = old.location.path.clone();
        tab.history.record(old, navigation);
        self.folder_left = Some((path, focus, offset));
        // A tab at phone width keeps its place, the keyboard's with it.
        let keyed = self.recent_focus.filter(|_| self.phone);
        if !self.phone {
            self.recent_scroll.to_top();
        }
        self.enter_recent(over_list, cx);
        self.recent_focus = keyed;
    }

    pub(crate) fn restore_recent(
        &mut self,
        visit: Visit<ViewRestore>,
        navigation: Navigation,
        cx: &mut Context<Self>,
    ) {
        // When Recent was opened over another folder, go there while
        // recording the outgoing visit exactly once, then show Recent.
        if visit.location.path != self.here().path || self.here().recent {
            self.go(visit.location.path, navigation, cx);
        } else {
            let page = self.page_left();
            let tab = self.here_mut();
            let old = tab.visit(false, page);
            tab.history.record(old, navigation);
        }
        let tab = self.here_mut();
        tab.focus = visit.restore.focus;
        tab.restore_offset = Some(visit.restore.offset);
        self.enter_recent(visit.restore.recent_over_list, cx);
    }

    pub(super) fn enter_recent(&mut self, over_list: bool, cx: &mut Context<Self>) {
        self.recent_over_list = over_list;
        self.browse_root = false;
        self.at_start = false;
        self.list_over = false;
        let tab = self.here_mut();
        tab.recent = true;
        tab.selected.clear();
        tab.anchor = None;
        tab.query.clear();
        self.leave_select();
        self.recent_focus = None;
        self.recent_bounds.borrow_mut().clear();
        self.recent_rows_top.set(None);
        self.recent_selected.clear();
        self.recent_motion.reset();
        // What it listed last stays until it's read again, so it doesn't
        // open empty.
        self.load_recent(cx);
        self.watch_recent(cx);
        self.check_file_history(cx);
        cx.notify();
    }

    /// Adds a file Jellyfiche opened, or showed in quick look, to the shared history, as GNOME Files does,
    /// so Recent and other apps list it; not while file history is off.
    pub(crate) fn note_opened(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        // Nor are files opened in places hidden from Recent recorded, or what's
        // looked at in the Trash.
        if self.file_history == Some(false)
            || self.preferences.hidden_from_recent(&path)
            || self.in_trash(&path)
        {
            return;
        }
        let Some(file) = self.recent_file.clone() else {
            return;
        };
        let now = now();
        cx.background_executor()
            .spawn(async move {
                if path.is_file() {
                    let mime = crate::recent::content_type(&path);
                    // Losing the entry is no reason to keep the file shut.
                    let _ = crate::recent::record(&file, &path, &mime, now);
                }
            })
            .detach();
    }

    /// The keys Recent answers itself, on its own items, while it has the
    /// focus: moving between them and choosing them, opening, quick look,
    /// properties and their menu. Keys for the folder's items (rename,
    /// paste, Trash) do nothing here, as there is no folder; everything
    /// else, from Ctrl+\\ to Ctrl+W, goes on as anywhere, and an arrow at
    /// an edge to what's nearest that way. True when the key was Recent's.
    pub(crate) fn recent_key(
        &mut self,
        k: &str,
        m: Modifiers,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let n = self.recent_items.len();
        let current = self.recent_focus.filter(|i| *i < n);
        let item = current.map(|i| self.recent_items[i].clone());
        if let Some(to) = self.recent_step(k, m, current) {
            if current == Some(to)
                && !held
                && let Some(direction) = skaera::FocusDirection::from_key(k)
            {
                w.stop_focus(direction);
            }
            self.recent_move(to, m);
            cx.notify();
            return true;
        }
        let cmd = match k {
            "enter" if m.alt => item.map(|item| Cmd::Inspect(Self::recent_entry(&item))),
            _ if m.alt => return false,
            "enter" => {
                if let Some(item) = item.as_ref().filter(|_| !held && !m.control) {
                    self.key_tap(item.path.as_os_str(), item.inode, item.directory);
                }
                item.map(|item| Cmd::OpenMatch(recent_hit(&item)))
            }
            "menu" | "m" if k == "menu" || m.control => {
                if let (Some(at), Some(item), false) = (current, item, held) {
                    let bounds = self.recent_bounds.borrow().get(&at).copied();
                    let view = self.recent_scroll.handle.bounds();
                    let point = bounds.unwrap_or(view).center();
                    let entry = Self::recent_entry(&item);
                    self.item_menu(super::item::Source::Recent(at), &entry, point, cx);
                }
                return true;
            }
            "space" if m.control => {
                if let (Some(at), Some(item), false) = (current, item, held) {
                    let entry = Self::recent_entry(&item);
                    self.toggle_pick(super::item::Source::Recent(at), &entry);
                }
                return true;
            }
            "space" => item.map(|item| Cmd::QuickLook(Self::recent_entry(&item))),
            "a" if m.control => {
                self.recent_selected = self
                    .recent_items
                    .iter()
                    .map(|i| (i.path.clone(), i.inode))
                    .collect();
                return true;
            }
            // The chosen items, or the one the keyboard is on, as in a folder.
            "c" | "x" if m.control => {
                let one = item
                    .filter(|_| self.recent_selected.is_empty())
                    .map(|item| Self::recent_entry(&item));
                Some(if k == "x" {
                    Cmd::Cut(one)
                } else {
                    Cmd::Copy(one)
                })
            }
            // Nothing to rename, paste into or put in Trash here.
            "v" | "r" if m.control => None,
            "delete" if !m.control => None,
            "escape" if !self.recent_selected.is_empty() => {
                self.recent_selected.clear();
                return true;
            }
            _ => return false,
        };
        if let Some(cmd) = cmd.filter(|_| !held) {
            self.dispatch(cmd, w, cx);
        }
        true
    }

    /// Where `k` moves the keyboard in Recent; `None` for another key, or at
    /// an edge. The cards sit in a row above the list: across them, Left and
    /// Right move, Down goes to the list, and Up from it to the card last
    /// on. At phone width they're a grid.
    fn recent_step(&self, k: &str, m: Modifiers, current: Option<usize>) -> Option<usize> {
        let n = self.recent_items.len();
        let last = n.checked_sub(1)?;
        if m.alt || !crate::focus::navigation_key(k) || k == "tab" {
            return None;
        }
        // Extractions take the first places, and aren't items to go to.
        let lead = self.recent_lead();
        let cards = self.recent_cards() - lead;
        let Some(i) = current else {
            return Some(if k == "end" { last } else { 0 });
        };
        if self.phone {
            let columns = self.recent_cards();
            let shape = skaera::widgets::collections::Shape {
                count: n + lead,
                columns,
                page_rows: 2,
            };
            if k == "left" && (i + lead).is_multiple_of(columns) {
                return None;
            }
            return shape.step(k, Some(i + lead))?.checked_sub(lead);
        }
        match k {
            "home" => Some(0),
            "end" => Some(last),
            "left" if i < cards => i.checked_sub(1),
            "left" => None,
            "right" => Some((i + 1).min(last)),
            "up" if i < cards => None,
            "up" if i == cards => Some(self.recent_card.min(i.saturating_sub(1))),
            "up" => Some(i - 1),
            "down" if i < cards => (cards <= last).then_some(cards),
            "down" => (i < last).then_some(i + 1),
            "pageup" => Some(i.saturating_sub(8)),
            _ => Some((i + 8).min(last)),
        }
    }

    /// The keyboard moves to item `to`: with Shift, choosing all the way
    /// from where that began; with Ctrl or in selection mode, choosing
    /// nothing.
    fn recent_move(&mut self, to: usize, m: Modifiers) {
        if m.shift {
            let from = self.range_from.or(self.recent_focus).unwrap_or(to);
            self.range_from = Some(from);
            self.recent_selected = jellyfiche_core::selection::range(&self.recent_items, from, to)
                .iter()
                .map(|i| (i.path.clone(), i.inode))
                .collect();
        } else {
            self.range_from = None;
            if !m.control && !self.select {
                self.recent_selected.clear();
            }
        }
        if to < self.recent_card_items() {
            self.recent_card = to;
        }
        self.recent_focus = Some(to);
        self.reveal_recent(to);
    }

    /// An item's picture at `zoom`, drawn as a tile's is, sinking with a
    /// press of the item.
    fn recent_picture(&mut self, e: &Entry, list: bool, zoom: f32, cx: &mut Context<Self>) -> Div {
        self.request_previews(e, cx);
        let scale = self
            .file_press
            .as_ref()
            .filter(|press| press.path.as_os_str() == e.name && press.inode == e.inode)
            .map(|press| press.sample().0)
            .unwrap_or(1.);
        let (width, height, _) = frame_size(list, zoom);
        let out = self.in_quick_view(&e.name, cx);
        let emblem = self.folder_emblem(Path::new(&e.name));
        // Dragged away, its picture stays, faded, until the drop: faded as
        // one piece into what it sits on, so its tag doesn't show the
        // picture through it as it did faded with opacity.
        let palette = match self.left_behind(&e.name) {
            Some(away) => faded_palette(accent_palette(), self.behind(&e.name), away),
            None => accent_palette(),
        };
        // Where it is drawn, for a drag to lift from and glide back to.
        let bounds = self.frame_bounds.clone();
        let name = e.name.clone();
        let slot = div()
            .relative()
            .child(skaera::widgets::menu::measure_bounds(move |rect| {
                bounds.borrow_mut().insert(name.clone(), rect);
            }))
            .w(px(width))
            .h(px(height))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(
                Self::paint_cached_frame(
                    e,
                    list,
                    scale * zoom,
                    &self.previews,
                    // As a drag shows it: the pill only at the grid's own size.
                    zoom >= self.zoom(),
                    emblem,
                    palette,
                    Some(zoom),
                )
                .when(out, |frame| frame.opacity(0.)),
            );
        // On whole pixels, as a grid tile's is: placed between them, by an
        // amount that changes as the page scrolls or a card is pressed, the
        // frame moved smoothly while the play mark and icons on it, drawn on
        // whole pixels, stepped against it.
        div().flex_none().child(snapped(slot))
    }

    /// An item's name as the file view writes it: with its extension if
    /// `extension`, and too long, cut in the middle so the end and
    /// extension stay.
    ///
    /// It is given its width outright: Skaera measures unwrapped text once and
    /// keeps that size, so measured before the page's width was known, a long
    /// name kept its full length and was clipped without its ellipsis.
    fn recent_name(&self, item: &crate::recent::Item, width: f32, extension: bool) -> Div {
        let (name, suffix) = recent_caption(item, extension);
        // The list view's caption, at a set width rather than a share of
        // the row: one shaped run, cut with the same ending.
        div()
            .flex_none()
            .w(px(width.max(0.).floor()))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(skaera::widgets::text::BODY.px())
            .line_height(px(BODY_LINE))
            .text_overflow(TextOverflow::Truncate(caption_overflow(
                &name,
                suffix.as_deref(),
            )))
            .child(name)
    }

    /// The room a card leaves its name: its share of the row, less its
    /// padding.
    pub(crate) fn recent_card_text_width(&self) -> f32 {
        self.recent_card_width() - 2. * CARD_PADDING
    }

    /// A card's width: its picture and its padding either side. It sits in
    /// the middle of its share of the row, as a tile in its lane, so the
    /// space between cards is the page's: a click there lets the chosen
    /// ones go. Stretched across its share, nearly all of that space was a
    /// card's own, and a click between two pictures chose the card.
    pub(crate) fn recent_card_width(&self) -> f32 {
        let (frame, _, _) = frame_size(false, self.zoom());
        frame + 2. * CARD_PADDING
    }

    /// The room a list row leaves its name: the row, less its padding, its
    /// picture, the time column, and the gaps between them.
    pub(crate) fn recent_row_text_width(&self) -> f32 {
        let (picture, _, _) = frame_size(false, ROW_PICTURE * self.zoom());
        // In selection mode, its circle and the gap after that too.
        let circle = match self.list_pick_room() {
            room if room > 0. => room + ROW_GAP - SPACE_S,
            _ => 0.,
        };
        self.pane_width - 2. * ROW_PADDING - picture - DATE_COLUMN - 2. * ROW_GAP - circle
    }

    /// How many cards fit across at full size: up to three, at least one.
    pub(crate) fn recent_cards(&self) -> usize {
        let (frame, _, _) = frame_size(false, self.zoom());
        // A card is its picture and its padding either side.
        let card = frame + 24.;
        (((self.pane_width + GAP) / (card + GAP)).floor() as usize).clamp(1, CARDS)
    }

    /// How many of Recent's items show as cards: the row of them after any
    /// extractions; at phone width, every one. The rest are the list's rows.
    fn recent_card_items(&self) -> usize {
        if self.phone {
            self.recent_items.len()
        } else {
            self.recent_cards() - self.recent_lead()
        }
    }

    /// Scrolls Recent so item `index` is in view.
    pub(crate) fn reveal_recent(&mut self, index: usize) {
        let view = self.recent_scroll.handle.bounds();
        let drawn = self.recent_bounds.borrow().get(&index).copied();
        // A row out of view isn't built: where it is follows from its place
        // in the list.
        let in_cards = self.recent_card_items();
        // With the first cards, what's above them comes back too.
        if index < in_cards && index + self.recent_lead() < self.recent_cards() {
            let up = -f32::from(self.recent_scroll.handle.offset_now().y);
            self.recent_scroll.reveal_by(up);
            return;
        }
        let item = match (drawn, self.recent_rows_top.get()) {
            (Some(item), _) => item,
            (None, Some(top)) if index >= in_cards => {
                let list = recent_list(&self.recent_items, in_cards, now());
                let Some(at) = list.iter().position(|p| *p == ListPiece::Row(index)) else {
                    return;
                };
                let y = view.top()
                    + self.recent_scroll.handle.offset_now().y
                    + px(top + ListLayout::new(&list, self.zoom()).top(at));
                let height = px(row_height(self.zoom()));
                Bounds::new(point(view.left(), y), size(view.size.width, height))
            }
            // Nor is a card: as many rows from one that is as it's placed.
            _ => {
                let columns = self.recent_cards().max(1) as f32;
                let lead = self.recent_lead();
                let row = |at: usize| ((at + lead) as f32 / columns).floor();
                let near = self
                    .recent_bounds
                    .borrow()
                    .iter()
                    .find(|(at, _)| **at < in_cards)
                    .map(|(at, bounds)| (*at, *bounds));
                let Some((at, bounds)) = near else {
                    return;
                };
                let pitch = f32::from(bounds.size.height) + GAP;
                bounds + point(px(0.), px((row(index) - row(at)) * pitch))
            }
        };
        let shift = if item.top() < view.top() {
            view.top() - item.top()
        } else if item.bottom() > view.bottom() {
            view.bottom() - item.bottom()
        } else {
            return;
        };
        // Eased, as the file view scrolls to the keyboard's item.
        self.recent_scroll.reveal_by(f32::from(shift));
    }

    /// Keeps Recent up to date while it shows: a change to a history or to
    /// Downloads reads everything again, a moment after a burst of them
    /// settles. Leaving Recent ends the watch.
    fn watch_recent(&mut self, cx: &mut Context<Self>) {
        let lists: Vec<PathBuf> = self
            .recent_file
            .iter()
            .chain(&self.recent_sandboxes)
            .cloned()
            .collect();
        let Some((watcher, changes)) =
            crate::recent::watch(&lists, self.recent_downloads.as_deref())
        else {
            return;
        };
        self.recent_watch = Some(watcher);
        self.recent_watch_generation = self.recent_watch_generation.wrapping_add(1);
        let generation = self.recent_watch_generation;
        cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                while changes.try_recv().is_ok() {}
                let still = this
                    .update(cx, |s, cx| {
                        if generation != s.recent_watch_generation || !s.here().recent {
                            return false;
                        }
                        s.load_recent(cx);
                        true
                    })
                    .unwrap_or(false);
                if !still {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn stop_recent_updates(&mut self) {
        self.recent_watch_generation = self.recent_watch_generation.wrapping_add(1);
        self.recent_watch = None;
        self.recent_load_generation = self.recent_load_generation.wrapping_add(1);
        self.recent_loading = false;
    }

    /// Reads the recent files again, off the window's thread. Not under quick
    /// look, which goes from one to the next: what's looked at comes first, and
    /// would be moved while it's looked at.
    pub(crate) fn load_recent(&mut self, cx: &mut Context<Self>) {
        self.recent_stale = self.quick.is_some();
        if self.recent_stale {
            return;
        }
        self.recent_loading = true;
        self.recent_load_generation = self.recent_load_generation.wrapping_add(1);
        let generation = self.recent_load_generation;
        let lists: Vec<PathBuf> = self
            .recent_file
            .iter()
            .chain(&self.recent_sandboxes)
            .cloned()
            .collect();
        let downloads = self.recent_downloads.clone();
        let now = now();
        cx.spawn(async move |this, cx| {
            let items = cx
                .background_executor()
                .spawn(async move { crate::recent::gather(&lists, downloads.as_deref(), now) })
                .await;
            let _ = this.update(cx, |s, cx| s.apply_recent(generation, items, cx));
        })
        .detach();
    }

    pub(crate) fn apply_recent(
        &mut self,
        generation: u64,
        items: std::io::Result<Vec<crate::recent::Item>>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.recent_load_generation || !self.here().recent {
            return;
        }
        self.recent_loading = false;
        let focused = self.recent_focus.and_then(|index| {
            self.recent_items
                .get(index)
                .map(|item| (item.path.clone(), item.inode))
        });
        let next: Vec<_> = match items {
            Ok(items) => items
                .into_iter()
                .filter(|i| !self.preferences.hidden_from_recent(&i.path))
                .collect(),
            Err(e) => {
                self.failed("Couldn’t read Recent", e.to_string(), cx);
                Vec::new()
            }
        };
        self.recent_focus = focused.and_then(|(path, inode)| {
            next.iter()
                .position(|new| new.path == path && new.inode == inode)
        });
        self.recent_selected.retain_listed(
            next.iter()
                .map(|i| ItemIdentity::new(i.path.as_path(), i.inode)),
        );
        self.recent_items = next;
        if self.select && self.recent_selected.is_empty() {
            self.leave_select();
        }
        cx.notify();
    }

    /// Reads GNOME's file history setting, off the window's thread. Turned
    /// off, Recent leaves the sidebar, and a view showing it returns to its
    /// folder.
    pub(crate) fn check_file_history(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let on = cx
                .background_executor()
                .spawn(async move { crate::recent::history_enabled() })
                .await;
            let _ = this.update(cx, |s, cx| {
                s.file_history = on;
                if on == Some(false) {
                    s.leave_recent(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn leave_recent(&mut self, cx: &mut Context<Self>) {
        self.here.history.retain(|location| !location.recent);
        if self.here().recent {
            let path = self.here().path.clone();
            self.go(path, Navigation::Open, cx);
            // Leaving Recent isn't a place to go back to.
            self.here_mut().history.take_back();
        }
        self.here.recent = false;
    }

    /// Turns GNOME's file history on or off, then reads it back.
    pub(crate) fn set_file_history(&mut self, on: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::recent::set_history_enabled(on) })
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Err(e) = result {
                    s.failed("Couldn’t change file history", e.to_string(), cx);
                }
                s.check_file_history(cx);
            });
        })
        .detach();
    }

    pub(crate) fn recent_entry(item: &crate::recent::Item) -> Entry {
        Entry {
            name: item.path.clone().into_os_string(),
            inode: item.inode,
            directory: item.directory,
            link: item.link,
            version: item.version,
        }
    }

    /// Where an item is: "Home", or its folder under it ("Projects/site"),
    /// or its full folder elsewhere.
    fn recent_folder(&self, item: &crate::recent::Item) -> String {
        let parent = item.path.parent().unwrap_or(Path::new("/"));
        match parent.strip_prefix(&self.home) {
            Ok(rel) if rel.as_os_str().is_empty() => "Home".into(),
            Ok(rel) => label(rel.as_os_str()),
            Err(_) => label(outside::shown(parent).as_os_str()),
        }
    }

    pub(super) fn recent_choices(&self, item: &crate::recent::Item) -> Vec<(String, Cmd)> {
        if let Some(rows) = self.picked_choices(&item.path, item.inode) {
            return rows;
        }
        let e = Self::recent_entry(item);
        let mut rows = Vec::new();
        if !item.directory {
            rows.push(("Open with".into(), Cmd::Launch(e.clone(), true)));
        }
        rows.extend([
            (
                "Open item location".into(),
                Cmd::OpenLocation(item.path.clone(), item.inode),
            ),
            ("Properties".into(), Cmd::Inspect(e.clone())),
        ]);
        if !self.select {
            rows.push(("Select".into(), Cmd::Select(e)));
        }
        rows
    }

    /// An item's surface, as every item's: pressed, held, clicked, dragged
    /// and given its menu as a tile is, and ringed while the keyboard is on
    /// it. Its fill is the view's: grey while it's chosen (by the keyboard
    /// or picked), lit under the pointer.
    fn recent_item(
        &mut self,
        id: (&'static str, usize),
        item: &crate::recent::Item,
        focused: bool,
        list: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let index = id.1;
        let radius = file_radius(list);
        let bounds = self.recent_bounds.clone();
        let ring = focused.then(|| ElementId::Path(item.path.clone().into()));
        // Where the arrows set off from as they leave the items.
        let keyed = focused.then(|| self.focus.clone());
        let entry = Self::recent_entry(item);
        let source = super::item::Source::Recent(index);
        self.item_surface(
            super::item::ItemView {
                id: ElementId::Name(format!("{}-{index}", id.0).into()),
                source,
                entry,
                highlight: item.path.clone().into_os_string(),
                list,
                // Dragged, it goes where a tile would: to another app, a
                // folder in the other pane or the sidebar.
                draggable: true,
            },
            cx,
        )
        // Where it is, for a press between items and for the keyboard to
        // bring it into view: measured as it's laid out, painting nothing.
        .child(
            canvas(
                move |b, _, _| {
                    bounds.borrow_mut().insert(index, b);
                },
                move |b, _, w, _| {
                    if let Some(focus) = &keyed {
                        w.note_focused_item(focus, b);
                    }
                },
            )
            .absolute()
            .size_full(),
        )
        .when_some(ring, |el, id| el.child(self.ring.marker(id, radius, None)))
    }

    /// A card's height: its padding, its picture, its name and, but at
    /// phone width, where and when. Every card is as tall, as the grid's
    /// cells are.
    fn recent_card_height(&self) -> f32 {
        let (_, picture, _) = frame_size(false, self.zoom());
        let words = if self.phone { 1. } else { 3. };
        2. * CARD_PADDING + picture + 8. + SPACE_S + words * BODY_LINE + (words - 1.) * 2.
    }

    #[allow(clippy::too_many_arguments)]
    fn recent_card(
        &mut self,
        index: usize,
        item: &crate::recent::Item,
        now: i64,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let entry = Self::recent_entry(item);
        let picked = self.is_picked(super::item::Source::Recent(index), &entry);
        let circle = self.pick_circle(&entry, picked, false, cx);
        let picture = self
            .recent_picture(&entry, false, self.zoom(), cx)
            .relative()
            .children(circle);
        let (_, height, _) = frame_size(false, self.zoom());
        let line = |el: Div| el.truncate().line_height(px(BODY_LINE));
        self.recent_item(("recent-card", index), item, focused, false, cx)
            .debug_selector(move || format!("recent-card-{index}"))
            .w(px(self.recent_card_width()))
            .h(px(self.recent_card_height()))
            .flex_none()
            .p(px(CARD_PADDING))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(height + 8.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .mb(px(SPACE_S))
                    .child(picture),
            )
            .child(
                // A card's picture wears its type's tag: its name follows
                // Settings, as a tile's does.
                self.recent_name(item, self.recent_card_text_width(), self.show_extensions)
                    .debug_selector(move || format!("recent-name-{index}"))
                    .font_weight(FontWeight::MEDIUM),
            )
            // At phone width a card is its picture and name alone, as a
            // phone's Recents are: where and when is for Properties.
            .when(!self.phone, |el| {
                el.child(
                    line(div())
                        .debug_selector(move || format!("recent-where-{index}"))
                        .text_size(skaera::widgets::text::SECONDARY.px())
                        .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                        .child(format!("in {}", self.recent_folder(item))),
                )
                .child(
                    line(div())
                        .text_size(skaera::widgets::text::SECONDARY.px())
                        .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                        .child(crate::recent::opened(item, now)),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn recent_row(
        &mut self,
        index: usize,
        item: &crate::recent::Item,
        now: i64,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // Compact: the picture, the name over its folder, and when.
        // Sized by Ctrl+plus and minus, as the cards are.
        let zoom = self.zoom();
        let entry = Self::recent_entry(item);
        let picked = self.is_picked(super::item::Source::Recent(index), &entry);
        // At the row's start, as a list row's.
        let circle = self.pick_circle(&entry, picked, true, cx);
        let picture = self.recent_picture(&entry, false, ROW_PICTURE * zoom, cx);
        self.recent_item(("recent-row", index), item, focused, true, cx)
            .debug_selector(move || format!("recent-row-{index}"))
            .w_full()
            .h(px(row_height(zoom)))
            .flex_none()
            .px(px(ROW_PADDING))
            .flex()
            .items_center()
            .gap(px(ROW_GAP))
            .children(circle)
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        // A row's picture has no tag, nor the list view's
                        // type column: the name always ends with its
                        // extension.
                        self.recent_name(item, self.recent_row_text_width(), true)
                            .debug_selector(move || format!("recent-name-{index}"))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        div()
                            .debug_selector(move || format!("recent-where-row-{index}"))
                            .truncate()
                            .text_size(skaera::widgets::text::SECONDARY.px())
                            .line_height(px(SECONDARY_LINE))
                            .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                            .child(self.recent_folder(item)),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || format!("recent-time-{index}"))
                    .w(px(DATE_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_size(skaera::widgets::text::SECONDARY.px())
                    .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                    .child(crate::recent::list_time(item.when, now)),
            )
    }

    /// Recent's item at place `place` (the extractions first, then the
    /// items) as one of the cards' grid: built as the grid lays it out.
    fn recent_card_item(&mut self, place: usize, w: &mut Window, cx: &mut Context<Self>) -> Item {
        let incoming = self.recent_incoming();
        let lead = incoming.len().min(self.recent_cards());
        if let Some(item) = incoming.into_iter().take(lead).nth(place) {
            let key = item.dir.join(&item.name);
            let name = label(item.name.as_os_str());
            let card = self.recent_incoming_card(item, w);
            return Item::new(name, self.recent_glide(card, key, place, true, w));
        }
        let index = place - lead;
        let Some(item) = self.recent_items.get(index).cloned() else {
            return Item::new("", div());
        };
        if let Some(finishing) = self.archive_flights.release_at(&item.path).cloned() {
            let card = self.recent_incoming_card(finishing, w);
            return Item::new(
                label(item.path.as_os_str()),
                self.recent_glide(card, item.path, place, true, w),
            );
        }
        let keyed = self.recent_keyed(w);
        let el = self.recent_card(index, &item, now(), keyed == Some(index), cx);
        self.recent_view_item(index, &item, el, lead + index, true, keyed, w)
    }

    /// Recent's list row for item `index`, as its day's list lays it out.
    fn recent_row_item(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) -> Item {
        let Some(item) = self.recent_items.get(index).cloned() else {
            return Item::new("", div());
        };
        let lead = self.recent_incoming().len().min(self.recent_cards());
        let keyed = self.recent_keyed(w);
        let el = self.recent_row(index, &item, now(), keyed == Some(index), cx);
        self.recent_view_item(index, &item, el, lead + index, false, keyed, w)
    }

    /// Item `index`'s element `el`, gliding to place `place`, as a view's
    /// item: named for screen readers, chosen while the keyboard is on it
    /// (`keyed`) or it's picked. Its picture is kept from the next prune.
    #[allow(clippy::too_many_arguments)]
    fn recent_view_item(
        &mut self,
        index: usize,
        item: &crate::recent::Item,
        el: Stateful<Div>,
        place: usize,
        card: bool,
        keyed: Option<usize>,
        w: &mut Window,
    ) -> Item {
        let entry = Self::recent_entry(item);
        let chosen =
            keyed == Some(index) || self.is_picked(super::item::Source::Recent(index), &entry);
        self.recent_built.push(item.path.clone().into_os_string());
        let name = label(item.path.file_name().unwrap_or(item.path.as_os_str()));
        let el = self.recent_glide(el, item.path.clone(), place, card, w);
        let el = self.lifting(entry.name, !card, el);
        Item::new(name, el).selected(chosen)
    }

    /// The item the keyboard is on, shown with its ring while the keyboard
    /// is in use.
    fn recent_keyed(&self, w: &Window) -> Option<usize> {
        (self.keyboard && self.focus.is_focused(w))
            .then_some(self.recent_focus)
            .flatten()
    }
    /// Archives being extracted: each shows at the front of Recent as its
    /// folder will, its handle draining as it goes, where the folder then
    /// appears.
    pub(crate) fn recent_incoming(&self) -> Vec<crate::progress::Item> {
        let mut items = Vec::new();
        for job in self.visible_jobs() {
            if let Ok(p) = job.progress.lock() {
                items.extend(
                    // All of a job's items are archives, or none is: a copy's
                    // thousands aren't gone through.
                    p.items
                        .iter()
                        .take_while(|i| i.zip.is_some())
                        .filter(|i| {
                            matches!(i.zip, Some(crate::progress::Zip::Opening(_)))
                                && !i.finished
                                && !i.name.is_empty()
                                && !self
                                    .recent_items
                                    .iter()
                                    .any(|r| r.path == i.dir.join(&i.name))
                        })
                        .cloned(),
                );
            }
        }
        items.extend(
            self.archive_flights
                .releasing()
                .filter(|item| {
                    matches!(item.zip, Some(crate::progress::Zip::Opening(_)))
                        && !self
                            .recent_items
                            .iter()
                            .any(|r| r.path == item.dir.join(&item.name))
                })
                .cloned(),
        );
        items
    }

    /// How many places at the front of Recent the extractions take.
    pub(crate) fn recent_lead(&self) -> usize {
        self.recent_incoming().len().min(self.recent_cards())
    }

    /// `el`, Recent's item `key` at place `place`, as it moves: gliding from
    /// where it was if its place changed, fading in if it's new.
    fn recent_glide(
        &mut self,
        el: Stateful<Div>,
        key: PathBuf,
        place: usize,
        card: bool,
        w: &mut Window,
    ) -> Stateful<Div> {
        let now = crate::motion::now();
        let m = &mut self.recent_motion;
        m.next.insert(key.clone(), (place, card));
        if !m.last.is_empty() {
            match m.last.get(&key) {
                // Changing shape: it fades in where it now is.
                Some(&(_, was_card)) if was_card != card && self.animations => {
                    m.glides.insert(key.clone(), (Point::default(), now, true));
                }
                Some(&(was, _)) if was != place => {
                    if let (Some(from), Some(to)) = (m.before.get(&was), m.before.get(&place)) {
                        // From wherever it had got to, if it was moving.
                        let still = m
                            .glides
                            .get(&key)
                            .map(|(off, start, _)| {
                                let t =
                                    crate::motion::elapsed(*start).as_secs_f32() / GLIDE_SECONDS;
                                *off * (1. - crate::motion::ease(t.min(1.)))
                            })
                            .unwrap_or_default();
                        m.glides
                            .insert(key.clone(), (*from - *to + still, now, false));
                    }
                }
                None if self.animations => {
                    m.glides.insert(key.clone(), (Point::default(), now, true));
                }
                _ => {}
            }
        }
        let (offset, alpha) = match m.glides.get(&key) {
            Some((off, start, appearing)) if self.animations => {
                let t = crate::motion::elapsed(*start).as_secs_f32() / GLIDE_SECONDS;
                if t >= 1. {
                    m.glides.remove(&key);
                    (Point::default(), 1.)
                } else {
                    w.request_animation_frame();
                    let k = crate::motion::ease(t);
                    (*off * (1. - k), if *appearing { k } else { 1. })
                }
            }
            _ => {
                m.glides.remove(&key);
                (Point::default(), 1.)
            }
        };
        let drawn = m.drawn.clone();
        el.relative()
            .left(offset.x)
            .top(offset.y)
            .opacity(alpha)
            .child(skaera::widgets::menu::measure_bounds(move |b| {
                // Its place as laid out, without the glide.
                drawn.borrow_mut().insert(place, b.origin - offset);
            }))
    }

    /// An archive being extracted, as a card: its handle draining as it goes, and
    /// the folder's name.
    fn recent_incoming_card(
        &mut self,
        item: crate::progress::Item,
        w: &mut Window,
    ) -> Stateful<Div> {
        let shown = self.incoming_progress(&item, w);
        let zoom = self.zoom();
        let (width, height, _) = frame_size(false, zoom);
        let name = item.name.to_string_lossy().into_owned();
        let selector = format!("recent-incoming-{name}");
        let pose = self
            .archive_flights
            .sample(&item, shown, self.animations, w);
        let Some(crate::progress::Zip::Opening(source)) = item.zip else {
            unreachable!("only extractions enter Recent")
        };
        div()
            .id(ElementId::Name(selector.clone().into()))
            .debug_selector(move || selector.clone())
            .w(px(self.recent_card_width()))
            .flex_none()
            .p(px(CARD_PADDING))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .h(px(height + 8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .mb(px(SPACE_S))
                    .child(
                        div()
                            .relative()
                            .w(px(width))
                            .h(px(height))
                            .debug_selector(|| "recent-zipping".into())
                            .child(archive_art(source, width, height, pose)),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_color(skaera::widgets::Style::with_current(|s| s.muted))
                    .child(name),
            )
    }

    /// Recent's page; `elsewhere` as a swipe shows it before it's there,
    /// as it was left, with nothing chosen and without the keyboard.
    pub(super) fn recent_page(
        &mut self,
        elsewhere: bool,
        corner: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let focus = if elsewhere {
            self.recent_focus = None;
            self.recent_selected.clear();
            cx.focus_handle()
        } else {
            self.focus.clone()
        };
        let now = now();
        let cards = self.recent_cards();
        let items = self.recent_items.clone();
        let incoming = self.recent_incoming();
        self.recent_motion.begin();
        // Only what's drawn this frame has bounds.
        self.recent_bounds.borrow_mut().clear();
        self.recent_built.clear();
        let mut page = self
            .recent_scroll
            .attach(div().id("recent-page"))
            .debug_selector(|| "recent-page".into())
            // With no items to hold the keyboard, it does, so window keys
            // such as Ctrl+W and Ctrl+Q have somewhere to go.
            .when(items.is_empty(), |page| page.track_focus(&focus))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.focus.focus(w);
                    // A plain press on the page between items lets the
                    // chosen ones go, as in a folder.
                    let on_item = s
                        .recent_bounds
                        .borrow()
                        .values()
                        .any(|b| b.contains(&e.position));
                    if !on_item
                        && !s.select
                        && !e.modifiers.control
                        && !e.modifiers.shift
                        && !s.recent_selected.is_empty()
                    {
                        s.recent_selected.clear();
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .px(px(MARGIN))
            // Room under the last item for selection mode's bar.
            .pb(px(MARGIN + self.selection_bar_room()))
            .flex()
            .flex_col()
            // Nothing here belongs to the folder underneath.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
        if items.is_empty() && incoming.is_empty() {
            // Nothing until GNOME's file history has been read, then a page
            // that says there's nothing in it.
            page = page.child(if self.recent_loading {
                div().flex_1().into_any_element()
            } else {
                StatusPage::new("recent-empty", "No recent files")
                    .icon("clock")
                    .description("Files you open appear here.")
                    .narrow(self.phone)
                    .build(&skaera::widgets::Style::current())
                    .flex_1()
                    .into_any_element()
            });
        } else {
            // Extractions first, then the items: each takes the next place.
            let lead = incoming.len().min(cards);
            let in_cards = self.recent_card_items();
            // The cards across in their lanes, each in its lane's middle,
            // as a tile is.
            let lanes = cards.max(1);
            let lane = ((self.pane_width - (lanes - 1) as f32 * GAP) / lanes as f32).max(0.);
            let layout = GridLayout {
                columns: lanes,
                cell_width: Some(self.recent_card_width().min(lane)),
                cell_height: self.recent_card_height(),
                lane,
                column_gap: GAP,
                row_gap: GAP,
            };
            // The list after the cards, a day's rows under its heading.
            let mut days: Vec<(crate::recent::Day, Vec<usize>)> = Vec::new();
            for piece in recent_list(&items, in_cards, now) {
                match piece {
                    ListPiece::Heading(day) => days.push((day, Vec::new())),
                    ListPiece::Row(i) => {
                        if let Some((_, rows)) = days.last_mut() {
                            rows.push(i)
                        }
                    }
                }
            }
            // An item scrolled out of view keeps its place, so it doesn't
            // fade in as new when it scrolls back.
            for (i, item) in items.iter().enumerate() {
                self.recent_motion
                    .note(item.path.clone(), lead + i, i < in_cards);
            }
            page = page.child(RecentViews {
                browser: cx.weak_entity(),
                phone: self.phone,
                cards: lead + in_cards,
                layout,
                days,
                row: row_height(self.zoom()),
                lazy: self.recent_lazy.clone(),
                scroll: self.recent_scroll.handle.clone(),
                rows_top: self.recent_rows_top.clone(),
                focus,
                current: self
                    .recent_focus
                    .filter(|at| *at < items.len())
                    .map(|at| lead + at),
            });
        }
        // It scrolls as the file view and the sidebar do: eased, with the
        // same overlay scrollbar at the page's right edge. Scrolled under
        // the header, it shows the same edge as a folder (`page_view`).
        let scrollbar = self.recent_scroll.scrollbar(0., "recent-scrollbar");
        div()
            .flex_1()
            .min_h_0()
            .mx(px(-MARGIN))
            .rounded_br(corner)
            .rounded_bl(self.page_corner_left)
            .overflow_hidden()
            .when(!self.phone || elsewhere, |page| {
                page.bg(skaera::widgets::Style::with_current(|s| s.main))
            })
            .relative()
            .child(page)
            .children(scrollbar)
    }
}

/// Recent's views, drawn once the Browser has drawn: Skaera's grid of
/// cards and, on a desktop, a list for each day's rows under its heading,
/// in the page that scrolls as a whole. A page's views build their rows
/// as they're laid out, asking the Browser for each item, which it can
/// only answer once it has finished drawing: hence an element of its own.
#[derive(IntoElement)]
struct RecentViews {
    browser: WeakEntity<Browser>,
    phone: bool,
    /// How many cards: the extractions leading, then the items.
    cards: usize,
    layout: GridLayout,
    /// The list's days, each with its items (by their index).
    days: Vec<(crate::recent::Day, Vec<usize>)>,
    /// A list row's height.
    row: f32,
    lazy: LazyRows,
    scroll: ScrollHandle,
    /// Where the list starts down the page, for the keyboard to find a row
    /// not built.
    rows_top: std::rc::Rc<std::cell::Cell<Option<f32>>>,
    /// The page's focus, which the view with the keyboard's item holds, for
    /// screen readers to hear that item.
    focus: FocusHandle,
    /// The keyboard's item, by its place after the extractions.
    current: Option<usize>,
}

impl RenderOnce for RecentViews {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let RecentViews {
            browser,
            phone,
            cards,
            layout,
            days,
            row,
            lazy,
            scroll,
            rows_top,
            focus,
            current,
        } = self;
        let style = skaera::widgets::Style::current();
        let in_page = Windowing::in_page(&lazy, &scroll);
        let card = {
            let browser = browser.clone();
            move |place: usize, w: &mut Window, cx: &mut App| {
                browser
                    .update(cx, |s, cx| s.recent_card_item(place, w, cx))
                    .unwrap_or_else(|_| Item::new("", div()))
            }
        };
        // Selection and keys are Jellyfiche's (`recent_key`): the views place
        // and fill the items.
        macro_rules! shown {
            ($view:expr, $current:expr, $focused:expr) => {{
                let view = $view;
                let view = if $focused { view.focus(&focus) } else { view };
                view.cursor($current)
                    .mode(SelectionMode::Multiple)
                    .item_presses(false)
                    .keys(false)
                    .rubber_band(false)
                    .build(&style, w, cx)
            }};
        }
        let in_cards = current.is_none_or(|at| at < cards);
        let id = if phone { "recent-grid" } else { "recent-cards" };
        let grid = shown!(
            GridView::new(id, in_page.clone(), cards, layout, card)
                .label("Recent files")
                .fill(Some(file_radius(false))),
            current.filter(|_| in_cards),
            in_cards
        );
        let mut views = div().flex().flex_col();
        if phone {
            // At phone width, as a phone's Recents: every item a card, in
            // a grid, newest first.
            views = views.child(div().pt(px(SPACE_XS)).child(grid));
        } else {
            views = views
                .child(sidebar_heading("Jump back in").px_0())
                .child(grid);
            if !days.is_empty() {
                let lead = cards - days[0].1[0];
                let mut list = div()
                    .debug_selector(|| "recent-list".into())
                    .relative()
                    .pt(px(LIST_GAP))
                    .flex()
                    .flex_col()
                    // Where the list starts down the page, measured as it's
                    // laid out, painting nothing.
                    .child(
                        canvas(
                            {
                                let scroll = scroll.clone();
                                move |b, _, _| {
                                    let page = scroll.bounds().top() + scroll.offset_now().y;
                                    rows_top.set(Some(f32::from(b.top() - page) + LIST_GAP));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    );
                for (day, rows) in days {
                    let browser = browser.clone();
                    let indices: std::rc::Rc<[usize]> = rows.into();
                    let count = indices.len();
                    let here = current
                        .filter(|_| !in_cards)
                        .and_then(|at| indices.iter().position(|i| lead + i == at));
                    let item = move |at: usize, w: &mut Window, cx: &mut App| {
                        let index = indices[at];
                        browser
                            .update(cx, |s, cx| s.recent_row_item(index, w, cx))
                            .unwrap_or_else(|_| Item::new("", div()))
                    };
                    list = list.child(recent_day_heading(day)).child(
                        // The room after each row, the last one's too.
                        div().pb(px(ROW_SPACING)).child(shown!(
                            ListView::new(
                                format!("recent-rows-{}", day.title()),
                                in_page.clone(),
                                count,
                                row,
                                item,
                            )
                            .gap(ROW_SPACING)
                            .label(day.title())
                            .fill(Some(file_radius(true))),
                            here,
                            here.is_some()
                        )),
                    );
                }
                views = views.child(list);
            }
        }
        // What was built keeps its pictures from the next prune; the rest
        // are let go before they're decoded.
        let _ = browser.update(cx, |s, _| {
            let built = std::mem::take(&mut s.recent_built);
            s.keep_previews(built);
        });
        views
    }
}

/// The words an item's name shows and the ending a cut keeps, as a tile's.
pub(super) fn recent_caption(
    item: &crate::recent::Item,
    show_extensions: bool,
) -> (String, Option<String>) {
    let e = Entry {
        name: item.path.file_name().unwrap_or_default().to_os_string(),
        inode: item.inode,
        directory: item.directory,
        link: item.link,
        version: None,
    };
    (
        caption(&e, show_extensions),
        caption_suffix(&e, show_extensions),
    )
}

pub(super) fn recent_hit(item: &crate::recent::Item) -> search::Hit {
    search::Hit {
        path: item.path.clone(),
        inode: item.inode,
        directory: item.directory,
        link: item.link,
    }
}

#[cfg(test)]
mod list_tests {
    use super::{HEADING_HEIGHT, ListLayout, ListPiece, ROW_HEIGHT, ROW_SPACING, recent_list};
    use crate::recent::{Day, Item};
    fn item(when: i64) -> Item {
        Item {
            version: None,
            path: format!("/home/me/{when}.txt").into(),
            inode: 1,
            when,
            directory: false,
            link: false,
            captured: false,
            downloaded: false,
        }
    }
    #[test]
    fn the_list_is_grouped_by_day_after_the_cards() {
        let now = 1_795_339_800;
        let day = 86_400;
        let items: Vec<_> = [0, 60, 120, day, 3 * day, 20 * day]
            .iter()
            .map(|ago| item(now - ago))
            .collect();
        // Three are cards; the rest are listed under their days.
        assert_eq!(
            recent_list(&items, 3, now),
            [
                ListPiece::Heading(Day::Yesterday),
                ListPiece::Row(3),
                ListPiece::Heading(Day::PastWeek),
                ListPiece::Row(4),
                ListPiece::Heading(Day::Earlier),
                ListPiece::Row(5),
            ]
        );
        assert_eq!(recent_list(&items, 6, now), []);
    }
    #[test]
    fn where_each_row_starts_follows_the_headings_and_the_zoom() {
        let row = ROW_HEIGHT + ROW_SPACING;
        assert_eq!(
            super::row_height(1.),
            ROW_HEIGHT,
            "100% is the standard row"
        );
        assert_eq!(super::row_height(1.5), 84.);
        // A heading and 100 rows: where the keyboard finds a row not built.
        let list: Vec<_> = std::iter::once(ListPiece::Heading(Day::Today))
            .chain((0..100).map(ListPiece::Row))
            .collect();
        let layout = ListLayout::new(&list, 1.);
        assert_eq!(layout.total, HEADING_HEIGHT + 100. * row);
        assert_eq!(layout.top(2), HEADING_HEIGHT + row);
        assert_eq!(layout.top(101), layout.total);
        // Zoomed, the rows are taller, the headings as they were.
        let zoomed = ListLayout::new(&list, 1.5);
        assert_eq!(zoomed.top(2), HEADING_HEIGHT + 84. + ROW_SPACING);
    }
}

#[cfg(test)]
mod caption_tests {
    use super::recent_caption;
    #[test]
    fn names_read_as_the_file_view_writes_them() {
        let item = |name: &str| crate::recent::Item {
            version: None,
            path: std::path::Path::new("/home/me/Pictures").join(name),
            inode: 1,
            directory: false,
            link: false,
            when: 0,
            downloaded: false,
            captured: false,
        };
        let long = item("A holiday photo with a very long name indeed.jpg");
        // Shown with its extension, a cut keeps it.
        let (name, suffix) = recent_caption(&long, true);
        assert_eq!(name, "A holiday photo with a very long name indeed.jpg");
        assert_eq!(suffix.as_deref(), Some(".jpg"));
        // Hidden, as Settings can ask, it's gone from the name too.
        let (name, _) = recent_caption(&long, false);
        assert_eq!(name, "A holiday photo with a very long name indeed");
    }
}

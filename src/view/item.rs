//! An item as every view shows it: a folder's tile or row, a search result,
//! a Recent card or row. What an item does is here once (the press and its
//! tap, holding to start selection mode, picking with Ctrl, Shift or the
//! mode, opening, its menu, dragging), so a change to it reaches every view.
//! A view says only what differs: where its picks are kept, how an item
//! opens and what its menu offers (`Source`), and how the item is laid out.
use super::*;
use crate::quick;
use skaera::widgets::Lift;

/// Which view an item is in, and so where its picks are kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    /// The folder shown: picks are the tab's, by name.
    Folder,
    /// Search result `pos`: picks are the results', by path.
    Search(usize),
    /// Recent's item `index`: picks are Recent's, by path.
    Recent(usize),
}

/// An item to draw: which, where, and how it looks.
pub(crate) struct ItemView {
    pub id: ElementId,
    pub source: Source,
    /// The item, named as its view knows it: a folder's item by its name, a
    /// result by its path from the folder searched, a Recent item by its
    /// full path. Presses, holds and ticks go by this name.
    pub entry: Entry,
    /// What its highlight is kept under.
    pub highlight: OsString,
    pub list: bool,
    pub draggable: bool,
}

impl Browser {
    /// The item at `source`'s place, named as its view names it.
    pub(crate) fn source_entry(&self, source: Source) -> Option<Entry> {
        match source {
            Source::Folder => self.focused(),
            Source::Search(pos) => self.search_hits.get(pos).map(|h| Entry {
                name: h.path.clone().into_os_string(),
                inode: h.inode,
                directory: h.directory,
                link: h.link,
                version: None,
            }),
            Source::Recent(index) => self.recent_items.get(index).map(Self::recent_entry),
        }
    }

    /// Whether item `entry` of `source` is picked.
    pub(crate) fn is_picked(&self, source: Source, entry: &Entry) -> bool {
        match source {
            Source::Folder => self.here().selected.contains(entry.identity()),
            Source::Search(_) => self.search_selected.contains(ItemIdentity::new(
                self.here().path.join(&entry.name).as_path(),
                entry.inode,
            )),
            Source::Recent(_) => self
                .recent_selected
                .contains(ItemIdentity::new(Path::new(&entry.name), entry.inode)),
        }
    }

    /// Picks item `entry` alone, or lets go of everything (`None`).
    pub(crate) fn pick_only(&mut self, source: Source, entry: Option<&Entry>) {
        match source {
            Source::Folder => {
                let tab = self.here_mut();
                tab.automatic_selection = None;
                tab.selected
                    .pick_only(entry.map(|e| ItemIdentity::new(e.name.clone(), e.inode)));
                if let Some(e) = entry {
                    tab.focus = Some(e.name.clone());
                    tab.anchor = Some(e.name.clone());
                }
            }
            Source::Search(pos) => {
                let here = self.here().path.clone();
                self.search_selected
                    .pick_only(entry.map(|e| ItemIdentity::new(here.join(&e.name), e.inode)));
                if entry.is_some() {
                    self.result_index = Some(pos);
                    self.result_clicked = true;
                }
            }
            Source::Recent(index) => {
                self.recent_selected
                    .pick_only(entry.map(|e| ItemIdentity::new(PathBuf::from(&e.name), e.inode)));
                if entry.is_some() {
                    self.recent_focus = Some(index);
                }
            }
        }
    }

    /// Picks or lets go of one item, as Ctrl+click and selection mode do.
    /// In the mode, its tick pops in, and letting go of the last ends it.
    pub(crate) fn toggle_pick(&mut self, source: Source, entry: &Entry) {
        let now = match source {
            Source::Folder => {
                let tab = self.here_mut();
                tab.automatic_selection = None;
                tab.focus = Some(entry.name.clone());
                tab.anchor = Some(entry.name.clone());
                tab.selected
                    .toggle(ItemIdentity::new(entry.name.clone(), entry.inode))
            }
            Source::Search(pos) => {
                let path = self.here().path.join(&entry.name);
                self.result_index = Some(pos);
                self.search_selected
                    .toggle(ItemIdentity::new(path, entry.inode))
            }
            Source::Recent(index) => {
                self.recent_focus = Some(index);
                self.recent_selected
                    .toggle(ItemIdentity::new(PathBuf::from(&entry.name), entry.inode))
            }
        };
        if self.select && !now && self.picked_count() == 0 {
            self.leave_select();
        }
    }

    /// Picks everything from where a range started to item `entry`, as
    /// Shift+click does.
    fn pick_range(
        &mut self,
        source: Source,
        entry: &Entry,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match source {
            Source::Folder => self.dispatch(Cmd::Range(entry.clone()), w, cx),
            Source::Search(pos) => {
                let here = self.here().path.clone();
                let from = self.result_index.unwrap_or(pos);
                self.search_selected =
                    jellyfiche_core::selection::range(&self.search_hits, from, pos)
                        .iter()
                        .map(|h| (here.join(&h.path), h.inode))
                        .collect();
            }
            Source::Recent(index) => {
                let from = self.recent_focus.unwrap_or(index);
                self.recent_selected =
                    jellyfiche_core::selection::range(&self.recent_items, from, index)
                        .iter()
                        .map(|i| (i.path.clone(), i.inode))
                        .collect();
            }
        }
    }

    /// What a tap or a click that opens item `entry` does.
    pub(crate) fn open_item_cmd(&self, source: Source, entry: &Entry) -> Option<Cmd> {
        // What can be seen here is, by a tap or a click as the settings say.
        let previews = match self.fingered {
            true => !self.preferences.taps_open,
            false => self.preferences.clicks_preview,
        };
        let opens = self.launch_item_cmd(source, entry)?;
        Some(match previews {
            true if entry.link => Cmd::QuickLink(entry.clone(), Box::new(opens)),
            true if quick::shows(entry) => Cmd::QuickLook(entry.clone()),
            _ => opens,
        })
    }
    fn launch_item_cmd(&self, source: Source, entry: &Entry) -> Option<Cmd> {
        match source {
            Source::Folder if matches!(self.surface, Some(Surface::Search)) => {
                Some(Cmd::OpenMatch(search::Hit {
                    path: entry.name.clone().into(),
                    inode: entry.inode,
                    directory: entry.directory,
                    link: entry.link,
                }))
            }
            Source::Folder => Some(Cmd::Activate(entry.clone())),
            Source::Search(pos) => self.search_hits.get(pos).cloned().map(Cmd::OpenMatch),
            Source::Recent(index) => self
                .recent_items
                .get(index)
                .map(|i| Cmd::OpenMatch(super::recent::recent_hit(i))),
        }
    }

    /// Item `entry`'s menu, at `point`.
    pub(crate) fn item_menu(
        &mut self,
        source: Source,
        entry: &Entry,
        point: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        match source {
            Source::Folder => self.context(Some(entry.clone()), point, cx),
            Source::Search(pos) => self.search_context(pos, point, cx),
            Source::Recent(index) => {
                if let Some(item) = self.recent_items.get(index) {
                    let choices = self.recent_choices(item);
                    self.choice_menu(choices, point, cx);
                }
            }
        }
    }

    /// A press on item `entry`: it becomes where the keyboard and a Shift
    /// range start, and a plain press outside the picks lets them go; a
    /// press on a picked item keeps them, to drag together.
    fn press_item(&mut self, source: Source, entry: &Entry, modifiers: Modifiers) {
        let plain = !modifiers.control && !modifiers.shift;
        match source {
            Source::Folder => {
                self.keyboard = false;
                self.here_mut().automatic_selection = None;
                if modifiers.shift && self.here().anchor.is_none() {
                    self.here_mut().anchor = self.here().focus.clone();
                }
                self.here_mut().focus = Some(entry.name.clone());
            }
            Source::Search(pos) => {
                if !modifiers.shift || self.result_index.is_none() {
                    self.result_index = Some(pos);
                }
                self.result_clicked = true;
            }
            Source::Recent(index) => {
                if !modifiers.shift || self.recent_focus.is_none() {
                    self.recent_focus = Some(index);
                }
            }
        }
        if !self.select && plain && !self.is_picked(source, entry) {
            self.pick_only(source, None);
        }
    }

    /// Whether a click on item `entry` counts: a whole click, where its
    /// press was, not the second of a double click that already opened it.
    fn accept_item_click(&mut self, source: Source, ev: &ClickEvent, entry: &Entry) -> bool {
        match source {
            Source::Folder | Source::Search(_) => {
                self.accept_file_click(ev, &entry.name, entry.inode)
            }
            // Recent's items are from everywhere, not the folder pressed in.
            Source::Recent(_) => {
                self.pressed.take();
                ev.standard_click() && !super::moved_click(ev)
            }
        }
    }

    /// `item`, named `name`, as it answers a finger held on it: pressing in,
    /// then lifted over the dimmed window with its menu beside it.
    pub(crate) fn lifting(&self, name: OsString, list: bool, item: impl IntoElement) -> Lift {
        let id = ElementId::Path(PathBuf::from(name).into());
        Lift::new(id, item)
            .radius(file_radius(list))
            .open(self.menu_shown().is_some())
    }

    /// Item `entry`, drawn in `item.source`'s view: its surface, with the
    /// press, picking, opening, menu and drag every item has. The view
    /// lays out what's in it.
    pub(crate) fn item_surface(&mut self, item: ItemView, cx: &mut Context<Self>) -> Stateful<Div> {
        let ItemView {
            id,
            source,
            entry,
            highlight,
            list,
            draggable,
        } = item;
        let epoch = self.epoch;
        let surface = self.file_highlight(id, highlight, list, cx);
        let surface = if draggable {
            self.file_drag(surface, entry.clone(), list, cx)
        } else {
            surface
        };
        let pressed = entry.clone();
        let clicked = entry.clone();
        // A folder opens in a tab with the middle button.
        let (tabbed, folder) = (entry.directory, entry.name.clone());
        let menu = entry;
        surface
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, ev: &MouseDownEvent, w, cx| {
                    if epoch != s.epoch {
                        return;
                    }
                    s.focus.focus(w);
                    s.press_item(source, &pressed, ev.modifiers);
                    s.start_file_press(&pressed.name, pressed.inode, ev.position);
                    s.pressed = Some((epoch, pressed.name.clone(), pressed.inode));
                    // Recent's page lets the picks go on a press between
                    // its items, and hears its items' presses to know.
                    if !matches!(source, Source::Recent(_)) {
                        cx.stop_propagation();
                    }
                    cx.notify()
                }),
            )
            .on_click(cx.listener(move |s, ev: &ClickEvent, w, cx| {
                if !matches!(source, Source::Recent(_)) {
                    cx.stop_propagation();
                }
                if s.surface.is_some() && !matches!(s.surface, Some(Surface::Search)) {
                    return;
                }
                if !s.accept_item_click(source, ev, &clicked) {
                    return;
                }
                if ev.modifiers().shift {
                    s.pick_range(source, &clicked, w, cx);
                } else if s.select || ev.modifiers().control {
                    s.toggle_pick(source, &clicked);
                } else if let Some(cmd) = s.open_item_cmd(source, &clicked) {
                    // The quick view goes on from the result it's opened on.
                    if let (Cmd::QuickLook(_) | Cmd::QuickLink(..), Source::Search(at)) =
                        (&cmd, source)
                    {
                        s.result_index = Some(at);
                    }
                    // Recent opens on a double click when that's the choice,
                    // a single one only choosing.
                    if matches!(source, Source::Recent(_))
                        && s.preferences.double_click
                        && !s.fingered
                        && ev.click_count() < 2
                    {
                        s.pick_only(source, Some(&clicked));
                    } else {
                        s.open_clicked(cmd, w, cx);
                    }
                }
                cx.notify();
            }))
            .when(tabbed, |surface| {
                surface.on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(move |s, _: &MouseUpEvent, w, cx| {
                        if epoch == s.epoch && !s.viewing_trash() {
                            cx.stop_propagation();
                            let path = s.here().path.join(&folder);
                            s.dispatch(Cmd::OpenTab(path), w, cx);
                        }
                    }),
                )
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if epoch == s.epoch {
                        s.item_menu(source, &menu, ev.position, cx);
                    }
                }),
            )
    }
}

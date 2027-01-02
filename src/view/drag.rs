//! Dragging items: the drag picture, drop targets and highlights.
use super::*;

use jellyfiche_core::drag_motion::{CLOSE_SECONDS, COUNT_DELAY, COUNT_SECONDS, OPEN_SECONDS, ease};
use skaera::widgets::collections::dnd::{self, DragCard, DragIcon, drop_highlight_at};
use skaera::widgets::collections::spring_fill;
use std::time::Instant;

/// What a drag over the view's folders shows: Skaera's `DropTarget` times
/// a folder's accent ring fading in and out and its bounce as it takes a
/// drop; Jellyfiche adds the live stack shrinking toward a folder that would take
/// it. Times are from `motion::now`, so tests can freeze them.
#[derive(Default)]
pub(crate) struct DropTarget {
    target: dnd::DropTarget<OsString>,
    /// When the stack began shrinking or growing back, and from how far.
    card_motion: Option<(Instant, f32)>,
}

impl DropTarget {
    /// A drag is over folder `name` of the view, or over none.
    pub(crate) fn hover(&mut self, name: Option<&OsString>) {
        if self.target.over() == name {
            return;
        }
        if self.target.over().is_some() != name.is_some() {
            // Reverse from the current shrink amount if the pointer changes
            // direction before the stack finishes moving.
            self.card_motion = Some((motion::now(), self.card_shrink(true)));
        }
        self.target.hover(name);
    }

    /// How far the live stack has shrunk toward the folder it's over, 0 to 1.
    pub(crate) fn card_shrink(&self, animate: bool) -> f32 {
        let (to, seconds) = if self.target.over().is_some() {
            (1., OPEN_SECONDS)
        } else {
            (0., CLOSE_SECONDS)
        };
        match self.card_motion {
            Some((start, from)) if animate => {
                let t = motion::now().saturating_duration_since(start).as_secs_f32() / seconds;
                from + (to - from) * ease(t)
            }
            _ => to,
        }
    }

    /// Clear the stack's hover transition when it leaves the screen, while
    /// the folder itself can still settle or bounce.
    pub(crate) fn finish_hover(&mut self) {
        self.hover(None);
        self.card_motion = None;
    }

    /// Folder `name` took a drop: ringed while the items fly in, then it
    /// bounces and the ring fades.
    pub(crate) fn took(&mut self, name: &OsString) {
        self.target.took(name);
        self.card_motion = None;
    }

    /// The folder the drag is over, if any.
    pub(crate) fn over(&self) -> Option<&OsString> {
        self.target.over()
    }

    /// How strongly folder `name` is ringed as the drag's target, 0 to 1.
    pub(crate) fn ring(&self, name: &OsString) -> f32 {
        self.target.ring(name)
    }

    /// How much bigger folder `name` is, bouncing as it takes a drop.
    pub(crate) fn gulp(&self, name: &OsString) -> f32 {
        self.target.gulp(name)
    }

    /// Whether anything is moving, so the window keeps drawing.
    pub(crate) fn moving(&self) -> bool {
        self.target.moving()
    }
}

/// What a drag's stack shows: the item dragged and, with others, up to two
/// of them behind it and how many go, as it's picked up (from `start`, the
/// others flying from their tiles at `gather`) or dropped, in `rect`, and
/// what a drop would do (`label`).
pub(crate) struct StackLook<'a> {
    pub entry: &'a Entry,
    pub stack: &'a [Entry],
    pub count: usize,
    pub rect: Bounds<Pixels>,
    pub start: Option<std::time::Instant>,
    pub gather: &'a [Option<Bounds<Pixels>>],
    pub copying: bool,
    pub label: Option<String>,
    /// Pictures to draw from instead of the view's.
    pub previews: Option<&'a HashMap<OsString, Preview>>,
}

/// The pictures a drag of `items` shows, from `previews`: each one's own
/// and, for a folder, those in its tray, kept for as long as it's drawn.
fn drag_pictures<'a>(
    previews: &HashMap<OsString, Preview>,
    items: impl Iterator<Item = &'a Entry>,
) -> HashMap<OsString, Preview> {
    let mut kept = HashMap::default();
    for e in items {
        let Some(preview) = previews.get(&e.name) else {
            continue;
        };
        if let Preview::Folder(children, ..) = preview {
            for child in children {
                let key = Path::new(&e.name).join(&child.name).into_os_string();
                if let Some(picture) = previews.get(&key) {
                    kept.insert(key, picture.clone());
                }
            }
        }
        kept.insert(e.name.clone(), preview.clone());
    }
    kept
}

/// How long a drag rests on a folder, in the view or the sidebar, before
/// the folder opens under it.
pub(crate) use jellyfiche_core::drag_motion::SPRING_DELAY;

/// The particular tile or place under the pointer, even if both open the same folder.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum SpringTarget {
    Tile(PathBuf),
    Place(PathBuf, ElementId),
}

impl SpringTarget {
    fn path(&self) -> &Path {
        match self {
            Self::Tile(path) | Self::Place(path, _) => path,
        }
    }
}

impl Browser {
    /// Where a dragged item's card is, in the window: easing over 160 ms from
    /// its tile to the drag size centred on the pointer, as it lifts away a
    /// little smaller. With whether it is still easing.
    pub(crate) fn drag_card_rect(&self, w: &Window) -> (Bounds<Pixels>, bool) {
        // The compositor has ended it: held where it was drawn until Jellyfiche
        // hears how. A finger that carried it has gone by then, and taken the
        // pointer off the window: followed there, the card came home from
        // far outside, seen only as it landed.
        let native = self.drag_visual.as_ref().is_some_and(|v| v.native);
        let window = Bounds::new(Point::default(), w.viewport_size());
        if native
            && !w.native_file_drag_active()
            && !window.contains(&w.mouse_position())
            && let Some(drawn) = self.drag_card_drawn.get()
        {
            return (drawn, false);
        }
        let (rect, easing) = self.lifted_card_rect(w);
        // Over a folder that will take it, a little smaller, so the folder
        // shows; over somewhere it won't, as it is.
        let easing = easing || self.drag_moving();
        let open = self.drop_target.card_shrink(self.animations);
        if open == 0. {
            return (rect, easing);
        }
        let k = 1. - jellyfiche_core::drag_motion::OVER_SHRINK * open;
        let sized = size(rect.size.width * k, rect.size.height * k);
        // And toward the folder's corner, so less of it is covered.
        let centre = rect.center() + point(px(16.), px(12.)) * open;
        (
            Bounds::new(
                point(centre.x - sized.width / 2., centre.y - sized.height / 2.),
                sized,
            ),
            easing,
        )
    }

    fn lifted_card_rect(&self, w: &Window) -> (Bounds<Pixels>, bool) {
        let drag = size(px(DRAG_SIZE.0), px(DRAG_SIZE.1));
        let settled = Bounds::new(
            w.mouse_position() - point(drag.width / 2., drag.height / 2.),
            drag,
        );
        let Some(visual) = &self.drag_visual else {
            return (settled, false);
        };
        let t = (crate::motion::elapsed(visual.start).as_secs_f32()
            / crate::motion::HIGHLIGHT_SECONDS)
            .min(1.);
        if !self.animations || t >= 1. {
            return (settled, false);
        }
        let p = 1. - (1. - t).powi(3);
        let mix = |a: Pixels, b: Pixels| a + (b - a) * p;
        (
            Bounds::new(
                point(
                    mix(visual.origin.x, settled.origin.x),
                    mix(visual.origin.y, settled.origin.y),
                ),
                size(
                    mix(visual.size.width, drag.width),
                    mix(visual.size.height, drag.height),
                ),
            ),
            true,
        )
    }

    /// A dragged item's frame, `width` wide, as the grid draws it but without
    /// its pill, the same for every kind of item. A file's placeholder tint
    /// is translucent, made for what is under its tile: on a card floating
    /// over other tiles it sits on `backing` instead, so it is opaque.
    /// Up to two of the items dragged besides `dragged`, as entries of this
    /// view (named as its previews are), to draw behind it.
    fn stack_entries(&self, dragged: &Entry, items: &[(PathBuf, u64)]) -> Vec<Entry> {
        let here = &self.here().path;
        let front = here.join(&dragged.name);
        items
            .iter()
            .filter(|(p, i)| !(p == &front && *i == dragged.inode))
            .take(2)
            .map(|(p, inode)| {
                // Recent names its items by their full paths; the folder
                // and search results by their paths under the folder.
                let name: OsString = if self.here().recent {
                    p.clone().into_os_string()
                } else {
                    p.strip_prefix(here)
                        .map_or_else(|_| p.clone().into_os_string(), |r| r.as_os_str().to_owned())
                };
                let directory = self
                    .entries
                    .iter()
                    .find(|e| e.name == name)
                    .map(|e| e.directory)
                    .or_else(|| {
                        self.search_hits
                            .iter()
                            .find(|h| h.path.as_os_str() == name)
                            .map(|h| h.directory)
                    })
                    .or_else(|| {
                        self.recent_items
                            .iter()
                            .find(|r| &r.path == p)
                            .map(|r| r.directory)
                    })
                    .unwrap_or(false);
                Entry {
                    name,
                    inode: *inode,
                    directory,
                    link: false,
                    version: None,
                }
            })
            .collect()
    }

    /// A drag's stack as drawn in the window, Skaera's `DragIcon`: the item
    /// dragged and, with others, up to two of them peeking out behind it, up
    /// and to the right, how many go in a pill on its corner, a "+" while
    /// it would copy, and what a drop would do under it. As it's picked up
    /// the others fly in from their tiles and the count pops in.
    pub(crate) fn drag_stack(&self, look: StackLook<'_>) -> Div {
        let StackLook {
            entry,
            stack,
            count,
            rect,
            start,
            gather,
            copying,
            label,
            previews,
        } = look;
        let previews = previews.unwrap_or(&self.previews);
        let size = rect.size;
        let elapsed = start.map_or(f32::INFINITY, |s| motion::elapsed(s).as_secs_f32());
        let card = |e: &Entry, shown: f32| {
            self.drag_frame_from(previews, e, size.width, MAIN(), shown, false)
                .size_full()
        };
        // A folder's (or an archive's) card is its shape, and its shadow
        // follows it; one behind comes dimmed, solid, as the toolkit can't
        // veil a shape.
        let parts = folder_parts(f32::from(size.width) / 144.);
        let stacked = |(k, e): (usize, &Entry)| {
            let named = |shown| card(e, shown).debug_selector(move || format!("drag-stack-{k}"));
            if shaped(previews, e) {
                DragCard::new(named(dnd::BEHIND_SHOWN)).shape(parts)
            } else {
                DragCard::new(named(1.))
            }
        };
        // The others flying in from their tiles, under the stack, until
        // they reach their places in it.
        let gathering = elapsed < dnd::GATHER_SECONDS;
        let flying = stack.iter().enumerate().filter_map(|(k, behind)| {
            let from = gather.get(k).copied().flatten().filter(|_| gathering)?;
            let d = px(dnd::STACK_STEP * (k + 1) as f32);
            let slot = Bounds::new(rect.origin + point(d, -d), size);
            let at = dnd::gather(from, slot, elapsed);
            Some(
                div()
                    .debug_selector(move || format!("drag-stack-{k}"))
                    .absolute()
                    .left(at.left() - rect.left())
                    .top(at.top() - rect.top())
                    .w(at.size.width)
                    .h(at.size.height)
                    // Dimmed as it will be in the stack, staying solid.
                    .child(card(behind, dnd::BEHIND_SHOWN)),
            )
        });
        let flying: Vec<_> = flying.collect();
        let settled = flying.is_empty();
        let pop = dnd::pop((elapsed - COUNT_DELAY) / COUNT_SECONDS);
        let mut icon = DragIcon::new(
            card(entry, 1.),
            (f32::from(size.width), f32::from(size.height)),
        )
        .radius(crate::design::RADIUS_FILE * f32::from(size.width) / 144.)
        .count(count)
        .popping(pop)
        .copying(copying)
        .when(shaped(previews, entry), |icon| icon.shape(parts));
        if settled {
            icon = icon.behind_cards(stack.iter().enumerate().map(stacked));
        }
        if let Some(label) = label {
            icon = icon.label(label);
        }
        div()
            .relative()
            .w(size.width)
            .h(size.height)
            .children(flying)
            .child(
                icon.build(&skaera::widgets::Style::current())
                    .absolute()
                    .top_0()
                    .left_0(),
            )
    }

    /// How much of item `name`'s own tile shows: faded while a drag of it
    /// is under way, None otherwise.
    pub(crate) fn left_behind(&self, name: &OsString) -> Option<f32> {
        let visual = self.drag_visual.as_ref()?;
        let drag = self.drag_files.as_ref()?;
        let path = self.here().path.join(name);
        // Named from the folder they were dragged from, or in full.
        let within = path.strip_prefix(&drag.parent).ok();
        let named = |path: &Path| drag.names.contains(path.as_os_str());
        (within.is_some_and(named) || named(&path)).then(|| {
            // Dimming over the drag's first moments.
            let t = (motion::elapsed(visual.start).as_secs_f32() / 0.12).clamp(0., 1.);
            1. - (1. - dnd::LEFT_BEHIND) * t
        })
    }

    /// The countdown on the target while a drag rests on it: how full its
    /// highlight is, and whether a blink lights it.
    pub(super) fn countdown_on(&self, target: &SpringTarget) -> Option<(f32, bool)> {
        let (resting_on, _, start) = self.spring.as_ref()?;
        (resting_on == target).then(|| {
            jellyfiche_core::drag_motion::countdown(
                motion::elapsed(*start).as_secs_f32(),
                SPRING_DELAY.as_secs_f32(),
            )
        })
    }

    /// The drag let go over folder `target`, which takes it: the stack flies
    /// into it, and it bounces as it takes them.
    pub(crate) fn land(&mut self, target: &OsString, w: &Window) {
        let to = self.frame_bounds.borrow().get(target).copied();
        if let (Some(visual), Some(to), true) = (&self.drag_visual, to, self.animations) {
            // On from exactly where it was drawn, shrunk over the folder.
            let from = self
                .drag_card_drawn
                .get()
                .unwrap_or_else(|| self.drag_card_rect(w).0);
            let previews = visual.previews.clone();
            self.landing = Some(Landing {
                entry: visual.entry.clone(),
                stack: visual.stack.clone(),
                count: visual.count,
                from,
                to,
                start: motion::now(),
                previews,
            });
        }
        self.drop_target.took(target);
        // It's dropped: no countdown goes on.
        self.spring = None;
        self.spring_rests += 1;
        self.drag_card_drawn.set(None);
    }

    /// Whether the drag's own motion is still going: the others gathering,
    /// the count popping, the tiles fading, a countdown.
    fn drag_moving(&self) -> bool {
        let settling = self
            .drag_visual
            .as_ref()
            .is_some_and(|v| motion::elapsed(v.start).as_secs_f32() < COUNT_DELAY + COUNT_SECONDS);
        settling || self.spring.is_some() || self.drop_target.moving()
    }

    /// The live drag's stack, in `rect`.
    pub(crate) fn live_stack(&self, entry: &Entry, rect: Bounds<Pixels>) -> Div {
        self.drag_card_drawn.set(Some(rect));
        self.live_stack_look(entry, rect)
    }

    fn live_stack_look(&self, entry: &Entry, rect: Bounds<Pixels>) -> Div {
        let copying = self.drag_files.as_ref().is_some_and(|d| !d.moving);
        // Over a folder that would take it, what a drop there does.
        let does = match self.drop_target.over() {
            Some(folder) => {
                let verb = if copying { "Copy" } else { "Move" };
                Some(format!("{verb} to {}", self.folder_said(folder)))
            }
            None => (self.drop_on_places && self.drag_place.is_none() && self.drag_pins)
                .then(|| "Pin to sidebar".to_string()),
        };
        match &self.drag_visual {
            Some(v) => self.drag_stack(StackLook {
                entry,
                stack: &v.stack,
                count: v.count,
                rect,
                start: Some(v.start),
                gather: &v.gather,
                copying,
                label: does,
                previews: Some(&v.previews),
            }),
            None => self.drag_stack(StackLook {
                entry,
                stack: &[],
                count: 1,
                rect,
                start: None,
                gather: &[],
                copying,
                label: does,
                previews: None,
            }),
        }
    }

    /// A dragged item's frame, its picture from `previews`.
    pub(crate) fn drag_frame_from(
        &self,
        previews: &HashMap<OsString, Preview>,
        entry: &Entry,
        width: Pixels,
        backing: u32,
        shown: f32,
        floating: bool,
    ) -> Div {
        let scale = f32::from(width) / 144.;
        let shaped = shaped(previews, entry);
        // Dimmed, it stays solid: a folder's colours blend toward the
        // window's, and a picture is shaded with it, never see-through.
        let palette = if shown < 1. {
            faded_palette(accent_palette(), MAIN(), shown)
        } else {
            accent_palette()
        };
        let frame = Self::paint_cached_frame(
            entry,
            false,
            scale,
            previews,
            false,
            self.folder_emblem(&self.here().path.join(&entry.name)),
            palette,
            None,
        );
        // The backing goes beneath the frame: set on the frame itself, it
        // replaced the tint it is there to carry.
        div()
            .debug_selector(|| "drag-backing".into())
            .rounded(px(crate::design::RADIUS_FILE * scale))
            .relative()
            .when(!shaped, |el| el.bg(rgb(backing)))
            .child(frame)
            // Floating, as a drag is, its edge and shadow are a floating
            // surface's: a dark picture's corner, against the dark window,
            // otherwise read as square, the card's rounding lost in it.
            .when(floating && !shaped, |el| {
                el.shadow(vec![floating_shadow()]).child(
                    div()
                        .debug_selector(|| "drag-edge".into())
                        .absolute()
                        .inset_0()
                        .rounded(px(crate::design::RADIUS_FILE * scale))
                        .border_1()
                        .border_color(skaera::widgets::Style::with_current(|s| s.edge)),
                )
            })
            .when(shown < 1. && !shaped, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(crate::design::RADIUS_FILE * scale))
                        .bg(rgba(MAIN() << 8 | ((1. - shown) * 255.).round() as u32)),
                )
            })
    }

    /// Whether item `name` is chosen in the view shown, by its name there.
    pub(crate) fn is_chosen(&self, name: &std::ffi::OsStr) -> bool {
        if self.here().recent {
            self.recent_selected.contains_key(Path::new(name))
        } else if self.showing_results() {
            let path = self.here().path.join(name);
            self.search_selected.contains_key(&path)
        } else {
            self.here().selected.contains_key(name)
        }
    }

    /// What item `name`'s frame fades into: what's under it.
    pub(super) fn behind(&self, name: &std::ffi::OsStr) -> u32 {
        match self.is_chosen(name) {
            true => FILE_SELECTED(),
            false => MAIN(),
        }
    }

    /// The colour under item `name`'s frame: its fill as Skaera's grid and
    /// list draw it, chosen, under the pointer, both or neither.
    pub(crate) fn tile_colour(&self, name: &std::ffi::OsStr) -> u32 {
        match (self.is_chosen(name), self.hovered.as_deref() == Some(name)) {
            (true, true) => FILE_SELECTED_HOVER(),
            (true, false) => FILE_SELECTED(),
            (false, true) => FILE_HOVER(),
            (false, false) => MAIN(),
        }
    }

    pub(super) fn cancel_file_drag(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_active_drag(w);
        self.drop_target.finish_hover();
        self.drop_on_places = false;
        self.drag_place = None;
        self.spring = None;
        // Where it came from shown (its folder, Recent, the search results),
        // it glides home to its tile, and so do the others in its stack; a
        // folder it opened since doesn't have them, and there it fades
        // where it is.
        let home = self.here().recent
            || self.showing_results()
            || self
                .drag_files
                .as_ref()
                .is_none_or(|d| d.parent == self.here().path);
        let drawn = self.drag_card_drawn.take();
        self.drag_files = None;
        self.pressed = None;
        self.file_press = None;
        if let Some(mut visual) = self.drag_visual.take() {
            visual.from = w.mouse_position()
                - point(visual.drag_size.width / 2., visual.drag_size.height / 2.);
            if let Some(drawn) = drawn {
                visual.from = drawn.origin;
                visual.drag_size = drawn.size;
            }
            // The others' tiles, to glide back to.
            visual.gather = visual
                .stack
                .iter()
                .map(|e| {
                    home.then(|| self.frame_bounds.borrow().get(&e.name).copied())
                        .flatten()
                })
                .collect();
            match self.frame_bounds.borrow().get(&visual.name).copied() {
                Some(rect) if home => {
                    visual.origin = rect.origin;
                    visual.size = rect.size;
                }
                _ if !home => {
                    visual.origin = visual.from;
                    visual.size = visual.drag_size;
                }
                _ => {}
            }
            visual.start = crate::motion::now();
            // Over the window the drag is Jellyfiche's own card, the compositor's
            // icon hidden, so it eases back from right where it is. Outside,
            // the compositor owns the icon and animates it itself: never run
            // a second return over it.
            let ours = !visual.native || self.drag_card_shown;
            self.returning_drag = (self.animations && ours).then_some(visual);
        }
        cx.notify();
    }

    pub(crate) fn cancel_file_drop(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A drop turned down here eases back from the card Jellyfiche was drawing.
        self.cancel_file_drag(w, cx);
    }

    /// Whether a drop of Jellyfiche's own drag would be taken where the pointer
    /// is: on a folder that isn't one of the dragged items, in the view or
    /// the sidebar, or on the sidebar around them to pin. On the items themselves, a file or the folder's own
    /// background, nothing would happen.
    pub(crate) fn own_drop_accepted(&self) -> bool {
        self.drag_files
            .as_ref()
            .is_none_or(|drag| self.drop_accepted(drag))
    }

    /// Whether `drag`, from this pane or the other, would be taken where the
    /// pointer is over this one. Over the other pane's folder background it
    /// would move there; over its own, nothing would happen.
    pub(crate) fn drop_accepted(&self, drag: &DragFiles) -> bool {
        if self.drop_on_places {
            return match &self.drag_place {
                Some((_, folder, _)) => folder
                    .as_deref()
                    .is_some_and(|folder| self.place_takes(folder, &drag.paths())),
                None => self.drag_pins,
            };
        }
        // Recent's items aren't destinations, nor is Recent: only the
        // sidebar takes a drop there, and elsewhere it glides back.
        if self.here().recent {
            return false;
        }
        let here = drag.parent == self.here().path;
        let Some(name) = &self.hovered else {
            return !here
                && !self.here().recent
                && !self.viewing_trash()
                && matches!(self.surface, None | Some(Surface::Search));
        };
        if here && drag.sources.iter().any(|(source, _)| source == name) {
            return false;
        }
        // Search results are named by their paths; their own handlers judge.
        self.entries
            .iter()
            .find(|e| &e.name == name)
            .is_none_or(|e| e.directory && !e.link)
    }

    /// What the drag carries, by full path: this pane's, or the other's.
    pub(super) fn dragged_paths(&self, cx: &App) -> Vec<PathBuf> {
        let own = self.drag_files.as_ref().map(DragFiles::paths);
        own.or_else(|| {
            let other = self.other_pane()?;
            other.read(cx).drag_files.as_ref().map(DragFiles::paths)
        })
        .unwrap_or_default()
    }

    /// What the drag calls folder `name`, an item's name or, from the
    /// sidebar, a full path.
    fn folder_said(&self, name: &OsString) -> String {
        let path = Path::new(name);
        if path == self.home {
            return "Home".into();
        }
        match path.file_name() {
            Some(name) => label(name),
            None => "Filesystem".into(),
        }
    }

    /// The drag comes over the sidebar, or leaves it.
    pub(crate) fn over_places(&mut self, inside: bool, cx: &mut Context<Self>) {
        self.drop_on_places = inside;
        self.drag_pins = false;
        cx.notify();
        if !inside || self.viewing_trash() {
            return;
        }
        // Asked of the files once, as the drag comes in, and of the disk
        // elsewhere: there may be thousands, or it may be slow.
        let mut paths = self.dragged_paths(cx);
        paths.retain(|path| self.may_pin(path));
        let drag = self.drag_generation;
        let found = cx
            .background_executor()
            .spawn(async move { paths.iter().any(|path| path.is_dir()) });
        cx.spawn(async move |this, cx| {
            let pins = found.await;
            let _ = this.update(cx, |s, cx| {
                if s.drop_on_places && s.drag_generation == drag {
                    s.drag_pins = pins;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Whether `folder`, in the sidebar, would take `paths`: not into
    /// themselves, nor back where they all are.
    fn place_takes(&self, folder: &Path, paths: &[PathBuf]) -> bool {
        !self.viewing_trash()
            && !paths.iter().any(|path| folder.starts_with(path))
            && !(!paths.is_empty() && paths.iter().all(|path| path.parent() == Some(folder)))
    }

    /// The drag comes over the sidebar's place `id` (`folder`, if that's
    /// what it is, drawn at `at`), or leaves it: ringed if it would take it.
    pub(super) fn drag_over_place(
        &mut self,
        id: &ElementId,
        folder: Option<&Path>,
        at: Bounds<Pixels>,
        inside: bool,
        cx: &mut Context<Self>,
    ) {
        let was = self.drag_place.as_ref().is_some_and(|(on, ..)| on == id);
        if inside == was {
            return;
        }
        if inside {
            let takes = folder.filter(|folder| self.place_takes(folder, &self.dragged_paths(cx)));
            let takes = takes.map(|folder| folder.as_os_str().to_owned());
            self.drop_target.hover(takes.as_ref());
            self.drag_place = Some((id.clone(), folder.map(Path::to_path_buf), at));
        } else {
            self.drag_place = None;
            if self.hovered.is_none() {
                self.drop_target.hover(None);
            }
        }
        cx.notify();
    }

    /// A drop in the sidebar: into the folder it's over, or around the
    /// places, pinned there.
    pub(super) fn drop_in_sidebar(
        &mut self,
        paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drop_on_places = false;
        let Some((_, folder, at)) = self.drag_place.take() else {
            self.cancel_file_drop(w, cx);
            let folders = cx.background_executor().spawn(async move {
                let folders = paths.into_iter().filter(|path| path.is_dir());
                folders.collect::<Vec<_>>()
            });
            cx.spawn_in(w, async move |this, cx| {
                let folders = folders.await;
                let _ = this.update_in(cx, |s, w, cx| s.dispatch(Cmd::Pin(folders), w, cx));
            })
            .detach();
            return;
        };
        let target = folder
            .filter(|folder| self.place_takes(folder, &paths))
            // A place can be a link to its folder: into that.
            .and_then(|folder| folder.canonicalize().ok())
            .and_then(|folder| Some((std::fs::metadata(&folder).ok()?, folder)))
            .filter(|(meta, _)| meta.is_dir());
        let Some((meta, folder)) = target else {
            self.cancel_file_drop(w, cx);
            return;
        };
        let target = Entry {
            name: folder.into_os_string(),
            inode: std::os::unix::fs::MetadataExt::ino(&meta),
            directory: true,
            link: false,
            version: None,
        };
        // Where it flies in, as into a folder's tile.
        self.frame_bounds
            .borrow_mut()
            .insert(target.name.clone(), at);
        self.dispatch(Cmd::ImportFiles(paths, Some(target)), w, cx);
    }

    pub(crate) fn drag_hover(
        &mut self,
        name: &OsString,
        inside: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if inside && self.hovered.as_ref() != Some(name) {
            self.hovered = Some(name.clone());
            let folder = self.spring_target(name);
            // A folder that would take the drop lifts to it.
            self.drop_target.hover(folder.is_some().then_some(name));
            match folder {
                Some(folder) => self.spring_rest(&SpringTarget::Tile(folder), true, w, cx),
                // On an item that won't open, nothing counts down, even if
                // the folder it came from hasn't heard it leave yet.
                None => self.spring = None,
            }
            cx.notify();
        } else if !inside && self.hovered.as_ref() == Some(name) {
            self.hovered = None;
            // Straight onto a place in the sidebar, that's what it's over.
            if self.drag_place.is_none() {
                self.drop_target.hover(None);
            }
            let target = SpringTarget::Tile(self.here().path.join(name));
            self.spring_rest(&target, false, w, cx);
            cx.notify();
        }
    }

    /// The folder item `name` of the view is, to open if a drag rests on
    /// it: a folder here or among the search results, not a link, and not
    /// one of the items dragged.
    fn spring_target(&self, name: &OsString) -> Option<PathBuf> {
        let folder = if self.showing_results() {
            self.search_hits
                .iter()
                .any(|h| h.path.as_os_str() == name && h.directory && !h.link)
        } else {
            !self.here().recent
                && self
                    .entries
                    .iter()
                    .any(|e| &e.name == name && e.directory && !e.link)
        };
        let path = self.here().path.join(name);
        let dragged = self
            .drag_files
            .as_ref()
            .is_some_and(|d| d.sources.iter().any(|(n, _)| d.parent.join(n) == path));
        (folder && !dragged).then_some(path)
    }

    /// Open this target after a continuous hover. Leaving one widget can only
    /// cancel its own countdown, even when another widget opens the same folder.
    pub(super) fn spring_rest(
        &mut self,
        target: &SpringTarget,
        inside: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same_target = self
            .spring
            .as_ref()
            .is_some_and(|(current, ..)| current == target);
        if !inside {
            if same_target {
                self.spring = None;
                cx.notify();
            }
            return;
        }
        let path = target.path();
        if same_target || (path == self.here().path && !self.here().recent) {
            return;
        }
        self.spring_rests += 1;
        let rest = self.spring_rests;
        let folder = path.to_path_buf();
        self.spring = Some((target.clone(), rest, crate::motion::now()));
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(SPRING_DELAY).await;
            let _ = this.update_in(cx, |s, w, cx| {
                if s.spring.as_ref().is_some_and(|(_, r, _)| *r == rest) && cx.has_active_drag() {
                    s.spring = None;
                    s.open_mid_drag(folder, w, cx);
                }
            });
        })
        .detach();
    }

    /// Opens `folder` while a drag goes on: the drag's items keep their
    /// paths, so it drops into the new folder as anywhere.
    fn open_mid_drag(&mut self, folder: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        self.hovered = None;
        self.drop_target.hover(None);
        self.dispatch(Cmd::Go(folder), w, cx);
        let epoch = self.epoch;
        if let Some(drag) = &mut self.drag_files {
            drag.epoch = epoch;
        }
        cx.notify();
    }

    /// The surface an item is drawn on: what a drag over it says, ringed
    /// in the accent if it'd take the drop, filling as the drag rests on it
    /// before it opens. Its fill is Skaera's grid's or list's.
    pub(super) fn file_highlight(
        &mut self,
        id: ElementId,
        name: OsString,
        list: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hover_name = name.clone();
        let external_hover = name.clone();
        let internal_hover = name.clone();
        // A drag over it: ringed if it'll take the drop, and filling as the
        // drag rests, before it opens.
        let ring = self.drop_target.ring(&name);
        let countdown = self.countdown_on(&SpringTarget::Tile(self.here().path.join(&name)));
        let radius = file_radius(list);
        div()
            .id(id)
            .cursor(CursorStyle::Arrow)
            .rounded(px(radius))
            .relative()
            .when_some(countdown, |el, (fill, lit)| {
                el.child(spring_fill(
                    fill,
                    lit,
                    radius,
                    &skaera::widgets::Style::current(),
                ))
            })
            .when(ring > 0., |el| {
                el.child(
                    drop_highlight_at(ring, radius, &skaera::widgets::Style::current())
                        .debug_selector(|| "drop-ring".into()),
                )
            })
            .on_drag_move::<ExternalPaths>(cx.listener(
                move |s, event: &DragMoveEvent<ExternalPaths>, w, cx| {
                    s.drag_hover(
                        &external_hover,
                        event.bounds.contains(&event.event.position),
                        w,
                        cx,
                    );
                },
            ))
            .on_drag_move::<(u64, Entry)>(cx.listener(
                move |s, event: &DragMoveEvent<(u64, Entry)>, w, cx| {
                    s.drag_hover(
                        &internal_hover,
                        event.bounds.contains(&event.event.position),
                        w,
                        cx,
                    );
                },
            ))
            .child(self.pointer_over(hover_name, cx))
    }

    /// What a drag from `entry` carries, by full path: every chosen item
    /// when it's one of them, in Recent's and search results' order as in
    /// the folder's; otherwise it alone, which becomes the choice and keeps
    /// its highlight from here on. Recent names its items by their full
    /// paths, search results by theirs under the folder searched.
    fn dragged_items(&mut self, entry: &Entry) -> Vec<(PathBuf, u64)> {
        let here = self.here().path.clone();
        let key = (here.join(&entry.name), entry.inode);
        if self.here().recent {
            if self
                .recent_selected
                .contains(ItemIdentity::new(key.0.as_path(), key.1))
            {
                return self
                    .recent_items
                    .iter()
                    .map(|i| (i.path.clone(), i.inode))
                    .filter(|k| {
                        self.recent_selected
                            .contains(ItemIdentity::new(k.0.as_path(), k.1))
                    })
                    .collect();
            }
            self.recent_selected
                .pick_only(Some(ItemIdentity::new(key.0.clone(), key.1)));
        } else if self.showing_results() {
            if self
                .search_selected
                .contains(ItemIdentity::new(key.0.as_path(), key.1))
            {
                return self.chosen_results();
            }
            self.search_selected
                .pick_only(Some(ItemIdentity::new(key.0.clone(), key.1)));
        } else if self.here().selected.get(&entry.name) == Some(&entry.inode) {
            return self
                .entries
                .iter()
                .filter(|e| self.here().selected.get(&e.name) == Some(&e.inode))
                .map(|e| (here.join(&e.name), e.inode))
                .collect();
        } else {
            self.here_mut().selected.clear();
            self.here_mut()
                .selected
                .insert(entry.name.clone(), entry.inode);
        }
        vec![key]
    }

    pub(super) fn file_drag(
        &self,
        v: Stateful<Div>,
        drag_entry: Entry,
        list: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let epoch = self.epoch;
        let owner = cx.weak_entity();

        // Selection is captured only once the drag crosses Skaera's threshold.
        v.on_drag(
            (epoch, drag_entry.clone()),
            move |(generation, entry), offset, window, cx| {
                let forced = window.modifiers().shift;
                let moving = forced || !window.modifiers().control;
                let files = owner
                    .update(cx, |s, cx| {
                        let valid = s.pressed.as_ref().is_some_and(|(g, name, i)| {
                            g == generation && name == &entry.name && *i == entry.inode
                        });
                        s.pressed = None;
                        s.drop_target.finish_hover();
                        // A quick drag never shows the press; a longer press
                        // eases back out rather than snapping.
                        if s.file_press.as_ref().is_some_and(|p| !p.shown()) {
                            s.file_press = None;
                        } else if let Some(press) = &mut s.file_press {
                            press.release_now();
                        }
                        cx.notify();
                        let items = if !valid || s.epoch != *generation {
                            Vec::new()
                        } else {
                            s.dragged_items(entry)
                        };
                        let stack = s.stack_entries(entry, &items);
                        let (parent, sources) = drag_sources(&s.here().path, items);
                        Some((
                            DragFiles {
                                moving,
                                forced,
                                epoch: *generation,
                                parent,
                                names: DragFiles::names(&sources),
                                sources: sources.into(),
                            },
                            stack,
                        ))
                    })
                    .ok()
                    .flatten();
                let (files, stack) = match files {
                    Some((files, stack)) => (Some(files), stack),
                    None => (None, Vec::new()),
                };
                let count = files.as_ref().map_or(1, |f| f.sources.len());
                let fallback_origin = window.mouse_position() - offset
                    + if list {
                        point(px(8.), px((56. - 34.125) / 2.))
                    } else {
                        point(px((TILE - 144.) / 2.), px((TILE - 117. - 8. - 16.) / 2.))
                    };
                let rect = owner
                    .upgrade()
                    .and_then(|s| s.read(cx).frame_bounds.borrow().get(&entry.name).copied())
                    .unwrap_or_else(|| Bounds::new(fallback_origin, size(px(144.), px(117.))));
                let origin = rect.origin;
                let _drag_generation = owner
                    .update(cx, |s, _| {
                        s.drag_generation = s.drag_generation.wrapping_add(1);
                        s.drag_visual = Some(DragReturn {
                            entry: entry.clone(),
                            native: false,
                            origin,
                            size: rect.size,
                            drag_size: size(px(DRAG_SIZE.0), px(DRAG_SIZE.1)),
                            name: entry.name.clone(),
                            from: origin,
                            start: crate::motion::now(),
                            previews: drag_pictures(
                                &s.previews,
                                std::iter::once(entry).chain(&stack),
                            ),
                            // The others fly in from where their tiles are.
                            gather: stack
                                .iter()
                                .map(|e| s.frame_bounds.borrow().get(&e.name).copied())
                                .collect(),
                            stack: stack.clone(),
                            count,
                        });
                        s.returning_drag = None;
                        s.drag_generation
                    })
                    .unwrap_or(0);
                #[cfg(not(test))]
                if let Some(files) = &files {
                    let paths: Vec<_> = files
                        .sources
                        .iter()
                        .map(|(n, _)| files.parent.join(n))
                        .collect();
                    // An item's picture: its thumbnail, or its type or folder.
                    let picture = |e: &Entry| {
                        owner
                            .upgrade()
                            .and_then(|s| {
                                let s = s.read(cx);
                                if let Some(Preview::Image(p)) = s.previews.get(&e.name) {
                                    thumbnail_drag(p, e)
                                } else {
                                    None
                                }
                            })
                            .or_else(|| {
                                let s = owner.upgrade()?;
                                let s = s.read(cx);
                                native_drag_icon(
                                    e,
                                    accent_palette(),
                                    s.folder_emblem(&s.here().path.join(&e.name)),
                                    &s.previews,
                                    cx,
                                )
                            })
                    };
                    let image = picture(entry);
                    // Several: the same stack the window draws.
                    let image = match image {
                        Some(front) if count > 1 => {
                            let behind: Vec<_> = stack.iter().filter_map(picture).collect();
                            stacked_drag_image(&front, &behind, count, cx).or(Some(front))
                        }
                        image => image,
                    };
                    let (tx, rx) = async_channel::bounded(1);
                    let handle = window.window_handle();
                    if window.start_file_drag(&paths, image, move |cancelled| {
                        let _ = tx.try_send(cancelled);
                    }) {
                        let _ = owner.update(cx, |s, cx| {
                            if let Some(visual) = &mut s.drag_visual {
                                visual.native = true;
                            }
                            cx.spawn(async move |this, cx| {
                                if let Ok(cancelled) = rx.recv().await {
                                    let _ = handle.update(cx, |_, w, cx| {
                                        let _ = this.update(cx, |s, cx| {
                                            if s.drag_generation != _drag_generation {
                                                return;
                                            }
                                            if cancelled && s.drag_files.is_some() {
                                                s.cancel_file_drag(w, cx);
                                            } else {
                                                s.drag_files = None;
                                                s.drag_visual = None;
                                                cx.notify();
                                            }
                                        });
                                    });
                                }
                            })
                            .detach();
                        });
                    }
                }
                let _ = owner.update(cx, |s, _| s.drag_files = files);
                cx.new(|_| DragBadge {
                    offset,
                    owner: owner.clone(),
                    entry: entry.clone(),
                })
            },
        )
    }
}

/// A drag's items as `DragFiles` holds them: a folder, and each item's path
/// under it. The folder shown when they're all in it, as a folder's and
/// search results' are; otherwise the deepest folder they share, as Recent's
/// from all over are.
pub(crate) fn drag_sources(
    here: &Path,
    items: Vec<(PathBuf, u64)>,
) -> (PathBuf, Vec<(OsString, u64)>) {
    let parent = if !items.is_empty()
        && items
            .iter()
            .all(|(p, _)| p.parent().is_some_and(|d| d.starts_with(here)))
    {
        here.to_path_buf()
    } else {
        let mut shared = items
            .first()
            .and_then(|(p, _)| p.parent())
            .map_or_else(|| here.to_path_buf(), Path::to_path_buf);
        for (p, _) in &items {
            while !p.starts_with(&shared) {
                if !shared.pop() {
                    break;
                }
            }
        }
        shared
    };
    let sources = items
        .into_iter()
        .map(|(p, inode)| {
            let name = p
                .strip_prefix(&parent)
                .map_or_else(|_| p.clone().into_os_string(), |n| n.as_os_str().to_owned());
            (name, inode)
        })
        .collect();
    (parent, sources)
}

#[cfg(test)]
mod drag_source_tests {
    use super::drag_sources;
    use std::path::{Path, PathBuf};
    fn names(items: &[(std::ffi::OsString, u64)]) -> Vec<&str> {
        items.iter().map(|(n, _)| n.to_str().unwrap()).collect()
    }
    #[test]
    fn items_are_named_under_the_folder_they_share() {
        let here = Path::new("/home/me/Pictures");
        // A folder's own items: named in it, as always.
        let (parent, items) =
            drag_sources(here, vec![(here.join("a.png"), 1), (here.join("b.png"), 2)]);
        assert_eq!(
            (parent.as_path(), names(&items)),
            (here, vec!["a.png", "b.png"])
        );
        // Search results under the folder searched keep it as their folder.
        let (parent, items) = drag_sources(
            here,
            vec![(here.join("trip/c.png"), 3), (here.join("d.png"), 4)],
        );
        assert_eq!(
            (parent.as_path(), names(&items)),
            (here, vec!["trip/c.png", "d.png"])
        );
        // Recent's, from anywhere: the deepest folder they share.
        let (parent, items) = drag_sources(
            here,
            vec![
                (PathBuf::from("/home/me/Documents/notes.txt"), 5),
                (PathBuf::from("/home/me/Downloads/x/y.zip"), 6),
            ],
        );
        assert_eq!(
            (parent.as_path(), names(&items)),
            (
                Path::new("/home/me"),
                vec!["Documents/notes.txt", "Downloads/x/y.zip"]
            )
        );
        // One alone: its own folder.
        let (parent, items) = drag_sources(here, vec![(PathBuf::from("/srv/data/report.pdf"), 7)]);
        assert_eq!(
            (parent.as_path(), names(&items)),
            (Path::new("/srv/data"), vec!["report.pdf"])
        );
        // From different drives' roots: the root.
        let (parent, _) = drag_sources(
            here,
            vec![(PathBuf::from("/a/x"), 8), (PathBuf::from("/b/y"), 9)],
        );
        assert_eq!(parent, Path::new("/"));
    }
}

#[cfg(test)]
mod drop_target_tests {
    use super::{CLOSE_SECONDS, DropTarget, OPEN_SECONDS};
    use skaera::widgets::collections::dnd::{FLY_SECONDS, GULP_SECONDS, RING_SECONDS};
    use std::ffi::OsString;
    use std::time::{Duration, Instant};

    #[test]
    fn a_folder_rings_to_a_drag_and_the_stack_shrinks_toward_it() {
        let start = Instant::now();
        let at = |s: f32| {
            crate::motion::freeze_clock(Some(start + Duration::from_secs_f32(s)));
        };
        let trips: OsString = "Trips".into();
        let mut target = DropTarget::default();
        at(0.);
        target.hover(Some(&trips));
        assert_eq!(target.over(), Some(&trips));
        assert_eq!(target.card_shrink(true), 0.);
        at(OPEN_SECONDS.max(RING_SECONDS));
        assert_eq!(target.ring(&trips), 1.);
        assert_eq!(target.card_shrink(true), 1.);
        // Off it, the stack grows back from where it had got.
        target.hover(None);
        at(OPEN_SECONDS.max(RING_SECONDS) + CLOSE_SECONDS / 2.);
        let back = target.card_shrink(true);
        assert!(back > 0. && back < 1., "{back}");
        assert_eq!(target.card_shrink(false), 0.);
        // Dropped on it: ringed while the items fly in, then a bounce.
        at(1.);
        target.hover(Some(&trips));
        target.took(&trips);
        assert_eq!(target.over(), None);
        assert_eq!(target.card_shrink(true), 0.);
        at(1. + FLY_SECONDS + GULP_SECONDS / 2.);
        assert!(target.gulp(&trips) > 1.);
        assert!(target.moving());
        at(1. + FLY_SECONDS + GULP_SECONDS);
        assert_eq!(target.gulp(&trips), 1.);
        assert!(!target.moving());
        crate::motion::freeze_clock(None);
    }
}

/// Whether `entry` is drawn as a shape rather than filling its card: a
/// folder, or an archive without a picture, drawn as one.
fn shaped(previews: &HashMap<OsString, Preview>, entry: &Entry) -> bool {
    let picture = matches!(previews.get(&entry.name), Some(Preview::Image(_)));
    entry.directory || !picture && crate::file_types::archive_art(&entry.name)
}

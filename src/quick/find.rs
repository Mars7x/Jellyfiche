//! Finding words in what's read: a text, or a PDF. The field takes the place
//! of the file's name, with how many there are and the way from one to the
//! next beside it.
use super::{Content, HEADER, QuickView, dark, down, over};
use jellyfiche_core::find::Query;
use skaera::widgets::{
    SearchEntry, TextInput,
    motion::{self, Fade},
};
use skaera::{
    AnyElement, Context, Entity, Focusable, HighlightStyle, Hsla, Window, div, prelude::*, px,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    time::{Duration, Instant},
};

/// The widest its field is.
const FIELD: f32 = 420.;
/// How long a frame may go on looking.
const SPENDS: Duration = Duration::from_millis(4);

/// One of those found: the page or the part of a text it's in, and where.
type Place = (usize, Range<usize>);

pub(super) struct Find {
    field: Entity<TextInput>,
    words: String,
    query: Option<Query>,
    pub(super) opening: Fade,
    /// Every one found, by the part it's in.
    found: BTreeMap<usize, Vec<Range<usize>>>,
    /// The parts still to be looked in.
    left: BTreeSet<usize>,
    /// The part that was in view as it was asked for.
    from: usize,
    /// The one that's gone to.
    on: Option<Place>,
}
impl Find {
    /// The next part to look in: from the one in view on, and then from the
    /// start.
    fn next_part(&mut self) -> Option<usize> {
        let after = self.left.range(self.from..).next();
        let part = after.or_else(|| self.left.first()).copied()?;
        self.left.remove(&part);
        Some(part)
    }
    fn count(&self) -> usize {
        self.found.values().map(Vec::len).sum()
    }
    /// Which one it's at, from one.
    fn number(&self) -> Option<usize> {
        let (part, there) = self.on.as_ref()?;
        let before = self.found.range(..part).map(|(_, found)| found.len());
        let at = self.found.get(part)?.iter().position(|one| one == there)?;
        Some(before.sum::<usize>() + at + 1)
    }
    /// The one after, or before, the one it's at, round and round.
    fn beside(&self, back: bool) -> Option<Place> {
        let all = |(part, found): (&usize, &Vec<Range<usize>>)| {
            let part = *part;
            let places: Vec<Place> = found.iter().map(|one| (part, one.clone())).collect();
            places
        };
        let key = |place: &Place| (place.0, place.1.start);
        let Some(on) = self.on.as_ref().map(key) else {
            return self.found.iter().flat_map(all).next();
        };
        match back {
            false => {
                let mut on_from = self.found.range(on.0..).flat_map(all);
                let next = on_from.find(|place| key(place) > on);
                next.or_else(|| self.found.iter().flat_map(all).next())
            }
            true => {
                let before = self.found.range(..=on.0).rev();
                let mut before = before.flat_map(|part| all(part).into_iter().rev());
                let last = before.find(|place| key(place) < on);
                last.or_else(|| {
                    self.found
                        .iter()
                        .next_back()
                        .and_then(|part| all(part).pop())
                })
            }
        }
    }
    /// Those in a part, and whether each is the one it's at.
    pub(super) fn in_part(&self, part: usize) -> impl Iterator<Item = (Range<usize>, bool)> {
        let found = self.found.get(&part).into_iter().flatten();
        found.map(move |one| {
            let on = self.on.as_ref();
            (
                one.clone(),
                on.is_some_and(|(at, there)| *at == part && there == one),
            )
        })
    }
    /// The same, as a text is drawn with them.
    pub(super) fn lit(
        &self,
        part: usize,
        accent: Hsla,
    ) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> {
        self.in_part(part).map(move |(one, on)| {
            let background_color = Some(shade(accent, on));
            let lit = HighlightStyle {
                background_color,
                ..Default::default()
            };
            (one, lit)
        })
    }
}
/// What's behind one that's found.
pub(super) fn shade(accent: Hsla, on: bool) -> Hsla {
    accent.opacity(if on { 0.7 } else { 0.3 })
}

impl QuickView {
    /// Opens the field, or goes back to it. Whether what shows can be looked
    /// through.
    pub(crate) fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.page.is_read() || self.edit.is_some() || self.is_closing() {
            return false;
        }
        let animate = motion::animate(cx);
        if self.find.is_none() {
            let field = cx.new(|cx| {
                let field = crate::fields::new_field(String::new(), 0, false, cx);
                field.label("Find")
            });
            field.update(cx, |field, cx| field.set_placeholder("Find", cx));
            cx.observe(&field, |view, field, cx| view.find_typed(&field, cx))
                .detach();
            self.find = Some(Find {
                field,
                words: String::new(),
                query: None,
                opening: Fade::new(motion::QUICK, 0.),
                found: BTreeMap::new(),
                left: BTreeSet::new(),
                from: 0,
                on: None,
            });
            if let Content::Leaves(leaves) = &mut self.page.content {
                leaves.seek(true);
            }
        }
        if let Some(find) = &mut self.find {
            find.opening.head_for(1., animate);
            find.field.update(cx, |field, cx| {
                field.select_all(cx);
                field.focus_handle(cx).focus(w);
            });
        }
        self.bare.head_for(0., animate);
        self.wake(w, cx);
        cx.notify();
        true
    }
    /// Which of those found it's at, and how many there are.
    #[cfg(test)]
    pub(crate) fn found(&self) -> Option<(usize, usize)> {
        let find = self.find.as_ref()?;
        find.left
            .is_empty()
            .then(|| (find.number().unwrap_or(0), find.count()))
    }
    pub(crate) fn finds(&self) -> bool {
        let find = self.find.as_ref();
        find.is_some_and(|find| find.opening.to() > 0.)
    }
    /// Whether its field has the keyboard.
    pub(crate) fn typing_find(&self, w: &Window, cx: &skaera::App) -> bool {
        let find = self.find.as_ref().filter(|_| self.finds());
        find.is_some_and(|find| find.field.read(cx).focus_handle(cx).is_focused(w))
    }
    /// Closes the field, and gives the keyboard back to what's read.
    pub(crate) fn stop_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.opening.head_for(0., motion::animate(cx));
        }
        self.focus.focus(w);
        cx.notify();
    }
    /// It's gone: with the file it was for, or once it has faded.
    pub(super) fn end_find(&mut self) {
        if self.find.take().is_some()
            && let Content::Leaves(leaves) = &mut self.page.content
        {
            leaves.seek(false);
        }
    }
    fn find_typed(&mut self, field: &Entity<TextInput>, cx: &mut Context<Self>) {
        let words = field.read(cx).text().to_string();
        let shown = down(&self.page.scroll);
        let tall = self.row_height(self.zoom.now().scale);
        let Some(find) = self.find.as_mut().filter(|find| find.words != words) else {
            return;
        };
        find.query = Query::new(&words);
        find.words = words;
        (find.found, find.left) = Default::default();
        // Typed on, it stays at the one it's at if that still is one.
        let at = find.on.take().map(|(part, _)| part);
        let looks = find.query.is_some();
        match &self.page.content {
            Content::Text(lines) if looks => {
                find.from = at.unwrap_or_else(|| lines.at(shown));
                find.left = (0..lines.count()).collect();
            }
            Content::Leaves(leaves) if looks => {
                find.from = at.unwrap_or_else(|| leaves.places.at(shown));
                find.left = leaves.known().collect();
            }
            content => {
                if let Some(count) = content.rows().filter(|_| looks) {
                    let first = (shown / tall) as usize;
                    find.from = at.unwrap_or(first).min(count);
                    find.left = (0..count).collect();
                }
            }
        }
        cx.notify();
    }
    /// What's looked through is another now.
    pub(super) fn find_again(&mut self, cx: &mut Context<Self>) {
        let field = self.find.as_mut().map(|find| {
            find.words.clear();
            find.on = None;
            find.field.clone()
        });
        if let Some(field) = field {
            self.find_typed(&field, cx);
        }
    }
    /// A page of the PDF that shows says something new.
    pub(super) fn find_in(&mut self, page: usize) {
        if let Some(find) = &mut self.find
            && find.query.is_some()
        {
            find.left.insert(page);
        }
    }
    /// Looks on, for a moment of each frame, and goes to the first it finds.
    pub(super) fn step_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else {
            return;
        };
        let (_, fading) = find.opening.sample();
        if !fading && find.opening.to() == 0. {
            return self.end_find();
        }
        let started = Instant::now();
        while started.elapsed() < SPENDS
            && let Some(part) = find.next_part()
        {
            let Some(query) = &find.query else {
                break;
            };
            let found = match &self.page.content {
                Content::Text(lines) => query.within(&lines.block(part)),
                Content::Leaves(leaves) => leaves.find(part, query),
                rows => query.within(&rows.row(part)),
            };
            match found.is_empty() {
                true => find.found.remove(&part),
                false => find.found.insert(part, found),
            };
        }
        if fading || !find.left.is_empty() {
            w.request_animation_frame();
        }
        if find.on.is_none() {
            let after = find.found.range(find.from..).next();
            let first = after.or_else(|| find.found.iter().next());
            let first = first.map(|(part, found)| (*part, found[0].clone()));
            // One further back waits until it's known there's none after.
            let first = first.filter(|(part, _)| *part >= find.from || find.left.is_empty());
            if let Some(first) = first {
                self.go_to_found(first, w, cx);
            }
        }
    }
    /// To the next one, or the one before.
    pub(crate) fn find_next(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let next = self.find.as_ref().and_then(|find| find.beside(back));
        if let Some(next) = next {
            self.go_to_found(next, w, cx);
        }
        cx.notify();
    }
    fn go_to_found(&mut self, (part, there): Place, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            find.on = Some((part, there.clone()));
        }
        self.stop_scrolling();
        self.reveal_cell(part, there.start);
        // What's laid out on the way there may put it somewhere else.
        for _ in 0..3 {
            let (top, tall) = match &self.page.content {
                Content::Leaves(leaves) => {
                    let areas = leaves.areas(part, there.clone());
                    let Some(area) = areas.first() else {
                        return;
                    };
                    let top = over(leaves, self.room) + leaves.places.top(part) + area.top;
                    (top, area.bottom - area.top)
                }
                Content::Text(lines) => {
                    let before = lines.block(part)[..there.start].to_owned();
                    let (top, shape) = (HEADER + lines.top(part), lines.shape);
                    let row = super::rows(&before.into(), &shape, lines.prose, w).saturating_sub(1);
                    (top + row as f32 * shape.row, shape.row)
                }
                content if content.rows().is_some() => {
                    let tall = self.row_height(self.zoom.now().scale);
                    (HEADER + part as f32 * tall, tall)
                }
                _ => return,
            };
            let (from, height) = (down(&self.page.scroll), self.room.height);
            let seen = from + HEADER + 12.;
            if top >= seen && top + tall <= from + height - 72. {
                break;
            }
            let handle = &self.page.scroll.handle;
            let to = px(-(top - height / 3.).max(0.));
            handle.set_offset(skaera::point(px(0.), to));
            self.step_text(w);
        }
        cx.notify();
    }

    /// The field and what goes with it, over the header.
    pub(super) fn find_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.find.as_ref()?;
        let count = find.count();
        let all = match &self.page.content {
            Content::Leaves(leaves) => leaves.all_known(),
            _ => true,
        };
        let mut entry = SearchEntry::new("quick-find-field", find.field.clone())
            .touch(self.touch)
            .passive(!self.finds());
        if find.query.is_some() {
            entry = match (count, find.number()) {
                (0, _) if all && find.left.is_empty() => entry.status("None", true),
                (0, _) => entry.status("Looking", false),
                (_, Some(number)) => entry.status(format!("{number} of {count}"), false),
                _ => entry.status(count.to_string(), false),
            };
        }
        let entry = entry.build(&dark(cx), cx);
        let previous = self.flat(
            ("quick-find-previous", "pan-up"),
            ("Previous", Some("Shift+Enter")),
            cx,
            |view, w, cx| view.find_next(true, w, cx),
        );
        let next = self.flat(
            ("quick-find-next", "pan-down"),
            ("Next", Some("Enter")),
            cx,
            |view, w, cx| view.find_next(false, w, cx),
        );
        // As far from each side, unless it needs the room.
        let end = 16. + 44. + 8.;
        let start = if self.phone { 16. } else { end };
        Some(
            div()
                .absolute()
                .inset_0()
                .pl(px(start))
                .pr(px(end))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(FIELD))
                        .flex()
                        .child(entry),
                )
                .child(previous)
                .child(next)
                .into_any_element(),
        )
    }
    /// Escape in the field: empties it, and closes it once it's empty.
    pub(crate) fn escape_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.find.as_ref().map(|find| find.field.clone()) else {
            return;
        };
        if skaera::widgets::input::search::escape(&field, cx) {
            self.stop_find(w, cx);
        }
    }
}

//! A PDF's pages, one under another. Only those in view, and just beyond it,
//! are drawn and kept.
use jellyfiche_core::{
    find::Query,
    pdf::Pdf,
    pdf_links::{Leads, Link},
    pdf_text::{Area, Words},
};
use skaera::{MappedImagePool, Pixels, Point, RenderImage};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::Arc,
};

/// Between one page and the next.
const GAP: f32 = 12.;
/// The widest a page is, upright and lying down.
const UPRIGHT: f32 = 900.;
const LYING: f32 = 1240.;
/// How far past the view pages are drawn ahead, and kept, in views.
const AHEAD: f32 = 1.25;
const KEPT: f32 = 2.;

/// The room there is for the pages, in points, and the display's scale.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Room {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) scale: f32,
}

/// Where every page goes, from the top of the first.
#[derive(Default)]
pub(super) struct Places {
    room: Room,
    pub(super) zoom: f32,
    /// Each page's top, and where the last one ends.
    tops: Vec<f32>,
    widths: Vec<f32>,
}
impl Places {
    pub(super) fn new(sizes: &[(f32, f32)], room: Room, zoom: f32) -> Self {
        // One scale for them all, as they are on paper.
        let widest = sizes.iter().map(|size| size.0).fold(1., f32::max);
        let lying = sizes.iter().filter(|size| size.0 > size.1).count() * 2 > sizes.len();
        let side = if room.width < 600. { 8. } else { 20. };
        let most = if lying { LYING } else { UPRIGHT };
        let across = (room.width - 2. * side).min(most).max(1.) * zoom;
        // On whole pixels, or the letters blur.
        let snap = |edge: f32| (edge * room.scale).round().max(1.) / room.scale;
        let mut top = 0.;
        let (mut tops, mut widths) = (vec![], vec![]);
        for (width, height) in sizes {
            let shown = snap(across * width / widest);
            tops.push(top);
            widths.push(shown);
            top += snap(shown * height / width) + snap(GAP * zoom);
        }
        tops.push(top);
        Places {
            room,
            zoom,
            tops,
            widths,
        }
    }
    pub(super) fn height(&self) -> f32 {
        self.tops
            .last()
            .map_or(0., |end| (end - GAP * self.zoom).max(0.))
    }
    pub(super) fn width(&self, page: usize) -> f32 {
        self.widths[page]
    }
    /// The widest page's width.
    pub(super) fn across(&self) -> f32 {
        self.widths.iter().copied().fold(0., f32::max)
    }
    pub(super) fn top(&self, page: usize) -> f32 {
        self.tops[page]
    }
    pub(super) fn tall(&self, page: usize) -> f32 {
        self.tops[page + 1] - self.tops[page] - GAP * self.zoom
    }
    fn pixels(&self, page: usize) -> u32 {
        (self.widths[page] * self.room.scale).round() as u32
    }
    /// The page at a height, or the nearest.
    pub(super) fn at(&self, y: f32) -> usize {
        let after = self.tops.partition_point(|top| *top <= y);
        after
            .saturating_sub(1)
            .min(self.widths.len().saturating_sub(1))
    }
    /// How far down a page goes on being the nearest.
    pub(super) fn reach(&self, page: usize) -> Range<f32> {
        let last = page + 1 >= self.widths.len();
        let from = if page == 0 { f32::MIN } else { self.tops[page] };
        from..if last { f32::MAX } else { self.tops[page + 1] }
    }
    /// The pages between two heights.
    pub(super) fn between(&self, from: f32, to: f32) -> Range<usize> {
        match self.widths.is_empty() {
            true => 0..0,
            false => self.at(from)..self.at(to) + 1,
        }
    }
}

type Wanted = Vec<(usize, u32)>;
/// A page's picture, cut across into strips: each goes to the graphics card as
/// it comes into view, where a whole page at once held up a frame.
pub(super) type Strips = Vec<Arc<RenderImage>>;
/// How tall a strip is, in pixels.
const STRIP: usize = 512;

/// A page that says fewer letters than this may be a scan.
const FEW: usize = 40;
/// How far from a word a finger may be held to choose it, in points.
const NEAR: f32 = 14.;

/// A place in a PDF's text: a page, and a place in its words.
pub(super) type Place = (usize, usize);
/// What a press chooses by: letters, or from the second and third, whole words
/// and lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum By {
    Letter,
    Word,
    Line,
}
impl By {
    pub(super) fn presses(count: usize) -> Self {
        match count {
            0 | 1 => By::Letter,
            2 => By::Word,
            _ => By::Line,
        }
    }
}

pub(crate) struct Leaves {
    sizes: Arc<[(f32, f32)]>,
    pub(super) places: Places,
    /// The pages there are pictures of, and how wide each was drawn.
    pub(super) drawn: BTreeMap<usize, (u32, Strips)>,
    /// Those that can't be drawn.
    lost: BTreeSet<usize>,
    /// What the pages say that have been in view, or all of them once all's
    /// been chosen.
    words: BTreeMap<usize, Words>,
    links: BTreeMap<usize, Vec<Link>>,
    /// Those that say next to nothing, as a scan does, and haven't been read
    /// from their pictures yet.
    scans: BTreeSet<usize>,
    /// The text chosen, from the one place up to the other.
    chosen: Option<Range<Place>>,
    /// Where the press that chooses began, while it's held.
    held: Option<(By, Range<Place>)>,
    /// What a finger held still has chosen, to go on from as it moves.
    picked: Option<Range<Place>>,
    /// All of it is chosen, whether or not every page has been read.
    all: bool,
    /// Something's looked for in all of it, so every page is read.
    sought: bool,
    /// It's to be copied once they have.
    copies: bool,
    /// How far across they've been moved, zoomed in.
    pub(super) aside: f32,
    /// To whoever draws them, while the file's open.
    asks: Option<async_channel::Sender<Wanted>>,
    asked: Wanted,
    /// Made up from the folder's small picture of its first page, until the
    /// file is open.
    pub(super) sketch: bool,
    /// How far down the first page was in the sketch before this.
    pub(super) sketched: Option<f32>,
}
impl Leaves {
    pub(super) fn new(sizes: &[(f32, f32)]) -> Self {
        Leaves {
            sizes: sizes.into(),
            places: Places::default(),
            drawn: BTreeMap::new(),
            lost: BTreeSet::new(),
            words: BTreeMap::new(),
            links: BTreeMap::new(),
            scans: BTreeSet::new(),
            chosen: None,
            held: None,
            picked: None,
            all: false,
            sought: false,
            copies: false,
            aside: 0.,
            asks: None,
            asked: vec![],
            sketch: false,
            sketched: None,
        }
    }
    /// One page of this shape, for its small picture to be on.
    pub(super) fn sketch(shape: (f32, f32)) -> Self {
        Leaves {
            sketch: true,
            ..Leaves::new(&[shape])
        }
    }
    /// The file, opened, in the place of its sketch.
    pub(super) fn after(sizes: &[(f32, f32)], sketch: &Leaves, over: f32) -> Self {
        Leaves {
            sketched: sketch.sketch.then_some(over),
            // Asked for before it was open.
            sought: sketch.sought,
            ..Leaves::new(sizes)
        }
    }
    pub(super) fn count(&self) -> usize {
        self.sizes.len()
    }
    pub(super) fn is_open(&self) -> bool {
        self.asks.is_some()
    }
    pub(super) fn opened(&mut self, asks: async_channel::Sender<Wanted>) {
        (self.asks, self.asked) = (Some(asks), vec![]);
    }
    /// The page to read next: one that's drawn, or with all of it chosen or
    /// something looked for, any.
    pub(super) fn unread(&self) -> Option<usize> {
        let unread = |page: &usize| !self.words.contains_key(page);
        let drawn = self.drawn.keys().copied().find(unread);
        drawn.or_else(|| {
            let every = self.all || self.sought;
            (0..self.count()).filter(|_| every).find(unread)
        })
    }
    /// The scans among the pages there are pictures of, for when the file's
    /// opened again.
    pub(super) fn unread_scans(&self) -> Vec<usize> {
        let drawn = self.drawn.keys().copied();
        drawn.filter(|page| self.scans.contains(page)).collect()
    }
    /// The scans still to be read, for what's looked for in every page.
    pub(super) fn sought_scans(&self) -> Vec<usize> {
        let scans = self.scans.iter().copied();
        scans.filter(|_| self.sought).collect()
    }
    /// What a page says and links to, once it's known.
    pub(super) fn read(&mut self, page: usize, words: Words, links: Vec<Link>) {
        if self.words.contains_key(&page) {
            return;
        }
        if cfg!(not(target_os = "ios")) && words.len() < FEW {
            self.scans.insert(page);
        }
        self.words.insert(page, words);
        self.links.insert(page, links);
    }
    /// Whether a page is a scan to be read, and not long gone by.
    pub(super) fn is_unread_scan(&self, page: usize) -> bool {
        self.scans.contains(&page) && (self.sought || self.drawn.contains_key(&page))
    }
    /// What was read in a scan, or nothing if that failed.
    pub(super) fn read_scan(&mut self, page: usize, words: Words) {
        self.scans.remove(&page);
        // A page number, say, that was right as it was.
        if words.len() <= 2 * self.words.get(&page).map_or(0, Words::len) {
            return;
        }
        // What was chosen there is no longer in the same places.
        let there = |chosen: &Range<Place>| (chosen.start.0..=chosen.end.0).contains(&page);
        if !self.all && self.chosen.as_ref().is_some_and(there) {
            self.choose_none();
        }
        self.words.insert(page, words);
    }
    pub(super) fn says(&self, page: usize) -> bool {
        self.words.get(&page).is_some_and(|words| !words.is_empty())
    }
    /// How much larger a page is shown than it is, in points.
    fn scale(&self, page: usize) -> f32 {
        self.places.width(page) / self.sizes[page].0
    }
    /// Where a page's left is, from the window's.
    pub(super) fn left(&self, page: usize) -> f32 {
        let room = self.places.room;
        let left = (room.width - self.places.width(page)) / 2. + self.aside;
        (left * room.scale).round() / room.scale
    }
    /// What's at a point, from the first page's top and the window's left, by
    /// `by`: on the page with text nearest it.
    fn under(&self, at: Point<Pixels>, by: By) -> Option<Range<Place>> {
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        let here = self.places.at(y);
        let near = self.words.iter().filter(|(_, words)| !words.is_empty());
        let (page, words) = near.min_by_key(|(page, _)| page.abs_diff(here))?;
        let page = *page;
        let left = self.left(page);
        let scale = self.scale(page);
        // Past its end, or before its start, on another page.
        let (x, y) = ((x - left) / scale, (y - self.places.top(page)) / scale);
        let found = match by {
            _ if page < here => words.len()..words.len(),
            _ if page > here => 0..0,
            By::Letter => {
                let place = words.at(x, y);
                place..place
            }
            By::Word => words.word(x, y),
            By::Line => words.line(x, y),
        };
        Some((page, found.start)..(page, found.end))
    }
    /// All of it is chosen, and the pages that haven't been are read.
    pub(super) fn choose_all(&mut self) {
        let last = self.count().saturating_sub(1);
        (self.held, self.picked) = (None, None);
        (self.chosen, self.all) = (Some((0, 0)..(last, usize::MAX)), true);
        self.nudge();
    }
    /// Whoever draws them may be waiting to be asked for something.
    fn nudge(&self) {
        if let Some(asks) = &self.asks {
            let _ = asks.try_send(vec![]);
        }
    }
    /// Something's looked for in every page, or no longer is.
    pub(super) fn seek(&mut self, sought: bool) {
        self.sought = sought;
        self.nudge();
    }
    /// The pages whose words are known.
    pub(super) fn known(&self) -> impl Iterator<Item = usize> {
        self.words.keys().copied()
    }
    /// Every page has been read, scans too.
    pub(super) fn all_known(&self) -> bool {
        self.words.len() == self.count() && self.scans.is_empty()
    }
    pub(super) fn find(&self, page: usize, query: &Query) -> Vec<Range<usize>> {
        self.words
            .get(&page)
            .map_or(vec![], |words| words.find(query))
    }
    /// Where some letters of a page are, line by line, in points on screen
    /// from its top left.
    pub(super) fn areas(&self, page: usize, letters: Range<usize>) -> Vec<Area> {
        let scale = self.scale(page);
        let areas = self.words.get(&page).map(|words| words.areas(letters));
        let areas = areas.into_iter().flatten();
        areas.map(|area| area.scaled(scale)).collect()
    }
    pub(super) fn choose_none(&mut self) {
        (self.chosen, self.held, self.picked) = (None, None, None);
        (self.all, self.copies) = (false, false);
    }
    pub(super) fn is_chosen(&self) -> bool {
        self.chosen.is_some()
    }
    /// What's chosen, to copy it. With pages of it still to be read, None: it's
    /// `ready` once they have been.
    pub(super) fn copy(&mut self) -> Option<String> {
        self.copies = self.all && self.is_open() && self.unread().is_some();
        match self.copies {
            true => None,
            false => self.chosen_text(),
        }
    }
    /// What was to be copied, once it's all been read.
    pub(super) fn ready(&mut self) -> Option<String> {
        (self.copies && self.unread().is_none()).then(|| self.copy())?
    }
    /// A finger's held still: the word under it is chosen, or what's chosen
    /// there already stays. Whether there's a word there.
    pub(super) fn hold(&mut self, at: Point<Pixels>) -> bool {
        let page = self.places.at(f32::from(at.y));
        let Some(Range { start, end }) = self.under(at, By::Word).filter(|_| self.says(page))
        else {
            return false;
        };
        let scale = self.scale(page);
        let x = (f32::from(at.x) - self.left(page)) / scale;
        let y = (f32::from(at.y) - self.places.top(page)) / scale;
        let near = NEAR / scale;
        let on = |area: &Area| {
            (area.left - near..area.right + near).contains(&x)
                && (area.top - near..area.bottom + near).contains(&y)
        };
        if !self.words[&page].areas(start.1..end.1).iter().any(on) {
            return false;
        }
        let there = |chosen: &Range<Place>| chosen.start <= start && end <= chosen.end;
        if !self.chosen.as_ref().is_some_and(there) {
            self.choose_none();
            self.chosen = Some(start..end);
        }
        self.picked = self.chosen.clone();
        true
    }
    /// The finger that held still moves, or lifts: from here on it chooses as
    /// the pointer does. Whether there was one.
    pub(super) fn pick(&mut self) -> bool {
        let Some(picked) = self.picked.take() else {
            return false;
        };
        self.held = Some((By::Word, picked));
        true
    }
    /// A page's links, each where it is on screen from the page's top left.
    pub(super) fn links(&self, page: usize) -> impl Iterator<Item = (Area, &Leads)> {
        let scale = self.scale(page);
        let links = self.links.get(&page).into_iter().flatten();
        links.map(move |link| (link.area.scaled(scale), &link.leads))
    }
    /// The link at a point, as for `under`.
    pub(super) fn link(&self, at: Point<Pixels>) -> Option<&Leads> {
        let page = self.places.at(f32::from(at.y));
        let x = f32::from(at.x) - self.left(page);
        let y = f32::from(at.y) - self.places.top(page);
        let on = |area: &Area| {
            (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
        };
        // The last is over the others.
        let over = self.links(page).filter(|(area, _)| on(area)).last();
        over.map(|(_, leads)| leads)
    }
    /// How far down from the top of the first page a place on a page is.
    pub(super) fn place_of(&self, page: usize, down: Option<f32>) -> f32 {
        let page = page.min(self.count().saturating_sub(1));
        let down = down.unwrap_or(0.) * self.scale(page);
        self.places.top(page) + down.clamp(0., self.places.tall(page))
    }
    /// The pointer goes down. `extends` what's chosen, with Shift. Whether
    /// there's any text to choose.
    pub(super) fn press(&mut self, at: Point<Pixels>, by: By, extends: bool) -> bool {
        let Some(under) = self.under(at, by) else {
            return false;
        };
        let chosen = self.chosen.clone().filter(|_| extends);
        self.choose_none();
        match chosen {
            Some(chosen) => {
                // From whichever end is further.
                let from = match under.start < chosen.start {
                    true => chosen.end,
                    false => chosen.start,
                };
                self.held = Some((by, from..from));
                self.drag(at);
            }
            None => {
                self.chosen = Some(under.clone()).filter(|chosen| chosen.start != chosen.end);
                self.held = Some((by, under));
            }
        }
        true
    }
    /// It moves, held down: all from where it went down to here is chosen.
    pub(super) fn drag(&mut self, at: Point<Pixels>) {
        if let Some((by, from)) = &self.held
            && let Some(under) = self.under(at, *by)
        {
            let chosen = from.start.min(under.start)..from.end.max(under.end);
            self.chosen = Some(chosen).filter(|chosen| chosen.start != chosen.end);
        }
    }
    pub(super) fn is_held(&self) -> bool {
        self.held.is_some()
    }
    pub(super) fn release(&mut self) {
        self.held = None;
    }
    /// The letters chosen on a page.
    fn chosen_on(&self, page: usize) -> Option<(&Words, Range<usize>)> {
        let chosen = self.chosen.as_ref()?;
        let words = self.words.get(&page)?;
        let start = match page.cmp(&chosen.start.0) {
            Ordering::Less => return None,
            Ordering::Equal => chosen.start.1,
            Ordering::Greater => 0,
        };
        let end = match page.cmp(&chosen.end.0) {
            Ordering::Less => words.len(),
            Ordering::Equal => chosen.end.1.min(words.len()),
            Ordering::Greater => return None,
        };
        (start < end).then_some((words, start..end))
    }
    /// What's chosen on a page, line by line, in points on screen from its
    /// top left.
    pub(super) fn marks(&self, page: usize) -> Vec<Area> {
        let chosen = self.chosen_on(page);
        chosen.map_or(vec![], |(_, letters)| self.areas(page, letters))
    }
    pub(super) fn chosen_text(&self) -> Option<String> {
        let chosen = self.chosen.as_ref()?;
        let texts: Vec<_> = (chosen.start.0..=chosen.end.0)
            .filter_map(|page| self.chosen_on(page))
            .map(|(words, chosen)| words.text(chosen))
            .collect();
        Some(texts.join("\n")).filter(|text| !text.is_empty())
    }
    /// Lays the pages out for a room, if it's another than before.
    pub(super) fn fit(&mut self, room: Room, zoom: f32) {
        if self.places.room != room || self.places.zoom != zoom || self.places.widths.is_empty() {
            self.places = Places::new(&self.sizes, room, zoom);
        }
    }
    /// Asks for the pages at `from`, that far down, and gives back pictures
    /// of those long gone by.
    pub(super) fn look(&mut self, from: f32) -> Vec<Arc<RenderImage>> {
        let tall = self.places.room.height;
        let around = |views: f32| (from - tall * views, from + tall * (1. + views));
        let (start, end) = around(KEPT);
        let kept = self.places.between(start, end);
        let gone: Vec<usize> = self
            .drawn
            .keys()
            .copied()
            .filter(|page| !kept.contains(page))
            .collect();
        let gone = gone
            .into_iter()
            .filter_map(|page| Some(self.drawn.remove(&page)?.1))
            .flatten()
            .collect();
        let (start, end) = around(AHEAD);
        let mut wanted: Wanted = self
            .places
            .between(start, end)
            .map(|page| (page, self.places.pixels(page)))
            .filter(|(page, wide)| {
                !self.lost.contains(page)
                    && self.drawn.get(page).is_none_or(|(drawn, _)| drawn != wide)
            })
            .collect();
        // What's in the middle of the view first.
        let middle = self.places.at(from + tall / 2.);
        wanted.sort_by_key(|(page, _)| (page.abs_diff(middle), *page < middle));
        if let Some(asks) = &self.asks
            && wanted != self.asked
        {
            if !wanted.is_empty() {
                // Only the latest matters.
                let _ = asks.force_send(wanted.clone());
            }
            self.asked = wanted;
        }
        gone
    }
    /// A page has been drawn, or can't be. Gives back the picture it had.
    pub(super) fn turn_up(&mut self, page: usize, wide: u32, picture: Option<Strips>) -> Strips {
        match picture {
            Some(picture) => self
                .drawn
                .insert(page, (wide, picture))
                .map_or_else(Vec::new, |(_, old)| old),
            None => {
                self.lost.insert(page);
                vec![]
            }
        }
    }
    /// It's out of sight: the file's closed, and only the pages it was left
    /// at are kept, for coming back to.
    pub(super) fn rest(&mut self, from: f32) -> Vec<Arc<RenderImage>> {
        self.asks = None;
        let seen = self.places.between(from, from + self.places.room.height);
        let gone: Vec<usize> = self
            .drawn
            .keys()
            .copied()
            .filter(|page| !seen.contains(page))
            .collect();
        gone.into_iter()
            .filter_map(|page| Some(self.drawn.remove(&page)?.1))
            .flatten()
            .collect()
    }
}

/// A strip of BGRA in memory the graphics card draws from, put there now
/// rather than copied as it comes into view, which holds up a frame. None if
/// there's no such memory.
fn put_there(strip: &[u8], width: u32, tall: u32) -> Option<RenderImage> {
    let mut pool = MappedImagePool::new(width, tall)?;
    let mut there = pool.writer()?;
    let (to, _) = there.as_mut().as_chunks_mut::<4>();
    for (to, [blue, green, red, alpha]) in to.iter_mut().zip(strip.as_chunks::<4>().0) {
        *to = [*red, *green, *blue, *alpha];
    }
    Some(RenderImage::from_mapped_frame(there.into()))
}
/// Draws a page. It waits: keep it off the UI thread.
pub(super) fn draw(pdf: &mut Pdf, page: usize, wide: u32) -> Option<Strips> {
    #[cfg(not(target_os = "ios"))]
    let (width, pixels) = {
        let frame = pdf.draw(page, wide).ok()?;
        (frame.dimensions().0, frame.into_bgra8())
    };
    #[cfg(target_os = "ios")]
    let (width, pixels) = pdf.draw(page, wide).ok()?;
    let row = width as usize * 4;
    pixels
        .chunks(row * STRIP)
        .map(|strip| {
            let tall = (strip.len() / row) as u32;
            if let Some(there) = put_there(strip, width, tall) {
                return Some(Arc::new(there));
            }
            let pixels = image::RgbaImage::from_raw(width, tall, strip.to_vec())?;
            Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
        })
        .collect()
}
/// Where each strip of a page at `top`, `tall` on screen, begins and ends: on
/// whole pixels, so no line shows between two at any size.
pub(super) fn edges(strips: &[Arc<RenderImage>], top: f32, tall: f32, scale: f32) -> Vec<f32> {
    let heights = strips
        .iter()
        .map(|strip| i32::from(strip.size(0).height) as f32);
    let whole: f32 = heights.clone().sum();
    let snap = |edge: f32| (edge * scale).round() / scale;
    let mut so_far = 0.;
    std::iter::once(snap(top))
        .chain(heights.map(|height| {
            so_far += height;
            snap(top + tall * so_far / whole.max(1.))
        }))
        .collect()
}
/// How wide the first page is drawn in a room.
pub(super) fn first(sizes: &[(f32, f32)], room: Room) -> u32 {
    Places::new(sizes, room, 1.).pixels(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use skaera::px;
    const ROOM: Room = Room {
        width: 1000.,
        height: 650.,
        scale: 2.,
    };

    #[test]
    fn a_scan_is_read_once_and_only_while_its_about() {
        let words = |count: usize| {
            Words::new((0..count).map(|at| {
                let area = Area {
                    left: 10. * at as f32,
                    top: 0.,
                    right: 10. * at as f32 + 10.,
                    bottom: 20.,
                };
                (area, "a".to_owned())
            }))
        };
        let mut leaves = Leaves::new(&[(612., 792.); 3]);
        leaves.fit(ROOM, 1.);
        for page in 0..3 {
            leaves.turn_up(page, 100, Some(vec![]));
        }
        assert_eq!(leaves.unread(), Some(0));
        // One with text of its own, one with its number, and one with none.
        for (page, count) in [(0, 50), (1, 3), (2, 0)] {
            leaves.read(page, words(count), vec![]);
        }
        assert!(!leaves.is_unread_scan(0) && leaves.is_unread_scan(1));
        leaves.press(Point::default(), By::Line, false);
        assert_eq!(leaves.unread(), None);
        assert_eq!(leaves.unread_scans(), [1, 2], "opened again");
        // What was chosen on the first stays.
        let chosen = leaves.chosen_text();
        assert!(chosen.is_some());
        leaves.read_scan(1, words(60));
        assert!(leaves.says(1) && !leaves.is_unread_scan(1));
        assert_eq!(leaves.chosen_text(), chosen);
        // And its own few words, asked for again, don't take its place.
        leaves.read(1, words(3), vec![]);
        assert_eq!(leaves.words[&1].len(), 60);
        // Gone by, or failed.
        leaves.drawn.remove(&2);
        assert!(!leaves.is_unread_scan(2));
        leaves.read_scan(2, Words::default());
        assert!(!leaves.says(2) && leaves.unread_scans().is_empty());
    }

    #[test]
    fn text_is_chosen_across_pages_and_grows_with_them() {
        let page = |text: &str| {
            let found = text.chars().enumerate().map(|(at, letter)| {
                let left = 100. + 10. * at as f32;
                let (top, right, bottom) = (100., left + 10., 120.);
                let area = Area {
                    left,
                    top,
                    right,
                    bottom,
                };
                (area, letter.to_string())
            });
            Words::new(found)
        };
        let mut leaves = Leaves::new(&[(612., 792.); 3]);
        leaves.fit(ROOM, 1.);
        assert!(!leaves.press(Point::default(), By::Letter, false));
        for (at, text) in ["red fox", "ran on", "home"].into_iter().enumerate() {
            leaves.read(at, page(text), vec![]);
        }
        // The middle of a letter on a page, a little before or after.
        let at = |leaves: &Leaves, page: usize, letter: f32| {
            let scale = leaves.scale(page);
            skaera::point(
                px(leaves.left(page) + (100. + 10. * letter) * scale),
                px(leaves.places.top(page) + 110. * scale),
            )
        };
        let (from, to) = (at(&leaves, 0, 4.1), at(&leaves, 2, 1.9));
        assert!(leaves.press(from, By::Letter, false));
        assert_eq!(leaves.chosen_text(), None);
        leaves.drag(to);
        assert_eq!(leaves.chosen_text().as_deref(), Some("fox\nran on\nho"));
        // Back past where it began.
        let back = at(&leaves, 0, 0.1);
        leaves.drag(back);
        assert_eq!(leaves.chosen_text().as_deref(), Some("red "));
        leaves.release();
        let mark = leaves.marks(0)[0];
        assert!(leaves.marks(1).is_empty());

        // Two clicks take a word, three a line, and Shift goes on from it.
        let word = at(&leaves, 1, 5.);
        leaves.press(word, By::presses(2), false);
        assert_eq!(leaves.chosen_text().as_deref(), Some("on"));
        leaves.press(word, By::presses(3), false);
        assert_eq!(leaves.chosen_text().as_deref(), Some("ran on"));
        let end = at(&leaves, 2, 4.);
        leaves.press(end, By::Letter, true);
        assert_eq!(leaves.chosen_text().as_deref(), Some("ran on\nhome"));

        // Zoomed, it's the same text in the same place on the page.
        leaves.fit(ROOM, 2.);
        leaves.press(at(&leaves, 0, 0.1), By::Letter, false);
        leaves.drag(at(&leaves, 0, 3.9));
        assert_eq!(leaves.chosen_text().as_deref(), Some("red "));
        assert!((leaves.marks(0)[0].right - 2. * mark.right).abs() < 1.);

        // A finger held on a word takes it, and goes on from there.
        leaves.fit(ROOM, 1.);
        let far = skaera::point(px(leaves.left(1) + 5.), px(leaves.places.top(1) + 5.));
        assert!(!leaves.hold(far) && !leaves.pick());
        assert!(leaves.hold(at(&leaves, 0, 5.)) && !leaves.is_held());
        assert_eq!(leaves.chosen_text().as_deref(), Some("fox"));
        assert!(leaves.pick() && leaves.is_held());
        leaves.drag(at(&leaves, 1, 1.));
        assert_eq!(leaves.chosen_text().as_deref(), Some("fox\nran"));
        leaves.release();
        let chosen = leaves.chosen_text();
        // Held there again, it's for what can be done with it.
        assert!(leaves.hold(at(&leaves, 0, 6.)));
        assert_eq!(leaves.chosen_text(), chosen);
    }
    #[test]
    fn all_of_it_is_copied_once_its_all_been_read() {
        let letter = |text: &str| {
            let area = Area {
                left: 100.,
                top: 100.,
                right: 110.,
                bottom: 120.,
            };
            Words::new([(area, text.to_owned())])
        };
        let mut leaves = Leaves::new(&[(612., 792.); 3]);
        leaves.fit(ROOM, 1.);
        leaves.turn_up(1, 100, Some(vec![]));
        let (asks, asked) = async_channel::bounded(1);
        leaves.opened(asks);
        assert_eq!(leaves.unread(), Some(1));
        leaves.read(1, letter("b"), vec![]);
        assert_eq!(leaves.unread(), None, "the others haven't been in view");
        leaves.choose_all();
        assert!(asked.try_recv().is_ok(), "whoever reads them is woken");
        assert_eq!(leaves.marks(1).len(), 1);
        assert_eq!((leaves.copy(), leaves.ready()), (None, None));
        for (page, text) in [(0, "a"), (2, "c")] {
            assert_eq!(leaves.unread(), Some(page));
            leaves.read(page, letter(text), vec![]);
        }
        assert_eq!(leaves.ready().as_deref(), Some("a\nb\nc"));
        assert_eq!(leaves.ready(), None, "it's copied once");
        assert_eq!(leaves.copy().as_deref(), Some("a\nb\nc"));
        // A press lets it all go.
        leaves.press(Point::default(), By::Letter, false);
        assert!(!leaves.is_chosen() && !leaves.all);
    }
    #[test]
    fn links_are_where_the_page_is() {
        let area = Area {
            left: 50.,
            top: 60.,
            right: 150.,
            bottom: 80.,
        };
        let leads = Leads::Page(2, Some(100.));
        let link = Link {
            area,
            leads: leads.clone(),
        };
        let mut leaves = Leaves::new(&[(612., 792.); 3]);
        leaves.read(1, Words::default(), vec![link]);
        for zoom in [1., 2.] {
            leaves.fit(ROOM, zoom);
            let scale = leaves.scale(1);
            let at = |x: f32, y: f32| {
                let left = leaves.left(1) + x * scale;
                skaera::point(px(left), px(leaves.places.top(1) + y * scale))
            };
            assert_eq!(leaves.link(at(51., 61.)), Some(&leads));
            assert_eq!(leaves.link(at(49., 61.)), None);
            assert_eq!(leaves.link(at(51., 81.)), None);
            let place = leaves.place_of(2, Some(100.));
            assert!((place - leaves.places.top(2) - 100. * scale).abs() < 0.01);
            // Nowhere past the page, whatever the file says.
            assert!(leaves.place_of(0, Some(1e9)) < leaves.places.top(1));
        }
    }
    fn strip(tall: u32) -> Arc<RenderImage> {
        let pixels = image::RgbaImage::new(1, tall);
        Arc::new(RenderImage::new([image::Frame::new(pixels)]))
    }
    fn picture() -> Option<Strips> {
        Some(vec![strip(1)])
    }

    #[test]
    fn strips_meet_on_whole_pixels() {
        let strips = [strip(512), strip(512), strip(100)];
        assert_eq!(edges(&strips, 10., 562., 2.), [10., 266., 522., 572.]);
        // Shown at another size than it was drawn at.
        for edge in edges(&strips, 10.3, 333.3, 1.5) {
            let pixels = edge * 1.5;
            assert!((pixels - pixels.round()).abs() < 0.001, "{edge}");
        }
    }

    #[test]
    fn pages_share_a_scale_and_sit_on_whole_pixels() {
        let places = Places::new(&[(612., 792.), (306., 396.), (595.3, 841.9)], ROOM, 1.);
        assert_eq!(places.width(0), 900.);
        assert_eq!(places.width(1), 450.);
        for page in 0..3 {
            for edge in [places.top(page), places.width(page), places.tall(page)] {
                assert_eq!((edge * 2.).fract(), 0., "page {page}");
            }
        }
        assert_eq!(places.top(1), places.tall(0) + GAP);
        assert_eq!(places.height(), places.top(2) + places.tall(2));
        // On a phone, nearly the whole width.
        let phone = Room {
            width: 390.,
            ..ROOM
        };
        assert_eq!(Places::new(&[(612., 792.)], phone, 1.).width(0), 374.);
    }
    #[test]
    fn a_height_finds_its_page() {
        let places = Places::new(&[(900., 1000.); 3], ROOM, 1.);
        assert_eq!(places.at(-50.), 0);
        assert_eq!(places.at(999.), 0);
        assert_eq!(places.at(1012.), 1);
        assert_eq!(places.at(1e9), 2);
        assert_eq!(places.between(900., 1100.), 0..2);
    }
    #[test]
    fn only_pages_near_the_view_are_asked_for_and_kept() {
        let mut leaves = Leaves::new(&[(900., 1000.); 100]);
        leaves.fit(ROOM, 1.);
        let (asks, asked) = async_channel::bounded(1);
        leaves.opened(asks);
        assert!(leaves.look(0.).is_empty());
        let wanted = asked.try_recv().unwrap();
        assert_eq!(wanted, [(0, 1800), (1, 1800)]);
        for (page, wide) in wanted {
            leaves.turn_up(page, wide, picture());
        }
        // Nothing's missing, so nothing's asked for.
        leaves.look(0.);
        assert!(asked.try_recv().is_err());
        // Far away, those are given back.
        assert_eq!(leaves.look(50_000.).len(), 2);
        let wanted = asked.try_recv().unwrap();
        assert_eq!(wanted[0].0, leaves.places.at(50_325.));
        // One that can't be drawn isn't asked for again.
        leaves.turn_up(wanted[0].0, wanted[0].1, None);
        leaves.look(50_000.);
        assert!(
            asked
                .try_recv()
                .unwrap()
                .iter()
                .all(|(page, _)| *page != wanted[0].0)
        );
    }
    #[test]
    fn out_of_sight_it_keeps_only_what_was_in_view() {
        let mut leaves = Leaves::new(&[(900., 1000.); 9]);
        leaves.fit(ROOM, 1.);
        let (asks, _asked) = async_channel::bounded(1);
        leaves.opened(asks);
        for page in 0..4 {
            leaves.turn_up(page, 1800, picture());
        }
        assert_eq!(leaves.rest(1100.).len(), 3);
        assert_eq!(leaves.drawn.keys().collect::<Vec<_>>(), [&1]);
        assert!(!leaves.is_open());
    }
}

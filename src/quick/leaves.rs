//! A PDF's pages, one under another. Only those in view, and just beyond it,
//! are drawn and kept.
use jellyfiche_core::pdf::Pdf;
use skaera::RenderImage;
use std::{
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
const AHEAD: f32 = 0.75;
const KEPT: f32 = 1.5;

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
    /// Each page's top, and where the last one ends.
    tops: Vec<f32>,
    widths: Vec<f32>,
}
impl Places {
    pub(super) fn new(sizes: &[(f32, f32)], room: Room) -> Self {
        // One scale for them all, as they are on paper.
        let widest = sizes.iter().map(|size| size.0).fold(1., f32::max);
        let lying = sizes.iter().filter(|size| size.0 > size.1).count() * 2 > sizes.len();
        let side = if room.width < 600. { 8. } else { 20. };
        let most = if lying { LYING } else { UPRIGHT };
        let across = (room.width - 2. * side).min(most).max(1.);
        // On whole pixels, or the letters blur.
        let snap = |edge: f32| (edge * room.scale).round().max(1.) / room.scale;
        let mut top = 0.;
        let (mut tops, mut widths) = (vec![], vec![]);
        for (width, height) in sizes {
            let shown = snap(across * width / widest);
            tops.push(top);
            widths.push(shown);
            top += snap(shown * height / width) + snap(GAP);
        }
        tops.push(top);
        Places { room, tops, widths }
    }
    pub(super) fn height(&self) -> f32 {
        self.tops.last().map_or(0., |end| (end - GAP).max(0.))
    }
    pub(super) fn width(&self, page: usize) -> f32 {
        self.widths[page]
    }
    pub(super) fn top(&self, page: usize) -> f32 {
        self.tops[page]
    }
    pub(super) fn tall(&self, page: usize) -> f32 {
        self.tops[page + 1] - self.tops[page] - GAP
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
    /// The pages between two heights.
    pub(super) fn between(&self, from: f32, to: f32) -> Range<usize> {
        match self.widths.is_empty() {
            true => 0..0,
            false => self.at(from)..self.at(to) + 1,
        }
    }
}

type Wanted = Vec<(usize, u32)>;

pub(crate) struct Leaves {
    sizes: Arc<[(f32, f32)]>,
    pub(super) places: Places,
    /// The pages there are pictures of, and how wide each was drawn.
    pub(super) drawn: BTreeMap<usize, (u32, Arc<RenderImage>)>,
    /// Those that can't be drawn.
    lost: BTreeSet<usize>,
    /// To whoever draws them, while the file's open.
    asks: Option<async_channel::Sender<Wanted>>,
    asked: Wanted,
}
impl Leaves {
    pub(super) fn new(sizes: &[(f32, f32)]) -> Self {
        Leaves {
            sizes: sizes.into(),
            places: Places::default(),
            drawn: BTreeMap::new(),
            lost: BTreeSet::new(),
            asks: None,
            asked: vec![],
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
    /// Lays the pages out for a room, if it's another than before.
    pub(super) fn fit(&mut self, room: Room) {
        if self.places.room != room || self.places.widths.is_empty() {
            self.places = Places::new(&self.sizes, room);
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
    pub(super) fn turn_up(
        &mut self,
        page: usize,
        wide: u32,
        picture: Option<Arc<RenderImage>>,
    ) -> Option<Arc<RenderImage>> {
        match picture {
            Some(picture) => self.drawn.insert(page, (wide, picture)).map(|(_, old)| old),
            None => {
                self.lost.insert(page);
                None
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
            .collect()
    }
}

/// Draws a page. It waits: keep it off the UI thread.
pub(super) fn draw(pdf: &mut Pdf, page: usize, wide: u32) -> Option<Arc<RenderImage>> {
    let frame = pdf.draw(page, wide).ok()?;
    let (width, height) = frame.dimensions();
    let pixels = image::RgbaImage::from_raw(width, height, frame.into_bgra8())?;
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}
/// How wide the first page is drawn in a room.
pub(super) fn first(sizes: &[(f32, f32)], room: Room) -> u32 {
    Places::new(sizes, room).pixels(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: Room = Room {
        width: 1000.,
        height: 650.,
        scale: 2.,
    };

    fn picture() -> Option<Arc<RenderImage>> {
        let pixels = image::RgbaImage::new(1, 1);
        Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
    }

    #[test]
    fn pages_share_a_scale_and_sit_on_whole_pixels() {
        let places = Places::new(&[(612., 792.), (306., 396.), (595.3, 841.9)], ROOM);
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
        assert_eq!(Places::new(&[(612., 792.)], phone).width(0), 374.);
    }
    #[test]
    fn a_height_finds_its_page() {
        let places = Places::new(&[(900., 1000.); 3], ROOM);
        assert_eq!(places.at(-50.), 0);
        assert_eq!(places.at(999.), 0);
        assert_eq!(places.at(1012.), 1);
        assert_eq!(places.at(1e9), 2);
        assert_eq!(places.between(900., 1100.), 0..2);
    }
    #[test]
    fn only_pages_near_the_view_are_asked_for_and_kept() {
        let mut leaves = Leaves::new(&[(900., 1000.); 100]);
        leaves.fit(ROOM);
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
        leaves.fit(ROOM);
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

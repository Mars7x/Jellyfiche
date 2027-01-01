//! The text on a PDF's page: every letter, and where it is, so it can be
//! chosen with the pointer and copied.
use crate::find::Query;
use hayro::{
    hayro_interpret::{
        BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
        InterpreterCache, InterpreterSettings, SoftMask,
        font::{Glyph, GlyphRun},
        hayro_cmap::BfString,
        interpret_page,
    },
    hayro_syntax::page::Page,
    kurbo::{BezPath, Rect},
};
use std::ops::Range;

/// More letters than any real page has.
const LETTERS: usize = 200_000;
/// How long one letter's text may be: a ligature's is a few.
const LONGEST: usize = 32;
/// How far a letter reaches above its baseline and below it, of its size.
const ABOVE: f64 = 800.;
const BELOW: f64 = -200.;
/// Letters further apart than this, of their height, have a space between.
const SPACE: f32 = 0.17;

/// What one letter covers, in points from the page's top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}
impl Area {
    fn height(&self) -> f32 {
        self.bottom - self.top
    }
    /// The same area on a page shown `times` as large.
    pub fn scaled(self, times: f32) -> Area {
        Area {
            left: self.left * times,
            top: self.top * times,
            right: self.right * times,
            bottom: self.bottom * times,
        }
    }
    fn over(self, other: Area) -> Area {
        Area {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// A page's letters, in the order they're read, and its lines.
///
/// A place in it is a number from 0 to `len()`: before that letter, or after
/// the last.
#[derive(Debug, Default, PartialEq)]
pub struct Words {
    text: String,
    letters: Vec<Letter>,
    lines: Vec<Range<usize>>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Letter {
    area: Area,
    /// Where its text ends.
    end: usize,
}

impl Words {
    /// From each letter's place and text, in the order they're read.
    pub fn new(found: impl IntoIterator<Item = (Area, String)>) -> Self {
        let mut words = Words::default();
        for (area, text) in found {
            // Shown twice in one place to look bold, it's one letter.
            if let Some(last) = words.letters.last()
                && words.text_of(words.letters.len() - 1) == text
                && (last.area.left - area.left).abs() < area.height() * 0.1
                && (last.area.top - area.top).abs() < area.height() * 0.1
            {
                continue;
            }
            let at = words.letters.len();
            match words.lines.last_mut() {
                Some(line) if on(words.letters[at - 1].area, area) => line.end = at + 1,
                _ => words.lines.push(at..at + 1),
            }
            words.text.push_str(&text);
            let end = words.text.len();
            words.letters.push(Letter { area, end });
        }
        words
    }
    pub fn len(&self) -> usize {
        self.letters.len()
    }
    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }
    fn text_of(&self, at: usize) -> &str {
        let start = at.checked_sub(1).map_or(0, |last| self.letters[last].end);
        &self.text[start..self.letters[at].end]
    }
    fn area(&self, letters: Range<usize>) -> Option<Area> {
        let areas = self.letters[letters].iter().map(|letter| letter.area);
        areas.reduce(Area::over)
    }
    /// The line nearest a point: beside it before above or below it.
    fn nearest(&self, x: f32, y: f32) -> Option<&Range<usize>> {
        let off = |from: f32, to: f32, at: f32| (from - at).max(at - to).max(0.);
        self.lines.iter().min_by(|a, b| {
            let far = |line: &Range<usize>| {
                let area = self.area(line.clone()).expect("a line has letters");
                off(area.left, area.right, x) + 3. * off(area.top, area.bottom, y)
            };
            far(a).total_cmp(&far(b))
        })
    }
    /// The place nearest a point.
    pub fn at(&self, x: f32, y: f32) -> usize {
        let Some(line) = self.nearest(x, y) else {
            return 0;
        };
        let after = |at: &usize| {
            let area = self.letters[*at].area;
            x < (area.left + area.right) / 2.
        };
        line.clone().find(after).unwrap_or(line.end)
    }
    /// The word nearest a point: letters and digits, or one of anything else.
    pub fn word(&self, x: f32, y: f32) -> Range<usize> {
        let Some(line) = self.nearest(x, y).cloned() else {
            return 0..0;
        };
        let off = |at: &usize| {
            let area = self.letters[*at].area;
            (area.left - x).max(x - area.right).max(0.)
        };
        let of = |a: &usize, b: &usize| off(a).total_cmp(&off(b));
        // Between two words, it's the nearer one.
        let blank = |at: &usize| self.text_of(*at).trim().is_empty();
        let printed = line.clone().filter(|at| !blank(at)).min_by(of);
        let at = printed.unwrap_or(line.start);
        let wordy = |at: usize| self.text_of(at).chars().all(char::is_alphanumeric);
        let joined = |a: usize, b: usize| wordy(a) && wordy(b) && !self.apart(a, b);
        let mut word = at..at + 1;
        while word.start > line.start && joined(word.start - 1, word.start) {
            word.start -= 1;
        }
        while word.end < line.end && joined(word.end - 1, word.end) {
            word.end += 1;
        }
        word
    }
    /// The line nearest a point.
    pub fn line(&self, x: f32, y: f32) -> Range<usize> {
        self.nearest(x, y).cloned().unwrap_or(0..0)
    }
    /// What's covered by the letters `chosen`, line by line.
    pub fn areas(&self, chosen: Range<usize>) -> Vec<Area> {
        let shared = |line: &Range<usize>| {
            let part = line.start.max(chosen.start)..line.end.min(chosen.end);
            let across = self.area((part.start < part.end).then_some(part)?)?;
            // As tall as the line, whatever sizes its letters are.
            let line = self.area(line.clone())?;
            Some(Area {
                top: line.top,
                bottom: line.bottom,
                ..across
            })
        };
        self.lines.iter().filter_map(shared).collect()
    }
    fn apart(&self, a: usize, b: usize) -> bool {
        let (a, b) = (self.letters[a].area, self.letters[b].area);
        b.left - a.right > SPACE * a.height().min(b.height())
    }
    /// The text of the letters `chosen`, with the spaces and new lines that
    /// are only seen on the page.
    pub fn text(&self, chosen: Range<usize>) -> String {
        let mut text = String::new();
        for line in &self.lines {
            let part = line.start.max(chosen.start)..line.end.min(chosen.end);
            if part.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.truncate(text.trim_end().len());
                text.push('\n');
            }
            for at in part.clone() {
                let letter = self.text_of(at);
                if at > part.start
                    && self.apart(at - 1, at)
                    && !text.ends_with(char::is_whitespace)
                    && !letter.starts_with(char::is_whitespace)
                {
                    text.push(' ');
                }
                text.push_str(letter);
            }
        }
        text
    }

    /// Where `query` is among its letters, over the ends of lines too.
    pub fn find(&self, query: &Query) -> Vec<Range<usize>> {
        let letters = self.lines.iter().flat_map(move |line| {
            line.clone().flat_map(move |at| {
                let spaced = at == line.start || self.apart(at - 1, at);
                let space = spaced.then_some((at, ' ')).into_iter();
                space.chain(self.text_of(at).chars().map(move |letter| (at, letter)))
            })
        });
        let found = query.among(letters).into_iter();
        found.map(|(first, last)| first..last + 1).collect()
    }

    /// As the worker sends it.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![];
        for (at, letter) in self.letters.iter().enumerate() {
            let Area {
                left,
                top,
                right,
                bottom,
            } = letter.area;
            for edge in [left, top, right, bottom] {
                bytes.extend(edge.to_le_bytes());
            }
            let text = self.text_of(at);
            bytes.push(text.len() as u8);
            bytes.extend(text.as_bytes());
        }
        bytes
    }
    /// What the worker sent, if it makes sense.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn from_bytes(mut bytes: &[u8]) -> Option<Self> {
        let mut found = vec![];
        while !bytes.is_empty() {
            let (edges, rest) = bytes.split_first_chunk::<16>()?;
            let (four, _) = edges.as_chunks::<4>();
            let edge = |at: usize| f32::from_le_bytes(four[at]);
            let (length, rest) = rest.split_first()?;
            let (text, rest) = rest.split_at_checked((*length).into())?;
            let area = Area {
                left: edge(0),
                top: edge(1),
                right: edge(2),
                bottom: edge(3),
            };
            found.push((sound(area)?, std::str::from_utf8(text).ok()?.to_owned()));
            bytes = rest;
        }
        Some(Words::new(found))
    }
    /// The most bytes a page's text may take.
    #[cfg(not(target_os = "ios"))]
    pub(crate) const MOST: usize = LETTERS * (17 + LONGEST);
}
/// An area that can be laid out and drawn.
pub(crate) fn sound(area: Area) -> Option<Area> {
    let edges = [area.left, area.top, area.right, area.bottom];
    let sane = edges
        .iter()
        .all(|edge| edge.is_finite() && edge.abs() < 1e6);
    (sane && area.right >= area.left && area.bottom > area.top).then_some(area)
}
/// Whether a letter goes on with the line of the one before it.
fn on(last: Area, next: Area) -> bool {
    let tall = last.height().max(next.height());
    let middle = |area: Area| (area.top + area.bottom) / 2.;
    (middle(last) - middle(next)).abs() < tall * 0.5 && next.left > last.left - tall * 0.5
}

/// Reads the text on a page, whose top left is 0, 0.
pub(crate) fn read<'a>(
    page: &'a Page<'a>,
    cache: &InterpreterCache<'a>,
    settings: &InterpreterSettings,
) -> Words {
    use hayro::hayro_interpret::TransformExt;
    let (width, height) = page.render_dimensions();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0., 0., width.into(), height.into()),
        cache,
        page.xref(),
        settings.clone(),
    );
    let mut reader = Reader {
        room: Rect::new(0., 0., width.into(), height.into()),
        found: vec![],
    };
    interpret_page(page, &mut context, &mut reader);
    Words::new(reader.found)
}
struct Reader {
    room: Rect,
    found: Vec<(Area, String)>,
}
impl<'a> Device<'a> for Reader {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        // Filled and outlined, it comes twice.
        if matches!(mode, DrawMode::Stroke(_)) && !self.found.is_empty() {
            let again = run.glyphs().len();
            let first = run.glyphs().first().and_then(|glyph| text(glyph));
            let start = self.found.len().saturating_sub(again);
            if first.is_some() && self.found.get(start).map(|(_, text)| text) == first.as_ref() {
                return;
            }
        }
        for glyph in run.glyphs() {
            if self.found.len() >= LETTERS {
                return;
            }
            let Some(text) = text(glyph) else {
                continue;
            };
            let wide = match &**glyph {
                Glyph::Outline(outline) => outline.advance_width(),
                Glyph::Type3(drawn) => drawn.advance_width(),
            };
            let wide = f64::from(wide.unwrap_or(500.)).max(0.);
            let area = (props.transform * glyph.transform())
                .transform_rect_bbox(Rect::new(0., BELOW, wide, ABOVE));
            if !area.overlaps(self.room) {
                continue;
            }
            let area = sound(Area {
                left: area.x0 as f32,
                top: area.y0 as f32,
                right: area.x1 as f32,
                bottom: area.y1 as f32,
            });
            self.found.extend(area.map(|area| (area, text)));
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
/// What a letter says, if the file tells.
fn text(glyph: &Glyph<'_>) -> Option<String> {
    let mut text = match glyph.as_unicode()? {
        BfString::Char(one) => one.to_string(),
        BfString::String(text) => text,
    };
    text.retain(|c| !c.is_control() && c != '\u{ad}');
    (!text.is_empty() && text.len() <= LONGEST).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Letters 10 points wide and 20 tall, with a gap where there's a `_`,
    /// each line at its own place.
    fn words(lines: &[(f32, f32, &str)]) -> Words {
        let mut found = vec![];
        for (left, top, line) in lines {
            for (at, letter) in line.chars().enumerate() {
                let left = left + 10. * at as f32;
                let area = Area {
                    left,
                    top: *top,
                    right: left + 10.,
                    bottom: top + 20.,
                };
                if letter != '_' {
                    found.push((area, letter.to_string()));
                }
            }
        }
        Words::new(found)
    }

    #[test]
    fn spaces_and_lines_that_are_only_seen_are_copied() {
        let words = words(&[(0., 0., "Red_fox"), (0., 25., "ran on ")]);
        assert_eq!(words.text(0..words.len()), "Red fox\nran on ");
        assert_eq!(words.text(1..5), "ed fo");
        assert_eq!(words.text(3..3), "");
    }
    #[test]
    fn a_point_finds_the_nearest_place() {
        let words = words(&[(0., 0., "Red_fox"), (0., 25., "ran")]);
        assert_eq!(words.at(-50., 5.), 0);
        assert_eq!(words.at(12., 5.), 1);
        assert_eq!(words.at(18., 5.), 2);
        assert_eq!(words.at(500., 5.), 6);
        assert_eq!(words.at(500., 500.), 9);
        assert_eq!(Words::default().at(5., 5.), 0);
    }
    #[test]
    fn the_columns_of_a_page_are_apart() {
        let words = words(&[(0., 0., "one"), (0., 25., "two"), (100., 0., "six")]);
        assert_eq!(words.at(104., 24.), 6);
        assert_eq!(words.at(33., 24.), 6, "the end of \"two\"");
        assert_eq!(words.text(0..9), "one\ntwo\nsix");
    }
    #[test]
    fn a_word_and_a_line_are_whole() {
        let words = words(&[(0., 0., "Red_fox,"), (0., 25., "ran")]);
        assert_eq!(
            words.text(words.word(32., 10.)),
            "Red",
            "the gap's first half"
        );
        assert_eq!(words.text(words.word(38., 10.)), "fox");
        assert_eq!(words.text(words.word(55., 10.)), "fox");
        assert_eq!(words.text(words.word(75., 10.)), ",");
        assert_eq!(words.text(words.line(55., 10.)), "Red fox,");
        assert_eq!(Words::default().word(5., 5.), 0..0);
    }
    #[test]
    fn whats_chosen_is_covered_line_by_line() {
        let words = words(&[(0., 0., "Red"), (0., 25., "ran")]);
        let areas = words.areas(1..4);
        assert_eq!(areas.len(), 2);
        assert_eq!((areas[0].left, areas[0].right), (10., 30.));
        assert_eq!((areas[1].left, areas[1].right), (0., 10.));
        assert_eq!(words.areas(2..2), []);
    }
    #[test]
    fn a_letter_drawn_twice_to_look_bold_is_one() {
        assert_eq!(words(&[(0., 0., "a"), (0.5, 0., "a")]).text(0..1), "a");
        assert_eq!(words(&[(0., 0., "a"), (0.5, 0., "a")]).len(), 1);
        assert_eq!(words(&[(0., 0., "aa")]).len(), 2);
    }
    #[test]
    fn only_what_makes_sense_is_taken_from_the_worker() {
        let words = words(&[(0., 0., "Red_fox"), (0., 25., "é")]);
        let bytes = words.to_bytes();
        assert_eq!(Words::from_bytes(&bytes).as_ref(), Some(&words));
        for cut in 1..bytes.len() {
            // Whole letters fewer, or nothing.
            let less = Words::from_bytes(&bytes[..cut]);
            assert!(less.is_none_or(|less| less.len() < words.len()));
        }
        let mut wild = bytes.clone();
        wild[..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(Words::from_bytes(&wild), None);
    }
}

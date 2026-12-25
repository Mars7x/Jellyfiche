//! Text in a picture of a page, such as a scan: every letter, and where it is.
//!
//! PaddleOCR's PP-OCRv6 tiny models do it, run by `rten`: one finds the lines,
//! the other reads each. Both are part of the program, and nothing leaves the
//! computer. It takes a second or two a page, so it's done in a worker (`pdf`).
use crate::pdf_text::{Area, Words};
use rten::Model;
use rten_tensor::{NdTensor, Tensor, prelude::*};

/// As trained: their inputs' sizes, and what counts as a line.
const STEP: usize = 32;
const TALL: usize = 48;
const LIKELY: f32 = 0.2;
const SURE: f32 = 0.4;
const ROUND: f32 = 1.4;
/// A line read with less certainty is a stain or a drawing.
const READ: f32 = 0.6;
/// How long the longer side of the picture lines are found in is.
const FIND: f32 = 1600.;
/// More lines than any real page has, and the longest one, in pixels.
const LINES: usize = 1500;
const LONGEST: usize = 2048;

static FINDS: &[u8] = include_bytes!("../models/find.onnx");
static READS: &[u8] = include_bytes!("../models/read.onnx");
static LETTERS: &str = include_str!("../models/letters.txt");

/// A picture: blue, green, red and one more byte a pixel.
pub(crate) struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    pub pixels: &'a [u8],
}
impl Picture<'_> {
    /// A colour at a point between pixels, or nearest it, from 0 to 1.
    fn at(&self, x: f32, y: f32, colour: usize) -> f32 {
        let x = x.clamp(0., (self.width - 1) as f32);
        let y = y.clamp(0., (self.height - 1) as f32);
        let (left, top) = (x as usize, y as usize);
        let right = (left + 1).min(self.width - 1);
        let bottom = (top + 1).min(self.height - 1);
        let (across, down) = (x - left as f32, y - top as f32);
        let of = |x: usize, y: usize| f32::from(self.pixels[(y * self.width + x) * 4 + colour]);
        let above = of(left, top) * (1. - across) + of(right, top) * across;
        let below = of(left, bottom) * (1. - across) + of(right, bottom) * across;
        (above * (1. - down) + below * down) / 255.
    }
}

type Failed = Box<dyn std::error::Error + Send + Sync>;

/// Both models, once they've been needed.
#[derive(Default)]
pub(crate) struct Reader(Option<(Model, Model)>);

/// What a model makes of a picture whose colours are `of` (colour, y, x), and
/// how long that is each way.
fn run(
    model: &Model,
    (height, width): (usize, usize),
    of: impl Fn(usize, usize, usize) -> f32,
) -> Result<(Vec<usize>, Vec<f32>), Failed> {
    let mut colours = Vec::with_capacity(3 * height * width);
    for colour in 0..3 {
        for y in 0..height {
            colours.extend((0..width).map(|x| of(colour, y, x)));
        }
    }
    let input = NdTensor::from_data([1, 3, height, width], colours);
    let answer: Tensor<f32> = model.run_one(input.into(), None)?.try_into()?;
    Ok((answer.shape().to_vec(), answer.to_vec()))
}

/// A line of text: its middle, how it leans, and how far it reaches from its
/// middle along and across.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    x: f32,
    y: f32,
    lean: f32,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}
impl Line {
    fn wide(&self) -> f32 {
        self.right - self.left
    }
    fn tall(&self) -> f32 {
        self.bottom - self.top
    }
    /// A point along it and across it, on the page.
    fn on_page(&self, along: f32, across: f32) -> (f32, f32) {
        let (sin, cos) = self.lean.sin_cos();
        (
            self.x + along * cos - across * sin,
            self.y + along * sin + across * cos,
        )
    }
    /// From one that's all of the model's marks, as large as the letters.
    fn round(marks: &[(f32, f32)]) -> Option<Self> {
        let count = marks.len() as f32;
        let sum = marks
            .iter()
            .fold((0., 0.), |sum, at| (sum.0 + at.0, sum.1 + at.1));
        let (x, y) = (sum.0 / count, sum.1 / count);
        let (mut flat, mut slant) = (0., 0.);
        for at in marks {
            flat += (at.0 - x).powi(2);
            slant += (at.0 - x) * (at.1 - y);
        }
        let reach = |lean: f32| {
            let (sin, cos) = lean.sin_cos();
            let start = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
            marks.iter().fold(start, |[l, r, t, b], at| {
                let (dx, dy) = (at.0 - x, at.1 - y);
                let (along, across) = (dx * cos + dy * sin, dy * cos - dx * sin);
                [
                    l.min(along - 0.5),
                    r.max(along + 0.5),
                    t.min(across - 0.5),
                    b.max(across + 0.5),
                ]
            })
        };
        let level = reach(0.);
        // Only a long one says how it leans.
        let long = level[1] - level[0] > 3. * (level[3] - level[2]);
        let lean = if long { (slant / flat).atan() } else { 0. };
        let [left, right, top, bottom] = reach(lean);
        let (wide, tall) = (right - left, bottom - top);
        // Upright text isn't read.
        if tall > 2.5 * wide {
            return None;
        }
        // The marks are in from the letters' edges.
        let out = wide * tall * ROUND / (2. * (wide + tall));
        Some(Line {
            x,
            y,
            lean,
            left: left - out,
            right: right + out,
            top: top - out,
            bottom: bottom + out,
        })
    }
}

/// The lines in what the first model said: how likely each point is in one.
fn lines(likely: &[f32], width: usize) -> Vec<Line> {
    let height = likely.len() / width;
    let mut seen = vec![false; likely.len()];
    let mut found = vec![];
    for start in 0..likely.len() {
        if seen[start] || likely[start] <= LIKELY {
            continue;
        }
        seen[start] = true;
        let (mut next, mut marks, mut sum) = (vec![start], vec![], 0.);
        while let Some(at) = next.pop() {
            let (x, y) = (at % width, at / width);
            marks.push((x as f32 + 0.5, y as f32 + 0.5));
            sum += likely[at];
            for y in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for x in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let at = y * width + x;
                    if !seen[at] && likely[at] > LIKELY {
                        seen[at] = true;
                        next.push(at);
                    }
                }
            }
        }
        if marks.len() >= 12 && sum / marks.len() as f32 >= SURE {
            found.extend(Line::round(&marks));
        }
        if found.len() == LINES {
            break;
        }
    }
    found
}

/// Puts lines in the order they're read: a column at a time where there are
/// columns, else from the top.
fn in_order(lines: Vec<Line>) -> Vec<Line> {
    // A page scanned askew has every line lean as much.
    let mut leans: Vec<f32> = lines.iter().map(|line| line.lean).collect();
    leans.retain(|lean| *lean != 0.);
    leans.sort_by(f32::total_cmp);
    let (sin, cos) = leans.get(leans.len() / 2).copied().unwrap_or(0.).sin_cos();
    let straight = |line: Line| {
        let (x, y) = (line.x * cos + line.y * sin, line.y * cos - line.x * sin);
        // Without the room round the letters, or lines one below the other
        // would overlap.
        let room = line.tall() * 0.2;
        Place {
            left: x + line.left,
            right: x + line.right,
            top: y + line.top + room,
            bottom: y + line.bottom - room,
            line,
        }
    };
    let mut places: Vec<_> = lines.into_iter().map(straight).collect();
    order(&mut places, 0);
    places.into_iter().map(|place| place.line).collect()
}
#[derive(Clone, Copy)]
struct Place {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    line: Line,
}
/// How many lines a column has, at least: two short ones side by side are a row.
const COLUMN: usize = 4;
fn order(places: &mut [Place], deep: usize) {
    if places.len() < 2 {
        return;
    }
    // More than this many columns in columns is no page.
    if places.len() >= 2 * COLUMN && deep < 64 {
        let tall = |place: &Place| place.bottom - place.top;
        let mean = places.iter().map(tall).sum::<f32>() / places.len() as f32;
        places.sort_by(|a, b| a.left.total_cmp(&b.left));
        if let Some(at) = gap(
            places,
            |place| (place.left, place.right),
            mean,
            |at| {
                let parts = [&places[..at], &places[at..]];
                parts.iter().all(|part| {
                    let wide: f32 = part.iter().map(|place| place.right - place.left).sum();
                    part.len() >= COLUMN && wide > 8. * mean * part.len() as f32
                })
            },
        ) {
            let (left, right) = places.split_at_mut(at);
            order(left, deep + 1);
            return order(right, deep + 1);
        }
        places.sort_by(|a, b| a.top.total_cmp(&b.top));
        if let Some(at) = gap(places, |place| (place.top, place.bottom), 0., |_| true) {
            let (above, below) = places.split_at_mut(at);
            order(above, deep + 1);
            return order(below, deep + 1);
        }
    }
    // Rows, each from the left.
    places.sort_by(|a, b| (a.top + a.bottom).total_cmp(&(b.top + b.bottom)));
    let mut start = 0;
    for at in 1..=places.len() {
        let on = places.get(at).is_some_and(|place| {
            let first = &places[start];
            place.top + place.bottom < 2. * first.bottom
        });
        if !on {
            places[start..at].sort_by(|a, b| a.left.total_cmp(&b.left));
            start = at;
        }
    }
}
/// The widest gap, over `least`, between places in order by where they begin:
/// the first after it.
fn gap(
    places: &[Place],
    side: impl Fn(&Place) -> (f32, f32),
    least: f32,
    fits: impl Fn(usize) -> bool,
) -> Option<usize> {
    let (mut end, mut widest) = (f32::MIN, None);
    for (at, place) in places.iter().enumerate() {
        let (from, to) = side(place);
        let gap = from - end;
        if at > 0 && gap > least && widest.is_none_or(|(most, _)| gap > most) && fits(at) {
            widest = Some((gap, at));
        }
        end = end.max(to);
    }
    Some(widest?.1)
}

/// The letters in what the second model said, each with how far along the line
/// its middle is, of `steps`, and how sure it was of them all. For each step
/// it's a number for every letter there is: 0 for none, and the last a space.
fn letters(said: &[f32], kinds: usize, known: &[&'static str]) -> (Vec<(f32, &'static str)>, f32) {
    let (mut found, mut sure): (Vec<(f32, &str)>, f32) = (vec![], 0.);
    let (mut last, mut began) = (0, 0);
    for (step, row) in said.chunks_exact(kinds).enumerate() {
        let of = |a: &(usize, &f32), b: &(usize, &f32)| a.1.total_cmp(b.1);
        let Some((kind, chance)) = row.iter().enumerate().max_by(of) else {
            break;
        };
        if kind != 0 && kind != last {
            began = step;
            found.push((0., known.get(kind - 1).copied().unwrap_or(" ")));
            sure += chance;
        }
        if kind != 0
            && let Some(letter) = found.last_mut()
        {
            letter.0 = (began + step + 1) as f32 / 2.;
        }
        last = kind;
    }
    let count = found.len().max(1) as f32;
    (found, sure / count)
}

impl Reader {
    /// The text in a picture, its places in the picture's pixels times
    /// `scale`.
    pub(crate) fn read(&mut self, picture: &Picture<'_>, scale: f32) -> Result<Words, Failed> {
        let (finds, reads) = match &mut self.0 {
            Some(models) => models,
            none => {
                // The worker has the one thread, and may start no more.
                let one = rayon::ThreadPoolBuilder::new().num_threads(1);
                let _ = one.use_current_thread().build_global();
                none.insert((
                    Model::load_static_slice(FINDS)?,
                    Model::load_static_slice(READS)?,
                ))
            }
        };
        let known: Vec<_> = LETTERS.lines().collect();
        let mut found = vec![];
        for line in in_order(find(finds, picture)?) {
            found.extend(letters_of(reads, picture, &line, &known)?);
        }
        let places = found.into_iter().map(|(area, letter)| {
            let area = Area {
                left: area.left * scale,
                top: area.top * scale,
                right: area.right * scale,
                bottom: area.bottom * scale,
            };
            (area, letter.to_owned())
        });
        Ok(Words::new(places))
    }
}

/// Where the lines are, in the picture's pixels.
fn find(model: &Model, picture: &Picture<'_>) -> Result<Vec<Line>, Failed> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
    let longer = picture.width.max(picture.height) as f32;
    let shrink = (longer / FIND).max(1.);
    let steps = |side: usize| ((side as f32 / shrink) as usize).div_ceil(STEP).max(1) * STEP;
    let size = (steps(picture.height), steps(picture.width));
    // Four points of each, so thin strokes aren't lost between.
    let near = [-0.25, 0.25];
    let (_, likely) = run(model, size, |colour, y, x| {
        let at = |along: usize, by: f32| (along as f32 + 0.5 + by) * shrink - 0.5;
        let mut sum = 0.;
        for down in near {
            for across in near {
                sum += picture.at(at(x, across), at(y, down), colour);
            }
        }
        (sum / 4. - MEAN[colour]) / SPREAD[colour]
    })?;
    let mut lines = lines(&likely, size.1);
    for line in &mut lines {
        line.x *= shrink;
        line.y *= shrink;
        line.left *= shrink;
        line.right *= shrink;
        line.top *= shrink;
        line.bottom *= shrink;
    }
    Ok(lines)
}

/// What a line says, letter by letter.
fn letters_of(
    model: &Model,
    picture: &Picture<'_>,
    line: &Line,
    known: &[&'static str],
) -> Result<Vec<(Area, &'static str)>, Failed> {
    let used = (TALL as f32 * line.wide() / line.tall()).min(LONGEST as f32);
    let width = (used as usize + 1).div_ceil(STEP) * STEP;
    let (shape, said) = run(model, (TALL, width), |colour, y, x| {
        if x as f32 >= used {
            return 0.;
        }
        let along = line.left + (x as f32 + 0.5) / used * line.wide();
        let across = line.top + (y as f32 + 0.5) / TALL as f32 * line.tall();
        let (x, y) = line.on_page(along, across);
        picture.at(x - 0.5, y - 0.5, colour) * 2. - 1.
    })?;
    let [_, steps, kinds] = shape[..] else {
        return Err("Not what this model says".into());
    };
    let (letters, sure) = letters(&said, kinds, known);
    if sure < READ {
        return Ok(vec![]);
    }
    let along = |step: f32| {
        let share = step / steps as f32 * width as f32 / used;
        line.left + share.min(1.) * line.wide()
    };
    // The room round the letters isn't theirs.
    let room = line.tall() * 0.12;
    let half = line.tall() / 2. - room;
    let (first, last) = (line.left + room, line.right - room);
    let places = letters.iter().enumerate().map(|(at, (step, letter))| {
        let middle = along(*step);
        // Each reaches half way to the next.
        let beside = |other: Option<&(f32, &str)>| Some((middle + along(other?.0)) / 2.);
        let before = at.checked_sub(1).and_then(|at| letters.get(at));
        let left = beside(before).unwrap_or(first).min(middle);
        let right = beside(letters.get(at + 1)).unwrap_or(last).max(middle);
        let (x, y) = line.on_page((left + right) / 2., (line.top + line.bottom) / 2.);
        let area = Area {
            left: x - (right - left) / 2.,
            right: x + (right - left) / 2.,
            top: y - half,
            bottom: y + half,
        };
        (area, *letter)
    });
    Ok(places.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(left: f32, top: f32, wide: f32) -> Line {
        Line {
            x: left + wide / 2.,
            y: top + 10.,
            lean: 0.,
            left: -wide / 2.,
            right: wide / 2.,
            top: -10.,
            bottom: 10.,
        }
    }
    fn tops(lines: Vec<Line>) -> Vec<(f32, f32)> {
        let lines = in_order(lines).into_iter();
        lines
            .map(|line| (line.x + line.left, line.y - 10.))
            .collect()
    }

    #[test]
    fn columns_are_read_one_after_the_other() {
        let mut lines = vec![line(0., 0., 620.)];
        for row in 0..5 {
            let top = 40. + 25. * row as f32;
            lines.push(line(320., top, 300.));
            lines.push(line(0., top, 300.));
        }
        let tops = tops(lines);
        assert_eq!(tops[0], (0., 0.), "the title over both");
        assert!(tops[1..6].iter().all(|at| at.0 == 0.));
        assert!(tops[6..].iter().all(|at| at.0 == 320.));
        assert!(tops[1..6].is_sorted_by(|a, b| a.1 < b.1));
    }
    #[test]
    fn a_form_is_read_row_by_row() {
        let mut lines = vec![];
        for row in 0..5 {
            let top = 25. * row as f32;
            lines.push(line(200., top + 2., 60.));
            lines.push(line(0., top, 80.));
        }
        let tops = tops(lines);
        let lefts: Vec<f32> = tops.iter().map(|at| at.0).collect();
        assert_eq!(lefts, [0., 200.].repeat(5));
    }
    #[test]
    fn a_line_is_found_where_it_leans() {
        // 200 across and 11 tall, down by one in twenty.
        let (width, height) = (240, 60);
        let mut likely = vec![0.; width * height];
        for x in 20..220 {
            let top = 20 + (x - 20) / 20;
            for y in top..top + 11 {
                likely[y * width + x] = 0.9;
            }
        }
        // And a speck.
        likely[5] = 0.9;
        let found = lines(&likely, width);
        assert_eq!(found.len(), 1);
        let line = found[0];
        assert!((line.lean - 0.05).abs() < 0.005, "{line:?}");
        assert!((line.x - 120.).abs() < 1.);
        assert!((14. ..32.).contains(&line.tall()), "{line:?}");
    }
    #[test]
    fn a_letter_held_is_one_and_twice_is_two() {
        // Nothing, "a" twice, nothing, "a", "b", a space.
        let said: Vec<f32> = [0, 1, 1, 0, 1, 2, 3]
            .into_iter()
            .flat_map(|kind| (0..4).map(move |at| if at == kind { 0.9 } else { 0. }))
            .collect();
        let (letters, sure) = letters(&said, 4, &["a", "b"]);
        assert_eq!(letters, [(2., "a"), (4.5, "a"), (5.5, "b"), (6.5, " ")]);
        assert!((sure - 0.9).abs() < 0.001);
    }
    #[test]
    fn there_are_as_many_letters_as_the_model_knows() {
        assert_eq!(LETTERS.lines().count(), 6904);
        assert!(LETTERS.lines().all(|letter| letter.chars().count() == 1));
    }
}

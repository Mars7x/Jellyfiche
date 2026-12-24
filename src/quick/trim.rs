//! Where the two ends of a trimmed video are, and how a finger moves them.
//! The bar under them shows the whole video; an end held still spreads out
//! the frames round it, so that a finger can stop on the one it wants.
use super::scrub;
use jellyfiche_player::strip::{Small, Strip, Want};
use skaera::{RenderImage, widgets::motion::Fade};
use std::{collections::BTreeMap, sync::Arc, time::Duration, time::Instant};

/// How many frames the bar shows once spread out.
const SPREAD: i64 = 120;
/// An end that rests this long is spread out round.
pub(super) const RESTED: Duration = Duration::from_millis(380);
/// A finger that goes no further than this rests, in points.
const RESTS: f32 = 3.;
/// This near an end of the bar, a finger takes the frames along.
const EDGE: f32 = 22.;
/// A finger this near an end of the video's part has it, in points.
const REACH: f32 = 24.;
/// A small picture's width on the bar, in points, and its size in pixels.
const CELL: f32 = 34.;
const CELL_SIZE: (u32, u32) = (68, 84);
/// The pictures over the two ends, in pixels.
const END_SIZE: (u32, u32) = (168, 122);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    From,
    Until,
    /// Neither: where it plays.
    Head,
}
pub(super) struct Held {
    pub(super) end: End,
    /// From the finger to what it holds.
    off: f32,
    x: f32,
    /// Where it last came to rest, and when.
    rest: (f32, Instant),
    /// When the frames were last taken along.
    along: Instant,
}

pub(super) struct Trim {
    frame: f64,
    frames: i64,
    /// The first frame kept, and the one after the last.
    pub(super) from: i64,
    pub(super) until: i64,
    pub(super) held: Option<Held>,
    /// What the bar shows once spread: its start and length, in seconds.
    near: (f64, f64),
    pub(super) spread: Fade,
    /// How far each end's picture has grown, as it does while held.
    pub(super) grown: [Fade; 2],
    pub(super) small: BTreeMap<Want, Arc<RenderImage>>,
    /// The picture over each end, and the frame it's of.
    pub(super) ends: [Option<(i64, Arc<RenderImage>)>; 2],
}

/// A small picture on the bar: from where to where, in points, and its time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cell {
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) at: f64,
}

impl Trim {
    pub(super) fn new(length: f64, frame: f64) -> Self {
        let frames = ((length / frame - 0.01).ceil() as i64).max(1);
        let quick = Fade::new(skaera::widgets::motion::QUICK, 0.);
        Trim {
            frame,
            frames,
            from: 0,
            until: frames,
            held: None,
            near: (0., length),
            spread: Fade::new(skaera::widgets::motion::MOVE, 0.),
            grown: [quick; 2],
            small: BTreeMap::new(),
            ends: [None, None],
        }
    }
    fn length(&self) -> f64 {
        self.frames as f64 * self.frame
    }
    pub(super) fn changed(&self) -> bool {
        (self.from, self.until) != (0, self.frames)
    }
    pub(super) fn reset(&mut self) {
        (self.from, self.until) = (0, self.frames);
    }
    /// The part kept, in seconds.
    pub(super) fn part(&self) -> (f64, f64) {
        (
            self.from as f64 * self.frame,
            self.until as f64 * self.frame,
        )
    }
    /// The frame an end shows: its first, or its last.
    pub(super) fn frame_of(&self, end: End) -> i64 {
        match end {
            End::Until => self.until - 1,
            _ => self.from,
        }
    }
    pub(super) fn time_of(&self, end: End) -> f64 {
        self.frame_of(end) as f64 * self.frame
    }
    pub(super) fn said(&self, end: End) -> String {
        scrub::clock(self.time_of(end), self.frame, true)
    }

    /// What the bar shows now: its start and its length, in seconds.
    pub(super) fn window(&self) -> (f64, f64) {
        let share = f64::from(self.spread.sample().0);
        let (start, span) = self.near;
        let whole = self.length();
        (start * share, whole + (span - whole) * share)
    }
    /// Where a time is on a bar this wide.
    pub(super) fn place(&self, at: f64, width: f32) -> f32 {
        let (start, span) = self.window();
        ((at - start) / span) as f32 * width
    }
    fn time(&self, x: f32, width: f32) -> f64 {
        let (start, span) = self.window();
        start + f64::from(x / width) * span
    }

    /// A finger comes down at `x`. What it has.
    pub(super) fn press(&mut self, x: f32, width: f32, now: Instant) -> End {
        let (from, until) = self.part();
        let ends = [(End::From, from), (End::Until, until)];
        let held = ends
            .map(|(end, at)| (end, x - self.place(at, width)))
            .into_iter()
            // Between two close together, the nearer; past both, the outer.
            .filter(|(_, off)| off.abs() <= REACH)
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap_or((End::Head, 0.));
        self.held = Some(Held {
            end: held.0,
            off: held.1,
            x,
            rest: (x, now),
            along: now,
        });
        held.0
    }
    /// It moves to `x`. The time it then has hold of.
    pub(super) fn drag(&mut self, x: f32, width: f32, now: Instant) -> Option<f64> {
        let held = self.held.as_mut()?;
        held.x = x;
        if (x - held.rest.0).abs() > RESTS {
            held.rest = (x, now);
        }
        let (end, to) = (held.end, x - held.off);
        let at = self.time(to, width);
        let on = (at / self.frame).round() as i64;
        Some(match end {
            End::From => {
                self.from = on.clamp(0, self.until - 1);
                self.time_of(End::From)
            }
            End::Until => {
                self.until = on.clamp(self.from + 1, self.frames);
                self.time_of(End::Until)
            }
            End::Head => {
                let on = (at / self.frame).floor() as i64;
                on.clamp(self.from, self.until - 1) as f64 * self.frame
            }
        })
    }
    /// An end goes by `frames`, or as many as there are. The time it's at.
    pub(super) fn step(&mut self, end: End, frames: i64) -> f64 {
        match end {
            End::Until => self.until = (self.until + frames).clamp(self.from + 1, self.frames),
            _ => self.from = (self.from + frames).clamp(0, self.until - 1),
        }
        self.time_of(end)
    }
    /// An end is held and has rested: its frames are spread out. How long
    /// until then, if it may come to it.
    pub(super) fn rest(&mut self, width: f32, now: Instant, animate: bool) -> Option<Duration> {
        let held = self.held.as_ref().filter(|held| held.end != End::Head)?;
        if self.spread.to() > 0. {
            return None;
        }
        let rested = now.saturating_duration_since(held.rest.1);
        if rested < RESTED {
            return Some(RESTED - rested);
        }
        let at = match held.end {
            End::Until => self.part().1,
            _ => self.part().0,
        };
        // What's under the finger stays there.
        let share = f64::from(self.place(at, width) / width);
        let span = (SPREAD as f64 * self.frame).min(self.length());
        self.near = (at - share * span, span);
        self.spread.head_for(1., animate);
        None
    }
    /// Near an end of the bar, spread out, the frames come along under the
    /// finger. Whether they do.
    pub(super) fn along(&mut self, width: f32, now: Instant) -> bool {
        let length = self.length();
        let spread = self.spread.to() > 0.;
        let Some(held) = self.held.as_mut().filter(|_| spread) else {
            return false;
        };
        let took = now.saturating_duration_since(held.along).as_secs_f64();
        held.along = now;
        let past = match held.x {
            x if x < EDGE => x - EDGE,
            x if x > width - EDGE => x - (width - EDGE),
            _ => return false,
        };
        let speed = f64::from((past / EDGE).clamp(-2., 2.)) * self.near.1 * 0.7;
        let last = (length - self.near.1).max(0.);
        let start = (self.near.0 + speed * took.min(0.05)).clamp(0., last);
        let moved = start != self.near.0;
        self.near.0 = start;
        moved
    }
    pub(super) fn release(&mut self, animate: bool) -> Option<End> {
        self.spread.head_for(0., animate);
        Some(self.held.take()?.end)
    }

    /// The small pictures the bar has room for now, side by side.
    pub(super) fn cells(&self, width: f32) -> Vec<Cell> {
        let (start, span) = self.window();
        let count = (width / CELL).round().max(1.) as i64;
        let step = span / count as f64;
        // Each stays with its frame as they come along.
        let first = (start / step).floor() as i64;
        (first..=first + count)
            .map(|cell| Cell {
                left: ((cell as f64 * step - start) / span) as f32 * width,
                width: width / count as f32,
                at: (cell as f64 + 0.5) * step,
            })
            .filter(|cell| cell.left < width - 0.01 && cell.at < self.length())
            .collect()
    }
    /// The picture nearest a time, of those there are.
    pub(super) fn nearest(&self, at: f64) -> Option<Arc<RenderImage>> {
        let at = (at * 1e9) as i64;
        self.small
            .iter()
            .filter(|(want, _)| want.size == CELL_SIZE)
            .min_by_key(|(want, _)| (want.at - at).abs())
            .map(|(_, image)| image.clone())
    }
    fn want_of(&self, end: End) -> Want {
        Want {
            // Into the frame, as its start may be rounded to the one before.
            at: ((self.time_of(end) + self.frame / 4.) * 1e9) as i64,
            exact: true,
            size: END_SIZE,
        }
    }
    /// Asks for the pictures that are to be seen, and takes those there are.
    /// The ones no longer wanted are returned; and whether any are new.
    pub(super) fn gather(&mut self, strip: &Strip, width: f32) -> (Vec<Arc<RenderImage>>, bool) {
        let held = self.held.as_ref().map(|held| held.end);
        let mut wants: Vec<Want> = [End::From, End::Until]
            .into_iter()
            // The player shows the one that's held.
            .filter(|end| held != Some(*end))
            .map(|end| self.want_of(end))
            .collect();
        let of = |at: f64, exact| Want {
            at: (at * 1e9) as i64,
            exact,
            size: CELL_SIZE,
        };
        if self.spread.to() > 0. && !self.spread.sample().1 {
            wants.extend(self.cells(width).iter().map(|cell| of(cell.at, true)));
        }
        let count = (width / CELL).round().max(1.) as i64;
        let step = self.length() / count as f64;
        wants.extend((0..count).map(|cell| of((cell as f64 + 0.5) * step, false)));
        strip.want(wants.clone());
        let mut new = false;
        for want in &wants {
            if !self.small.contains_key(want)
                && let Some(image) = strip.wanted(want).and_then(|small| picture(&small))
            {
                self.small.insert(*want, image);
                new = true;
            }
        }
        for (at, end) in [End::From, End::Until].into_iter().enumerate() {
            let want = self.want_of(end);
            if let Some(image) = self.small.get(&want)
                && held != Some(end)
            {
                self.ends[at] = Some((self.frame_of(end), image.clone()));
            }
        }
        let shown: Vec<_> = self.ends.iter().flatten().map(|end| end.1.id).collect();
        let far: Vec<Want> = self
            .small
            .iter()
            .filter(|(want, image)| !wants.contains(want) && !shown.contains(&image.id))
            .map(|(want, _)| *want)
            .collect();
        let gone = far.iter().filter_map(|want| self.small.remove(want));
        let gone = gone.collect();
        (gone, new)
    }
}

pub(super) fn picture(small: &Small) -> Option<Arc<RenderImage>> {
    let pixels = image::RgbaImage::from_raw(small.width, small.height, small.pixels.clone())?;
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1. / 30.;
    const WIDE: f32 = 300.;
    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn an_end_goes_with_the_finger_from_frame_to_frame() {
        let (mut trim, start) = (Trim::new(60., FRAME), Instant::now());
        assert!(!trim.changed());
        // Taken a little to its side, it doesn't jump to the finger.
        assert_eq!(trim.press(8., WIDE, start), End::From);
        trim.drag(8., WIDE, start);
        assert_eq!(trim.from, 0);
        trim.drag(58., WIDE, start + ms(100));
        assert_eq!(trim.from, 300);
        assert_eq!(trim.said(End::From), "0:10.00");
        trim.release(false);
        // The other never comes before it, and one frame is left at least.
        assert_eq!(trim.press(300., WIDE, start), End::Until);
        trim.drag(10., WIDE, start + ms(200));
        assert_eq!((trim.from, trim.until), (300, 301));
        trim.release(false);
        trim.reset();
        assert!(!trim.changed());
    }
    #[test]
    fn held_still_its_frames_spread_out_where_it_is() {
        let (mut trim, start) = (Trim::new(60., FRAME), Instant::now());
        trim.press(0., WIDE, start);
        trim.drag(150., WIDE, start + ms(100));
        assert_eq!(trim.from, 900);
        assert_eq!(trim.rest(WIDE, start + ms(200), false), Some(ms(280)));
        assert_eq!(trim.rest(WIDE, start + ms(600), false), None);
        // The end is still under the finger, and a frame is a good step.
        assert!((trim.place(30., WIDE) - 150.).abs() < 0.01);
        trim.drag(150. + WIDE / 120. * 4., WIDE, start + ms(700));
        assert_eq!(trim.from, 904);
        trim.release(false);
        assert_eq!(trim.window(), (0., 60.));
        assert_eq!(trim.from, 904);
    }
    #[test]
    fn at_the_edge_the_frames_come_along_no_further_than_the_video() {
        let (mut trim, start) = (Trim::new(60., FRAME), Instant::now());
        trim.press(0., WIDE, start);
        trim.drag(30., WIDE, start);
        trim.rest(WIDE, start + ms(600), false);
        trim.drag(2., WIDE, start + ms(700));
        let mut now = start + ms(700);
        while trim.along(WIDE, now) || now < start + ms(720) {
            now += ms(8);
            trim.drag(2., WIDE, now);
            assert!(now < start + ms(20_000));
        }
        assert_eq!(trim.window().0, 0.);
        assert!(trim.from < 5, "{}", trim.from);
    }
    #[test]
    fn between_the_ends_it_goes_where_it_is_pressed() {
        let (mut trim, start) = (Trim::new(60., FRAME), Instant::now());
        assert_eq!(trim.press(100., WIDE, start), End::Head);
        assert_eq!(trim.drag(100., WIDE, start), Some(20.));
        assert_eq!(trim.rest(WIDE, start + ms(900), false), None);
        assert!(!trim.changed());
    }
    #[test]
    fn small_pictures_fill_the_bar_and_stay_with_their_frames() {
        let trim = Trim::new(60., FRAME);
        let cells = trim.cells(WIDE);
        assert_eq!(cells.len(), 9);
        assert_eq!(cells[0].left, 0.);
        let end = cells[8].left + cells[8].width;
        assert!((end - WIDE).abs() < 0.01, "{end}");
        let mut spread = Trim::new(60., FRAME);
        spread.near = (10.1, 4.);
        spread.spread.head_for(1., false);
        let cells = spread.cells(WIDE);
        assert_eq!(cells.len(), 10);
        assert!(cells[0].left < 0.);
        let before = cells[3].at;
        spread.near.0 += 0.05;
        assert_eq!(spread.cells(WIDE)[3].at, before);
    }
}

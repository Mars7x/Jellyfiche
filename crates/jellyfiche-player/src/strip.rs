//! Small pictures of a video, one a second, for a seek bar: made on a thread
//! of their own with a decoder of their own, so neither the video playing nor
//! a finger on the bar ever waits for one. Only those near where the bar is
//! are made or kept, so a film takes no more memory than a clip.
//!
//! Each is of the keyframe before its second, the one frame that decodes by
//! itself. The exact frame is the bar's middle, which the player shows. Exact
//! ones are made too, for those that ask ([`Strip::want`]).
use crate::{
    Time,
    chip::Frame,
    decode::Decoder,
    source::{Colour, Source},
};
use std::{
    collections::BTreeMap,
    fs::File,
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::{Duration, Instant},
};

const SECOND: Time = 1_000_000_000;
/// How many seconds either side of the bar's place are made, and kept.
const NEAR: i64 = 14;
const KEPT: i64 = 45;
/// A keyframe takes this long at the most, or its second goes without.
const LONGEST: Duration = Duration::from_millis(600);

/// A small upright picture, its middle cut to the shape asked for: blue,
/// green, red and a full alpha.
pub struct Small {
    /// When its frame shows.
    pub at: Time,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A picture asked for by its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Want {
    pub at: Time,
    /// The very frame, rather than the keyframe before it.
    pub exact: bool,
    pub size: (u32, u32),
}

pub struct Strip(Arc<Shared>);
struct Shared {
    state: Mutex<State>,
    asked: Condvar,
}
#[derive(Default)]
struct State {
    /// The second the bar is at.
    at: i64,
    made: BTreeMap<i64, Option<Arc<Small>>>,
    /// Asked for by their times, before any other.
    wants: Vec<Want>,
    had: BTreeMap<Want, Option<Arc<Small>>>,
    over: bool,
}
enum Next {
    Second(i64),
    Wanted(Want),
}
impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|broken| broken.into_inner())
    }
}
impl State {
    /// What to make next: what's wanted, or the second nearest the bar with
    /// no picture yet.
    fn next(&self, last: i64) -> Option<Next> {
        let wanted = self.wants.iter().find(|want| !self.had.contains_key(want));
        if !self.wants.is_empty() {
            return wanted.copied().map(Next::Wanted);
        }
        (0..=NEAR)
            .flat_map(|off| [self.at + off, self.at - off])
            .find(|at| (0..=last).contains(at) && !self.made.contains_key(at))
            .map(Next::Second)
    }
}

impl Strip {
    /// Pictures of `size` pixels. `woken` is called on the strip's thread
    /// when there's another.
    pub fn open(
        file: File,
        size: (u32, u32),
        woken: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            asked: Condvar::new(),
        });
        let strip = Strip(shared.clone());
        std::thread::Builder::new()
            .name("video strip".into())
            .spawn(move || {
                // Without one, the bar shows its middle alone.
                let _ = make(file, size, &shared, &woken);
            })?;
        Ok(strip)
    }
    /// The bar is at `at`: those round it are made next.
    pub fn near(&self, at: Time) {
        let at = at.div_euclid(SECOND);
        let mut state = self.0.state();
        if state.at != at {
            state.at = at;
            state.made.retain(|second, _| (second - at).abs() <= KEPT);
            self.0.asked.notify_one();
        }
    }
    /// Makes these and no others, in this order, until told otherwise with
    /// none. What was made of others before is let go of.
    pub fn want(&self, wants: Vec<Want>) {
        let mut state = self.0.state();
        if state.wants != wants {
            state.had.retain(|want, _| wants.contains(want));
            state.wants = wants;
            self.0.asked.notify_one();
        }
    }
    /// One of those wanted, once there is one.
    pub fn wanted(&self, want: &Want) -> Option<Arc<Small>> {
        self.0.state().had.get(want)?.clone()
    }
    /// The picture for a second, once there is one.
    pub fn get(&self, second: i64) -> Option<Arc<Small>> {
        self.0.state().made.get(&second)?.clone()
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        self.0.state().over = true;
        self.0.asked.notify_one();
    }
}

/// A keyframe's time, the size it was asked for at, and its picture.
type Made = (Time, (u32, u32), Option<Arc<Small>>);

fn make(file: File, size: (u32, u32), shared: &Shared, woken: &dyn Fn()) -> io::Result<()> {
    let mut source = Source::open(Arc::new(file))?;
    let mut chip = None;
    let last = (source.length - 1).max(0) / SECOND;
    // Seconds between two keyframes show the same one.
    let mut before: Option<Made> = None;
    let mut walk = Walk::default();
    loop {
        let next = {
            let mut state = shared.state();
            loop {
                if state.over {
                    return Ok(());
                }
                if let Some(next) = state.next(last) {
                    break next;
                }
                // Nothing to do for now: the chip is let go of, for others.
                (walk, chip) = (Walk::default(), None);
                state = shared
                    .asked
                    .wait(state)
                    .unwrap_or_else(|broken| broken.into_inner());
            }
        };
        if chip.is_none() {
            chip = Some(Decoder::open(&source.picture)?);
        }
        let Some(chip) = &mut chip else {
            continue;
        };
        let picture = source.picture.clone();
        let small =
            |frame: &Frame, size| shrink(frame, picture.colour, picture.turn, size).map(Arc::new);
        if let Next::Wanted(want @ Want { exact: true, .. }) = next {
            before = None;
            let made = walk
                .to(want.at, &mut source, chip)?
                .and_then(|frame| small(frame, want.size));
            shared.state().had.insert(want, made);
            woken();
            continue;
        }
        let (at, wide) = match next {
            Next::Second(second) => (second * SECOND, size),
            Next::Wanted(want) => (want.at, want.size),
        };
        walk = Walk::default();
        let key = source.seek(at)?;
        let made = match &before {
            Some((at, was, made)) if (*at, *was) == (key, wide) => made.clone(),
            _ => {
                chip.flush()?;
                first(&mut source, chip)?.and_then(|frame| small(&frame, wide))
            }
        };
        before = Some((key, wide, made.clone()));
        let mut state = shared.state();
        match next {
            Next::Second(second) => _ = state.made.insert(second, made),
            Next::Wanted(want) => _ = state.had.insert(want, made),
        }
        drop(state);
        woken();
    }
}

/// Goes through a video to one exact frame after another. Those on the way
/// are decoded once, when it's asked for them in order.
#[derive(Default)]
struct Walk {
    /// The frame it's at, and the next, once it's come out.
    at: Option<Frame>,
    next: Option<Frame>,
    /// It has begun, and not come to the end.
    going: bool,
}
impl Walk {
    /// The frame that shows at `to`.
    fn to(
        &mut self,
        to: Time,
        source: &mut Source,
        chip: &mut Decoder,
    ) -> io::Result<Option<&Frame>> {
        /// A frame can take this long to come, far from a keyframe.
        const LONGEST: Duration = Duration::from_millis(2500);
        /// A frame shows no longer than this, or it's told too late.
        const SHOWS: Time = SECOND / 4;
        let here = self.at.as_ref().map(|frame| frame.at);
        let on = here.is_some_and(|at| (at..at + SECOND).contains(&to));
        if !on || !self.going {
            source.seek(to)?;
            chip.flush()?;
            *self = Walk {
                going: true,
                ..Walk::default()
            };
        }
        let (since, mut given) = (Instant::now(), self.at.is_some());
        while since.elapsed() < LONGEST {
            if self.next.as_ref().is_some_and(|next| next.at > to) {
                break;
            }
            if let Some(next) = self.next.take() {
                // The one before is given back first, for the chip to use.
                self.at = Some(next);
            }
            if let Some(frame) = chip.frame()? {
                self.next = Some(frame);
                continue;
            }
            if chip.finished() {
                self.going = false;
                break;
            }
            if self.going && chip.hungry()? {
                match source.next()? {
                    Some(packet) => {
                        // The first is seen, so there's always one.
                        let seen = !given || packet.at >= to - SHOWS;
                        given = true;
                        chip.give(packet, seen)?;
                    }
                    None => {
                        self.going = false;
                        chip.finish()?;
                    }
                }
                continue;
            }
            chip.wait(Duration::from_millis(5))?;
        }
        Ok(self.at.as_ref().or(self.next.as_ref()))
    }
}

/// The first frame to come out.
fn first(source: &mut Source, chip: &mut Decoder) -> io::Result<Option<Frame>> {
    let since = Instant::now();
    let mut given = 0;
    while since.elapsed() < LONGEST {
        if chip.hungry()? {
            // The keyframe alone, then the end: the chip needn't be given
            // those after it to be told there are none before it to wait for.
            match source.next()?.filter(|_| given == 0) {
                Some(packet) => chip.give(packet, true)?,
                None => chip.finish()?,
            }
            given += 1;
        }
        if let Some(frame) = chip.frame()? {
            return Ok(Some(frame));
        }
        if chip.finished() {
            break;
        }
        chip.wait(Duration::from_millis(5))?;
    }
    Ok(None)
}

/// A frame shrunk, turned upright, and cut to the shape of `size`.
fn shrink(frame: &Frame, colour: Colour, turn: u8, size: (u32, u32)) -> Option<Small> {
    let shape = frame.shape;
    let (width, height) = (shape.width as usize, shape.height as usize);
    let stride = shape.stride as usize;
    let read = |bytes: &[u8]| {
        shrink_bytes(
            |at| match shape.deep {
                true => f32::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 6) / 1023.,
                false => f32::from(bytes[at]) / 255.,
            },
            (width, height, stride, shape.chroma as usize),
            1 + usize::from(shape.deep),
            colour,
            turn,
            size,
        )
    };
    let small = frame.read(read).ok()?;
    Some(Small {
        at: frame.at,
        ..small
    })
}

fn shrink_bytes(
    code: impl Fn(usize) -> f32,
    (width, height, stride, chroma): (usize, usize, usize, usize),
    wide: usize,
    colour: Colour,
    turn: u8,
    size: (u32, u32),
) -> Small {
    /// Samples across each pixel, and down it.
    const TAPS: usize = 4;
    let (across, down) = (size.0 as f32, size.1 as f32);
    // The picture upright, and as much of its middle as has the shape.
    let upright = match turn % 2 {
        0 => (width as f32, height as f32),
        _ => (height as f32, width as f32),
    };
    let scale = (upright.0 / across).min(upright.1 / down);
    let share = (across * scale / upright.0, down * scale / upright.1);
    let full = colour.full;
    let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
    for y in 0..size.1 {
        for x in 0..size.0 {
            let mut sum = [0f32; 3];
            for tap in 0..TAPS * TAPS {
                let place = |at: u32, of: f32, share: f32, tap: usize| {
                    let within = (at as f32 + (tap as f32 + 0.5) / TAPS as f32) / of;
                    0.5 + (within - 0.5) * share
                };
                let u = place(x, across, share.0, tap % TAPS);
                let v = place(y, down, share.1, tap / TAPS);
                let (u, v) = match turn % 4 {
                    0 => (u, v),
                    1 => (v, 1. - u),
                    2 => (1. - u, 1. - v),
                    _ => (1. - v, u),
                };
                let (px, py) = (
                    ((u * width as f32) as usize).min(width - 1),
                    ((v * height as f32) as usize).min(height - 1),
                );
                sum[0] += code(py * stride + px * wide);
                let half = chroma + py / 2 * stride + px / 2 * 2 * wide;
                sum[1] += code(half);
                sum[2] += code(half + wide);
            }
            let [y, cb, cr] = sum.map(|sum| sum / (TAPS * TAPS) as f32);
            let (y, cb, cr) = match full {
                true => (y, cb - 0.502, cr - 0.502),
                false => (
                    (y - 0.0627) * 1.1644,
                    (cb - 0.502) * 1.1384,
                    (cr - 0.502) * 1.1384,
                ),
            };
            // The wide matrix for HDR, BT.709's for the rest: near enough
            // for a picture this small.
            let rgb = match colour.hdr() {
                true => [
                    y + 1.4746 * cr,
                    y - 0.1646 * cb - 0.5714 * cr,
                    y + 1.8814 * cb,
                ],
                false => [
                    y + 1.5748 * cr,
                    y - 0.1873 * cb - 0.4681 * cr,
                    y + 1.8556 * cb,
                ],
            };
            let rgb = rgb.map(|part| match colour.transfer {
                16 => ordinary(part),
                _ => part,
            });
            let byte = |part: f32| (part.clamp(0., 1.) * 255. + 0.5) as u8;
            pixels.extend([byte(rgb[2]), byte(rgb[1]), byte(rgb[0]), 255]);
        }
    }
    Small {
        at: 0,
        width: size.0,
        height: size.1,
        pixels,
    }
}

/// HDR10's curve to an ordinary screen's, its highlights eased in.
fn ordinary(code: f32) -> f32 {
    let p = code.clamp(0., 1.).powf(1. / 78.84375);
    let linear = ((p - 0.835_937_5).max(0.) / (18.851_562 - 18.6875 * p)).powf(6.277_395);
    let bright = linear * (10_000. / 203.);
    (bright * (1. + bright / 24.) / (1. + bright * 0.35)).powf(1. / 2.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_picture_is_the_middle_the_right_way_up() {
        // 8 by 4: its left half white, its right half black, grey colour.
        let mut bytes = [0u8; 8 * 6];
        for y in 0..4 {
            for x in 0..8 {
                bytes[y * 8 + x] = if x < 4 { 235 } else { 16 };
            }
        }
        bytes[32..].fill(128);
        let small = |turn, size| {
            shrink_bytes(
                |at| f32::from(bytes[at]) / 255.,
                (8, 4, 8, 32),
                1,
                Colour::default(),
                turn,
                size,
            )
        };
        let greys =
            |small: &Small| -> Vec<u8> { small.pixels.chunks(4).map(|pixel| pixel[1]).collect() };
        let near = |got: Vec<u8>, wanted: &[u8]| {
            let alike = got.iter().zip(wanted).all(|(a, b)| a.abs_diff(*b) <= 3);
            assert!(
                alike && got.len() == wanted.len(),
                "{got:?}, not {wanted:?}"
            );
        };
        near(greys(&small(0, (2, 1))), &[255, 0]);
        near(greys(&small(2, (2, 1))), &[0, 255]);
        // A quarter clockwise, the left side is on top.
        near(greys(&small(1, (1, 2))), &[255, 0]);
        near(greys(&small(3, (1, 2))), &[0, 255]);
        // Square, from the middle: still half and half.
        near(greys(&small(0, (2, 2))), &[255, 0, 255, 0]);
    }

    #[test]
    fn those_nearest_the_bar_come_first_and_none_off_its_ends() {
        let mut state = State {
            at: 1,
            ..Default::default()
        };
        let mut order = vec![];
        while let Some(Next::Second(second)) = state.next(4) {
            order.push(second);
            state.made.insert(second, None);
        }
        assert_eq!(order, [1, 2, 0, 3, 4]);
    }

    #[test]
    fn those_wanted_come_before_any_other() {
        let want = |at| Want {
            at,
            exact: true,
            size: (4, 4),
        };
        let mut state = State {
            wants: vec![want(9), want(2)],
            ..Default::default()
        };
        for at in [9, 2] {
            assert!(matches!(state.next(4), Some(Next::Wanted(it)) if it == want(at)));
            state.had.insert(want(at), None);
        }
        // With those made it waits, and goes back to the bar's afterwards.
        assert!(state.next(4).is_none());
        state.wants.clear();
        assert!(matches!(state.next(4), Some(Next::Second(0))));
    }
}

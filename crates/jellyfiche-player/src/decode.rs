//! Decoding, by the video chip where it can and the processor where not.
use crate::Time;
use crate::{
    chip::{Chip, Frame, configuration},
    soft::Soft,
    source::{Codec, Packet, Picture},
};
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    io,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    time::{Duration, Instant},
};

/// Who's decoding, of those that work at once for a finger on the seek bar.
/// The chip is shared evenly, so the frame waited for would come far later
/// with the others at it: they wait while there's one of a lower number.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Turn {
    /// The frame that's to show now.
    Now,
    /// The same, sharp.
    Sharp,
    /// Those round it.
    Round,
    /// Small pictures on the bar.
    Bar,
    /// Those of a video that isn't open yet.
    Ahead,
}
static AT_WORK: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
impl Turn {
    /// Works, until dropped.
    pub fn take(self) -> Working {
        AT_WORK[self as usize].fetch_add(1, Relaxed);
        Working(self)
    }
    /// Whether someone's at what matters more.
    pub fn waits(self) -> bool {
        AT_WORK[..self as usize].iter().any(|n| n.load(Relaxed) > 0)
    }
}
pub(crate) struct Working(Turn);
impl Drop for Working {
    fn drop(&mut self) {
        AT_WORK[self.0 as usize].fetch_sub(1, Relaxed);
    }
}

/// The times of packets whose frames haven't come, for a decoder that can't
/// say which frame is whose, or a file that says when each is decoded and not
/// when it shows. Frames come out in the order they show, so each has the
/// earliest time there is.
#[derive(Default)]
pub(crate) struct Times {
    left: BinaryHeap<Reverse<Time>>,
    /// Those whose frames aren't wanted.
    unseen: Vec<Time>,
}
impl Times {
    pub fn give(&mut self, at: Time, seen: bool) {
        self.left.push(Reverse(at));
        if !seen {
            self.unseen.push(at);
        }
    }
    /// A frame's come out, which says it's for `at` if it can: when it shows,
    /// or `None` for one that isn't wanted.
    pub fn take(&mut self, at: Option<Time>) -> Option<Time> {
        let at = at.or(self.left.peek().map(|Reverse(at)| *at))?;
        // Those before it never came.
        while self.left.peek().is_some_and(|Reverse(time)| *time <= at) {
            self.left.pop();
        }
        match self.unseen.iter().position(|time| *time == at) {
            Some(unseen) => {
                self.unseen.swap_remove(unseen);
                None
            }
            None => Some(at),
        }
    }
}

/// Whether no other frame is made from a packet's: one that isn't wanted
/// needn't be decoded at all, which is most of them in many films.
fn spare(picture: &Picture, prefix: usize, packet: &[u8]) -> bool {
    if prefix == 0 {
        return false;
    }
    let mut rest = packet;
    let mut pictured = false;
    while let Some((size, after)) = rest.split_at_checked(prefix) {
        let size = size.iter().fold(0, |sum, b| sum << 8 | usize::from(*b));
        let Some((part, after)) = after.split_at_checked(size) else {
            return false;
        };
        rest = after;
        let kind = match (picture.codec, part) {
            (Codec::H264, [first, ..]) => match first & 31 {
                1..=5 => Some(first >> 5 & 3 == 0),
                _ => None,
            },
            // Those of its own layer aren't made from it; the layers over it
            // may be, so only one of the highest is.
            (Codec::Hevc, [first, second, ..]) => match first >> 1 & 63 {
                kind @ 0..=31 => {
                    let layers = picture.config.get(21).map_or(0, |b| b >> 3 & 7);
                    Some(kind < 16 && kind % 2 == 0 && layers > 0 && second & 7 >= layers)
                }
                _ => None,
            },
            _ => return false,
        };
        match kind {
            Some(false) => return false,
            Some(true) => pictured = true,
            None => {}
        }
    }
    pictured
}

/// Does it until it goes well: the chip has others to serve, and may refuse
/// for a moment. Not for ever, as a file may be broken.
pub(crate) fn again_and_again(mut it: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    const TRIES: u32 = 8;
    for tried in 1..TRIES {
        if it().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(25) * tried);
    }
    it()
}

/// Whether a chip that said no may say yes soon.
fn is_busy(error: &io::Error) -> bool {
    use rustix::io::Errno;
    let code = error.raw_os_error();
    let busy = [Errno::BUSY, Errno::NOMEM, Errno::AGAIN, Errno::IO];
    busy.iter().any(|busy| code == Some(busy.raw_os_error()))
}

pub struct Decoder {
    by: By,
    picture: Picture,
    /// What the chip's been given, until its first frame comes: it may only
    /// say by then that it can't, and the processor starts from here.
    given: Vec<(Packet, bool)>,
    /// It's given a frame before.
    works: bool,
    finishing: bool,
    times: Times,
    /// What it takes for a keyframe's frame to come.
    takes: Takes,
    /// The size of the lengths between a packet's parts.
    prefix: usize,
}
/// A decoder may hold a frame back in case one that shows before it follows.
#[derive(Clone, Copy, PartialEq)]
enum Takes {
    /// The keyframe alone.
    Nothing,
    /// Another keyframe after it, which nothing shows across: itself does.
    Again,
    /// The end, and a new session for the next.
    End,
}
enum By {
    Chip(Box<Chip>),
    Soft(Box<Soft>),
}
/// Asks whichever it is.
macro_rules! ask {
    ($decoder:expr, $by:ident => $ask:expr) => {
        match &mut $decoder.by {
            By::Chip($by) => $ask,
            By::Soft($by) => $ask,
        }
    };
}
impl Decoder {
    pub fn open(picture: &Picture) -> io::Result<Self> {
        // It has only so many decoders, and those of the film before may be
        // closing still.
        const TRIES: u32 = 4;
        for tried in 1..=TRIES {
            match Chip::open(picture) {
                Ok(chip) => return Ok(Self::by(By::Chip(Box::new(chip)), picture)),
                Err(error) if tried < TRIES && is_busy(&error) => {
                    std::thread::sleep(Duration::from_millis(25) * tried);
                }
                Err(_) => break,
            }
        }
        Self::soft(picture)
    }
    /// The processor, whatever the chip can do.
    pub fn soft(picture: &Picture) -> io::Result<Self> {
        Ok(Self::by(By::Soft(Box::new(Soft::open(picture)?)), picture))
    }
    fn by(by: By, picture: &Picture) -> Self {
        Decoder {
            by,
            picture: picture.clone(),
            given: Vec::new(),
            works: false,
            finishing: false,
            times: Times::default(),
            takes: Takes::Nothing,
            prefix: configuration(picture).map_or(0, |(prefix, ..)| prefix),
        }
    }
    /// Whether it's the processor's work, which costs more.
    pub fn is_soft(&self) -> bool {
        matches!(self.by, By::Soft(_))
    }

    /// The chip can't after all: the processor does it, from the start.
    fn instead(&mut self, error: io::Error) -> io::Result<()> {
        if self.works || self.is_soft() {
            return Err(error);
        }
        let mut soft = Soft::open(&self.picture).map_err(|_| error)?;
        for (packet, seen) in self.given.drain(..) {
            soft.give(packet, seen)?;
        }
        if self.finishing {
            soft.finish()?;
        }
        self.by = By::Soft(Box::new(soft));
        Ok(())
    }

    /// Whether another packet can be given now.
    pub fn hungry(&mut self) -> io::Result<bool> {
        ask!(self, by => by.hungry())
    }
    /// Gives it a packet ([`Self::hungry`] first). `seen` is false for one
    /// before the frame wanted: it's decoded, and its frame kept back.
    pub fn give(&mut self, packet: Packet, seen: bool) -> io::Result<()> {
        if !seen && !self.picture.unordered && spare(&self.picture, self.prefix, &packet.bytes) {
            return Ok(());
        }
        match &mut self.by {
            By::Soft(soft) => soft.give(packet, seen),
            By::Chip(chip) => {
                let unordered = self.picture.unordered;
                if unordered {
                    self.times.give(packet.at, seen);
                }
                // Which frame isn't wanted is only known as it comes out.
                let given = chip.give(&packet, seen || unordered);
                if !self.works {
                    self.given.push((packet, seen));
                }
                given.or_else(|error| self.instead(error))
            }
        }
    }
    /// No more packets: what's left comes out.
    pub fn finish(&mut self) -> io::Result<()> {
        self.finishing = true;
        ask!(self, by => by.finish())
    }
    /// How many frames can be out at once with it still at work.
    pub fn spare(&mut self) -> usize {
        ask!(self, by => by.spare())
    }
    /// After [`Self::finish`], every frame has come out.
    pub fn finished(&self) -> bool {
        match &self.by {
            By::Chip(chip) => chip.finished(),
            By::Soft(soft) => soft.finished(),
        }
    }
    /// The next frame, in the order they show, if it's ready.
    pub fn frame(&mut self) -> io::Result<Option<Frame>> {
        match ask!(self, by => by.frame()) {
            Ok(Some(mut frame)) => {
                self.works = true;
                self.given.clear();
                if self.picture.unordered && !self.is_soft() {
                    match self.times.take(None) {
                        Some(at) => frame.at = at,
                        None => return self.frame(),
                    }
                }
                Ok(Some(frame))
            }
            Ok(None) => Ok(None),
            Err(error) => self.instead(error).map(|()| None),
        }
    }
    /// Waits until there's a frame, room for a packet or something to know.
    pub fn wait(&mut self, longest: Duration) -> io::Result<()> {
        ask!(self, by => by.wait(longest))
    }
    /// Whether the next keyframe can be from elsewhere without a new session,
    /// which costs a chip more than the keyframe does.
    fn goes_on(&self) -> bool {
        match &self.by {
            By::Chip(chip) => self.works && !self.picture.unordered && chip.ready(),
            By::Soft(_) => false,
        }
    }
    /// The frame of a keyframe alone, if it comes within `longest`.
    pub(crate) fn alone(&mut self, key: Packet, longest: Duration) -> io::Result<Option<Frame>> {
        /// A frame that hasn't come by now may be held back. Asked for too
        /// soon, it costs one more keyframe.
        const COMES: Duration = Duration::from_millis(12);
        const HELD: Duration = Duration::from_millis(150);
        if self.is_soft() {
            self.takes = Takes::End;
        }
        if self.goes_on() && self.takes != Takes::End {
            if let By::Chip(chip) = &mut self.by {
                chip.forget();
            }
        } else {
            self.flush()?;
        }
        let (since, at) = (Instant::now(), key.at);
        // In VP9 and AV1 each packet has its frame at once.
        let holds = matches!(self.picture.codec, Codec::H264 | Codec::Hevc);
        let mut again = holds.then(|| Packet {
            bytes: key.bytes.clone(),
            ..key
        });
        let mut key = Some(key);
        while since.elapsed() < longest {
            if key.is_some() && self.hungry()? {
                if let Some(key) = key.take() {
                    self.give(key, true)?;
                }
                if self.takes == Takes::End || self.is_soft() {
                    self.finish()?;
                }
            }
            if key.is_none()
                && !self.finishing
                && again.is_some()
                && (self.takes == Takes::Again || since.elapsed() > COMES)
                && self.hungry()?
                && let Some(again) = again.take()
            {
                self.again(again)?;
            }
            if let Some(frame) = self.frame()? {
                if frame.at == at || self.picture.unordered {
                    if holds && again.is_none() && self.takes == Takes::Nothing {
                        self.takes = Takes::Again;
                    }
                    return Ok(Some(frame));
                }
                continue;
            }
            if self.finished() {
                break;
            }
            if key.is_none() && !self.finishing && since.elapsed() > HELD {
                self.takes = Takes::End;
                self.finish()?;
            }
            self.wait(Duration::from_millis(3))?;
        }
        Ok(None)
    }
    /// Gives a chip a keyframe once more, for the frame before it to come.
    fn again(&mut self, key: Packet) -> io::Result<()> {
        match &mut self.by {
            By::Chip(chip) => chip.give(&key, false),
            By::Soft(_) => Ok(()),
        }
    }
    /// The next packet is a keyframe from elsewhere, with those after it.
    pub(crate) fn restart(&mut self) -> io::Result<()> {
        // In the others, frames that show before the keyframe can follow it,
        // made from ones that a new session knows it hasn't got.
        let whole = matches!(self.picture.codec, Codec::Vp9 | Codec::Av1);
        if !whole || !self.goes_on() {
            return self.flush();
        }
        if let By::Chip(chip) = &mut self.by {
            chip.forget();
        }
        Ok(())
    }
    /// Forgets every packet given: the next is a keyframe from elsewhere.
    pub fn flush(&mut self) -> io::Result<()> {
        self.given.clear();
        self.times = Times::default();
        self.finishing = false;
        ask!(self, by => by.flush())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Colour;

    #[test]
    fn a_frame_none_is_made_from_can_be_left_out() {
        let picture = |codec, layers: u8| Picture {
            codec,
            width: 64,
            height: 64,
            config: [vec![1; 21], vec![layers << 3 | 3]].concat(),
            colour: Colour::default(),
            turn: 0,
            frame: 1,
            unordered: false,
        };
        let spare = |codec, layers, packet: &[u8]| spare(&picture(codec, layers), 4, packet);
        let h264 = |packet: &[u8]| spare(Codec::H264, 0, packet);
        assert!(h264(&[0, 0, 0, 2, 0x01, 9]));
        // With words of another kind before it.
        assert!(h264(&[0, 0, 0, 1, 0x06, 0, 0, 0, 1, 0x01]));
        assert!(!h264(&[0, 0, 0, 2, 0x41, 9]));
        assert!(!h264(&[0, 0, 0, 1, 0x06]));
        assert!(!h264(&[0, 0, 0, 9, 0x01]));
        // The highest of one layer, and of two.
        let hevc = |layers, packet| spare(Codec::Hevc, layers, packet);
        assert!(hevc(1, &[0, 0, 0, 2, 0, 1]));
        assert!(!hevc(1, &[0, 0, 0, 2, 2, 1]));
        assert!(!hevc(2, &[0, 0, 0, 2, 0, 1]));
        assert!(hevc(2, &[0, 0, 0, 2, 0, 2]));
        assert!(!hevc(0, &[0, 0, 0, 2, 0, 1]));
        assert!(!spare(Codec::Vp9, 1, &[0, 0, 0, 2, 0, 1]));
    }
    #[test]
    fn the_frame_waited_for_comes_before_the_others() {
        assert!(!Turn::Now.waits());
        let sharp = Turn::Sharp.take();
        assert!(Turn::Bar.waits() && Turn::Round.waits());
        assert!(!Turn::Now.waits());
        drop(sharp);
    }
}

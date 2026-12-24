//! Decoding, by the video chip where it can and the processor where not.
use crate::Time;
use crate::{
    chip::{Chip, Frame},
    soft::Soft,
    source::{Packet, Picture},
};
use std::{cmp::Reverse, collections::BinaryHeap, io, time::Duration};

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
        match Chip::open(picture) {
            Ok(chip) => Ok(Self::by(By::Chip(Box::new(chip)), picture)),
            Err(_) => Self::soft(picture),
        }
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
    /// Forgets every packet given: the next is a keyframe from elsewhere.
    pub fn flush(&mut self) -> io::Result<()> {
        self.given.clear();
        self.times = Times::default();
        self.finishing = false;
        ask!(self, by => by.flush())
    }
}

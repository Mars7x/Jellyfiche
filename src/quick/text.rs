//! A text file, however long. It's in blocks of a few lines, and only those in
//! view, and a little beyond it, are laid out: how tall the others are is
//! reckoned from how long their lines are, and put right as they come near.
use skaera::SharedString;
use std::ops::Range;

/// The most of a file that's read, in bytes.
pub(crate) const MOST: usize = 16 << 20;
/// How much text a block has, and the longest line that isn't broken in two.
const BLOCK: usize = 2 << 10;
const LONGEST: usize = 8 << 10;
/// A line shorter than this fits on one row in most windows.
const SHORT: usize = 32;
/// How far past the view blocks are laid out, in views.
const AHEAD: f32 = 1.;

/// How the text's laid out: how wide it is, how tall a row is, and about how
/// many letters go on one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Shape {
    pub(super) width: f32,
    pub(super) row: f32,
    pub(super) letters: f32,
}
struct Block {
    text: SharedString,
    lines: usize,
    /// How long those are that may not fit on a row.
    long: Vec<usize>,
    rows: usize,
    /// It has been laid out, so `rows` is right.
    known: bool,
}
impl Block {
    fn new(text: &str) -> Self {
        let long = |line: &str| (line.len() > SHORT).then(|| line.chars().count());
        Block {
            lines: text.split('\n').count(),
            long: text.split('\n').filter_map(long).collect(),
            text: text.to_owned().into(),
            rows: 1,
            known: false,
        }
    }
    fn reckon(&mut self, letters: f32) {
        let more = |line: &usize| (*line as f32 / letters.max(1.)).ceil() as usize;
        let short = self.lines - self.long.len();
        self.rows = short + self.long.iter().map(more).sum::<usize>();
        self.known = false;
    }
}

pub(crate) struct Lines {
    blocks: Vec<Block>,
    /// Each block's top, and where the last one ends.
    tops: Vec<f32>,
    pub(super) shape: Shape,
    /// There's more in the file than was read.
    pub(super) cut: bool,
    /// It's prose rather than something written in columns or code.
    pub(super) prose: bool,
}
impl Lines {
    pub(crate) fn new(text: &str, cut: bool) -> Self {
        let text = text.replace("\r\n", "\n");
        let mut rest = text.strip_suffix('\n').unwrap_or(&text);
        let mut blocks = vec![];
        loop {
            // To the end of the line it comes to, unless that goes on and on.
            let from = rest.floor_char_boundary(BLOCK);
            let end = match rest.len() <= BLOCK {
                true => None,
                // Looked for no further than it would be taken.
                false => {
                    let near = &rest.as_bytes()[from..rest.len().min(BLOCK + LONGEST + 1)];
                    near.iter()
                        .position(|byte| *byte == b'\n')
                        .map(|at| from + at)
                }
            };
            let end = end.unwrap_or(rest.len());
            if end > BLOCK + LONGEST {
                let end = match rest[..from].rfind('\n') {
                    Some(line) => line,
                    None => rest.floor_char_boundary(LONGEST),
                };
                blocks.push(Block::new(&rest[..end]));
                rest = &rest[end..];
                rest = rest.strip_prefix('\n').unwrap_or(rest);
                continue;
            }
            blocks.push(Block::new(&rest[..end]));
            match rest.get(end + 1..) {
                Some(more) => rest = more,
                None => break,
            }
        }
        Lines {
            blocks,
            tops: vec![],
            shape: Shape::default(),
            cut,
            prose: false,
        }
    }
    #[cfg(test)]
    pub(crate) fn text(&self) -> String {
        let blocks: Vec<&str> = self
            .blocks
            .iter()
            .map(|block| block.text.as_ref())
            .collect();
        blocks.join("\n")
    }
    /// How tall it all is.
    pub(super) fn height(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.)
    }
    pub(super) fn top(&self, block: usize) -> f32 {
        self.tops[block]
    }
    pub(super) fn tall(&self, block: usize) -> f32 {
        self.tops[block + 1] - self.tops[block]
    }
    pub(super) fn block(&self, block: usize) -> SharedString {
        self.blocks[block].text.clone()
    }
    pub(super) fn count(&self) -> usize {
        self.blocks.len()
    }
    pub(super) fn at(&self, y: f32) -> usize {
        let after = self.tops.partition_point(|top| *top <= y);
        after.saturating_sub(1).min(self.blocks.len() - 1)
    }
    /// The blocks to lay out with `tall` of it in view, `from` down.
    pub(super) fn near(&self, from: f32, tall: f32) -> Range<usize> {
        let beyond = AHEAD * tall;
        self.at(from - beyond)..self.at(from + tall + beyond) + 1
    }
    fn stack(&mut self) {
        self.tops.clear();
        self.tops.push(0.);
        let mut rows = 0;
        for block in &self.blocks {
            rows += block.rows;
            self.tops.push(rows as f32 * self.shape.row);
        }
    }
    /// Lays out what's near the view, `rows` saying how many rows a block's
    /// text takes. Gives back how far down the view now is: what's at its top
    /// stays there, or at the end it stays at the end.
    pub(super) fn look(
        &mut self,
        shape: Shape,
        from: f32,
        tall: f32,
        mut rows: impl FnMut(&SharedString) -> usize,
    ) -> f32 {
        let mut from = from;
        let ends = !self.tops.is_empty() && from > 0. && from + tall >= self.height() - 1.;
        if shape != self.shape || self.tops.is_empty() {
            let there = (from > 0. && !self.tops.is_empty()).then(|| {
                let block = self.at(from);
                (block, (from - self.top(block)) / self.tall(block))
            });
            self.shape = shape;
            for block in &mut self.blocks {
                block.reckon(shape.letters);
            }
            self.stack();
            if let Some((block, part)) = there {
                from = self.top(block) + part * self.tall(block);
            }
        }
        // What was reckoned wrong brings others near, or takes them away.
        for _ in 0..8 {
            let near = self.near(from, tall);
            if self.blocks[near.clone()].iter().all(|block| block.known) {
                break;
            }
            let top = self.at(from);
            let mut above = 0.;
            for at in near {
                let block = &mut self.blocks[at];
                if !block.known {
                    let right = rows(&block.text).max(1);
                    if at < top {
                        above += (right as f32 - block.rows as f32) * shape.row;
                    }
                    (block.rows, block.known) = (right, true);
                }
            }
            self.stack();
            from = match ends {
                true => self.height() - tall,
                false => from + above,
            };
        }
        from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        width: 400.,
        row: 20.,
        letters: 40.,
    };
    /// Rows as they'd be if every line wrapped a little early.
    fn rows(text: &SharedString) -> usize {
        text.split('\n')
            .map(|line| line.chars().count().div_ceil(36).max(1))
            .sum()
    }

    #[test]
    fn its_all_there_whatever_its_made_of() {
        let long = "é".repeat(30_000);
        for text in [
            String::new(),
            "one".to_owned(),
            "one\n\n\ntwo".to_owned(),
            "a line\n".repeat(5_000) + "end",
        ] {
            assert_eq!(Lines::new(&text, false).text(), text);
        }
        // The end of the last line isn't another, nor are Windows' two marks.
        assert_eq!(Lines::new("a\r\nb\r\n", false).text(), "a\nb");
        // A line that goes on and on is broken, and nothing's lost.
        for text in [long.clone(), format!("a\n{long}\nb"), format!("{long}\n")] {
            let lines = Lines::new(&text, false);
            assert!(lines.blocks.len() > 3);
            assert!(lines.blocks.iter().all(|b| b.text.len() <= BLOCK + LONGEST));
            assert_eq!(lines.text().replace('\n', ""), text.replace('\n', ""));
        }
    }
    #[test]
    fn only_whats_near_is_laid_out_and_the_view_stays_on_it() {
        let text = format!("{}\n", "word ".repeat(30)).repeat(20_000);
        let mut lines = Lines::new(&text, false);
        let mut asked = 0;
        let mut look = |lines: &mut Lines, shape, from| {
            lines.look(shape, from, 600., |text| {
                asked += 1;
                rows(text)
            })
        };
        assert_eq!(look(&mut lines, SHAPE, 0.), 0.);
        let near = lines.near(0., 600.);
        assert!(near.end < 20 && lines.height() > 100_000.);
        // Somewhere in the middle, what's at the top stays at the top.
        let from = lines.height() / 2.;
        let block = lines.at(from);
        let part = from - lines.top(block);
        let now = look(&mut lines, SHAPE, from);
        assert_eq!(lines.at(now), block);
        assert!((now - lines.top(block) - part).abs() < 1.);
        assert!(lines.blocks[lines.near(now, 600.)].iter().all(|b| b.known));
        // As it is with the window narrower.
        let narrow = Shape {
            width: 200.,
            letters: 20.,
            ..SHAPE
        };
        let now = look(&mut lines, narrow, now);
        assert_eq!(lines.at(now), block);
        // At the end, it stays at the end.
        let end = lines.height() - 600.;
        let now = look(&mut lines, narrow, end);
        assert!((now + 600. - lines.height()).abs() < 1.);
        assert!(asked < 200, "{asked}");
    }
}

/// A text file for Quick look, and whether there's more of it than that.
/// Refused if it looks binary.
pub(crate) fn quick_text(path: &std::path::Path) -> std::io::Result<(String, bool)> {
    use std::io::Read;
    #[cfg(not(target_os = "ios"))]
    use std::os::unix::fs::OpenOptionsExt;
    // Not waited for, should it be a pipe that nothing's put in.
    #[cfg(target_os = "ios")]
    let mut file = std::fs::File::open(path)?;
    #[cfg(not(target_os = "ios"))]
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    // The start says what it is, without reading all of a large file.
    for part in [64 << 10, MOST - (64 << 10)] {
        let from = bytes.len();
        file.by_ref().take(part as u64).read_to_end(&mut bytes)?;
        if bytes[from..].contains(&0) {
            return Err(std::io::Error::other("This file isn’t text"));
        }
    }
    let cut = file.read(&mut [0])? > 0;
    if cut {
        // Not half a letter at the end.
        let tail = bytes.len() - 3;
        let begins = bytes[tail..].iter().rposition(|byte| byte & 0xc0 != 0x80);
        if let Some(from) = begins.map(|at| tail + at) {
            let half = std::str::from_utf8(&bytes[from..]).err();
            if half.is_some_and(|e| e.error_len().is_none()) {
                bytes.truncate(from);
            }
        }
    }
    Ok((String::from_utf8_lossy(&bytes).into_owned(), cut))
}

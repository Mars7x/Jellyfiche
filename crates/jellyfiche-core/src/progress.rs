//! Live progress of the running file operation. The operation's thread
//! reports through `run`'s thread-local handle; the window reads `Shared`.
use std::{
    cell::RefCell,
    ffi::OsString,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// One item an operation brings into a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The folder it arrives in.
    pub dir: PathBuf,
    pub name: OsString,
    pub directory: bool,
    /// Bytes to copy; 0 when it only moves.
    pub total: u64,
    pub done: u64,
    pub finished: bool,
    /// The archive this item is being zipped into, or unzipped from: its
    /// tile shows the zip closing or opening as it goes.
    pub zip: Option<Zip>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zip {
    /// An archive being made: its zip closes, left to right.
    Closing,
    /// An archive being extracted into a folder: its zip opens, right to left.
    Opening,
}
impl Item {
    pub fn fraction(&self) -> f32 {
        if self.finished {
            1.
        } else if self.total == 0 {
            0.
        } else {
            (self.done as f64 / self.total as f64).min(1.) as f32
        }
    }
}

/// An item a copy or move can't take, and why, put to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub reason: String,
    pub moving: bool,
}
/// What to do about a [`Problem`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Leave it out: with `alike`, every other with the same reason too.
    Skip {
        alike: bool,
    },
    Retry,
    Stop,
}
/// What an item was left out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Copying,
    Moving,
    /// There's no trying it again.
    Extracting,
}
impl Doing {
    pub(crate) fn of(moving: bool) -> Self {
        if moving { Self::Moving } else { Self::Copying }
    }
}
/// An item left out of a copy or move, and what it takes to try it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub source: PathBuf,
    /// The folder it was going into.
    pub into: PathBuf,
    pub doing: Doing,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct State {
    pub items: Vec<Item>,
    /// Someone is there to answer: without, a problem ends the operation.
    pub asks: bool,
    /// The problem waiting for an answer.
    pub question: Option<Problem>,
    pub answer: Option<Answer>,
    /// The reasons whose items are left out unasked.
    spared: Vec<String>,
    /// What was left out.
    pub skipped: Vec<Skipped>,
    /// Counted steps for operations without items, such as moving to Trash.
    pub steps: Option<(usize, usize)>,
    started: Option<Instant>,
}
impl State {
    /// The question, until it's answered.
    pub fn waiting(&self) -> Option<&Problem> {
        self.question.as_ref().filter(|_| self.answer.is_none())
    }
    /// Answers the question.
    pub fn answer(&mut self, answer: Answer) {
        if self.question.is_some() {
            self.answer = Some(answer);
        }
    }
    fn bytes(&self) -> (u64, u64) {
        self.items
            .iter()
            .fold((0, 0), |(d, t), i| (d + i.done.min(i.total), t + i.total))
    }
    /// How far along the whole operation is, when known.
    pub fn fraction(&self) -> Option<f32> {
        if let Some((done, total)) = self.steps {
            return (total > 0).then(|| done as f32 / total as f32);
        }
        if self.items.is_empty() {
            return None;
        }
        let (done, total) = self.bytes();
        // Bytes drive the bar once there are any; moves only count items.
        Some(if total > 0 {
            (done as f64 / total as f64) as f32
        } else {
            self.finished() as f32 / self.items.len() as f32
        })
    }
    pub fn finished(&self) -> usize {
        self.items.iter().filter(|i| i.finished).count()
    }
    /// "2 of 5, 1.2 of 3.4 GB, about 30 s left": the parts as a sentence,
    /// not set apart by dots.
    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        if let Some((done, total)) = self.steps {
            parts.push(format!("{done} of {total}"));
        } else if !self.items.is_empty() {
            parts.push(format!("{} of {}", self.finished(), self.items.len()));
            let (done, total) = self.bytes();
            if total > 0 {
                parts.push(sizes(done, total));
            }
        }
        if let Some(left) = self.remaining() {
            // After the counts, it reads on in lower case.
            parts.push(if parts.is_empty() {
                left
            } else {
                let mut chars = left.chars();
                chars
                    .next()
                    .map(|c| c.to_lowercase().chain(chars).collect())
                    .unwrap_or_default()
            });
        }
        parts.join(", ")
    }
    /// The time left at the average rate so far, once there is enough to go on.
    fn remaining(&self) -> Option<String> {
        let elapsed = self.started?.elapsed();
        let fraction = self.fraction()?;
        if elapsed < Duration::from_secs(2) || !(0.02..1.).contains(&fraction) {
            return None;
        }
        let left = elapsed.as_secs_f32() * (1. - fraction) / fraction;
        Some(if left < 5. {
            "A few seconds left".into()
        } else if left < 60. {
            format!("About {} s left", (left / 5.).round() as u32 * 5)
        } else if left < 3600. {
            let minutes = (left / 60.).round() as u32;
            format!("About {minutes} min left")
        } else {
            format!("About {:.0} h left", left / 3600.)
        })
    }
}

/// "1.2 of 3.4 GB", in the larger amount's unit.
fn sizes(done: u64, total: u64) -> String {
    let whole = crate::properties::human_size(total);
    match whole.split_once(' ') {
        Some((_, unit)) if unit != "bytes" && unit != "byte" => {
            let scale = match unit {
                "kB" => 1e3,
                "MB" => 1e6,
                "GB" => 1e9,
                "TB" => 1e12,
                "PB" => 1e15,
                _ => 1e18,
            };
            format!("{:.1} of {whole}", done as f64 / scale)
        }
        _ => format!("{done} of {whole}"),
    }
}

pub type Shared = Arc<Mutex<State>>;

thread_local! { static ACTIVE: RefCell<Option<Shared>> = const { RefCell::new(None) }; }

/// Runs `f` with `shared` receiving its progress.
pub fn run<T>(shared: &Shared, f: impl FnOnce() -> T) -> T {
    if let Ok(mut s) = shared.lock() {
        *s = State {
            started: Some(Instant::now()),
            asks: s.asks,
            ..Default::default()
        };
    }
    ACTIVE.with(|a| *a.borrow_mut() = Some(shared.clone()));
    let result = f();
    ACTIVE.with(|a| a.borrow_mut().take());
    CURRENT.with(|c| c.set(None));
    result
}

fn with(change: impl FnOnce(&mut State)) {
    ACTIVE.with(|a| {
        if let Some(shared) = &*a.borrow()
            && let Ok(mut s) = shared.lock()
        {
            change(&mut s)
        }
    })
}

/// Asks what to do about `path`, which failed for `reason`, and waits: `None`
/// if there's no one to ask, and `Stop` once `cancelled`.
pub(crate) fn ask(
    path: PathBuf,
    reason: &str,
    moving: bool,
    cancelled: &impl Fn() -> bool,
) -> Option<Answer> {
    let mut asked = None;
    with(|s| {
        if s.spared.iter().any(|spared| spared == reason) {
            asked = Some(Some(Answer::Skip { alike: true }));
        } else if s.asks {
            asked = Some(None);
            s.answer = None;
            s.question = Some(Problem {
                path,
                reason: reason.to_owned(),
                moving,
            });
        }
    });
    let since = Instant::now();
    let mut answer = asked?;
    while answer.is_none() {
        if cancelled() {
            answer = Some(Answer::Stop);
        } else {
            std::thread::sleep(Duration::from_millis(30));
            // Taken with its question, which else would seem unanswered.
            with(|s| {
                answer = s.answer.take();
                if answer.is_some() {
                    s.question = None;
                }
            });
        }
    }
    with(|s| {
        s.question = None;
        // The wait says nothing of how fast it copies.
        s.started = s.started.map(|started| started + since.elapsed());
        if answer == Some(Answer::Skip { alike: true })
            && !s.spared.iter().any(|spared| spared == reason)
        {
            s.spared.push(reason.to_owned());
        }
    });
    answer
}
/// These were left out.
pub(crate) fn skipped(items: impl IntoIterator<Item = Skipped>) {
    with(|s| s.skipped.extend(items));
}
/// Item `index` won't arrive.
pub(crate) fn left_out(index: usize) {
    with(|s| {
        if let Some(i) = s.items.get_mut(index) {
            i.name = OsString::new();
        }
    });
    finish(index);
}

/// The items this operation will bring in, before any of them starts.
pub fn plan(items: Vec<Item>) {
    with(|s| s.items = items);
}
/// `n` more bytes of item `index` are copied.
fn bytes(index: usize, n: u64) {
    with(|s| {
        if let Some(i) = s.items.get_mut(index) {
            i.done += n;
        }
    });
}
/// Item `index` is in place.
pub fn finish(index: usize) {
    with(|s| {
        if let Some(i) = s.items.get_mut(index) {
            i.finished = true;
            i.done = i.total;
        }
    });
}
/// `done` of `total` steps are complete.
pub fn step(done: usize, total: usize) {
    with(|s| s.steps = Some((done, total)));
}

thread_local! { static CURRENT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) }; }
/// Bytes reported by the copy engine count towards item `index` while `f` runs.
pub fn item<T>(index: usize, f: impl FnOnce() -> T) -> T {
    CURRENT.with(|c| c.set(Some(index)));
    let result = f();
    CURRENT.with(|c| c.set(None));
    result
}
/// Bytes reported from here on count towards item `index`.
pub fn enter(index: usize) {
    CURRENT.with(|c| c.set(Some(index)));
}
/// The current item has reached byte `n` of its input, as a reader that may
/// seek back reports it.
pub fn reached(n: u64) {
    if let Some(index) = CURRENT.with(|c| c.get()) {
        with(|s| {
            if let Some(i) = s.items.get_mut(index) {
                i.done = i.done.max(n);
            }
        });
    }
}
/// The copy engine wrote `n` bytes of the current item.
pub fn copied(n: u64) {
    if let Some(index) = CURRENT.with(|c| c.get()) {
        bytes(index, n)
    }
}

/// A shown fraction that eases toward the true one and never goes back, so
/// the bar glides between reports instead of jumping. It also learns the
/// job's pace from its reports and keeps moving at it between them, never
/// past the true fraction, so a slow job's bar doesn't stop and start.
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_items_and_bytes() {
        let shared = Shared::default();
        run(&shared, || {
            plan(vec![
                Item {
                    dir: "/d".into(),
                    name: "a".into(),
                    directory: false,
                    total: 3_000_000,
                    done: 0,
                    finished: false,
                    zip: None,
                },
                Item {
                    dir: "/d".into(),
                    name: "b".into(),
                    directory: false,
                    total: 1_000_000,
                    done: 0,
                    finished: false,
                    zip: None,
                },
            ]);
            item(0, || copied(1_500_000));
            copied(99);
        });
        let s = shared.lock().unwrap();
        assert_eq!(s.fraction(), Some(1_500_000. / 4_000_000.));
        assert_eq!(s.detail(), "0 of 2, 1.5 of 4.0 MB");
        assert_eq!(s.items[0].fraction(), 0.5);
        assert_eq!(sizes(512, 900), "512 of 900 bytes");
    }
}

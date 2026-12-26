//! PDFs, drawn a page at a time by a worker of their own.
//!
//! The worker is this program again, locked down before it reads any of the
//! file as the preview worker is. It lives as long as the PDF is open, so what
//! it has read, and its fonts, serve every page. It's asked for a page by
//! number and width, and answers with the pixels, or for its text: what the
//! file says, or what can be read in a picture of the page (`scan`). It's asked
//! for the page's links the same way.
//!
//! A password goes to it ahead of all that, down the same pipe: never where
//! other programs could see it, as what a program is started with can be.
//!
//! If a page brings it down, or takes too long, only that page is lost: the
//! next one asked for starts it again.
use crate::{
    media::{Frame, confine},
    pdf_links::{self, Finder, Link},
    pdf_text::{self, Words},
    scan,
};
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::{InterpreterCache, InterpreterSettings},
    hayro_syntax::{self, DecryptionError, LoadPdfError},
    vello_cpu::color::palette::css::WHITE,
};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Mode, OFlags, open},
    mm::{MapFlags, ProtFlags, mmap},
};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) const MODE: &str = "--pdf-worker-v1";
/// The most pixels a page is drawn with: a page of a very odd shape is drawn
/// smaller.
const PIXELS: f32 = 24e6;
const WIDEST: u32 = 4096;
/// Asked for in place of a width, it's a page's text that's wanted.
const TEXT: u32 = 0;
/// Or it's the text in a picture of the page.
const SCAN: u32 = u32::MAX;
/// Or its links.
const LINKS: u32 = u32::MAX - 1;
/// How long the longer side of that picture is.
const SCANNED: f32 = 2400.;
/// More pages than any real PDF has.
const PAGES: usize = 200_000;
/// The largest file, which is mapped rather than read into memory.
const LARGEST: u64 = 4 << 30;
const PATIENCE: Duration = Duration::from_secs(12);
/// Longer than any PDF's password.
const PASSWORD: usize = 1024;
/// Reading a scan takes a second or two on a fast computer.
const READING: Duration = Duration::from_secs(60);

/// Why a PDF can't be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// It opens only with a password, and not with the one given.
    Locked,
    Unreadable,
}
impl From<io::Error> for Closed {
    fn from(_: io::Error) -> Self {
        Closed::Unreadable
    }
}

/// How large a page `(width, height)` in points is drawn when it's wanted
/// `width` pixels wide.
fn drawn(page: (f32, f32), width: u32) -> (u16, u16) {
    let width = width.clamp(1, WIDEST) as f32;
    let shape = page.1 / page.0;
    let width = width.min((PIXELS / shape).sqrt()).min(16_000. / shape);
    let side = |edge: f32| (edge.round() as u16).max(1);
    (side(width), side(width * shape))
}
/// A page's size that can be laid out and drawn, whatever the file says.
fn sane((width, height): (f32, f32)) -> (f32, f32) {
    let right = |edge: f32| edge.is_finite() && (1. ..=1e6).contains(&edge);
    match right(width) && right(height) {
        true => (width, height),
        false => (612., 792.),
    }
}

/// An open PDF. Everything here waits: keep it off the UI thread.
pub struct Pdf {
    executable: PathBuf,
    file: File,
    password: Arc<str>,
    worker: Option<Worker>,
    sizes: Vec<(f32, f32)>,
}
struct Worker {
    process: Child,
    asks: ChildStdin,
    answers: ChildStdout,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Pdf {
    /// `executable` as for [`crate::media::Decoder::new`]. `password` is empty
    /// until one's needed.
    pub fn open(executable: PathBuf, path: &Path, password: Arc<str>) -> Result<Self, Closed> {
        assert!(executable.is_absolute(), "the worker needs a whole path");
        // Not a pipe or a device, which opening could wait on.
        let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let pin = File::from(open(path, flags, Mode::empty()).map_err(io::Error::from)?);
        let about = pin.metadata()?;
        if !about.is_file() || about.len() == 0 || about.len() > LARGEST {
            return Err(Closed::Unreadable);
        }
        let file = File::open(crate::linux::fd_path(&pin))?;
        let (worker, sizes) = Worker::start(&executable, &file, &password)?;
        Ok(Pdf {
            executable,
            file,
            password,
            worker: Some(worker),
            sizes,
        })
    }
    /// Each page's width and height, in points.
    pub fn sizes(&self) -> &[(f32, f32)] {
        &self.sizes
    }
    /// A page, `width` pixels wide unless that's too many.
    pub fn draw(&mut self, page: usize, width: u32) -> io::Result<Frame> {
        let size = *self.sizes.get(page).ok_or(io::ErrorKind::InvalidInput)?;
        self.ask(|worker| worker.draw(page, size, width.clamp(1, WIDEST)))
    }
    /// What a page says, and where. A scan says nothing, unless whoever made
    /// it had its text recognized.
    pub fn words(&mut self, page: usize) -> io::Result<Words> {
        self.sizes.get(page).ok_or(io::ErrorKind::InvalidInput)?;
        self.ask(|worker| worker.words(page, TEXT, PATIENCE))
    }
    /// What can be read in a picture of a page, for one that says nothing. It
    /// takes a second or more, and nothing else is answered meanwhile.
    pub fn scanned(&mut self, page: usize) -> io::Result<Words> {
        self.sizes.get(page).ok_or(io::ErrorKind::InvalidInput)?;
        self.ask(|worker| worker.words(page, SCAN, READING))
    }
    /// A page's links to the web and to other pages.
    pub fn links(&mut self, page: usize) -> io::Result<Vec<Link>> {
        let pages = self.sizes.len();
        self.sizes.get(page).ok_or(io::ErrorKind::InvalidInput)?;
        self.ask(|worker| {
            let bytes = worker.told(page, LINKS, pdf_links::MOST, PATIENCE)?;
            pdf_links::from_bytes(&bytes, pages).ok_or_else(|| io::ErrorKind::InvalidData.into())
        })
    }
    fn ask<T>(&mut self, what: impl FnOnce(&mut Worker) -> io::Result<T>) -> io::Result<T> {
        let mut worker = match self.worker.take() {
            Some(worker) => worker,
            None => {
                Worker::start(&self.executable, &self.file, &self.password)
                    .map_err(|_| io::Error::other("The PDF no longer opens"))?
                    .0
            }
        };
        let answer = what(&mut worker)?;
        // Kept only if that went well.
        self.worker = Some(worker);
        Ok(answer)
    }
}

impl Worker {
    fn start(
        executable: &Path,
        file: &File,
        password: &str,
    ) -> Result<(Self, Vec<(f32, f32)>), Closed> {
        if password.len() > PASSWORD {
            return Err(Closed::Locked);
        }
        let mut process = Command::new(executable)
            .arg(MODE)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // The three it may have open are what it's asked, what it
            // answers, and the file.
            .stderr(file.try_clone()?)
            .spawn()?;
        let mut worker = Worker {
            asks: process.stdin.take().unwrap(),
            answers: process.stdout.take().unwrap(),
            process,
        };
        let length = (password.len() as u32).to_le_bytes();
        worker.asks.write_all(&length)?;
        worker.asks.write_all(password.as_bytes())?;
        let by = Instant::now() + PATIENCE;
        let mut head = [0; 8];
        worker.read(&mut head, by)?;
        let count = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        match &head[..4] {
            b"PDF1" if (1..=PAGES).contains(&count) => {}
            b"LOCK" => return Err(Closed::Locked),
            _ => return Err(Closed::Unreadable),
        }
        let mut sizes = vec![0; count * 8];
        worker.read(&mut sizes, by)?;
        let (numbers, _) = sizes.as_chunks::<4>();
        let numbers: Vec<f32> = numbers
            .iter()
            .map(|four| f32::from_le_bytes(*four))
            .collect();
        let (pairs, _) = numbers.as_chunks::<2>();
        let sizes = pairs.iter().map(|[width, height]| sane((*width, *height)));
        Ok((worker, sizes.collect()))
    }
    fn draw(&mut self, page: usize, size: (f32, f32), width: u32) -> io::Result<Frame> {
        self.ask(page, width)?;
        let (width, height) = drawn(size, width);
        let mut pixels = vec![0; usize::from(width) * usize::from(height) * 4];
        self.read(&mut pixels, Instant::now() + PATIENCE)?;
        Frame::from_bgra8(width.into(), height.into(), pixels)
            .ok_or_else(|| io::Error::other("Invalid page"))
    }
    fn words(&mut self, page: usize, kind: u32, patience: Duration) -> io::Result<Words> {
        let bytes = self.told(page, kind, Words::MOST, patience)?;
        Words::from_bytes(&bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }
    /// What the worker has to say of a page, `most` bytes of it.
    fn told(
        &mut self,
        page: usize,
        kind: u32,
        most: usize,
        patience: Duration,
    ) -> io::Result<Vec<u8>> {
        self.ask(page, kind)?;
        let by = Instant::now() + patience;
        let mut length = [0; 4];
        self.read(&mut length, by)?;
        let length = u32::from_le_bytes(length) as usize;
        if length > most {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; length];
        self.read(&mut bytes, by)?;
        Ok(bytes)
    }
    fn ask(&mut self, page: usize, width: u32) -> io::Result<()> {
        let mut ask = [0; 8];
        ask[..4].copy_from_slice(&(page as u32).to_le_bytes());
        ask[4..].copy_from_slice(&width.to_le_bytes());
        self.asks.write_all(&ask)
    }
    /// Fills `into`, unless that takes too long.
    fn read(&mut self, into: &mut [u8], by: Instant) -> io::Result<()> {
        let mut got = 0;
        while got < into.len() {
            let left = by.saturating_duration_since(Instant::now());
            let left = Timespec {
                tv_sec: left.as_secs() as i64,
                tv_nsec: left.subsec_nanos().into(),
            };
            match poll(
                &mut [PollFd::new(&self.answers, PollFlags::IN)],
                Some(&left),
            ) {
                Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
                Err(rustix::io::Errno::INTR) => continue,
                answer => answer?,
            };
            match self.answers.read(&mut into[got..])? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                more => got += more,
            }
        }
        Ok(())
    }
}

/// The file, mapped: only the parts of it that are read take memory, and the
/// system can have those back.
struct Mapped(&'static [u8]);
impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        self.0
    }
}
#[allow(unsafe_code)]
fn map(file: impl rustix::fd::AsFd) -> io::Result<Mapped> {
    let length = usize::try_from(rustix::fs::fstat(&file)?.st_size).unwrap_or(0);
    if length == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Private and only read, and mapped until the process ends. Should the
    // file be cut short meanwhile, a read past its end stops this process,
    // which the app takes as a page that couldn't be drawn.
    let bytes = unsafe {
        let start = mmap(
            std::ptr::null_mut(),
            length,
            ProtFlags::READ,
            MapFlags::PRIVATE,
            file,
            0,
        )?;
        std::slice::from_raw_parts(start.cast::<u8>(), length)
    };
    Ok(Mapped(bytes))
}

/// The worker itself: draws what it's asked for until nothing more is.
pub(crate) fn worker() -> i32 {
    let Ok(file) = map(io::stderr()) else {
        return 71;
    };
    let memory = (1 << 30) + file.0.len() as u64;
    // Long enough to read hundreds of scanned pages.
    if confine(memory, 3600).is_err() {
        return 70;
    }
    match serve(file) {
        Ok(()) => 0,
        Err(_) => 71,
    }
}
/// The password it's to open the file with, which comes first.
fn password() -> io::Result<String> {
    let mut length = [0; 4];
    io::stdin().read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > PASSWORD {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut password = vec![0; length];
    io::stdin().read_exact(&mut password)?;
    String::from_utf8(password).map_err(io::Error::other)
}
fn serve(file: Mapped) -> io::Result<()> {
    let mut answers = io::stdout().lock();
    let mut say = |bytes: &[u8]| answers.write_all(bytes).and_then(|()| answers.flush());
    let password = password()?;
    let pdf = match hayro_syntax::Pdf::new_with_password(Arc::new(file), &password) {
        Ok(pdf) => pdf,
        Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
            return say(b"LOCK\0\0\0\0");
        }
        Err(_) => return say(b"NONE\0\0\0\0"),
    };
    let pages = pdf.pages();
    let sizes: Vec<_> = pages
        .iter()
        .map(|page| sane(page.render_dimensions()))
        .collect();
    let mut head = b"PDF1".to_vec();
    head.extend((sizes.len() as u32).to_le_bytes());
    for (width, height) in &sizes {
        head.extend(width.to_le_bytes());
        head.extend(height.to_le_bytes());
    }
    say(&head)?;
    let cache = RenderCache::new();
    let fonts = InterpreterCache::new();
    let reading = InterpreterSettings::default();
    let mut reader = scan::Reader::default();
    let mut finder = Finder::new(&pdf);
    let mut ask = [0; 8];
    while io::stdin().read_exact(&mut ask).is_ok() {
        let number = |at: usize| u32::from_le_bytes(ask[at..at + 4].try_into().unwrap());
        let index = number(0) as usize;
        let (Some(page), Some(size)) = (pages.get(index), sizes.get(index)) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut tell = |bytes: &[u8]| {
            say(&(bytes.len() as u32).to_le_bytes())?;
            say(bytes)
        };
        let wide = match number(4) {
            TEXT => {
                tell(&pdf_text::read(page, &fonts, &reading).to_bytes())?;
                continue;
            }
            LINKS => {
                tell(&pdf_links::to_bytes(&finder.links(page)))?;
                continue;
            }
            SCAN => (size.0 * SCANNED / size.0.max(size.1)).ceil() as u32,
            wide => wide,
        };
        let (width, height) = drawn(*size, wide);
        let real = page.render_dimensions();
        // A little over, so rounding down gives the size said.
        let scale = |to: u16, from: f32| (f32::from(to) + 0.01) / from;
        let settings = PixmapSettings {
            x_scale: scale(width, real.0),
            y_scale: scale(height, real.1),
            bg_color: WHITE,
        };
        let mut drawn = hayro::render(
            page,
            &cache,
            &reading,
            &RenderSettings::default(),
            &settings,
        );
        if (drawn.width(), drawn.height()) != (width, height) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let pixels = drawn.data_as_u8_slice_mut();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        if number(4) == SCAN {
            let picture = scan::Picture {
                width: width.into(),
                height: height.into(),
                pixels,
            };
            let words = reader.read(&picture, size.0 / f32::from(width));
            tell(&words.map_err(io::Error::other)?.to_bytes())?;
            continue;
        }
        say(pixels)?;
    }
    Ok(())
}

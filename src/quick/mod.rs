//! The quick view: a file filling the window, over plain black, with its
//! controls on glass. A swipe or the arrow keys go to the next one.
//!
//! It's a view of its own over the folder's, which it covers. A video's
//! frames, and the seek bar's, are painted by themselves as they come, and
//! nothing of either view is made again for them.
mod app;
mod crisp;
mod drive;
mod edit;
mod film;
mod flight;
mod glass;
mod leaves;
mod playing;
mod scrub;
mod seek;
mod trim;
mod zoom;

use crate::{Browser, Cmd, design::icon, label, media, view, view::Scroll};

use drive::Drive;
use edit::Editing;
pub(crate) use flight::Origin;
use flight::{Flight, Free};
use jellyfiche_core::{
    catalog::Entry,
    edited,
    pdf::{Closed, Pdf},
};
use leaves::{By, Leaves, Room};
use playing::{Playing, Still};
use skaera::widgets::{
    Button, Pager, PagerState, StatusPage, Style,
    motion::{self, Fade},
};
use skaera::{
    AnyElement, App, Context, Corners, Div, FocusHandle, FontWeight, Hsla, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point,
    RenderImage, ScrollDelta, ScrollWheelEvent, SharedString, Task, TouchHold, TouchHoldEvent,
    TouchPhase, WeakEntity, Window, canvas, div, img, prelude::*, px, white,
};
use std::{
    cell::Cell, collections::BTreeSet, path::PathBuf, rc::Rc, sync::Arc, time::Duration,
    time::Instant,
};
use zoom::{Look, Zoom};

/// The controls go this long after the last move.
pub(crate) const LEAVE: Duration = Duration::from_millis(2600);
const HEADER: f32 = 72.;
/// How long a PDF's pages are left be before scans among them are read.
const SETTLED: Duration = Duration::from_millis(400);
/// How far apart files are as a swipe goes from one to the next.
const GAP: f32 = 24.;
/// How far what comes in at the foot rises.
const RISE: f32 = 14.;
/// Two taps come within this of each other.
const TWICE: Duration = Duration::from_millis(280);
/// This near the top or the foot, text being chosen brings more into view.
const EDGE: f32 = 28.;
/// A glass button within its rim: what lights fills it.
const INSIDE: f32 = 42.;
/// How near the seek bar's playhead takes hold of it, for a pointer and for a
/// finger.
const REACH: (f64, f64) = (8., 22.);
/// How many times further than two fingers on a touchpad Skaera scrolls. On the
/// seek bar the playhead goes only as far as they do.
const TOUCHPAD: f64 = 3.;
/// The most of a file's name the header has.
const NAME: f32 = 420.;
/// Where the name of the app that opens the file begins, past its picture.
const APP: f32 = 44.;
const SETTINGS: f32 = 165.;
const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 3.];
/// How far apart they are on the dial.
const STEP: f32 = 59.;
/// The one chosen, in the dial's middle.
const CHOSEN: (f32, f32) = (78., 44.);

/// Whether there's a view of this kind of file, rather than only its name.
pub(crate) fn shows(entry: &Entry) -> bool {
    let key = crate::file_types::type_key(&entry.name);
    match view::kind(entry) {
        "image" | "video" | "file-code" | "subtitles" => true,
        // Written for an app of their own, not as plain text or sound.
        "file-text" => matches!(key.as_str(), "PDF" | "TXT" | "MD" | "TEX" | "BIB" | "LOG"),
        "music" => !matches!(key.as_str(), "MIDI" | "MID" | "FLP" | "ALS" | "LOGICX"),
        "table" => matches!(key.as_str(), "CSV" | "TSV"),
        "sliders" => !matches!(key.as_str(), "DLL" | "SO" | "KO" | "REG"),
        _ => false,
    }
}

fn is_pdf(entry: &Entry) -> bool {
    !entry.directory && crate::file_types::type_key(&entry.name) == "PDF"
}

/// Whether the controls may go.
enum Leave {
    Now,
    /// Not while they're in use.
    Later,
    /// They're all there is to look at.
    Never,
}

/// A file read as text, or what it turns out to be.
enum Written {
    Text(SharedString),
    /// A recording: its name ends as TypeScript's does.
    Film,
    Neither,
}
fn read(path: &std::path::Path) -> Written {
    if jellyfiche_player::source::is_recording(path) {
        return Written::Film;
    }
    match crate::quick_text(path) {
        Ok(text) => Written::Text(text),
        Err(_) => Written::Neither,
    }
}

/// A file and where it is.
#[derive(Clone)]
pub(crate) struct Item {
    pub(crate) entry: Entry,
    pub(crate) path: PathBuf,
    /// It's in the Trash, or somewhere else it isn't to be changed.
    pub(crate) fixed: bool,
    /// The folder's small picture of it, to show until the large one's here.
    pub(crate) small: Option<Arc<RenderImage>>,
}
impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.entry.inode == other.entry.inode
    }
}

/// What there is to see of a file.
pub(crate) enum Content {
    /// Not asked for yet: it's beside the one that shows.
    Waiting,
    Loading,
    /// A picture, still or moving.
    Picture(Arc<RenderImage>),
    Text(SharedString),
    Leaves(Box<Leaves>),
    Playing(Box<Playing>),
    /// Nothing, and why.
    Nothing(&'static str, String),
}
struct Page {
    item: Item,
    content: Content,
    /// Which of a moving picture's frames shows.
    frame: usize,
    /// A song's cover, large, or a video's picture until it's open.
    cover: Option<Arc<RenderImage>>,
    /// How far down it is, if there's more of it than fits.
    scroll: Scroll,
    /// The arrow keys, scrolling it.
    drive: Drive,
    /// Where it was when it was left, in seconds.
    left: Option<f64>,
    /// The frame there, to show until it's open again and has come to it.
    still: Option<Rc<Still>>,
    /// Whether it can be trimmed or turned, once that's known.
    edits: Option<bool>,
    /// The app it opens in, if any, once that's known.
    app: Option<Option<app::App>>,
    _app: Option<Task<()>>,
    /// The picture coming in over the folder's small one.
    sharp: Fade,
    /// The picture in more detail, while it's zoomed into.
    finer: Option<Arc<RenderImage>>,
    _finer: Option<Task<()>>,
    /// A video's small pictures, made before it's come to.
    ahead: Option<film::Ahead>,
    _task: Option<Task<()>>,
}

pub(crate) struct QuickView {
    browser: WeakEntity<Browser>,
    pub(crate) focus: FocusHandle,
    ring: skaera::widgets::focus::Ring,
    page: Page,
    /// The ones before and after, ready to be swiped to.
    beside: [Option<Page>; 2],
    pager: PagerState,
    /// Fingers are down, and may take the pages anywhere.
    swiping: bool,
    /// The pages come to rest on the first or the last file.
    landing: bool,
    /// How large the window is, for laying pages out.
    room: Room,
    /// Where a PDF's first page is: its top, and the window's left.
    leaves_from: Rc<Cell<Point<Pixels>>>,
    zoom: Zoom,
    /// Zoomed in, only what it shows is there: no controls.
    bare: Fade,
    /// Until it's plain a tap isn't the first of two.
    tapped: Option<Task<()>>,
    /// Where a drag that moves what's zoomed has got to.
    dragged: Option<Point<Pixels>>,
    /// On its way out of the file, or back into it, or pulled by fingers.
    flight: Flight,
    /// Each control at the foot, coming in once the file has it.
    came: [Fade; 4],
    pub(crate) phone: bool,
    pub(crate) touch: bool,
    pub(crate) keyboard: bool,
    controls: Fade,
    moved: Instant,
    leaving: Option<Task<()>>,
    settings: Fade,
    /// Where the dial is, in steps, and where a finger has hold of it.
    dial: motion::Glide,
    dialled: Option<(f32, f32)>,
    /// Where fingers scrolling along the bar set out from, and have got to.
    scrolled: Option<(f64, f64)>,
    /// Where the seek bar is, whose fingers are its own.
    bar: Option<skaera::Hitbox>,
    /// It's a finger on the screen that has the bar.
    fingered: bool,
    /// Where the page was pressed, to tell a click from a drag.
    pressed: Option<Point<Pixels>>,
    edit: Option<Editing>,
    /// How wide the pictures on the trimming bar are together.
    strip_width: f32,
    /// Where a finger has hold of something there.
    finger: Option<f32>,
    resting: Option<Task<()>>,
}

impl QuickView {
    pub(crate) fn new(
        browser: WeakEntity<Browser>,
        ring: skaera::widgets::focus::Ring,
        item: Item,
        beside: [Option<Item>; 2],
        from: Option<Origin>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = QuickView {
            browser,
            focus: cx.focus_handle(),
            ring,
            page: Page::waiting(item),
            beside: beside.map(|item| item.map(Page::waiting)),
            pager: PagerState::default(),
            swiping: false,
            landing: false,
            room: Room::default(),
            leaves_from: Rc::default(),
            zoom: Zoom::default(),
            bare: Fade::new(motion::MOVE, 0.),
            tapped: None,
            dragged: None,
            flight: Flight::new(from),
            came: std::array::from_fn(|_| Fade::new(motion::MOVE, 0.)),
            phone: false,
            touch: false,
            keyboard: false,
            controls: Fade::new(motion::QUICK, 1.),
            moved: motion::now(),
            leaving: None,
            settings: Fade::new(motion::MOVE, 0.),
            dial: motion::Glide::new(speed_at(1.)),
            dialled: None,
            scrolled: None,
            bar: None,
            fingered: false,
            pressed: None,
            edit: None,
            strip_width: 1.,
            finger: None,
            resting: None,
        };
        view.load(w, cx);
        view.wake(w, cx);
        view
    }
    pub(crate) fn scroll(&self) -> &Scroll {
        &self.page.scroll
    }
    #[cfg(test)]
    pub(crate) fn content(&self) -> &Content {
        &self.page.content
    }
    /// Where the seek bar is, and whether something has hold of it.
    #[cfg(test)]
    pub(crate) fn seeking(&self) -> Option<(f64, bool)> {
        match &self.page.content {
            Content::Playing(playing) => Some((playing.scrub.at(), playing.scrub.held())),
            _ => None,
        }
    }
    /// How far off its place the page is, and whether it's the last.
    #[cfg(test)]
    pub(crate) fn swiped_to(&self) -> (f32, bool) {
        (self.pager.offset(), self.beside[1].is_none())
    }
    #[cfg(test)]
    pub(crate) fn set_text(&mut self, text: String) {
        self.page.content = Content::Text(text.into());
    }

    /// A PDF, as though it had been opened, with pages of these sizes.
    #[cfg(test)]
    pub(crate) fn set_pdf(&mut self, sizes: &[(f32, f32)]) {
        self.page.content = Content::Leaves(Box::new(Leaves::new(sizes)));
    }

    /// How far in it's going, and whether the controls make way.
    #[cfg(test)]
    pub(crate) fn zoomed_in(&self) -> (f32, bool) {
        let gone = self.bare.to() == 1. || self.controls.to() == 0.;
        (self.zoom.heading(), gone)
    }

    /// A picture, as though it had been decoded, that may be turned.
    #[cfg(test)]
    pub(crate) fn set_picture(&mut self, width: u32, height: u32) {
        let pixels = image::RgbaImage::new(width, height);
        let image = RenderImage::new([image::Frame::new(pixels)]);
        self.page.content = Content::Picture(Arc::new(image));
        self.page.edits = Some(true);
    }

    /// Goes to a file, `by` on or back from the one that shows; `slides`
    /// unless a swipe has already brought it.
    pub(crate) fn show(
        &mut self,
        item: Item,
        beside: [Option<Item>; 2],
        by: i32,
        slides: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.end_edit(cx);
        self.page.drop_finer(cx);
        if slides && motion::animate(cx) {
            self.pager.slide(by);
        }
        let mut about: Vec<Page> = std::mem::take(&mut self.beside)
            .into_iter()
            .flatten()
            .collect();
        about.push(std::mem::replace(&mut self.page, Page::waiting(item)));
        let mut take = |item: &Item| {
            let at = about.iter().position(|page| page.item == *item)?;
            Some(about.swap_remove(at))
        };
        if let Some(page) = take(&self.page.item) {
            self.page = page;
        }
        self.beside = beside.map(|item| {
            let item = item?;
            Some(take(&item).unwrap_or_else(|| Page::waiting(item)))
        });
        // The last that way: it's come half in already.
        if !slides && !self.swiping && self.beside[usize::from(by > 0)].is_none() {
            self.come_to_rest();
        }
        // One left behind plays no more, and holds no picture.
        for page in about {
            page.let_go(cx);
        }
        for page in self.beside.iter_mut().flatten() {
            if let Content::Playing(playing) = &page.content {
                playing.player.pause();
            }
        }
        (self.zoom, self.tapped, self.dragged) = Default::default();
        self.flight.arrive();
        self.bare.head_for(0., motion::animate(cx));
        self.settings = Fade::new(motion::MOVE, 0.);
        (self.dialled, self.scrolled, self.fingered) = (None, None, false);
        let speed = self.playing().map_or(1., |playing| playing.speed);
        self.dial = motion::Glide::new(speed_at(speed));
        self.load(w, cx);
        self.wake(w, cx);
        cx.notify();
    }
    /// It was opened while `gone`, showing the same file, was on its way back.
    pub(crate) fn turn_back(&mut self, gone: &Self) {
        if gone.page.item == self.page.item {
            self.flight.turn_back(&gone.flight);
        }
    }
    pub(crate) fn is_closing(&self) -> bool {
        self.flight.is_closing()
    }
    pub(crate) fn is_opening(&self) -> bool {
        self.flight.is_opening()
    }
    /// Closed, and back where it came from.
    pub(crate) fn is_gone(&self) -> bool {
        self.flight.is_gone()
    }
    pub(crate) fn entry(&self) -> &Entry {
        &self.page.item.entry
    }
    /// Whether it has the picture of the file called `name`, whose place in
    /// the folder is empty meanwhile.
    pub(crate) fn has_picture_of(&self, name: &std::ffi::OsStr) -> bool {
        let back = !self.is_closing() || self.flight.from.is_some();
        back && self.flight.covers() == 1.
            && self.page.is_picture()
            && self.page.item.entry.name == name
    }
    /// It's closing, back `into` the file's own picture if that's in sight:
    /// what plays stops, and pictures are let go of.
    pub(crate) fn close(&mut self, into: Option<Origin>, cx: &mut Context<Self>) {
        self.end_edit(cx);
        self.flight.close(into);
        cx.notify();
        if let Content::Playing(playing) = &self.page.content {
            playing.player.pause();
        }
        for page in std::mem::take(&mut self.beside).into_iter().flatten() {
            page.let_go(cx);
        }
    }
    pub(crate) fn drop_pictures(&mut self, cx: &mut Context<Self>) {
        self.end_edit(cx);
        let item = self.page.item.clone();
        std::mem::replace(&mut self.page, Page::waiting(item)).let_go(cx);
        self.close(None, cx);
    }

    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.measure(w);
        if matches!(self.page.content, Content::Waiting) {
            self.load_page(w, cx);
        }
        self.ask_if_edits(cx);
        match &self.page.content {
            Content::Playing(playing) => playing.player.play(),
            // Seen beside another, it's there but not open.
            Content::Leaves(leaves) if !leaves.is_open() => self.page.open_leaves(cx),
            _ => {}
        }
        self.page.load_app(cx);
    }
    fn load_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let item = self.page.item.clone();
        let entry = &item.entry;
        let kind = match entry.directory {
            true => "folder",
            false => view::kind(entry),
        };
        match kind {
            "image" => self.page.load_picture(cx),
            _ if is_pdf(entry) => self.page.open_leaves(cx),
            "video" | "music" => self.open_playing(kind == "music", w, cx),
            "folder" => self.page.content = Content::Nothing("No preview", "Folder".into()),
            // Any other may be written plainly, whatever it's called.
            _ => {
                self.page.content = Content::Loading;
                self.page._task = Some(cx.spawn_in(w, async move |this, cx| {
                    let path = item.path.clone();
                    let text = cx
                        .background_executor()
                        .spawn(async move { read(&path) })
                        .await;
                    let _ = this.update_in(cx, |view, w, cx| {
                        let content = match text {
                            Written::Film if view.page.item == item => {
                                return view.open_playing(false, w, cx);
                            }
                            Written::Text(text) => Content::Text(text),
                            Written::Film => Content::Waiting,
                            Written::Neither => {
                                Content::Nothing("No preview", view::type_label(&item.entry))
                            }
                        };
                        view.set(&item, cx, |page, _| page.content = content);
                    });
                }));
            }
        }
        // The pictures beside it come once it's here itself.
        if !matches!(self.page.content, Content::Loading) {
            self.load_beside(cx);
        }
    }
    /// Finds out which files can be trimmed or turned, and saved: those beside
    /// too, so Edit stays as one goes to another.
    fn ask_if_edits(&mut self, cx: &mut Context<Self>) {
        for page in std::iter::once(&mut self.page).chain(self.beside.iter_mut().flatten()) {
            page.ask_if_edits(cx);
        }
    }
    fn load_beside(&mut self, cx: &mut Context<Self>) {
        for page in self.beside.iter_mut().flatten() {
            page.load_app(cx);
            if !matches!(page.content, Content::Waiting) || page.item.entry.directory {
                continue;
            }
            match view::kind(&page.item.entry) {
                "image" => page.load_picture(cx),
                _ if is_pdf(&page.item.entry) && page._task.is_none() => {
                    page.load_first_leaf(self.room, cx);
                }
                "video" => {
                    if page.cover.is_none() && page._task.is_none() {
                        page.load_still(cx);
                    }
                    page.ahead
                        .get_or_insert_with(|| film::Ahead::new(&page.item.path));
                }
                _ => {}
            }
        }
    }
    /// Changes the page of `item`, if it's still about.
    fn set(
        &mut self,
        item: &Item,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Page, &mut Context<Self>),
    ) {
        let shows = self.page.item == *item;
        let page = std::iter::once(&mut self.page)
            .chain(self.beside.iter_mut().flatten())
            .find(|page| page.item == *item);
        if let Some(page) = page {
            change(page, cx);
            self.ask_if_edits(cx);
            if shows {
                self.load_beside(cx);
            }
            cx.notify();
        }
    }
    /// A page of a PDF has been drawn, or can't be.
    fn turn_up(
        &mut self,
        item: &Item,
        leaf: usize,
        wide: u32,
        picture: Option<leaves::Strips>,
        cx: &mut Context<Self>,
    ) {
        let page = std::iter::once(&mut self.page)
            .chain(self.beside.iter_mut().flatten())
            .find(|page| page.item == *item);
        if let Some(Content::Leaves(leaves)) = page.map(|page| &mut page.content) {
            for old in leaves.turn_up(leaf, wide, picture) {
                cx.drop_image(old, None);
            }
            cx.notify();
        }
    }
    fn open_playing(&mut self, sound: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.page.content = Content::Loading;
        self.page.ahead = None;
        let item = self.page.item.clone();
        let (woken, wakes) = async_channel::bounded(1);
        self.page._task = Some(cx.spawn_in(w, async move |this, cx| {
            let path = item.path.clone();
            // A song's cover.
            let still = {
                let path = path.clone();
                cx.background_executor()
                    .spawn(async move { sound.then(|| media::decode_large(&path, || false).ok()) })
            };
            let opened = cx
                .background_executor()
                .spawn(async move {
                    Playing::open(&path, move || {
                        let _ = woken.try_send(());
                    })
                })
                .await;
            let found = opened.is_ok();
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    page.content = match opened {
                        Ok(opened) => {
                            let mut playing = Playing::new(opened);
                            if let Some(left) = page.left.take() {
                                playing.go(left);
                            }
                            Content::Playing(Box::new(playing))
                        }
                        Err(error) => Content::Nothing("Can't play this", error.to_string()),
                    };
                });
            });
            if let Some(cover) = still.await.flatten() {
                let _ = this.update(cx, |view, cx| {
                    view.set(&item, cx, |page, _| {
                        let frame = image::Frame::new(cover);
                        page.cover = Some(Arc::new(RenderImage::new([frame])));
                    });
                });
            }
            while found && wakes.recv().await.is_ok() {
                let alive = this.update_in(cx, |view, w, cx| view.heard(&item, w, cx));
                if alive.is_err() {
                    return;
                }
            }
        }));
    }
    /// The player has something new.
    fn heard(&mut self, item: &Item, w: &mut Window, cx: &mut Context<Self>) {
        if self.page.item != *item {
            return;
        }
        let Content::Playing(playing) = &mut self.page.content else {
            return;
        };
        let plays = playing.last.playing;
        let mut heard = playing.heard();
        // It never got as far as a frame.
        let failed = playing.last.failed && playing.last.frame.is_none();
        for far in playing.stale() {
            cx.drop_image(far, None);
        }
        if failed {
            self.page.content = Content::Nothing("Can't play this", String::new());
            cx.notify();
            return;
        }
        let stopped = plays && !playing.last.playing && !playing.scrub.held();
        let started = !plays && playing.last.playing;
        if self.edit.is_some() {
            self.loop_part();
            heard.round |= self.gather_edit(cx);
        }
        // Stopped, its controls come back, and stay; playing, they go again.
        if stopped || started && self.controls_shown() {
            self.wake(w, cx);
        }
        let there = self.playing().is_some_and(|playing| playing.is_there());
        if there && self.page.still.take().is_some() {
            cx.notify();
        }
        let round = heard.round && (self.controls_shown() || self.page.is_sound());
        match round || heard.said {
            true => cx.notify(),
            false => w.live_on(),
        }
    }
    fn playing(&mut self) -> Option<&mut Playing> {
        match &mut self.page.content {
            Content::Playing(playing) => Some(playing),
            _ => None,
        }
    }

    fn controls_shown(&self) -> bool {
        self.controls.to() > 0. || self.controls.sample().1
    }
    /// The controls come, and go again when nothing's been moved for a while.
    fn wake(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.moved = motion::now();
        if self.controls.to() < 1. {
            self.controls.head_for(1., motion::animate(cx));
            cx.notify();
        }
        if self.leaving.is_none() {
            self.leaving = Some(cx.spawn_in(w, async move |this, cx| {
                loop {
                    let left = this.update_in(cx, |view, w, cx| {
                        let left = LEAVE.saturating_sub(motion::elapsed(view.moved));
                        if !left.is_zero() {
                            return Some(left);
                        }
                        match view.may_leave(cx) {
                            Leave::Now => view.leave(w, cx),
                            // In use: once they aren't, it's time enough.
                            Leave::Later => return Some(LEAVE / 4),
                            Leave::Never => {}
                        }
                        view.leaving = None;
                        None
                    });
                    match left {
                        Ok(Some(left)) => cx.background_executor().timer(left).await,
                        _ => break,
                    }
                }
            }));
        }
    }
    /// Whether the controls may go: not while they're in use, nor when
    /// they're all there is to look at.
    fn may_leave(&self, cx: &App) -> Leave {
        // On its way back, it leaves the keyboard with the folder.
        if self.is_closing() {
            return Leave::Never;
        }
        let looks = match &self.page.content {
            Content::Picture(_) | Content::Leaves(_) => true,
            Content::Playing(playing) => playing.plays() && !self.page.is_sound(),
            _ => false,
        };
        let menu = self
            .browser
            .upgrade()
            .is_some_and(|browser| browser.read(cx).menu_shown().is_some());
        let held = matches!(&self.page.content, Content::Playing(playing) if playing.scrub.held());
        let in_use =
            self.edit.is_some() || self.settings.to() > 0. || self.dialled.is_some() || menu;
        match (looks, in_use || held) {
            (false, _) => Leave::Never,
            (true, true) => Leave::Later,
            (true, false) => Leave::Now,
        }
    }
    fn leave(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.controls.head_for(0., motion::animate(cx));
        // None that's gone from sight has the keyboard: the next key brings
        // them back.
        self.focus.focus(w);
        cx.notify();
    }
    fn toggle_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let to = 1. - self.settings.to();
        self.settings.head_for(to, motion::animate(cx));
        self.wake(w, cx);
        cx.notify();
    }

    /// A key, before the window's own; whether it was one of this view's.
    pub(crate) fn key(&mut self, k: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.wake(w, cx);
        if k == "escape" && self.settings.to() > 0. {
            self.toggle_settings(w, cx);
            self.focus.focus(w);
            return true;
        }
        if self.edits() {
            match k {
                "escape" => self.stop_edit(cx),
                "space" => _ = self.play_part(),
                "tab" => return false,
                // No other file, nor its app, until it's done.
                _ if !self.focus.is_focused(w) => return false,
                "left" | "right" | "," | "." => {
                    let by = if matches!(k, "left" | ",") { -1 } else { 1 };
                    if let Some(playing) = self.playing() {
                        playing.step(by);
                    }
                }
                _ => {}
            }
            cx.notify();
            return true;
        }
        let Some(playing) = self.playing() else {
            return false;
        };
        match k {
            "space" => playing.toggle(),
            "," => playing.step(-1),
            "." => playing.step(1),
            _ => return false,
        }
        cx.notify();
        true
    }
    fn send(&self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let browser = self.browser.clone();
        // The window's view may be the one that's asking.
        w.defer(cx, move |w, cx| {
            let _ = browser.update(cx, |browser, cx| browser.dispatch(cmd, w, cx));
        });
    }

    /// Tab goes round the preview's own controls, never to the window behind.
    fn tab(&self, back: bool, w: &mut Window, cx: &mut App) {
        // More steps than there are controls, so the search always ends.
        for _ in 0..512 {
            match back {
                true => w.focus_prev(),
                false => w.focus_next(),
            }
            if self.focus.is_focused(w) {
                break;
            }
            if self.focus.contains_focused(w, cx) {
                return;
            }
        }
        self.focus.focus(w);
    }

    /// An arrow key scrolls what shows, as long as it's held.
    pub(crate) fn scroll_key(&mut self, down: bool, held: bool, cx: &mut Context<Self>) {
        let scroll = &self.page.scroll;
        if !motion::animate(cx) {
            let by = if down { -drive::LINE } else { drive::LINE };
            scroll.reveal_by(by);
        } else if !held {
            let at = self::down(scroll);
            self.page.drive.press(down, at, motion::now());
        }
        cx.notify();
    }
    /// The text chosen in a PDF.
    pub(crate) fn chosen_text(&self) -> Option<String> {
        match &self.page.content {
            Content::Leaves(leaves) => leaves.chosen_text(),
            _ => None,
        }
    }
    /// The PDF that shows, while text is being chosen in it.
    fn choosing(&mut self) -> Option<&mut Leaves> {
        match &mut self.page.content {
            Content::Leaves(leaves) if leaves.is_held() => Some(leaves),
            _ => None,
        }
    }
    /// Held at the top or the foot of the window, the pages go on by.
    fn step_choosing(&mut self, w: &mut Window) {
        let (at, tall) = (w.mouse_position(), f32::from(w.viewport_size().height));
        let handle = self.page.scroll.handle.clone();
        let from = self.leaves_from.get();
        let Some(leaves) = self.choosing() else {
            return;
        };
        let y = f32::from(at.y);
        let past = (y - (tall - EDGE)).max(0.) - (EDGE - y).max(0.);
        let was = handle.offset_now().y;
        let to =
            (was - px(past.clamp(-EDGE, EDGE) * 0.4)).clamp(-handle.max_offset().height, px(0.));
        if past != 0. && to != was {
            handle.set_offset(skaera::point(px(0.), to));
            leaves.drag(at - from);
            w.request_animation_frame();
        }
    }
    /// How a page is looked at: the one that shows may be zoomed, and grows
    /// the last of the way as it opens.
    fn look(&self, page: &Page) -> Look {
        if page.item != self.page.item {
            return Zoom::default().now();
        }
        let now = self.zoom.now();
        if !page.is_picture() {
            // It's all carried, not only what's zoomed.
            return now;
        }
        let (scale, by) = self.flight.placed(self.room.height);
        Look {
            scale: now.scale * scale,
            x: now.x * scale + f32::from(by.x),
            y: now.y * scale + f32::from(by.y),
        }
    }
    /// What it came out of, and how far on its way it is, if that's a page's
    /// picture.
    fn origin(&self, page: &Page) -> Option<(Origin, f32)> {
        let flies = page.item == self.page.item && page.is_picture();
        self.flight.from().filter(|_| flies)
    }
    /// The page that shows, carried by the fingers, and out of its file and
    /// back: a picture does most of that itself.
    fn carried(&self, body: AnyElement, w: &Window) -> AnyElement {
        let (shown, tall) = (self.flight.shown(), self.room.height);
        if self.page.is_picture() {
            let covers = self.flight.covers();
            return match covers < 1. {
                true => div()
                    .size_full()
                    .opacity(covers)
                    .child(body)
                    .into_any_element(),
                false => body,
            };
        }
        let (mut scale, mut by) = self.flight.placed(tall);
        if shown == 1. && by == Point::default() {
            return body;
        }
        let mut clear = shown;
        if let Some((from, _)) = self.flight.from() {
            // As wide as the file's picture, in its middle.
            let inset = w.client_inset().map_or(0., f32::from);
            let middle = skaera::point(px(inset + self.room.width / 2.), px(inset + tall / 2.));
            let small = f32::from(from.bounds.size.width) / self.room.width;
            scale *= small + (1. - small) * shown;
            by += (from.bounds.center() - middle) * (1. - shown);
            clear = motion::ease_in_out(shown * 2.);
        }
        div()
            .relative()
            .size_full()
            .left(by.x)
            .top(by.y)
            .child(
                motion::layer(div().size_full().child(body))
                    .scaled(scale)
                    .opacity(clear),
            )
            .into_any_element()
    }
    /// How large a song's cover is.
    fn sleeve(&self) -> f32 {
        if self.phone { 240. } else { 300. }
    }
    /// How large what shows is before it's zoomed, if it can be.
    fn extent(&self) -> Option<(f32, f32)> {
        let room = (self.room.width, self.room.height);
        let within = |(width, height): (f32, f32)| {
            let scale = (room.0 / width).min(room.1 / height);
            (width * scale, height * scale)
        };
        match &self.page.content {
            _ if self.edit.is_some() => None,
            Content::Picture(image) => {
                let size = image.size(0).map(|side| i32::from(side) as f32);
                Some(within((size.width, size.height)))
            }
            Content::Playing(playing) => match playing.upright() {
                Some(size) => Some(within(size)),
                None => self.page.cover.as_ref().map(|_| {
                    // Nowhere to go but over the rest of the window.
                    (self.sleeve(), self.sleeve())
                }),
            },
            // They scroll up and down as ever.
            Content::Leaves(leaves) => {
                let zoomed = self.zoom.now().scale;
                Some((leaves.places.across() / zoomed, 0.))
            }
            Content::Text(_) => Some((0., 0.)),
            _ => None,
        }
    }
    /// Zooms by `times` about a point in the window, or its middle.
    pub(crate) fn zoom(
        &mut self,
        times: f32,
        at: Option<Point<Pixels>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(size) = self.extent() else {
            return;
        };
        let about = self.off_middle(at);
        self.zoom
            .by(times, about, size, (self.room.width, self.room.height));
        self.zoomed(w, cx);
    }
    fn off_middle(&self, at: Option<Point<Pixels>>) -> (f32, f32) {
        at.map_or((0., 0.), |at| {
            let (x, y) = (f32::from(at.x), f32::from(at.y));
            (x - self.room.width / 2., y - self.room.height / 2.)
        })
    }
    /// The controls go as it's zoomed in, and come back once it isn't.
    fn zoomed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let bare = if self.zoom.is_in() { 1. } else { 0. };
        if bare == 0. && self.bare.to() == 1. {
            self.wake(w, cx);
        }
        self.bare.head_for(bare, motion::animate(cx));
        self.tapped = None;
        cx.notify();
    }
    /// Goes on by a frame while it zooms.
    fn step_zoom(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.zoom.step(motion::now(), motion::animate(cx));
        let (room, now) = (self.room, self.zoom.now().scale);
        if let Content::Leaves(leaves) = &mut self.page.content
            && let was = leaves.places.zoom
            && now != was
            && was > 0.
        {
            // The point it's about stays where it is, by scrolling.
            let at = self.zoom.about.1 + room.height / 2.;
            let from = down(&self.page.scroll) + at - over(leaves, room);
            leaves.fit(room, now);
            let to = (from * now / was + over(leaves, room) - at).max(0.);
            self.page.drive.stop();
            let to = skaera::point(px(0.), px(-to));
            self.page.scroll.handle.set_offset(to);
        }
        if !self.zoom.is_moving() {
            match self.extent().filter(|_| self.zoom.is_in()) {
                Some((across, _)) => self.page.load_finer(across * now * room.scale, cx),
                None => self.page.drop_finer(cx),
            }
        }
        let fades = [&self.bare, &self.page.sharp];
        if self.zoom.is_easing() || fades.iter().any(|fade| fade.sample().1) {
            w.request_animation_frame();
        }
    }
    /// Fingers pull it down to close it, or a little past the first or the
    /// last file. Whether these do.
    fn pulled(
        &mut self,
        event: &skaera::ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event.touch_phase {
            skaera::TouchPhase::Started => {
                self.flight.touched();
                return false;
            }
            skaera::TouchPhase::Ended => {
                self.swiping = false;
                self.let_pull_go(w, cx);
                // The pages, and what scrolls, hear of it too.
                return false;
            }
            // A touchpad tells of no start.
            skaera::TouchPhase::Moved => {
                self.swiping = matches!(event.delta, skaera::ScrollDelta::Pixels(_));
            }
        }
        let on_bar = self.scrolled.is_some()
            || self
                .bar
                .as_ref()
                .is_some_and(|bar| bar.should_handle_scroll(w));
        let theirs = on_bar
            || self.zoom.is_in()
            || self.zoom.is_moving()
            || self.pager.is_moving()
            || self.edit.is_some()
            || self.settings.to() > 0.
            || event.modifiers.control
            || self.menu_open(cx);
        let [first, last] = self.beside.each_ref().map(Option::is_none);
        let by = match event.delta {
            skaera::ScrollDelta::Pixels(by) => by.map(f32::from),
            skaera::ScrollDelta::Lines(by) => {
                // A wheel turned on past the end goes nowhere.
                let across = if event.modifiers.shift {
                    by.x + by.y
                } else {
                    by.x
                };
                return !theirs && (first && across > 0. || last && across < 0.);
            }
        };
        if theirs && !self.flight.is_held() {
            self.flight.leave_be();
            return false;
        }
        // What scrolls is pulled down from its top.
        let down = match self.page.content {
            Content::Leaves(_) | Content::Text(_) => down(&self.page.scroll) < 1.,
            _ => true,
        };
        let taken = self.flight.swiped(by, Free { down, first, last });
        if taken {
            cx.notify();
        }
        taken
    }
    /// A flick sends the pages on by several, whether there are as many files
    /// or not: at the first and the last they come to rest, a little past it if
    /// they were fast.
    fn land(&mut self) {
        if !self.pager.is_moving() {
            self.swiping = false;
        }
        if self.swiping || !self.pager.is_moving() {
            self.landing = false;
            return;
        }
        let offset = self.pager.offset();
        let [first, last] = self.beside.each_ref().map(Option::is_none);
        if !self.landing && (first && offset < 0. || last && offset > 0.) {
            self.come_to_rest();
        }
    }
    fn come_to_rest(&mut self) {
        self.landing = true;
        self.pager.slide(0);
    }
    fn let_pull_go(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.flight.lifted(self.room.height) {
            self.send(Cmd::Close, w, cx);
        }
        cx.notify();
    }
    /// The wheel or fingers, before anything else has them: with Ctrl they
    /// zoom, and zoomed in, they move what shows. Whether they did.
    fn wheeled(
        &mut self,
        event: &skaera::ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.pulled(event, w, cx) {
            return true;
        }
        let Some(size) = self.extent() else {
            return false;
        };
        if event.modifiers.control {
            let times = match event.delta {
                skaera::ScrollDelta::Lines(lines) => 1.25_f32.powf(lines.y / 3.),
                skaera::ScrollDelta::Pixels(by) => (f32::from(by.y) * 0.008).exp(),
            };
            self.zoom(times, Some(event.position), w, cx);
            return true;
        }
        let moved = event.touch_phase == skaera::TouchPhase::Moved;
        if !self.zoom.is_in() || !moved || self.menu_open(cx) {
            return false;
        }
        let by = event.delta.pixel_delta(px(20.)).map(f32::from);
        let scrolls = matches!(self.page.content, Content::Leaves(_) | Content::Text(_));
        // Up and down is for its own scrolling.
        if scrolls && by.y.abs() >= by.x.abs() {
            return false;
        }
        self.zoom
            .pan(by.x, by.y, size, (self.room.width, self.room.height));
        cx.notify();
        true
    }
    /// Two fingers over what shows: it goes with them. Whether it does.
    fn pinched(
        &mut self,
        event: &skaera::PinchEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let room = (self.room.width, self.room.height);
        if event.phase == skaera::TouchPhase::Ended {
            // Whatever shows by now.
            let size = self.extent().unwrap_or_default();
            if !self.zoom.let_go(size, room) {
                return false;
            }
        } else {
            let Some(size) = self.extent().filter(|_| !self.menu_open(cx)) else {
                return false;
            };
            let about = self.off_middle(Some(event.position));
            let by = event.delta.map(f32::from);
            self.zoom
                .pinch(event.scale, about, (by.x, by.y), size, room);
            if matches!(self.page.content, Content::Leaves(_)) {
                let handle = &self.page.scroll.handle;
                let to = handle.offset_now().y + px(by.y);
                let to = to.clamp(-handle.max_offset().height, px(0.));
                handle.set_offset(skaera::point(px(0.), to));
            }
        }
        // It's no tap, nor a drag.
        (self.pressed, self.dragged) = (None, None);
        self.zoomed(w, cx);
        true
    }
    /// Zoomed in, a drag moves what shows.
    fn drag_zoomed(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(last) = self.dragged else {
            return;
        };
        let (Some(MouseButton::Left), Some(size)) = (event.pressed_button, self.extent()) else {
            self.dragged = None;
            return;
        };
        self.dragged = Some(event.position);
        let by = (event.position - last).map(f32::from);
        self.zoom
            .pan(by.x, by.y, size, (self.room.width, self.room.height));
        if matches!(self.page.content, Content::Leaves(_)) {
            self.page.scroll.reveal_by(by.y);
        }
        cx.notify();
    }
    fn menu_open(&self, cx: &App) -> bool {
        self.browser
            .upgrade()
            .is_some_and(|browser| browser.read(cx).menu_shown().is_some())
    }
    /// A tap while it's zoomed in: the controls come, or go again, once it's
    /// plain it wasn't the first of two.
    fn tap_zoomed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tapped = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(TWICE).await;
            let _ = this.update_in(cx, |view, w, cx| {
                // They may have gone by themselves.
                let shown = view.bare.to() == 0. && view.controls.to() == 1.;
                if !shown {
                    view.wake(w, cx);
                }
                let bare = if shown { 1. } else { 0. };
                view.bare.head_for(bare, motion::animate(cx));
                cx.notify();
            });
        }));
    }
    /// Another key takes the page elsewhere.
    pub(crate) fn stop_scrolling(&mut self) {
        self.page.drive.stop();
    }
    fn scroll_key_up(&mut self, cx: &mut Context<Self>) {
        self.page.drive.release();
        cx.notify();
    }
    /// Goes on by a frame while the arrow keys scroll.
    fn step_drive(&mut self, w: &mut Window) {
        // Its letting go isn't heard from another window.
        if !w.is_window_active() {
            self.page.drive.release();
        }
        let handle = &self.page.scroll.handle;
        let most = f32::from(handle.max_offset().height);
        let at = down(&self.page.scroll);
        if let Some(to) = self.page.drive.step(at, most, motion::now()) {
            // On whole pixels, or letters shimmer as they go by.
            let scale = w.scale_factor();
            let to = (to * scale).round() / scale;
            handle.set_offset(skaera::point(px(0.), px(-to)));
            w.request_animation_frame();
        }
    }

    /// Presses and drags on the seek bar.
    fn bar_moved(&mut self, cx: &mut Context<Self>) {
        self.moved = motion::now();
        cx.notify();
    }

    fn pages(&self) -> impl Iterator<Item = &Page> {
        std::iter::once(&self.page).chain(self.beside.iter().flatten())
    }
    /// A page, `at` from the one that shows, with a gap between them.
    fn page_at(&self, at: i32, page: &Page, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = self.body(page, cx);
        if at == 0 {
            body = self.carried(body, w);
        }
        let gap = (at as f32 - self.pager.offset()) * GAP;
        match gap == 0. {
            true => body,
            false => div()
                .relative()
                .size_full()
                .left(px(gap))
                .child(body)
                .into_any_element(),
        }
    }
    fn body(&self, page: &Page, cx: &mut Context<Self>) -> AnyElement {
        let style = dark(cx);
        let place = div().size_full().flex().items_center().justify_center();
        let look = self.look(page);
        let placed = Placed {
            look,
            from: self.origin(page),
        };
        let small = page.item.small.clone();
        match &page.content {
            Content::Waiting | Content::Loading | Content::Playing(_) if page.still.is_some() => {
                let still = page.still.clone();
                let paint = move |bounds, (), w: &mut Window, _: &mut App| {
                    if let Some(still) = &still {
                        still.paint(looked(bounds, look), w);
                    }
                };
                place
                    .child(canvas(|_, _, _| {}, paint).size_full())
                    .into_any_element()
            }
            Content::Waiting | Content::Loading => match page.cover.clone().or(small) {
                Some(still) => place.child(whole(still, 0, placed)).into_any_element(),
                None => place.into_any_element(),
            },
            Content::Picture(image) => {
                // Over the small one, which is there at once.
                let (sharp, _) = page.sharp.sample();
                let small = small.filter(|_| sharp < 1.);
                let image = page.finer.as_ref().unwrap_or(image).clone();
                let picture = whole(image, page.frame, placed);
                place
                    .relative()
                    .children(small.map(|small| whole(small, 0, placed).absolute().inset_0()))
                    .child(div().size_full().opacity(sharp).child(picture))
                    .into_any_element()
            }
            Content::Text(text) => place
                .items_start()
                .child(
                    page.scroll
                        .attach(div().id("quick-text"))
                        .size_full()
                        .pt(px(HEADER))
                        .pb(px(HEADER))
                        .px(px(20.))
                        .text_size(skaera::widgets::text::SECONDARY.px() * look.scale)
                        .line_height(px(crate::design::SECONDARY_LINE * look.scale))
                        .font_family("monospace")
                        .text_color(style.text)
                        .child(
                            div()
                                .mx_auto()
                                .max_w(px(920. * look.scale))
                                .child(text.clone()),
                        ),
                )
                .into_any_element(),
            Content::Leaves(leaves) => self.leaves(leaves, &page.scroll, &style),
            Content::Playing(playing) if playing.picture().is_some() => {
                let (view, item) = (cx.entity().downgrade(), page.item.clone());
                // Until its first frame's here.
                let still = page.cover.clone().or(small);
                let still = still.filter(|_| playing.last.frame.is_none());
                place
                    .relative()
                    .children(still.map(|still| whole(still, 0, placed).absolute().inset_0()))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, (), w, cx| {
                                let _ = view.update(cx, |view, _| {
                                    // It may be sliding out, as another slides in.
                                    let page = view.pages().find(|page| page.item == item);
                                    if let Some(Content::Playing(playing)) =
                                        page.map(|page| &page.content)
                                    {
                                        let shape = playing.upright();
                                        let cut = shape.and_then(|shape| placed.cut(bounds, shape));
                                        let (area, corners) = cut
                                            .unwrap_or((looked(bounds, look), Corners::default()));
                                        playing.paint(area, corners, cut.is_some(), w);
                                    }
                                });
                            },
                        )
                        .size_full(),
                    )
                    .into_any_element()
            }
            Content::Playing(playing) => {
                let song = playing.player.about.song.clone();
                let line = |words: Option<String>, size: f32, colour: Hsla| {
                    words.map(|words| {
                        div()
                            .max_w(px(480.))
                            .px(px(20.))
                            .truncate()
                            .text_size(px(size))
                            .line_height(skaera::relative(1.35))
                            .text_color(colour)
                            .child(words)
                    })
                };
                let named = song.title.is_some() || song.artist.is_some();
                let edge = self.sleeve() * look.scale;
                place
                    .flex_col()
                    .gap(px(20.))
                    .pb(px(HEADER))
                    .child(match &page.cover {
                        Some(cover) => img(cover.clone())
                            .map(|image| {
                                // Whole, whatever its shape.
                                let size = cover.size(0).map(|side| i32::from(side) as f32);
                                let scale = edge / size.width.max(size.height).max(1.);
                                image.w(px(size.width * scale)).h(px(size.height * scale))
                            })
                            .rounded(px(18.))
                            .object_fit(ObjectFit::Cover)
                            .flex_none()
                            .relative()
                            .left(px(look.x))
                            .top(px(look.y))
                            .into_any_element(),
                        None => div()
                            .size(px(edge))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon("music", 96.).text_color(style.muted))
                            .into_any_element(),
                    })
                    .children(named.then(|| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .children(line(song.title, 20., style.text))
                            .children(line(song.artist, 15., style.muted))
                    }))
                    .into_any_element()
            }
            Content::Nothing(title, why) => {
                let page = StatusPage::new("quick-status", *title)
                    .icon(view::kind(&page.item.entry))
                    .description(why.clone())
                    .compact(true);
                place.child(page.build(&style)).into_any_element()
            }
        }
    }

    fn glass(&self, radius: f32) -> Div {
        // From one to the other as a swipe goes between them.
        let paper = |page: &Page| page.on_paper() as u8 as f32;
        let (here, there) = (paper(&self.page), self.next().map_or(0., paper));
        let gone = self.pager.offset().abs().min(1.);
        glass::over(radius, here + (there - here) * gone)
    }
    /// The file a swipe is bringing.
    fn next(&self) -> Option<&Page> {
        let offset = self.pager.offset();
        self.beside[usize::from(offset > 0.)]
            .as_ref()
            .filter(|_| offset != 0.)
    }
    fn measure(&mut self, w: &Window) {
        let inset = w.client_inset().map_or(0., f32::from);
        let size = w.viewport_size();
        self.room = Room {
            width: f32::from(size.width) - 2. * inset,
            height: f32::from(size.height) - 2. * inset,
            scale: w.scale_factor(),
        };
    }
    /// Lays out the PDFs there are, and asks for the pages in view.
    fn step_leaves(&mut self, cx: &mut Context<Self>) {
        let room = self.room;
        let look = self.zoom.now();
        if let Content::Leaves(leaves) = &mut self.page.content {
            leaves.fit(room, look.scale);
            leaves.aside = look.x;
            // Stretched while it zooms, and drawn afresh once that's done.
            if !self.zoom.is_moving() {
                for gone in leaves.look(down(&self.page.scroll) - HEADER) {
                    cx.drop_image(gone, None);
                }
            }
        }
        for page in self.beside.iter_mut().flatten() {
            if let Content::Leaves(leaves) = &mut page.content {
                leaves.fit(room, 1.);
                leaves.aside = 0.;
                for gone in leaves.look(down(&page.scroll) - HEADER) {
                    cx.drop_image(gone, None);
                }
            }
        }
    }
    /// A PDF's pages, those near the view.
    fn leaves(&self, leaves: &Leaves, scroll: &Scroll, style: &Style) -> AnyElement {
        let (places, room) = (&leaves.places, self.room);
        // Drawn with a screen to spare each way, it needn't be again for each
        // step it's scrolled.
        let step = (room.height / 4.).max(1.);
        scroll
            .handle
            .offset_as(move |at| (f32::from(at.y) / step).round() as i32);
        let from = down(scroll);
        let near = places.between(from - room.height, from + 2. * room.height);
        let count = leaves.count();
        // One that fits is in the middle.
        let over = over(leaves, room);
        let origin = self.leaves_from.clone();
        let shows =
            matches!(&self.page.content, Content::Leaves(on) if std::ptr::eq(&**on, leaves));
        let origin = canvas(
            move |bounds, _, _| {
                if shows {
                    origin.set(bounds.origin + skaera::point(px(0.), px(over)));
                }
            },
            |_, _, _, _| {},
        );
        let pages = near.map(|page| {
            let strips = leaves.drawn.get(&page).map(|(_, strips)| strips.clone());
            let (width, height) = (places.width(page), places.tall(page));
            div()
                .id(("quick-leaf", page))
                .debug_selector(move || format!("quick-leaf-{page}"))
                .role(skaera::Role::Image)
                .aria_label(format!("Page {} of {count}", page + 1))
                .absolute()
                .top(px(over + places.top(page)))
                .left(px(leaves.left(page)))
                .w(px(width))
                .h(px(height))
                // Paper, until it's drawn.
                .bg(white())
                .when(leaves.says(page), |leaf| leaf.cursor_text())
                .children(strips.map(sheet))
                .children(leaves.marks(page).into_iter().map(|mark| {
                    div()
                        .absolute()
                        .left(px(mark.left))
                        .top(px(mark.top))
                        .w(px(mark.right - mark.left))
                        .h(px(mark.bottom - mark.top))
                        .bg(style.accent.opacity(0.35))
                }))
        });
        div()
            .size_full()
            .relative()
            .child(
                scroll.attach(div().id("quick-leaves")).size_full().child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(places.height() + 2. * over))
                        .child(origin.absolute().size_full())
                        .children(pages),
                ),
            )
            .children(
                scroll
                    .bar
                    .overlay(scroll.handle.clone(), "quick-scrollbar", style),
            )
            .into_any_element()
    }
    /// Which of a PDF's pages is in view, of how many.
    fn leaf_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Content::Leaves(leaves) = &self.page.content else {
            return None;
        };
        let count = leaves.count();
        if count < 2 {
            return None;
        }
        let half = self.room.height / 2. - HEADER;
        let page = leaves.places.at(down(&self.page.scroll) + half);
        let reach = leaves.places.reach(page);
        let handle = &self.page.scroll.handle;
        handle.offset_as(move |at| reach.contains(&(half - f32::from(at.y))));
        let page = page + 1;
        Some(
            self.glass(22.)
                .debug_selector(|| "quick-count".into())
                .h(px(44.))
                .flex_none()
                .px(px(16.))
                .flex()
                .items_center()
                .text_size(skaera::widgets::text::SECONDARY.px())
                .text_color(dark(cx).text)
                .child(format!("{page} of {count}"))
                .into_any_element(),
        )
    }

    /// A round button on glass.
    fn round(
        &self,
        id: &'static str,
        symbol: &'static str,
        label: &'static str,
        lit: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let mut style = dark(cx);
        if lit {
            style.text = skaera::black();
        }
        let button = Button::new(id)
            .flat()
            .circular()
            .pill()
            .size(skaera::widgets::ButtonSize::Large)
            .icon(symbol)
            .label(label)
            .on_click(cx.listener(move |view, _, w, cx| on_click(view, w, cx)))
            .build(&style)
            .size(px(INSIDE))
            .debug_selector(move || id.into());
        let glass = self
            .glass(22.)
            .size(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when(lit, |glass| glass.bg(white()));
        self.holds(glass, button, id, cx).into_any_element()
    }
    /// `glass` with a button filling it. The focus ring goes round the glass,
    /// which is what's seen, not round the button inside its rim.
    fn holds(&self, glass: Div, button: skaera::Stateful<Div>, id: &'static str, cx: &App) -> Div {
        let handle = self.ring.handle(id.into(), cx);
        glass.relative().child(button.track_focus(&handle)).child(
            div()
                .absolute()
                .inset(-px(1.))
                .child(self.ring.marker(id.into(), 22., Some(handle))),
        )
    }

    /// The file's own name, cut in the middle where it's too long for the
    /// header. Out of its folder, as in Recent, an entry's name is its path.
    #[cfg(test)]
    pub(crate) fn title(&self, w: &Window) -> String {
        self.title_of(&self.page, w)
    }
    fn title_of(&self, page: &Page, w: &Window) -> String {
        let mut entry = page.item.entry.clone();
        if let Some(name) = std::path::Path::new(&entry.name).file_name() {
            entry.name = name.to_owned();
        }
        let name = view::caption(&entry, !self.phone);
        let suffix = crate::file_types::extension(&entry.name)
            .filter(|_| !self.phone)
            .map(|extension| format!(".{}", label(extension)));
        // Less the close button and as much on the other side, and what the
        // button has beside its words: its padding and its arrow.
        let room = self.room.width - 2. * (16. + 44. + 12.) - 2. * 28. - 22.;
        let mut style = w.text_style();
        style.font_weight = FontWeight::MEDIUM;
        let size = skaera::widgets::text::BODY.px();
        let mut runs = vec![style.to_run(name.len())];
        w.text_system()
            .line_wrapper(style.font(), size)
            .truncate_line(
                name.clone().into(),
                px(room.clamp(40., NAME)),
                &crate::design::caption_overflow(&name, suffix.as_deref()),
                &mut runs,
            )
            .into()
    }
    /// A file's name on glass: its menu's button, for the one that shows.
    fn title_pill(&self, page: &Page, shows: bool, w: &Window, cx: &mut Context<Self>) -> Div {
        let id = if shows {
            "quick-name"
        } else {
            "quick-name-beside"
        };
        let named = Button::new(id)
            .flat()
            .pill()
            .size(skaera::widgets::ButtonSize::Large)
            .label(self.title_of(page, w))
            .chevron(true)
            .on_click(cx.listener(|view, _, w, cx| {
                let browser = view.browser.clone();
                w.defer(cx, move |_, cx| {
                    let _ = browser.update(cx, |browser, cx| browser.quick_menu(cx));
                });
            }))
            .build(&dark(cx))
            .h(px(INSIDE))
            .debug_selector(move || id.into());
        let browser = self.browser.clone();
        let paper = if page.on_paper() { 1. } else { 0. };
        let glass = glass::over(22., paper)
            .h(px(44.))
            .min_w_0()
            .flex()
            .items_center();
        if !shows {
            return glass.child(named);
        }
        let place = canvas(
            move |bounds, _, cx| {
                let _ = browser.update(cx, |browser, _| {
                    let mut places = browser.menu_buttons.borrow_mut();
                    places.insert("quick-name", bounds);
                });
            },
            |_, _, _, _| {},
        );
        self.holds(glass.child(place.absolute().inset_0()), named, id, cx)
    }
    fn header(&self, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        // Each file's name goes with it, smaller the further it is.
        let offset = self.pager.offset();
        let beside = [-1., 1.].into_iter().zip(&self.beside);
        let titles: Vec<_> = beside
            .filter_map(|(at, page)| Some((at, page.as_ref()?)))
            .filter(|_| self.pager.is_moving())
            .chain([(0., &self.page)])
            .filter_map(|(at, page)| {
                let far: f32 = at - offset;
                let shown = motion::ease_in_out((1.1 - 1.3 * far.abs()).clamp(0., 1.));
                let title = self.title_pill(page, at == 0., w, cx);
                let smaller = 0.4 * far.abs().min(1.);
                (shown > 0.).then(|| {
                    div()
                        .absolute()
                        .top_0()
                        .left(px(far * self.room.width * 0.55))
                        .w_full()
                        .h_full()
                        .px(px(16. + 44. + 12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            motion::layer(title)
                                .scaled(1. - smaller)
                                .opacity(shown)
                                .inert(at != 0.),
                        )
                })
            })
            .collect();
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEADER))
            .px(px(16.))
            .flex()
            .items_center()
            .justify_end()
            .children(titles)
            .child(self.round(
                "quick-close",
                "window-close",
                "Close",
                false,
                cx,
                |view, w, cx| {
                    view.send(Cmd::Close, w, cx);
                },
            ))
            .into_any_element()
    }

    /// How much of the window's foot its controls take: a toast goes above.
    pub(crate) fn foot_room(&self) -> f32 {
        let playing = matches!(self.page.content, Content::Playing(_));
        let paged = matches!(self.page.content, Content::Leaves(_));
        match (self.edits(), self.phone && (playing || paged)) {
            (true, _) if playing => edit::FOOT + seek::HEIGHT,
            (true, _) => edit::FOOT,
            // The time is over the bar.
            (false, true) if playing => HEADER * 2. + seek::TIME + seek::OVER,
            (false, false) if playing => HEADER + 4. + seek::TIME + seek::OVER,
            (false, true) => HEADER * 2.,
            (false, false) => HEADER + 4.,
        }
    }

    /// The same button while a swipe goes on to a file that opens in another
    /// app: as wide as its place between the two, the names sliding by.
    fn app_turning(&self, w: &Window) -> Option<AnyElement> {
        let next = self.next()?;
        let offset = self.pager.offset();
        let (here, there) = (self.page.app.as_ref()?, next.app.as_ref()?);
        let name = |app: &Option<app::App>| app.as_ref().map(|app| app.name.clone());
        if name(here) == name(there) {
            return None;
        }
        // The file before, while it's still most in sight, is this one.
        let gone = offset.abs().min((1. - offset.abs()).abs());
        let on = if (offset > 0.) == (offset.abs() <= 0.5) {
            1.
        } else {
            -1.
        };
        let gone = motion::ease_in_out(gone);
        let mut style = w.text_style();
        style.font_weight = FontWeight::MEDIUM;
        let size = skaera::widgets::text::BODY.px();
        let measured = |app: &Option<app::App>| {
            let name: SharedString = name(app).unwrap_or_else(|| "Open".into()).into();
            let picture = app.as_ref().and_then(|app| app.icon.clone());
            let runs = [style.to_run(name.len())];
            let line = w.text_system().shape_line(name.clone(), size, &runs, None);
            let (_, side) = skaera::widgets::ButtonSize::Large.metrics(false);
            let start = if picture.is_some() { APP } else { side };
            (
                name,
                picture,
                start,
                f32::from(line.width).ceil() + start + side,
            )
        };
        let (here, there) = (measured(here), measured(there));
        let width = here.3 + (there.3 - here.3) * gone;
        let far = (here.3 + there.3) / 2. - 12.;
        let words = [(here, -on * gone), (there, on * (1. - gone))];
        let words = words.map(|((name, picture, start, wide), by)| {
            div()
                .absolute()
                .top_0()
                .left(px((width - wide) / 2. + by * far))
                .w(px(wide))
                .h(px(INSIDE))
                .pl(px(start))
                .flex()
                .items_center()
                .opacity(1. - 0.5 * by.abs())
                .text_size(size)
                .font_weight(FontWeight::MEDIUM)
                .text_color(white())
                .whitespace_nowrap()
                .children(picture.map(|path| {
                    let picture = img(path).size(px(28.));
                    div().absolute().left(px(8.)).top(px(7.)).child(picture)
                }))
                .child(name)
        });
        let glass = self.glass(22.).h(px(44.)).w(px(width + 2.)).flex_none();
        Some(
            glass
                .relative()
                .overflow_hidden()
                .children(words)
                .into_any_element(),
        )
    }

    fn app_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = &self.page.item.entry;
        if entry.directory {
            return None;
        }
        let style = dark(cx);
        // It waits to know which app, rather than change its mind.
        let app = self.page.app.as_ref()?;
        let name = match app {
            Some(app) => app.name.clone(),
            None => "Open".into(),
        };
        let item = entry.clone();
        let picture = app.as_ref().and_then(|app| app.icon.clone());
        let button = Button::new("quick-open")
            .flat()
            .pill()
            .size(skaera::widgets::ButtonSize::Large)
            .label(name.clone())
            .on_click(cx.listener(move |view, _, w, cx| {
                if let Some(playing) = view.playing() {
                    playing.player.pause();
                }
                view.send(Cmd::QuickOpen(item.clone()), w, cx);
            }))
            .build(&style)
            .aria_label(match app {
                Some(_) => format!("Open in {name}"),
                None => name,
            })
            .h(px(INSIDE))
            // Room for the app's picture, over its start.
            .when(picture.is_some(), |button| button.pl(px(APP)))
            .debug_selector(|| "quick-open".into());
        let glass = self.glass(22.).h(px(44.)).flex_none().flex().items_center();
        Some(
            self.holds(glass, button, "quick-open", cx)
                .children(picture.map(|path| {
                    let picture = img(path).size(px(28.));
                    div().absolute().left(px(8.)).top(px(7.)).child(picture)
                }))
                .into_any_element(),
        )
    }

    /// The foot of the file most in sight. That's the one before while the
    /// arrow keys bring the next, which is the current one from the start.
    fn foot(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let offset = self.pager.offset();
        let before = usize::from(offset > 0.);
        let before = (offset.abs() > 0.5 && self.beside[before].is_some()).then_some(before);
        let swap = |view: &mut Self| {
            if let Some(page) = before.and_then(|at| view.beside[at].as_mut()) {
                std::mem::swap(&mut view.page, page);
            }
        };
        swap(self);
        let foot = self.foot_shown(width, w, cx);
        swap(self);
        foot
    }
    /// How much of each control at the foot shows: the bar, what's beside it,
    /// the app and Edit. One the file has only now fades in.
    fn step_foot(&mut self, w: &mut Window, cx: &mut App) -> [f32; 4] {
        // An app comes once its picture's there; the ones beside get theirs.
        let mut pictured = |page: &Page| {
            let icon = page.app.as_ref().and_then(|app| app.as_ref()?.icon.clone());
            icon.is_none_or(|icon| {
                let icon = skaera::Resource::Path(icon.into());
                w.use_asset::<skaera::ImgResourceLoader>(&icon, cx)
                    .is_some()
            })
        };
        for page in self.beside.iter().flatten() {
            pictured(page);
        }
        let pictured = pictured(&self.page);
        let playing = |page: &Page| matches!(page.content, Content::Playing(_));
        let counted = |page: &Page| match &page.content {
            Content::Leaves(leaves) => leaves.count() > 1,
            _ => false,
        };
        let name = |page: &Page| {
            let app = page.app.as_ref()?.as_ref();
            Some(app.map(|app| app.name.clone()))
        };
        let app = name(&self.page);
        let beside = |page: &Page| playing(page) || counted(page);
        let edits = |page: &Page| page.edits == Some(true);
        let page = &self.page;
        let has = [
            playing(page),
            beside(page),
            app.is_some() && pictured,
            edits(page),
        ];
        // Swapped for the one before, what's next is the other way.
        let gone = self.pager.offset().abs();
        let gone = gone.min((1. - gone).abs());
        let stays = |same: bool| {
            if same {
                1.
            } else {
                motion::ease_in_out(1. - 2. * gone)
            }
        };
        let next = self.next();
        let stays = [
            stays(next.is_none_or(playing)),
            stays(next.is_none_or(|next| {
                playing(next) == playing(page) && counted(next) == counted(page)
            })),
            // One name goes as the other comes, on the same button.
            stays(next.is_none_or(|next| name(next).is_some() == app.is_some())),
            stays(next.is_none_or(edits)),
        ];
        let mut shown = [0.; 4];
        for at in 0..4 {
            let fade = &mut self.came[at];
            match has[at] {
                true => fade.head_for(1., motion::animate(cx)),
                false => *fade = Fade::new(motion::MOVE, 0.),
            }
            let (came, moving) = fade.sample();
            if moving {
                w.request_animation_frame();
            }
            shown[at] = came * stays[at];
        }
        shown
    }
    fn foot_shown(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.step_foot(w, cx);
        let faded = |at: usize| {
            move |control: AnyElement| {
                // The bar, and what's beside it, rise as they come.
                let below = if at < 2 { RISE * (1. - shown[at]) } else { 0. };
                let control = div().relative().top(px(below)).child(control);
                control.opacity(shown[at])
            }
        };
        let playing = matches!(self.page.content, Content::Playing(_));
        let bar = playing.then(|| {
            let across = match self.phone {
                true => width - 24.,
                false => (width - 420.).clamp(320., 600.),
            };
            self.bar(across, w, cx)
        });
        let settings = playing.then(|| {
            let lit = self.settings.to() > 0.;
            self.round(
                "quick-settings",
                "sliders",
                "Playback settings",
                lit,
                cx,
                |view, w, cx| view.toggle_settings(w, cx),
            )
        });
        // On a phone there's no room for it beside the app.
        let count = self.leaf_pill(cx);
        let (bar, settings) = match self.phone {
            true => (bar.map(faded(0)).or(count.map(faded(1))), settings),
            false => (bar.map(faded(0)), settings.or(count)),
        };
        let settings = settings.map(faded(1));
        let app = self.app_turning(w).or_else(|| self.app_pill(cx));
        let app = app.map(faded(2));
        let pencil = (self.page.edits == Some(true)).then(|| {
            self.round("quick-edit", "pencil", "Edit", false, cx, |view, w, cx| {
                view.start_edit(w, cx);
            })
        });
        // Making room for itself as it comes.
        let pencil = pencil.map(|pencil| {
            div()
                .w(px((44. + 12.) * shown[3]))
                .flex_none()
                .flex()
                .justify_end()
                .child(div().flex_none().opacity(shown[3]).child(pencil))
        });
        let blank = || div().w(px(44.)).flex_none();
        let foot = div().absolute().bottom_0().left_0().right_0();
        if self.phone {
            return foot
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.))
                .px(px(12.))
                .pb(px(20.))
                .children(bar)
                .child(
                    div()
                        .w_full()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .justify_between()
                        // As wide as each other, so the app stays centred.
                        .child(div().flex_1().flex().children(settings))
                        .children(app)
                        .child(div().flex_1().flex().justify_end().children(pencil)),
                )
                .into_any_element();
        }
        foot.h(px(78.))
            .px(px(16.))
            .pb(px(12.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(16.))
                    .flex()
                    .justify_center()
                    .children(bar),
            )
            .child(settings.unwrap_or_else(blank))
            .child(div().flex().children(app).children(pencil))
            .into_any_element()
    }

    /// The seek bar, and in the same glass, grown upward, the settings.
    fn bar(&mut self, across: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (open, growing) = self.settings.sample();
        if growing {
            w.request_animation_frame();
        }
        let grown = SETTINGS * open;
        let panel = (open > 0.).then(|| self.settings_panel(across, w, cx));
        let Content::Playing(playing) = &mut self.page.content else {
            return div().into_any_element();
        };
        playing.measure(across - seek::BEGINS - seek::ENDS);
        let frame = playing.frame();
        let at = playing.bar.now();
        // To the frame while it's held or still.
        let still = playing.scrub.held() || !playing.last.playing;
        let time = scrub::clock(at, frame, still && playing.picture().is_some());
        // Over the playhead, and no further than the bar's ends.
        let wide = time.len() as f32 * 7.6 + 20.;
        let place = seek::BEGINS + playing.scrub.place() as f32 - wide / 2.;
        let place = place.clamp(0., across - wide);
        let length = playing.length;
        let paints = cx.entity().downgrade();
        let play = self.play_button(cx);
        let seek = div()
            .id("quick-seek")
            .debug_selector(|| "quick-seek".into())
            .role(skaera::Role::Slider)
            .aria_label("Position")
            .aria_value(format!(
                "{} of {}",
                scrub::clock(at, frame, false),
                scrub::clock(length, frame, false)
            ))
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(length)
            .aria_numeric_value(at)
            .size_full()
            .on_key_down(cx.listener(|view, event: &skaera::KeyDownEvent, w, cx| {
                let second = |playing: &Playing| (1. / playing.frame()).round() as i32;
                let Some(playing) = view.playing() else {
                    return;
                };
                match event.keystroke.key.as_str() {
                    "left" => playing.step(-1),
                    "right" => playing.step(1),
                    "pageup" | "up" => playing.step(second(playing)),
                    "pagedown" | "down" => playing.step(-second(playing)),
                    "home" => playing.go(0.),
                    "end" => playing.go(playing.length),
                    _ => return,
                }
                cx.stop_propagation();
                view.wake(w, cx);
                cx.notify();
            }))
            .child(
                canvas(
                    move |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
                    move |bounds, hitbox, w, cx| {
                        let _ = paints.update(cx, |view, cx| {
                            if let Content::Playing(playing) = &view.page.content {
                                seek::paint(bounds, playing, w, cx);
                            }
                        });
                        let over = hitbox.clone();
                        let _ = paints.update(cx, |view, _| view.bar = Some(over));
                        // The play button is over its left end.
                        let on_strip = move |at: Point<Pixels>| at.x >= bounds.left() + px(54.);
                        let along = move |at: Point<Pixels>| {
                            f64::from(f32::from(at.x - bounds.left()) - seek::BEGINS)
                        };
                        let (down, hold, moved) = (paints.clone(), paints.clone(), paints.clone());
                        let (up, left, wheel) = (paints.clone(), paints.clone(), paints);
                        let (pressed, held, over) =
                            (hitbox.clone(), hitbox.clone(), hitbox.clone());
                        w.on_mouse_event(move |event: &MouseDownEvent, phase, w, cx| {
                            if phase.bubble()
                                && event.button == MouseButton::Left
                                && pressed.is_hovered(w)
                                && on_strip(event.position)
                            {
                                let _ = down.update(cx, |view, cx| {
                                    // A finger that held on to it presses
                                    // again as it sets off.
                                    let fingers = view.fingered;
                                    if let Some(playing) = view.playing()
                                        && !fingers
                                    {
                                        playing.press(along(event.position), REACH.0);
                                        view.bar_moved(cx);
                                    }
                                });
                                cx.stop_propagation();
                            }
                        });
                        // A finger held still where it came down: it has the
                        // bar from now on, and the strip opens.
                        w.on_mouse_event(move |event: &TouchHoldEvent, phase, w, cx| {
                            if phase.bubble()
                                && event.phase == TouchHold::Held
                                && held.is_hovered(w)
                                && on_strip(event.position)
                            {
                                w.prevent_default();
                                cx.stop_propagation();
                                let _ = hold.update(cx, |view, cx| {
                                    if let Some(playing) = view.playing() {
                                        playing.press(along(event.position), REACH.1);
                                        playing.scrub.rested();
                                        view.fingered = true;
                                        view.bar_moved(cx);
                                    }
                                });
                            }
                        });
                        w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                            // Where the pointer goes as a finger lifts: far off
                            // the window, before the bar is let go.
                            let lifted = event.position.x < px(-5000.);
                            if phase.capture() && !lifted {
                                let over = over.is_hovered(w) && on_strip(event.position);
                                let _ = moved.update(cx, |view, cx| {
                                    if let Some(playing) = view.playing() {
                                        playing.hover(over);
                                    }
                                    if view.scrolled.is_none()
                                        && let Some(playing) = view.playing()
                                        && playing.scrub.held()
                                    {
                                        // It's the finger's to drag.
                                        w.prevent_default();
                                        playing.drag(along(event.position));
                                        view.bar_moved(cx);
                                    }
                                });
                            }
                        });
                        // A finger held longer is a right click too: not this.
                        w.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase.capture() && event.button == MouseButton::Left {
                                let _ = up.update(cx, |view, cx| view.let_bar_go(cx));
                            }
                        });
                        w.on_mouse_event(move |event: &MouseExitEvent, phase, _, cx| {
                            if !phase.capture() {
                                return;
                            }
                            let _ = left.update(cx, |view, cx| match view.scrolled {
                                // The pointer goes as a finger on the screen
                                // begins to slide, and not for a touchpad's:
                                // the playhead belongs under this one.
                                Some((set_out, to)) if !view.fingered => {
                                    view.fingered = true;
                                    if let Some(playing) = view.playing() {
                                        let from = along(event.position);
                                        let to = from + (to - set_out) * TOUCHPAD;
                                        playing.press(from, REACH.1);
                                        playing.drag(to);
                                        view.scrolled = Some((from, to));
                                        view.bar_moved(cx);
                                    }
                                }
                                Some(_) => {}
                                // One that held it lifted without moving.
                                None if view.fingered => view.let_bar_go(cx),
                                None => {
                                    if let Some(playing) = view.playing() {
                                        playing.hover(false);
                                    }
                                }
                            });
                        });
                        w.on_mouse_event(move |event: &ScrollWheelEvent, phase, w, cx| {
                            if phase.capture() && hitbox.should_handle_scroll(w) {
                                let taken = wheel
                                    .update(cx, |view, cx| view.scroll_bar(event, w, cx))
                                    .unwrap_or(false);
                                if taken {
                                    cx.stop_propagation();
                                }
                            }
                        });
                    },
                )
                .size_full(),
            );
        // The ring gives it a place in the flow, so what's round it has the
        // bar's own size.
        let seek = self.ring.control(seek, "quick-seek".into(), 22., cx);
        let seek = div().absolute().inset_0().child(seek);
        let time = self
            .glass(seek::TIME / 2.)
            .debug_selector(|| "quick-time".into())
            .absolute()
            .left(px(place))
            .bottom(px(seek::HEIGHT + grown + seek::OVER))
            .w(px(wide))
            .h(px(seek::TIME))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(white())
            .child(time);
        let bar = self
            .glass(22.)
            .w(px(across))
            .h(px(seek::HEIGHT + grown))
            .relative()
            .children(panel.map(|panel| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(grown))
                    .overflow_hidden()
                    .opacity(open)
                    .child(panel)
            }))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(seek::HEIGHT))
                    .child(seek)
                    .child(
                        div()
                            .absolute()
                            .left(px(6.))
                            .top(px((seek::HEIGHT - 44.) / 2.))
                            .size(px(44.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(play),
                    ),
            );
        div().relative().child(bar).child(time).into_any_element()
    }
    fn play_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let plays = matches!(&self.page.content, Content::Playing(playing) if playing.plays());
        let play = Button::new("quick-play")
            .flat()
            .circular()
            .pill()
            .size(skaera::widgets::ButtonSize::Large)
            .icon(if plays { "pause" } else { "play" })
            .label(if plays { "Pause" } else { "Play" })
            .shortcut("Space")
            .on_click(cx.listener(|view, _, w, cx| {
                if !view.play_part()
                    && let Some(playing) = view.playing()
                {
                    playing.toggle();
                }
                view.wake(w, cx);
            }))
            .build(&dark(cx))
            .debug_selector(|| "quick-play".into());
        self.ring
            .control(play, "quick-play".into(), 22., cx)
            .into_any_element()
    }
    fn let_bar_go(&mut self, cx: &mut Context<Self>) {
        if self.scrolled.is_none()
            && let Some(playing) = self.playing()
            && playing.scrub.held()
        {
            playing.release();
            self.fingered = false;
            self.bar_moved(cx);
        }
        if self.dialled.take().is_some() {
            // It comes to rest on the one nearest.
            let speed = self.playing().map_or(1., |playing| playing.speed);
            self.dial.head_for(speed_at(speed), motion::animate(cx));
            cx.notify();
        }
    }
    /// Fingers on a touchpad or the screen, along the bar.
    fn scroll_bar(
        &mut self,
        event: &ScrollWheelEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.wake(w, cx);
        let (at, fingered) = (self.scrolled, self.fingered);
        let Some(playing) = self.playing() else {
            return false;
        };
        match (event.touch_phase, event.delta) {
            (TouchPhase::Ended, _) => {
                if at.is_some() {
                    playing.release();
                    (self.scrolled, self.fingered) = (None, false);
                }
            }
            (_, ScrollDelta::Pixels(delta)) => {
                let by = f64::from(f32::from(delta.x));
                if at.is_none() && by == 0. {
                    return false;
                }
                // The playhead goes as far as they do, from where it is.
                let (set_out, from) = at.unwrap_or_else(|| {
                    let place = playing.scrub.place();
                    playing.press(place, 0.);
                    (place, place)
                });
                // On a touchpad, they turn back from the end at once.
                let to = match fingered {
                    true => from + by,
                    false => playing.scrub.place() + by / TOUCHPAD,
                };
                playing.drag(to);
                self.scrolled = Some((set_out, to));
            }
            // A mouse wheel's notch is a frame.
            (_, ScrollDelta::Lines(delta)) => {
                let by = if delta.x == 0. { delta.y } else { delta.x };
                playing.step(-(by.signum() as i32));
            }
        }
        cx.notify();
        true
    }

    fn settings_panel(&mut self, across: f32, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (at, moving) = self.dial.sample(motion::now());
        if moving {
            w.request_animation_frame();
        }
        let Content::Playing(playing) = &self.page.content else {
            return div().into_any_element();
        };
        let speed = playing.speed;
        let view = cx.entity().downgrade();
        let hears = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
            move |bounds, hitbox, w, _| {
                let (down, moved) = (view.clone(), view);
                w.on_mouse_event(move |event: &MouseDownEvent, phase, w, cx| {
                    if phase.bubble() && hitbox.is_hovered(w) {
                        let x = event.position.x;
                        let _ = down.update(cx, |view, cx| {
                            // A press on another speed goes to it.
                            let off = f32::from(x - bounds.center().x) / STEP;
                            if off.abs() > CHOSEN.0 / 2. / STEP {
                                let on = (at + off).round().clamp(0., SPEEDS.len() as f32 - 1.);
                                view.set_speed(on as usize, cx);
                                view.dial.head_for(on, motion::animate(cx));
                            } else {
                                view.dialled = Some((x.into(), at));
                            }
                            cx.notify();
                        });
                        cx.stop_propagation();
                    }
                });
                w.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if !phase.capture() {
                        return;
                    }
                    let _ = moved.update(cx, |view, cx| {
                        if let Some((from, was)) = view.dialled {
                            let by = (from - f32::from(event.position.x)) / STEP;
                            let at = (was + by).clamp(0., SPEEDS.len() as f32 - 1.);
                            view.dial = motion::Glide::new(at);
                            view.set_speed(at.round() as usize, cx);
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0();
        let middle = (across - 32.) / 2.;
        let numbers = SPEEDS.iter().enumerate().filter_map(|(step, speed)| {
            let off = step as f32 - at;
            // Under the one chosen, and at the ends, they're gone.
            let near = 1. - (1. - off.abs() * 1.15).max(0.) * 2.;
            let edge = ((middle - (off * STEP).abs()) / 75.).min(1.);
            (near > 0. && edge > 0.).then(|| {
                div()
                    .absolute()
                    .left(px(middle + off * STEP - STEP / 2.))
                    .w(px(STEP))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white().opacity(0.75 * near.min(edge)))
                    .child(format!("{speed}"))
            })
        });
        let step = speed_at(speed) as usize;
        let dial = div()
            .id("quick-speed")
            .debug_selector(|| "quick-speed".into())
            .role(skaera::Role::Slider)
            .aria_label("Speed")
            .aria_value(format!("{speed}×"))
            .aria_min_numeric_value(SPEEDS[0])
            .aria_max_numeric_value(SPEEDS[SPEEDS.len() - 1])
            .aria_numeric_value(speed)
            .w_full()
            .h(px(CHOSEN.1))
            .on_key_down(
                cx.listener(move |view, event: &skaera::KeyDownEvent, _, cx| {
                    let to = match event.keystroke.key.as_str() {
                        "left" | "down" => step.saturating_sub(1),
                        "right" | "up" => (step + 1).min(SPEEDS.len() - 1),
                        _ => return,
                    };
                    view.set_speed(to, cx);
                    view.dial.head_for(to as f32, motion::animate(cx));
                    cx.stop_propagation();
                }),
            )
            .child(hears)
            .children(numbers)
            .child(
                div()
                    .absolute()
                    .left(px(middle - CHOSEN.0 / 2.))
                    .w(px(CHOSEN.0))
                    .h_full()
                    .rounded(px(15.))
                    .bg(white())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(skaera::black())
                    .child(format!("{speed}×")),
            );
        let tracks = &playing.player.about.tracks;
        let said = match (playing.muted, tracks.get(playing.track)) {
            (_, None) => "None".to_owned(),
            (true, _) => "Off".into(),
            (false, Some(track)) => track.language.clone().unwrap_or("On".into()),
        };
        let silent = tracks.is_empty();
        let quiet = playing.muted || silent;
        let sound = self.large(
            ("quick-sound", if quiet { "volume-off" } else { "volume" }),
            ("Sound", said),
            silent,
            cx,
            |view, cx| {
                if let Some(playing) = view.playing() {
                    // Through its languages, then off, then round again.
                    let next = playing.track + 1;
                    let more = next < playing.player.about.tracks.len();
                    match (playing.muted, more) {
                        (true, _) => {
                            playing.set_track(0);
                            playing.set_muted(false);
                        }
                        (false, true) => playing.set_track(next),
                        (false, false) => playing.set_muted(true),
                    }
                }
                cx.notify();
            },
        );
        let names = playing.player.subtitles.names();
        let none = names.is_empty();
        let saying = match playing.said {
            _ if none => "None".to_owned(),
            None => "Off".into(),
            Some(track) => match names.get(track) {
                Some(name) if !name.is_empty() => name.clone(),
                _ => format!("Track {}", track + 1),
            },
        };
        let subtitles = playing.picture().is_some().then(|| {
            let looks = ("quick-subtitles", "subtitles");
            self.large(looks, ("Subtitles", saying), none, cx, |view, cx| {
                if let Some(playing) = view.playing() {
                    playing.next_said();
                }
                cx.notify();
            })
        });
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(SETTINGS))
            .px(px(12.))
            .pt(px(12.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white().opacity(0.75))
                    .child("Speed"),
            )
            .child(self.ring.control(dial, "quick-speed".into(), 15., cx))
            .child(
                div()
                    .w_full()
                    .pt(px(4.))
                    .flex()
                    .gap(px(12.))
                    .children(subtitles)
                    .child(sound),
            )
            .into_any_element()
    }
    /// A large button of the settings: what it's for, and how that is now.
    fn large(
        &self,
        (id, symbol): (&'static str, &'static str),
        (label, now): (&'static str, String),
        disabled: bool,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let style = dark(cx);
        let button = div()
            .id(id)
            .debug_selector(move || id.into())
            .role(skaera::Role::Button)
            .aria_label(format!("{label}: {now}"))
            .flex_1()
            .min_w_0()
            .h(px(54.))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(16.))
            .bg(white().opacity(0.2))
            .text_color(style.text)
            .map(|button| match disabled {
                true => button.opacity(0.5),
                false => button
                    .hover(|button| button.bg(white().opacity(0.26)))
                    .active(|button| button.bg(white().opacity(0.32)))
                    .on_click(cx.listener(move |view, _, _, cx| on_click(view, cx))),
            })
            .child(icon(symbol, 20.).text_color(white()))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(white().opacity(0.75))
                            .child(now),
                    ),
            );
        self.ring
            .control(button, id.into(), 16., cx)
            .into_any_element()
    }
    fn set_speed(&mut self, step: usize, cx: &mut Context<Self>) {
        let speed = SPEEDS[step.min(SPEEDS.len() - 1)];
        if let Some(playing) = self.playing()
            && playing.speed != speed
        {
            playing.set_speed(speed);
            cx.notify();
        }
    }
}

/// Which of the speeds this is.
fn speed_at(speed: f64) -> f32 {
    let step = SPEEDS.iter().position(|one| *one == speed);
    step.unwrap_or(3) as f32
}

impl Page {
    /// Loads a picture in more detail, once it's shown `across` pixels wide.
    fn load_finer(&mut self, across: f32, cx: &mut Context<QuickView>) {
        let Content::Picture(image) = &self.content else {
            return;
        };
        let has = image.size(0).map(i32::from);
        // Smaller than quick look asks for, that's all there is.
        let whole = has.width.max(has.height) < 2048 || image.frame_count() > 1;
        if whole || across <= has.width as f32 || self._finer.is_some() {
            return;
        }
        let item = self.item.clone();
        self._finer = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let pixels = cx
                .background_executor()
                .spawn(async move { media::decode_full(&path, || false) })
                .await;
            let Ok(pixels) = pixels else {
                return;
            };
            // Pixel art was made larger, and needs no more.
            if pixels.width() as i32 <= has.width {
                return;
            }
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    let frame = image::Frame::new(pixels);
                    page.finer = Some(Arc::new(RenderImage::new([frame])));
                });
            });
        }));
    }
    fn drop_finer(&mut self, cx: &mut App) {
        self._finer = None;
        if let Some(image) = self.finer.take() {
            cx.drop_image(image, None);
        }
    }
    fn ask_if_edits(&mut self, cx: &mut Context<QuickView>) {
        let video = match &self.content {
            Content::Playing(_) if self.is_sound() => return,
            Content::Playing(_) => true,
            Content::Picture(image) if image.frame_count() == 1 => false,
            _ => return,
        };
        let item = self.item.clone();
        if self.edits.is_some() || item.fixed {
            return;
        }
        self.edits = Some(false);
        cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let edits = cx
                .background_executor()
                .spawn(async move {
                    let kind = match video {
                        true => std::fs::File::open(&path)
                            .is_ok_and(|file| jellyfiche_player::trim::can(&file)),
                        false => path.file_name().is_some_and(edited::turns),
                    };
                    kind && edited::may_save(&path)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| page.edits = Some(edits));
            });
        })
        .detach();
    }
    fn on_paper(&self) -> bool {
        matches!(self.content, Content::Leaves(_))
    }
    /// Finds the app it opens in.
    fn load_app(&mut self, cx: &mut Context<QuickView>) {
        if self._app.is_some() || self.item.entry.directory {
            return;
        }
        let item = self.item.clone();
        self._app = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let found = cx
                .background_executor()
                .spawn(async move { app::default_for(&path) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| page.app = Some(found));
            });
        }));
    }
    fn waiting(item: Item) -> Self {
        Page {
            item,
            content: Content::Waiting,
            frame: 0,
            cover: None,
            scroll: Default::default(),
            drive: Drive::default(),
            left: None,
            still: None,
            edits: None,
            app: None,
            _app: None,
            sharp: Fade::new(motion::LOAD, 0.),
            finer: None,
            _finer: None,
            ahead: None,
            _task: None,
        }
    }
    /// Whether a picture's what it shows, for now or for good.
    fn is_picture(&self) -> bool {
        match &self.content {
            Content::Picture(_) => true,
            Content::Playing(playing) => playing.picture().is_some(),
            Content::Waiting | Content::Loading => {
                self.cover.is_some() || self.item.small.is_some()
            }
            _ => false,
        }
    }
    fn is_sound(&self) -> bool {
        matches!(&self.content, Content::Playing(playing) if playing.picture().is_none())
    }
    fn load_picture(&mut self, cx: &mut Context<QuickView>) {
        self.content = Content::Loading;
        let item = self.item.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let picture = cx
                .background_executor()
                .spawn(async move {
                    let pixels = media::decode_large(&path, || false)?;
                    std::io::Result::Ok(match crisp::times(&pixels, 1) {
                        Some(times) => crisp::enlarge(&pixels, times),
                        None => pixels,
                    })
                })
                .await;
            let shown = picture.is_ok();
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, cx| {
                    page.sharp.head_for(1., motion::animate(cx));
                    page.content = match picture {
                        Ok(pixels) => {
                            let frame = image::Frame::new(pixels);
                            Content::Picture(Arc::new(RenderImage::new([frame])))
                        }
                        Err(error) => Content::Nothing("Can't show a preview", error.to_string()),
                    }
                });
            });
            let key = jellyfiche_core::file_types::type_key(&item.entry.name);
            if !shown || !matches!(key.as_str(), "GIF" | "WEBP" | "PNG" | "APNG") {
                return;
            }
            // Its first frame shows already. Now the rest, if it moves.
            let path = item.path.clone();
            let moving = cx
                .background_executor()
                .spawn(async move {
                    let mut frames = media::decode_moving(&path)?;
                    let first = frames.first().map(image::Frame::buffer);
                    if let Some(times) = first.and_then(|one| crisp::times(one, frames.len())) {
                        for frame in &mut frames {
                            let large = crisp::enlarge(frame.buffer(), times);
                            *frame = image::Frame::from_parts(large, 0, 0, frame.delay());
                        }
                    }
                    std::io::Result::Ok(frames)
                })
                .await;
            let Ok(frames) = moving else {
                return;
            };
            let times: Vec<Duration> = frames.iter().map(|frame| frame.delay().into()).collect();
            let moving = Arc::new(RenderImage::new(frames));
            let there = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, cx| {
                    if let Content::Picture(still) =
                        std::mem::replace(&mut page.content, Content::Picture(moving))
                    {
                        cx.drop_image(still, None);
                    }
                });
            });
            if there.is_err() {
                return;
            }
            for frame in (0..times.len()).cycle() {
                cx.background_executor().timer(times[frame]).await;
                let next = (frame + 1) % times.len();
                let there = this.update(cx, |view, cx| {
                    // Beside the one that shows, it waits.
                    if view.page.item == item {
                        view.page.frame = next;
                        cx.notify();
                    }
                });
                if there.is_err() {
                    return;
                }
            }
        }));
    }
    /// A small picture of a video beside the one that shows, for a swipe to it.
    fn load_still(&mut self, cx: &mut Context<QuickView>) {
        let item = self.item.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let still = cx
                .background_executor()
                .spawn(async move { media::decode(&path, || false) })
                .await;
            let Ok(still) = still else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    let frame = image::Frame::new(still);
                    page.cover = Some(Arc::new(RenderImage::new([frame])));
                });
            });
        }));
    }
    /// Opens a PDF, or opens it again, and draws the pages it's asked for.
    fn open_leaves(&mut self, cx: &mut Context<QuickView>) {
        if !matches!(self.content, Content::Leaves(_)) {
            self.content = Content::Loading;
        }
        let item = self.item.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let opened = cx
                .background_executor()
                .spawn(async move { Pdf::open("/proc/self/exe".into(), &path) })
                .await;
            let mut pdf = match opened {
                Ok(pdf) => pdf,
                Err(why) => {
                    let _ = this.update(cx, |view, cx| {
                        view.set(&item, cx, |page, cx| {
                            let why = match why {
                                Closed::Locked => "It needs a password",
                                Closed::Unreadable => "PDF",
                            };
                            let nothing = Content::Nothing("No preview", why.into());
                            std::mem::replace(&mut page.content, nothing).let_go(cx);
                        });
                    });
                    return;
                }
            };
            // Scans are read by a worker of their own, so pages never wait.
            let (scans, scanned) = async_channel::unbounded();
            let _reading = this.update(cx, |_, cx| read_scans(item.clone(), scanned, cx));
            // Drawn, and not read yet.
            let mut unread = vec![];
            let mut read = BTreeSet::new();
            let (asks, asked) = async_channel::bounded(1);
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    // Seen beside another, its first page is there already.
                    if !matches!(page.content, Content::Leaves(_)) {
                        page.content = Content::Leaves(Box::new(Leaves::new(pdf.sizes())));
                    }
                    if let Content::Leaves(leaves) = &mut page.content {
                        leaves.opened(asks);
                        unread = leaves.unread();
                        read.extend(&unread);
                    }
                });
            });
            loop {
                while asked.is_empty()
                    && let Some(page) = unread.pop()
                {
                    let reading = cx.background_executor().spawn(async move {
                        let words = pdf.words(page).unwrap_or_default();
                        (pdf, words)
                    });
                    let words;
                    (pdf, words) = reading.await;
                    let there = this.update(cx, |view, cx| {
                        view.set(&item, cx, |shown, _| {
                            if let Content::Leaves(leaves) = &mut shown.content {
                                leaves.read(page, words);
                            }
                        });
                    });
                    if there.is_err() {
                        return;
                    }
                    let _ = scans.try_send(page);
                }
                let Ok(wanted) = asked.recv().await else {
                    return;
                };
                for (page, wide) in wanted {
                    let drawing = cx.background_executor().spawn(async move {
                        let picture = leaves::draw(&mut pdf, page, wide);
                        (pdf, picture)
                    });
                    let picture;
                    (pdf, picture) = drawing.await;
                    let there = this.update(cx, |view, cx| {
                        view.turn_up(&item, page, wide, picture, cx);
                    });
                    if there.is_err() {
                        return;
                    }
                    if read.insert(page) {
                        unread.push(page);
                    } else {
                        // Gone by before it was read, it may be back.
                        let _ = scans.try_send(page);
                    }
                    // It's been scrolled on since: others matter more.
                    if !asked.is_empty() {
                        break;
                    }
                }
            }
        }));
    }
    /// The first page of a PDF beside the one that shows, for a swipe to it.
    fn load_first_leaf(&mut self, room: Room, cx: &mut Context<QuickView>) {
        let item = self.item.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.path.clone();
            let drawn = cx
                .background_executor()
                .spawn(async move {
                    let mut pdf = Pdf::open("/proc/self/exe".into(), &path).ok()?;
                    let wide = leaves::first(pdf.sizes(), room);
                    let picture = leaves::draw(&mut pdf, 0, wide)?;
                    let mut leaves = Leaves::new(pdf.sizes());
                    leaves.turn_up(0, wide, Some(picture));
                    Some(leaves)
                })
                .await;
            let Some(leaves) = drawn else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    // Unless it's been gone to, and opened, meanwhile.
                    if matches!(page.content, Content::Waiting) {
                        page.content = Content::Leaves(Box::new(leaves));
                    }
                });
            });
        }));
    }
    /// Closes what plays, to be opened again where it was. Whether it did.
    fn rest(&mut self, cx: &mut App) -> bool {
        if let Content::Leaves(leaves) = &mut self.content
            && leaves.is_open()
        {
            self._task = None;
            for gone in leaves.rest(down(&self.scroll) - HEADER) {
                cx.drop_image(gone, None);
            }
        }
        let playing = matches!(self.content, Content::Playing(_));
        if let Content::Playing(playing) = &self.content {
            let at = playing.scrub.at();
            // At its end, it starts over.
            self.left = (at < playing.length - 2. * playing.frame()).then_some(at);
            // One that never came to it is still at the last.
            let still = playing.still().map(Rc::new).or(self.still.take());
            self.still = still.filter(|_| self.left.is_some());
            self._task = None;
            std::mem::replace(&mut self.content, Content::Waiting).let_go(cx);
        }
        playing
    }
    fn let_go(mut self, cx: &mut App) {
        self.drop_finer(cx);
        self.content.let_go(cx);
        if let Some(cover) = self.cover {
            cx.drop_image(cover, None);
        }
    }
}

impl Content {
    fn let_go(self, cx: &mut App) {
        if let Content::Picture(image) = self {
            cx.drop_image(image, None);
        } else if let Content::Leaves(leaves) = self {
            for strip in leaves.drawn.into_values().flat_map(|(_, strips)| strips) {
                cx.drop_image(strip, None);
            }
        } else if let Content::Playing(playing) = self {
            for (image, _) in playing.small.into_values() {
                cx.drop_image(image, None);
            }
        }
    }
}

/// Reads the scans among a PDF's pages as they're drawn, the last one first.
fn read_scans(
    item: Item,
    pages: async_channel::Receiver<usize>,
    cx: &mut Context<QuickView>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut waiting = vec![];
        let mut open = None;
        loop {
            if waiting.is_empty() {
                // Its memory isn't kept while there's nothing to read.
                if pages.is_empty() {
                    open = None;
                }
                let Ok(page) = pages.recv().await else {
                    return;
                };
                waiting.push(page);
                // Once the pages have come to rest.
                cx.background_executor().timer(SETTLED).await;
            }
            while let Ok(page) = pages.try_recv() {
                waiting.push(page);
            }
            let Some(page) = waiting.pop() else {
                continue;
            };
            let unread = this.update(cx, |view, _| {
                view.pages().any(|shown| match &shown.content {
                    Content::Leaves(leaves) if shown.item == item => leaves.is_unread_scan(page),
                    _ => false,
                })
            });
            match unread {
                Ok(true) => {}
                Ok(false) => continue,
                Err(_) => return,
            }
            let path = item.path.clone();
            let mut pdf: Option<Pdf> = open.take();
            let reading = cx.background_executor().spawn(async move {
                if pdf.is_none() {
                    pdf = Pdf::open("/proc/self/exe".into(), &path).ok();
                }
                let words = pdf.as_mut().and_then(|pdf| pdf.scanned(page).ok());
                (pdf, words.unwrap_or_default())
            });
            let words;
            (open, words) = reading.await;
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |shown, _| {
                    if let Content::Leaves(leaves) = &mut shown.content {
                        leaves.read_scan(page, words);
                    }
                });
            });
        }
    })
}

/// How far down something is scrolled. What's drawn by it says when that
/// matters (`ScrollHandle::offset_as`).
fn down(scroll: &Scroll) -> f32 {
    -f32::from(scroll.handle.offset_now().y)
}

/// What's over a PDF's first page: one that fits is in the middle.
fn over(leaves: &Leaves, room: Room) -> f32 {
    ((room.height - leaves.places.height()) / 2.).max(HEADER)
}

/// A PDF's page, strip by strip: only those in sight are painted.
fn sheet(strips: leaves::Strips) -> skaera::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), w, _| {
            let (top, tall) = (bounds.top().into(), bounds.size.height.into());
            let edges = leaves::edges(&strips, top, tall, w.scale_factor());
            let sight = w.content_mask().bounds;
            for (strip, two) in strips.into_iter().zip(edges.windows(2)) {
                let at = skaera::Bounds::from_corners(
                    skaera::point(bounds.left(), px(two[0])),
                    skaera::point(bounds.right(), px(two[1])),
                );
                if at.intersects(&sight) {
                    let _ = w.paint_image(at, Corners::default(), strip, 0, false);
                }
            }
        },
    )
    .size_full()
}

/// Where what fills `bounds` goes, looked at as `look` says.
fn looked(bounds: skaera::Bounds<Pixels>, look: Look) -> skaera::Bounds<Pixels> {
    let middle = bounds.center() + skaera::point(px(look.x), px(look.y));
    skaera::Bounds::centered_at(middle, bounds.size.map(|side| side * look.scale))
}

/// Where a picture is: how it's looked at, and what it's still on its way out
/// of.
#[derive(Clone, Copy)]
struct Placed {
    look: Look,
    from: Option<(Origin, f32)>,
}
impl Placed {
    /// Where one of this shape is in `bounds` on its way, and how round. It
    /// covers that, cut to it as the folder cuts it.
    fn cut(
        &self,
        bounds: skaera::Bounds<Pixels>,
        (width, height): (f32, f32),
    ) -> Option<(skaera::Bounds<Pixels>, Corners<Pixels>)> {
        let (from, shown) = self.from?;
        let area = looked(bounds, self.look);
        let scale = f32::min(
            f32::from(area.size.width) / width,
            f32::from(area.size.height) / height,
        );
        let size = skaera::size(px(width * scale), px(height * scale));
        let whole = skaera::Bounds::centered_at(area.center(), size);
        let corners = Corners::all(px(from.radius * (1. - shown)));
        Some((flight::between(from.bounds, whole, shown), corners))
    }
}

/// A picture, as large as fits.
fn whole(image: Arc<RenderImage>, frame: usize, placed: Placed) -> skaera::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), w, _| {
            let size = image.size(frame);
            let shape = size.map(|side| i32::from(side) as f32);
            let Some((area, corner_radii)) = placed.cut(bounds, (shape.width, shape.height)) else {
                let at = ObjectFit::Contain.get_bounds(looked(bounds, placed.look), size);
                let _ = w.paint_image(at, Corners::default(), image, frame, false);
                return;
            };
            let mask = skaera::ContentMask {
                bounds: area,
                corner_radii,
                corner_bounds: area,
            };
            w.with_content_mask(Some(mask), |w| {
                let at = ObjectFit::Cover.get_bounds(area, size);
                let _ = w.paint_image(at, Corners::default(), image, frame, false);
            });
        },
    )
    .size_full()
}

/// The palette over black, whatever the window's own.
fn dark(cx: &App) -> Style {
    let style = cx.global::<Style>();
    let accent: Hsla = style.accent;
    let mut dark = Style::for_scheme(style.font.clone(), false, 0x4687d7)
        .with_high_contrast(style.high_contrast)
        .over_art();
    dark.accent = accent;
    dark.text = white();
    dark
}

impl Render for QuickView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Closed, it gives the keyboard back to what opened it.
        if !self.is_closing() {
            w.return_focus_after(&self.focus);
        }
        let inset = w.client_inset().map_or(0., f32::from);
        let width = f32::from(w.viewport_size().width) - 2. * inset;
        // The seek bar opens and closes, a step for each of the display's
        // frames.
        let animate = motion::animate(cx);
        if self
            .playing()
            .is_some_and(|playing| playing.run_on(animate))
        {
            w.request_animation_frame();
            self.moved = motion::now();
        }
        let (seen, fading) = self.controls.sample();
        self.measure(w);
        let (flying, forgotten) = self.flight.step(animate);
        if forgotten {
            self.let_pull_go(w, cx);
        }
        if flying {
            w.request_animation_frame();
        }
        let tall = self.room.height;
        let clear = self.flight.controls(tall);
        let seen = seen * (1. - self.bare.sample().0) * clear;
        if fading {
            w.request_animation_frame();
        }
        let corner = match skaera::widgets::window::floating(w) {
            true => px(crate::design::WINDOW_RADIUS),
            false => px(0.),
        };
        let mut pager = Pager::new("quick-pager", &self.pager).on_turn({
            let view = cx.entity().downgrade();
            move |by, w, cx| {
                let by = *by;
                let _ = view.update(cx, |view, cx| view.send(Cmd::QuickTurn(by), w, cx));
            }
        });
        self.land();
        self.step_zoom(w, cx);
        self.step_drive(w);
        self.step_choosing(w);
        self.step_leaves(cx);
        self.step_edit(w, cx);
        let editing = self.edited(cx);
        // While it's edited, no swipe goes to the next.
        let still = editing.is_some();
        if !still {
            let body = self.page_at(0, &self.page, w, cx);
            pager = pager.page(0, body);
        }
        if !self.pager.is_moving() {
            // One that's gone from sight is closed: it held the video chip, and
            // tens of megabytes of frames.
            let mut rested = false;
            for page in self.beside.iter_mut().flatten() {
                rested |= page.rest(cx);
            }
            if rested {
                self.load_beside(cx);
            }
        }
        if !still && self.pager.is_moving() {
            for (at, page) in [-1, 1].into_iter().zip(&self.beside) {
                if let Some(page) = page {
                    let body = self.page_at(at, page, w, cx);
                    pager = pager.page(at, body);
                }
            }
        }
        // Above the controls while they're up, or near the foot.
        let above = self.foot_room() + 12. + SETTINGS * self.settings.sample().0;
        let above = 28. + (above - 28.) * seen;
        let saying = match &self.page.content {
            Content::Playing(playing) if self.edit.is_none() => playing.saying.clone(),
            _ => None,
        };
        let saying = saying.map(|words| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(above))
                .opacity(clear)
                .px(px(20.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .debug_selector(|| "quick-saying".into())
                        .max_w(px(900.))
                        .px(px(12.))
                        .py(px(4.))
                        .rounded(px(8.))
                        .bg(skaera::black().opacity(0.6))
                        .text_center()
                        .text_color(white())
                        .text_size(px((width / 46.).clamp(17., 34.)))
                        .line_height(skaera::relative(1.3))
                        .font_weight(FontWeight::MEDIUM)
                        .child(words),
                )
        });
        let controls = (seen > 0.).then(|| {
            // From the one to the other as it goes in or out of editing.
            let open = self
                .edit
                .as_ref()
                .map_or(0., |edit| edit.opening.sample().0);
            let layer = |share: f32, header, foot| {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(share)
                    .child(header)
                    .child(foot)
            };
            let view = (open < 1.).then(|| {
                let (header, foot) = (self.header(w, cx), self.foot(width, w, cx));
                layer(1. - open, header, foot)
            });
            let edit = (open > 0.).then(|| {
                let (header, foot) = (self.edit_header(cx), self.edit_foot(width, cx));
                layer(open, header, foot)
            });
            div()
                .absolute()
                .inset_0()
                .opacity(seen)
                .children(view)
                .children(edit)
        });
        // A move anywhere, over the controls too, keeps them there.
        let view = cx.entity().downgrade();
        let (pressed, browser) = (view.clone(), self.browser.clone());
        let (wheels, pinches) = (view.clone(), view.clone());
        let moves = canvas(
            |_, _, _| {},
            move |_, (), w, _| {
                w.on_mouse_event(move |event: &skaera::ScrollWheelEvent, phase, w, cx| {
                    if phase.capture()
                        && wheels
                            .update(cx, |view, cx| view.wheeled(event, w, cx))
                            .unwrap_or(false)
                    {
                        cx.stop_propagation();
                    }
                });
                w.on_mouse_event(move |event: &skaera::PinchEvent, phase, w, cx| {
                    if phase.capture()
                        && pinches
                            .update(cx, |view, cx| view.pinched(event, w, cx))
                            .unwrap_or(false)
                    {
                        // On a touchscreen, it's this that takes both fingers.
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                });
                // A press takes over from the keyboard, here as in the
                // window's own view, whatever it's on: a menu it opens has
                // nothing chosen yet.
                w.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        let _ = pressed.update(cx, |view, _| view.keyboard = false);
                        let _ = browser.update(cx, |browser, cx| {
                            if std::mem::take(&mut browser.keyboard) {
                                cx.notify();
                            }
                        });
                    }
                });
                let let_go = view.clone();
                w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() {
                        let _ = view.update(cx, |view, cx| {
                            let from = view.leaves_from.get();
                            if let Some(leaves) = view.choosing() {
                                match event.pressed_button {
                                    Some(MouseButton::Left) => leaves.drag(event.position - from),
                                    _ => leaves.release(),
                                }
                                cx.notify();
                            }
                            view.drag_zoomed(event, cx);
                            view.wake(w, cx);
                        });
                    }
                });
                w.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        let _ = let_go.update(cx, |view, _| {
                            if let Some(leaves) = view.choosing() {
                                leaves.release();
                            }
                        });
                    }
                });
            },
        )
        .absolute();
        let page = div()
            .id("quick-page")
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, w, cx| {
                    view.pressed = Some(event.position);
                    let at = event.position;
                    let (mut reads, from) = (false, view.leaves_from.get());
                    if let Content::Leaves(leaves) = &mut view.page.content
                        && !view.touch
                    {
                        let by = By::presses(event.click_count);
                        reads = leaves.press(at - from, by, event.modifiers.shift);
                        cx.notify();
                    }
                    if reads {
                        return;
                    }
                    // The second of two taps that opened it isn't for it.
                    if event.click_count == 2
                        && !view.flight.is_opening()
                        && let Some(size) = view.extent()
                    {
                        let about = view.off_middle(Some(at));
                        let room = (view.room.width, view.room.height);
                        view.zoom.turn(about, size, room);
                        view.zoomed(w, cx);
                    } else if view.zoom.is_in() {
                        view.dragged = Some(at);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, event: &MouseDownEvent, _, cx| {
                    let Some(text) = view.chosen_text() else {
                        return;
                    };
                    cx.stop_propagation();
                    let copy = vec![("Copy".to_owned(), Cmd::CopyChosen(text))];
                    let _ = view.browser.update(cx, |browser, cx| {
                        browser.choice_menu(copy, event.position, cx);
                    });
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, event: &MouseUpEvent, w, cx| {
                    let Some(at) = view.pressed.take() else {
                        return;
                    };
                    let still = (event.position - at).magnitude() < 6.;
                    view.dragged = None;
                    if view.zoom.is_in() || event.click_count > 1 {
                        if still && event.click_count == 1 {
                            view.tap_zoomed(w, cx);
                        }
                        return;
                    }
                    // A tap on the picture shows the controls, or puts them away.
                    if still && view.settings.to() > 0. {
                        view.toggle_settings(w, cx);
                    } else if still && view.touch && view.controls.to() > 0. {
                        view.controls.head_for(0., motion::animate(cx));
                        cx.notify();
                    } else if still {
                        view.wake(w, cx);
                    }
                }),
            )
            .map(|page| match editing {
                Some(body) => page.child(body),
                None => page.child(pager.build(w)),
            });
        div()
            .id("quick-look")
            .debug_selector(|| "quick-look".into())
            .role(skaera::Role::Dialog)
            .aria_modal(true)
            .aria_label(view::properties_title(&self.page.item.entry))
            .track_focus(&self.focus)
            .on_key_up(cx.listener(|view, event: &skaera::KeyUpEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "up" | "down") {
                    view.scroll_key_up(cx);
                }
            }))
            .on_key_down(cx.listener(|view, event: &skaera::KeyDownEvent, w, cx| {
                let held = event.keystroke.modifiers;
                if event.keystroke.key == "tab" && !held.control && !held.alt {
                    cx.stop_propagation();
                    view.wake(w, cx);
                    view.bare.head_for(0., motion::animate(cx));
                    view.tab(held.shift, w, cx);
                } else {
                    w.keep_arrows_within(&view.focus);
                }
            }))
            .size_full()
            .relative()
            .occlude()
            .overflow_hidden()
            .rounded(corner)
            .bg(skaera::black().opacity(self.flight.dark(tall)))
            // Nor does the pointer stay over a video.
            .when(seen == 0. && self.playing().is_some(), |view| {
                view.cursor(skaera::CursorStyle::None)
            })
            .child(moves)
            .child(page)
            .children(saying)
            .children(controls)
    }
}

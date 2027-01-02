//! The quick view: a file filling the window, over plain black, with its
//! controls on glass. A swipe or the arrow keys go to the next one.
//!
//! It's a view of its own over the folder's, which it covers. A video's
//! frames, and the seek bar's, are painted by themselves as they come, and
//! nothing of either view is made again for them.
#[cfg(not(target_os = "ios"))]
mod app;
mod crisp;
#[cfg(not(target_os = "ios"))]
mod crop;
mod drive;
#[cfg(not(target_os = "ios"))]
mod edit;
mod find;
mod flight;
mod float;
mod foot;
mod glass;
mod leaves;
mod listed;
mod playing;
use skaera::widgets::scrub;
mod seek;
mod text;
#[cfg(not(target_os = "ios"))]
mod trim;
mod zoom;

use crate::{Browser, Cmd, design::icon, label, media, view, view::Scroll};

#[cfg(not(target_os = "ios"))]
use jellyfiche_core::edited;
const BLUE: u32 = 0x4687d7;
use drive::Drive;
#[cfg(not(target_os = "ios"))]
use edit::Editing;
use find::Find;
pub(crate) use flight::Origin;
use flight::{Flight, Free};
use foot::{Hold, Touch};
use jellyfiche_core::{
    catalog::Entry,
    pdf::{Closed, Pdf},
    pdf_links::Leads,
    pdf_text::Area,
};
use leaves::{By, Leaves, Room};
use playing::{Playing, Still};
use skaera::widgets::style::radius;
use skaera::widgets::{
    Button, ButtonRole, Pager, PagerState, PasswordEntry, StatusPage, Style, TextInput, Tooltip,
    motion::{self, Fade},
};
use skaera::{
    AnyElement, App, ClipboardItem, Context, Corners, Div, Entity, Float, FocusHandle, Focusable,
    FontWeight, Hsla, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, Pixels, Point, RenderImage, StyledText, Task, TouchHold, TouchHoldEvent, WeakEntity,
    Window, canvas, div, img, prelude::*, px, white,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
    time::Instant,
};
use text::Shape;
pub(crate) use text::{Lines, quick_text};
use zoom::{Look, Zoom};

/// The controls go this long after the last move.
pub(crate) const LEAVE: Duration = Duration::from_millis(2550);
const HEADER: f32 = 64.;
/// How long a PDF's pages are left be before scans among them are read.
const SETTLED: Duration = Duration::from_millis(400);
/// A text's widest, what's either side of it at least, and its letters.
const TEXT: f32 = 920.;
const MARGIN: f32 = 20.;
const MONOSPACE: &str = "monospace";
/// How far apart files are as a swipe goes from one to the next.
const GAP: f32 = 24.;
/// More links than a PDF's page may have, to number them all by.
const LINKS: usize = 1 << 20;
/// This near the top or the foot, text being chosen brings more into view.
const EDGE: f32 = 28.;
/// A glass button within its rim: what lights fills it.
const INSIDE: f32 = 42.;
/// What a song and who it's by take, under its cover.
const NAMES: f32 = 72.;
/// How many parts of a sound its bar knows of.
const SHAPE: usize = 400;
/// Whether there's a view of this kind of file, rather than only its name.
#[cfg(not(target_os = "ios"))]
pub(crate) fn shows(entry: &Entry) -> bool {
    !entry.directory && shows_name(&entry.name)
}
#[cfg(not(target_os = "ios"))]
fn shows_name(name: &std::ffi::OsStr) -> bool {
    let key = crate::file_types::type_key(name);
    match crate::file_types::icon(&key) {
        "image" | "video" | "file-code" | "subtitles" => true,
        // Written for an app of their own, not as plain text or sound.
        "file-text" | "presentation" => {
            matches!(key.as_str(), "PDF" | "TXT" | "MD" | "TEX" | "BIB" | "LOG")
                || jellyfiche_core::words::reads(&key)
        }
        "music" => !matches!(key.as_str(), "MIDI" | "MID" | "FLP" | "ALS" | "LOGICX"),
        "table" => matches!(&*key, "CSV" | "TSV") || jellyfiche_core::sheets::reads(&key),
        "file-font" => matches!(key.as_str(), "TTF" | "OTF"),
        "file-archive" => jellyfiche_core::extract::supported(name),
        "cube" => jellyfiche_core::solid::draws(&key),
        "sliders" => !matches!(key.as_str(), "DLL" | "SO" | "KO" | "REG"),
        _ => false,
    }
}

fn open_pdf(path: &std::path::Path, password: Arc<str>) -> Result<Pdf, Closed> {
    #[cfg(target_os = "ios")]
    return Pdf::open(path, password);
    #[cfg(not(target_os = "ios"))]
    Pdf::open("/proc/self/exe".into(), path, password)
}
fn is_pdf(item: &Item) -> bool {
    !item.entry.directory && item.key() == "PDF"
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
    Text(Lines),
    /// A recording: its name ends as TypeScript's does.
    Film,
    /// One that has a view of its own.
    Made(listed::Made),
    Neither,
}
fn read(path: &std::path::Path, directory: bool) -> Written {
    if let Some(content) = listed::read(path, directory) {
        return Written::Made(content);
    }
    if directory {
        return Written::Neither;
    }
    #[cfg(not(target_os = "ios"))]
    if jellyfiche_player::source::is_recording(path) {
        return Written::Film;
    }
    match crate::quick_text(path) {
        Ok((text, cut)) => Written::Text(Lines::new(&text, cut)),
        Err(_) => Written::Neither,
    }
}

/// A file and where it is.
#[derive(Clone)]
pub(crate) struct Item {
    pub(crate) entry: Entry,
    pub(crate) path: PathBuf,
    #[cfg(target_os = "ios")]
    pub(crate) source: crate::storage::Source,
    /// It's in the Trash, or somewhere else it isn't to be changed.
    pub(crate) fixed: bool,
    /// The folder's small picture of it, to show until the large one's here.
    pub(crate) small: Option<Arc<RenderImage>>,
    /// The file a link leads to, once that's known.
    pub(crate) leads: Option<PathBuf>,
}
impl Item {
    /// The file to read: nothing's read through a link.
    fn file(&self) -> &std::path::Path {
        self.leads.as_deref().unwrap_or(&self.path)
    }
    /// What's in it, by its name: a link's own can be anything.
    fn key(&self) -> String {
        crate::file_types::type_key(self.file().file_name().unwrap_or(&self.entry.name))
    }
    fn kind(&self) -> &'static str {
        match self.entry.directory {
            true => "folder",
            false => crate::file_types::icon(&self.key()),
        }
    }
}
/// Whether the link at `path` leads to a file there's a view of.
#[cfg(not(target_os = "ios"))]
pub(crate) fn leads_to_a_view(path: &std::path::Path) -> bool {
    follow(path).is_ok_and(|file| file.file_name().is_some_and(shows_name))
}
/// The file the link at `path` leads to, or why there's none to see.
pub(crate) fn follow(path: &std::path::Path) -> Result<PathBuf, &'static str> {
    let file = path
        .canonicalize()
        .map_err(|_| "The file it links to is missing")?;
    match file.metadata() {
        Ok(about) if about.is_file() => Ok(file),
        Ok(about) if about.is_dir() => Err("Folder"),
        _ => Err("The file it links to can’t be opened"),
    }
}
impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.entry.inode == other.entry.inode
            && self.entry.version == other.entry.version
    }
}

/// What there is to see of a file.
pub(crate) enum Content {
    /// Not asked for yet: it's beside the one that shows.
    Waiting,
    Loading,
    /// A picture, still or moving.
    Picture(Arc<RenderImage>),
    Text(Box<Lines>),
    Leaves(Box<Leaves>),
    /// A PDF that asks for its password.
    Locked(Lock),
    Playing(Box<Playing>),
    /// What's in an archive or a folder.
    Rows(Box<listed::Rows>),
    Table(Box<listed::Table>),
    /// An app's package: what it's called, what it's for, and which it is.
    Package(String, String, String),
    /// Nothing, and why.
    Nothing(&'static str, String),
}
/// What a PDF's password is typed in.
pub(crate) struct Lock {
    field: Entity<TextInput>,
    /// The last one typed wasn't right.
    wrong: bool,
    /// It's being tried.
    trying: bool,
}
impl Lock {
    #[cfg(test)]
    pub(crate) fn is_wrong(&self) -> bool {
        self.wrong
    }
}
struct Page {
    item: Item,
    #[cfg(target_os = "ios")]
    snapshot: Option<tempfile::TempDir>,
    /// The password a PDF was opened with, for as long as the preview has it.
    password: Arc<str>,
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
    /// How it was set to play then.
    set: Option<playing::Set>,
    /// The frame there, to show until it's open again and has come to it.
    still: Option<Rc<Still>>,
    /// Whether it can be trimmed or turned, once that's known.
    edits: Option<bool>,
    /// The app it opens in, if any, once that's known.
    app: Option<Option<String>>,
    _app: Option<Task<()>>,
    /// The picture coming in over the folder's small one.
    sharp: Fade,
    /// The picture in more detail, while it's zoomed into.
    finer: Option<Arc<RenderImage>>,
    _finer: Option<Task<()>>,
    _task: Option<Task<()>>,
}

type Later = Box<dyn FnOnce(&mut QuickView, &mut Context<QuickView>)>;

pub(crate) struct QuickView {
    browser: WeakEntity<Browser>,
    pub(crate) focus: FocusHandle,
    ring: skaera::widgets::focus::Ring,
    page: Page,
    /// The ones before and after, ready to be swiped to.
    beside: [Option<Page>; 2],
    pager: PagerState,
    /// What's been drawn of a page that may have the keyboard, and what had
    /// been before that.
    holding: RefCell<Vec<FocusHandle>>,
    held_by: Vec<FocusHandle>,
    /// A finger held still on a PDF's text has chosen some, and has it yet.
    picking: bool,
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
    /// Briefly pending so a quick second press can take priority.
    tapped: Option<Task<()>>,
    /// Where a drag that moves what's zoomed has got to.
    dragged: Option<Point<Pixels>>,
    /// On its way out of the file, or back into it, or pulled by fingers.
    flight: Flight,
    /// What's to be done once it's about there: large pictures take the
    /// graphics card a while, and it would stall on its way.
    waiting: Vec<Later>,
    /// Resume a clip paused where it was left during this Quick View session.
    playback_positions: Vec<(Item, f64)>,
    /// What plays begins once it's as good as out of its file.
    begins: bool,
    /// The foot and Edit, coming in once the file has them, and how much of
    /// each shows now.
    came: [Fade; 2],
    play_scale: motion::Glide,
    play_icon: Fade,
    shown: [f32; 2],
    pub(crate) phone: bool,
    pub(crate) touch: bool,
    pub(crate) keyboard: bool,
    controls: Fade,
    moved: Instant,
    leaving: Option<Task<()>>,
    /// How it's played is open, from its button here.
    settings: bool,
    settings_from: Rc<Cell<skaera::Bounds<Pixels>>>,
    /// What has hold of a video or a sound.
    hold: Option<Hold>,
    /// Where the seek bar is, thicker as it's used.
    bar: Option<skaera::Bounds<Pixels>>,
    thick: Fade,
    /// The frame it's at is told, large.
    telling: Fade,
    /// The pointer's near a side, with a file beside it there.
    near: [Fade; 2],
    /// A finger's on the screen, and came down here.
    finger_at: Option<Touch>,
    /// Where the page was pressed, to tell a click from a drag.
    pressed: Option<(Point<Pixels>, Instant)>,
    /// Where a tap put the controls away.
    put_away: Option<Point<Pixels>>,
    #[cfg(not(target_os = "ios"))]
    edit: Option<Editing>,
    /// What's looked for in what's read.
    find: Option<Find>,
    /// How wide the pictures on the trimming bar are together.
    strip_width: f32,
    /// Where a finger has hold of something there.
    finger: Option<f32>,
    resting: Option<Task<()>>,
}

impl QuickView {
    fn editing(&self) -> bool {
        #[cfg(not(target_os = "ios"))]
        {
            self.edit.is_some()
        }
        #[cfg(target_os = "ios")]
        {
            false
        }
    }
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
            holding: RefCell::default(),
            held_by: vec![],
            picking: false,
            zoom: Zoom::default(),
            bare: Fade::new(motion::MOVE, 0.),
            tapped: None,
            dragged: None,
            flight: Flight::new(from),
            waiting: vec![],
            playback_positions: Vec::new(),
            begins: false,
            play_scale: motion::Glide::new(1.),
            play_icon: Fade::new(motion::QUICK, 0.),
            came: [0; 2].map(|_| Fade::new(motion::MOVE, 0.)),
            shown: [0.; 2],
            phone: false,
            touch: false,
            keyboard: false,
            controls: Fade::new(motion::QUICK, 1.),
            moved: motion::now(),
            leaving: None,
            settings: false,
            settings_from: Rc::default(),
            hold: None,
            bar: None,
            thick: Fade::new(motion::SNAP, 0.),
            telling: Fade::new(motion::QUICK, 0.),
            near: [0; 2].map(|_| Fade::new(motion::QUICK, 0.)),
            finger_at: None,
            pressed: None,
            put_away: None,
            #[cfg(not(target_os = "ios"))]
            edit: None,
            find: None,
            strip_width: 1.,
            finger: None,
            resting: None,
        };
        cx.observe_window_activation(w, |view, w, cx| {
            if w.is_window_active() {
                view.wake(w, cx);
            } else {
                view.cancel_seek(cx);
                view.leaving = None;
                view.tapped = None;
            }
        })
        .detach();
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
    /// Whether it plays, or will once it's let go.
    #[cfg(test)]
    pub(crate) fn plays(&self) -> Option<bool> {
        match &self.page.content {
            Content::Playing(playing) => Some(playing.plays()),
            _ => None,
        }
    }
    /// Whether it's only to play once it's out of its file.
    #[cfg(test)]
    pub(crate) fn awaits(&self) -> bool {
        matches!(&self.page.content, Content::Playing(playing) if playing.awaits())
    }
    /// How far off its place the page is, and whether it's the last.
    #[cfg(test)]
    pub(crate) fn swiped_to(&self) -> (f32, bool) {
        (self.pager.offset(), self.beside[1].is_none())
    }
    #[cfg(test)]
    pub(crate) fn set_text(&mut self, text: String) {
        self.page.content = Content::Text(Box::new(Lines::new(&text, false)));
    }

    /// A PDF, as though it had been opened, with pages of these sizes.
    #[cfg(test)]
    pub(crate) fn set_pdf(&mut self, sizes: &[(f32, f32)]) {
        self.page.content = Content::Leaves(Box::new(Leaves::new(sizes)));
    }

    /// What a page of the PDF says and links to, as though it had been read.
    #[cfg(test)]
    pub(crate) fn set_page(
        &mut self,
        page: usize,
        words: jellyfiche_core::pdf_text::Words,
        links: Vec<jellyfiche_core::pdf_links::Link>,
    ) {
        if let Content::Leaves(leaves) = &mut self.page.content {
            leaves.read(page, words, links);
        }
    }
    /// A PDF that's locked, as though its worker had said so.
    #[cfg(test)]
    pub(crate) fn set_locked(&mut self, cx: &mut Context<Self>) {
        self.page.ask_password(cx);
    }

    /// How far in it's going, and whether the controls make way.
    #[cfg(test)]
    pub(crate) fn zoomed_in(&self) -> (f32, bool) {
        let gone = self.bare.to() == 1. || self.controls.to() == 0.;
        (self.zoom.heading(), gone)
    }

    /// Whether the controls are there, or on their way.
    #[cfg(test)]
    pub(crate) fn has_controls(&self) -> bool {
        self.controls.to() > 0.
    }
    /// A picture as it's drawn over a video that has begun, `left` of it.
    #[cfg(test)]
    pub(crate) fn fading_picture(left: f32) -> skaera::Div {
        let pixels = image::RgbaImage::new(40, 20);
        let image = Arc::new(RenderImage::new([image::Frame::new(pixels)]));
        let placed = Placed {
            look: Look {
                scale: 1.,
                x: 0.,
                y: 0.,
            },
            from: None,
        };
        whole(image, 0, placed).absolute().inset_0().opacity(left)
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
        self.begins = false;
        self.play_scale = motion::Glide::new(1.);
        self.leaving = None;
        if let Content::Playing(playing) = &mut self.page.content {
            playing.park();
            if playing.picture().is_some() {
                let mut item = self.page.item.clone();
                item.small = None;
                self.playback_positions.retain(|(file, _)| *file != item);
                self.playback_positions.push((item, playing.bar.now()));
            }
        }
        #[cfg(not(target_os = "ios"))]
        self.end_edit(cx);
        self.end_find();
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
        self.settings = false;
        self.hold = None;
        self.telling = Fade::new(motion::QUICK, 0.);
        self.thick = Fade::new(motion::SNAP, 0.);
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
    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn is_about_there(&self) -> bool {
        self.flight.is_about_there()
    }
    /// Closed, and back where it came from.
    pub(crate) fn is_gone(&self) -> bool {
        self.flight.is_gone()
    }
    /// The app the file opens in, once that's known.
    pub(crate) fn app(&self) -> Option<&str> {
        self.page.app.as_ref()?.as_deref()
    }
    pub(crate) fn entry(&self) -> &Entry {
        &self.page.item.entry
    }
    /// Whether it has the picture of the file called `name`, whose place in
    /// the folder is empty meanwhile.
    pub(crate) fn has_picture_of(&self, name: &std::ffi::OsStr) -> bool {
        let back = !self.is_closing() || self.flight.from.is_some();
        back && self.flight.covers() == 1.
            && (self.page.is_picture() || self.page.is_paper())
            && self.page.item.entry.name == name
    }
    /// It's closing, back `into` the file's own picture if that's in sight:
    /// what plays stops, and pictures are let go of.
    pub(crate) fn close(&mut self, into: Option<Origin>, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "ios"))]
        self.end_edit(cx);
        self.end_find();
        self.cancel_seek(cx);
        self.tapped = None;
        self.leaving = None;
        self.begins = false;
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
        #[cfg(not(target_os = "ios"))]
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
        #[cfg(not(target_os = "ios"))]
        self.ask_if_edits(cx);
        match &self.page.content {
            Content::Playing(_) => self.play_once_there(),
            // Seen beside another, it's there but not open.
            Content::Leaves(leaves) if !leaves.is_open() => self.page.open_leaves(cx),
            _ => {}
        }
        #[cfg(not(target_os = "ios"))]
        self.page.load_app(cx);
    }
    /// It plays, but not on its way out of a file, which that would slow: it
    /// shows its first frame until then.
    fn play_once_there(&mut self) {
        let Content::Playing(playing) = &mut self.page.content else {
            return;
        };
        if let Some((_, at)) = self
            .playback_positions
            .iter()
            .find(|(file, _)| *file == self.page.item)
        {
            playing.go(*at);
            playing.spread();
            return;
        }
        playing.await_landing();
        match self.flight.is_opening() {
            true => self.begins = true,
            false => {
                playing.begin();
                playing.spread();
            }
        }
    }
    fn load_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page.follows(cx) {
            return self.load_beside(cx);
        }
        let item = self.page.item.clone();
        let kind = item.kind();
        match kind {
            "image" => self.page.load_picture(cx),
            _ if is_pdf(&item) => self.page.open_leaves(cx),
            "video" | "music" => self.open_playing(kind == "music", w, cx),
            "file-font" if matches!(&*item.key(), "TTF" | "OTF") => self.page.load_picture(cx),
            // Any other may be written plainly, whatever it's called.
            _ => {
                self.page.content = Content::Loading;
                self.page._task = Some(cx.spawn_in(w, async move |this, cx| {
                    let path = item.file().to_owned();
                    let directory = item.entry.directory;
                    let text = cx
                        .background_executor()
                        .spawn(async move { read(&path, directory) })
                        .await;
                    let _ = this.update_in(cx, |view, w, cx| {
                        let content = match text {
                            Written::Film if view.page.item == item => {
                                return view.open_playing(false, w, cx);
                            }
                            Written::Text(text) => Content::Text(Box::new(text)),
                            Written::Made(content) => {
                                view.page.sharp.head_for(1., motion::animate(cx));
                                content.into()
                            }
                            Written::Film => Content::Waiting,
                            Written::Neither => Content::Nothing(
                                "No preview",
                                listed::plainly(item.file(), &view::type_label(&item.entry)),
                            ),
                        };
                        view.set(&item, cx, |page, _| page.content = content);
                    });
                }));
            }
        }
        self.load_beside_once_here(cx);
    }
    /// The pictures beside it come once it's here itself.
    fn load_beside_once_here(&mut self, cx: &mut Context<Self>) {
        let on_the_way = match &self.page.content {
            Content::Loading => true,
            Content::Leaves(leaves) => leaves.sketch,
            _ => false,
        };
        if !on_the_way {
            self.load_beside(cx);
        }
    }
    /// The files beside it are others now: some came or went, in the folder.
    pub(crate) fn neighbours(&mut self, beside: [Option<Item>; 2], cx: &mut Context<Self>) {
        let now = self
            .beside
            .iter()
            .map(|page| page.as_ref().map(|p| &p.item));
        if now.eq(beside.iter().map(Option::as_ref)) {
            return;
        }
        let mut had: Vec<Page> = std::mem::take(&mut self.beside)
            .into_iter()
            .flatten()
            .collect();
        self.beside = beside.map(|item| {
            let item = item?;
            let at = had.iter().position(|page| page.item == item);
            Some(at.map_or_else(|| Page::waiting(item), |at| had.swap_remove(at)))
        });
        for page in had {
            page.let_go(cx);
        }
        #[cfg(not(target_os = "ios"))]
        self.ask_if_edits(cx);
        self.load_beside_once_here(cx);
        cx.notify();
    }
    #[cfg(test)]
    pub(crate) fn has_next(&self) -> bool {
        self.beside[1].is_some()
    }
    /// One's being swiped to, or on its way.
    pub(crate) fn is_turning(&self) -> bool {
        self.swiping || self.pager.is_moving()
    }
    /// Finds out which files can be trimmed or turned, and saved: those beside
    /// too, so Edit stays as one goes to another.
    #[cfg(not(target_os = "ios"))]
    fn ask_if_edits(&mut self, cx: &mut Context<Self>) {
        for page in std::iter::once(&mut self.page).chain(self.beside.iter_mut().flatten()) {
            page.ask_if_edits(cx);
        }
    }
    fn load_beside(&mut self, cx: &mut Context<Self>) {
        // Not while it's on its way, which they'd slow.
        if self.flight.is_opening() && !self.flight.is_about_there() {
            return;
        }
        for page in self.beside.iter_mut().flatten() {
            #[cfg(not(target_os = "ios"))]
            page.load_app(cx);
            if !matches!(page.content, Content::Waiting) || page.item.entry.directory {
                continue;
            }
            #[cfg(target_os = "ios")]
            if page.snapshot.is_none() {
                continue;
            }
            if page.follows(cx) {
                continue;
            }
            match page.item.kind() {
                "image" => page.load_picture(cx),
                _ if is_pdf(&page.item) && page._task.is_none() => {
                    page.load_first_leaf(self.room, cx);
                }
                "video" if page.cover.is_none() && page._task.is_none() => {
                    page.load_still(cx);
                }
                _ => {}
            }
        }
    }
    /// Does something at once, or if it's on its way out of a file and has the
    /// small picture of `item` to show, once it's about there.
    fn once_there(
        &mut self,
        item: &Item,
        cx: &mut Context<Self>,
        does: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let on_the_way = self.flight.is_opening() && !self.flight.is_about_there();
        match on_the_way && item.small.is_some() {
            true => self.waiting.push(Box::new(does)),
            false => does(self, cx),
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
            #[cfg(not(target_os = "ios"))]
            self.ask_if_edits(cx);
            if shows {
                self.load_beside(cx);
            }
            cx.notify();
        }
    }
    /// The pages of a PDF, if it's one of those here.
    fn leaves_of(&mut self, item: &Item) -> Option<&mut Leaves> {
        let mut pages = std::iter::once(&mut self.page).chain(self.beside.iter_mut().flatten());
        match &mut pages.find(|page| page.item == *item)?.content {
            Content::Leaves(leaves) => Some(leaves),
            _ => None,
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
            #[cfg(all(target_os = "ios", target_abi = "sim"))]
            if leaf == 0 && picture.as_ref().is_some_and(|strips| !strips.is_empty()) {
                eprintln!("Quick Look rendered PDF page");
            }
            for old in leaves.turn_up(leaf, wide, picture) {
                cx.drop_image(old, None);
            }
            cx.notify();
        }
    }
    fn open_playing(&mut self, sound: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.page.content = Content::Loading;
        self.page.sharp = Fade::new(motion::LOAD, 0.);
        let item = self.page.item.clone();
        let (woken, wakes) = async_channel::bounded(1);
        self.page._task = Some(cx.spawn_in(w, async move |this, cx| {
            let path = item.file().to_owned();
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
            #[cfg(test)]
            if let Err(error) = &opened {
                eprintln!("Quick View could not open playback: {error:?}");
            }
            let found = opened.is_ok();
            let _ = this.update(cx, |view, cx| {
                // Gone on from meanwhile, or closed, it isn't heard.
                let shows = view.page.item == item && !view.is_closing();
                view.set(&item, cx, |page, _| {
                    page.content = match opened {
                        Ok(opened) => {
                            let mut playing = Playing::new(opened);
                            if let Some(set) = page.set.take() {
                                playing.set(set);
                            }
                            if let Some(left) = page.left.take() {
                                playing.go(left);
                            }
                            Content::Playing(Box::new(playing))
                        }
                        Err(error) => Content::Nothing("Can’t play this", error.to_string()),
                    };
                });
                if shows {
                    view.play_once_there();
                }
            });
            if let Some(cover) = still.await.flatten() {
                let _ = this.update(cx, |view, cx| {
                    view.set(&item, cx, |page, cx| {
                        let frame = image::Frame::new(cover);
                        let cover = Arc::new(RenderImage::new([frame]));
                        // From when it was open before.
                        if let Some(old) = page.cover.replace(cover) {
                            cx.drop_image(old, None);
                        }
                    });
                });
            }
            // Its own shape goes on the bar once all of it has been read, which
            // isn't done unasked over a network.
            #[cfg(not(target_os = "ios"))]
            let _shape = (found && sound).then(|| {
                let (item, path) = (item.clone(), item.file().to_owned());
                let wanted = Arc::new(());
                let still = Arc::downgrade(&wanted);
                let read = cx.background_executor().spawn(async move {
                    if jellyfiche_core::watch::gvfs(&path) {
                        return None;
                    }
                    let file = std::fs::File::open(&path).ok()?;
                    let left = || still.strong_count() == 0;
                    // Only its shape is lost if what decodes it gives way.
                    let shape = || jellyfiche_player::sound::shape(file, SHAPE, left);
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(shape)).ok()?
                });
                let this = this.clone();
                cx.spawn(async move |cx| {
                    // Its preview is gone, and the reading with it.
                    let _wanted = wanted;
                    let Some(shape) = read.await else {
                        return;
                    };
                    let _ = this.update(cx, |view, cx| {
                        view.set(&item, cx, |page, cx| {
                            if let Content::Playing(playing) = &mut page.content {
                                playing.set_wave(shape.into(), motion::animate(cx));
                            }
                        });
                    });
                })
            });
            while found && wakes.recv().await.is_ok() {
                #[cfg(target_os = "ios")]
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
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
        let blank = playing.last.frame.is_none();
        #[cfg(target_os = "ios")]
        let previous = playing.last.frame.clone();
        let heard = playing.heard();
        #[cfg(not(target_os = "ios"))]
        let mut heard = heard;
        // AVFoundation frames use the same image renderer as stills. Repaint
        // even with hidden controls and release the prior texture promptly.
        #[cfg(target_os = "ios")]
        if let Some(frame) = &playing.last.frame
            && previous.as_ref().is_none_or(|old| !Arc::ptr_eq(old, frame))
        {
            if let Some(old) = previous {
                cx.drop_image(old, None);
            }
            cx.notify();
        }
        if blank && playing.last.frame.is_some() {
            // Out of the folder's picture, which is from further on, unless
            // it's the very frame it was left at that shows.
            let fades = self.page.still.is_none() && motion::animate(cx);
            self.page.sharp.head_for(1., fades);
        }
        // It never got as far as a frame.
        let failed = playing.last.failed && playing.last.frame.is_none();
        if failed {
            self.page.content = Content::Nothing("Can’t play this", String::new());
            cx.notify();
            return;
        }
        let stopped = plays && !playing.last.playing && !playing.scrub.held();
        let started = !plays && playing.last.playing;
        #[cfg(not(target_os = "ios"))]
        if self.editing() {
            self.loop_part();
            heard.round |= self.gather_edit(cx);
        }
        // Stopped, its controls come back, and stay; playing, they go again.
        if stopped {
            self.leaving = None;
        }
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
    /// The pointer is a finger on the screen.
    fn is_fingered(&self, cx: &App) -> bool {
        self.browser
            .upgrade()
            .is_some_and(|browser| browser.read(cx).fingered)
    }
    /// The controls come, and go again when nothing's been moved for a while.
    fn wake(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.moved = motion::now();
        if self.controls.to() < 1. {
            self.controls.head_for(1., motion::animate(cx));
            cx.notify();
        }
        if self.leaving.is_none()
            && (matches!(self.page.content, Content::Leaves(_))
                || matches!(&self.page.content,Content::Playing(p) if p.picture().is_some() && p.plays()))
        {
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
            Content::Leaves(_) => true,
            Content::Playing(playing) => playing.plays() && !self.page.is_sound(),
            _ => false,
        };
        let menu = self
            .browser
            .upgrade()
            .is_some_and(|browser| browser.read(cx).menu_shown().is_some());
        let held = self.hold.is_some();
        let in_use = self.editing() || self.finds() || self.settings || menu;
        match (looks, in_use || held) {
            (false, _) => Leave::Never,
            (true, true) => Leave::Later,
            (true, false) => Leave::Now,
        }
    }
    fn leave(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.controls.head_for(0., motion::animate(cx));
        // None that's gone from sight has the keyboard: the next key brings
        // them back. The header of what's read stays.
        if !self.page.is_read() {
            self.focus.focus(w);
        }
        cx.notify();
    }
    fn toggle_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.settings = !self.settings;
        self.wake(w, cx);
        cx.notify();
    }

    /// A key, before the window's own; whether it was one of this view's.
    /// `held`, it's one that repeats itself.
    pub(crate) fn key(
        &mut self,
        k: &str,
        held: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.wake(w, cx);
        if k == "escape" && self.hold.is_some() {
            self.cancel_seek(cx);
            return true;
        }
        if k == "escape" && self.settings {
            self.toggle_settings(w, cx);
            self.focus.focus(w);
            return true;
        }
        #[cfg(not(target_os = "ios"))]
        if self.edits() {
            match k {
                "escape" => self.cancel_edit(cx),
                "tab" => return false,
                "enter" | "space" if self.on_a_button(w) => return false,
                "space" if held => {}
                "space" => {
                    self.focus.focus(w);
                    self.play_part();
                }
                // No other file, nor its app, until it's done.
                "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "home" | "end"
                | "enter"
                    if !self.focus.is_focused(w) => {}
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
        let on_a_button = self.on_a_button(w);
        let Some(playing) = self.playing() else {
            return false;
        };
        match k {
            // One of its buttons hears it itself, as it's let go.
            "space" if on_a_button => return false,
            // The one that opened it may be down still.
            "space" if held => return true,
            "space" => {
                playing.toggle();
                self.focus.focus(w);
            }
            "," => playing.step(-1),
            "." => playing.step(1),
            _ => return false,
        }
        cx.notify();
        true
    }
    /// The keyboard was moved to one of its controls. One that was only
    /// pressed with the pointer has it too, but it isn't to be pressed again.
    fn on_a_button(&self, w: &Window) -> bool {
        !self.focus.is_focused(w) && w.focus_was_visible()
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
    /// Chooses all of a PDF's text. Whether there's a PDF.
    pub(crate) fn choose_all(&mut self, cx: &mut Context<Self>) -> bool {
        let Content::Leaves(leaves) = &mut self.page.content else {
            return false;
        };
        leaves.choose_all();
        cx.notify();
        true
    }
    /// Copies the text chosen, now or once it's all been read.
    pub(crate) fn copy_chosen(&mut self, cx: &mut Context<Self>) {
        if let Content::Leaves(leaves) = &mut self.page.content
            && let Some(text) = leaves.copy()
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }
    /// What can be done at a point of a PDF: with the text chosen, and with a
    /// link there.
    fn leaf_menu(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Content::Leaves(leaves) = &self.page.content else {
            return false;
        };
        let mut rows = vec![];
        if leaves.is_chosen() {
            rows.push(("Copy".to_owned(), Cmd::CopyChosen));
        }
        if let Some(Leads::Web(address)) = leaves.link(at - self.leaves_from.get()) {
            rows.push(("Copy address".to_owned(), Cmd::CopyText(address.clone())));
        }
        let any = !rows.is_empty();
        if any {
            let _ = self.browser.update(cx, |browser, cx| {
                browser.choice_menu(rows, at, cx);
            });
        }
        any
    }
    /// Follows a link in a PDF: to the web, or to a page of it.
    fn follow_link(&mut self, leads: &Leads, cx: &mut Context<Self>) {
        let (page, down) = match leads {
            Leads::Web(address) => return cx.open_url(address),
            Leads::Page(page, down) => (*page, *down),
        };
        let Content::Leaves(leaves) = &self.page.content else {
            return;
        };
        // Clear of the header.
        let place = over(leaves, self.room) + leaves.place_of(page, down) - HEADER;
        self.stop_scrolling();
        let handle = &self.page.scroll.handle;
        let to = (-px(place)).clamp(-handle.max_offset().height, px(0.));
        handle.set_offset(skaera::point(px(0.), to));
        cx.notify();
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
        if self.flight.is_at_rest() {
            return body;
        }
        let inset = w.client_inset().map_or(0., f32::from);
        let window = skaera::Bounds::new(
            skaera::point(px(inset), px(inset)),
            skaera::size(px(self.room.width), px(tall)),
        );
        let corner = match skaera::widgets::window::floating(w) {
            true => crate::design::WINDOW_RADIUS,
            false => 0.,
        };
        let (mut scale, mut by) = self.flight.placed(tall);
        let (mut clip, mut round) = (window, corner);
        let mut clear = shown;
        if let Some((from, _)) = self.flight.from() {
            if let Some((page, column)) = self.paper(window) {
                // The page in view and the file's picture are one, and what's
                // around it comes into sight as it grows.
                let middle = window.center();
                let there = |at: Point<Pixels>| middle + (at - middle) * scale + by;
                let moved = |of: skaera::Bounds<Pixels>| {
                    skaera::Bounds::new(there(of.origin), of.size.map(|side| side * scale))
                };
                let tile = from.bounds.size;
                let small = f32::max(tile.width / page.size.width, tile.height / page.size.height);
                let across = page.size.width * small;
                let aside = (tile.width - across) / 2.;
                let first = skaera::Bounds::new(
                    from.bounds.origin + skaera::point(aside, px(0.)),
                    page.size.map(|side| side * small),
                );
                let area = flight::between(first, moved(page), shown);
                clip = flight::between(from.bounds, moved(column), shown).intersect(&window);
                round = from.radius * (1. - shown);
                scale = area.size.width / page.size.width;
                by = area.origin - middle - (page.origin - middle) * scale;
                clear = self.flight.covers();
            } else {
                // As wide as the file's picture, in its middle.
                let small = f32::from(from.bounds.size.width) / self.room.width;
                scale *= small + (1. - small) * shown;
                by += (from.bounds.center() - window.center()) * (1. - shown);
                clear = motion::ease_in_out(shown * 2.);
            }
        }
        let now = Float {
            scale,
            opacity: clear,
            offset: by,
            clip: Some(clip),
            clip_corners: px(round),
            within: None,
            // It's what clips it where it ends up, and not where it's from.
            moving: true,
        };
        float::floating(div().size_full().child(body), move || now).into_any_element()
    }
    /// Where the page of a PDF that's in view is in the `window`, and all of
    /// them that's in sight, if it's one the folder has a picture of.
    fn paper(
        &self,
        window: skaera::Bounds<Pixels>,
    ) -> Option<(skaera::Bounds<Pixels>, skaera::Bounds<Pixels>)> {
        let Content::Leaves(leaves) = &self.page.content else {
            return None;
        };
        self.page.item.small.as_ref()?;
        let (places, down) = (&leaves.places, down(&self.page.scroll));
        let over = over(leaves, self.room);
        let page = places.at(down - over + self.room.height / 2.);
        let top = over + places.top(page) - down;
        let at = |left: f32, top: f32| window.origin + skaera::point(px(left), px(top));
        let size = skaera::size(px(places.width(page)), px(places.tall(page)));
        let paper = skaera::Bounds::new(at(leaves.left(page), top), size);
        let across = places.across();
        let left = (self.room.width - across) / 2. + leaves.aside;
        let over = if page == 0 { top.max(0.) } else { 0. };
        let size = skaera::size(px(across), px(self.room.height - over));
        Some((paper, skaera::Bounds::new(at(left, over), size)))
    }
    /// How large a song's cover is.
    fn sleeve(&self) -> f32 {
        let taken = HEADER + foot::SONG_FOOT + 16. + NAMES + 12.;
        (self.room.height - taken).clamp(96., 300.)
    }
    /// How much room there is below a song's buttons.
    fn under_song(&self, page: &Page) -> f32 {
        let names = match &page.content {
            Content::Playing(playing) if playing.is_named() => NAMES,
            _ => 0.,
        };
        let all = self.sleeve() + names + 16. + foot::SONG_FOOT;
        ((self.room.height - HEADER - all) / 2.).max(12.)
    }
    /// How large what shows is before it's zoomed, if it can be.
    fn extent(&self) -> Option<(f32, f32)> {
        let room = (self.room.width, self.room.height);
        let within = |(width, height): (f32, f32)| {
            let scale = (room.0 / width).min(room.1 / height);
            (width * scale, height * scale)
        };
        match &self.page.content {
            _ if self.editing() => None,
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
            Content::Text(_) | Content::Rows(_) | Content::Table(_) => Some((0., 0.)),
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
                self.tapped = None;
                self.flight.touched();
                self.touch_down(event.position);
                return false;
            }
            skaera::TouchPhase::Ended => {
                self.swiping = false;
                self.finger_at = None;
                self.let_pull_go(w, cx);
                // The pages, and what scrolls, hear of it too.
                return false;
            }
            // A touchpad tells of no start.
            skaera::TouchPhase::Moved => {
                self.swiping = matches!(event.delta, skaera::ScrollDelta::Pixels(_));
            }
        }
        if self.finger_on_bar(event, w, cx) {
            return true;
        }
        let theirs = self.zoom.is_in()
            || self.zoom.is_moving()
            || self.pager.is_moving()
            || self.editing()
            || self.settings
            || event.modifiers.control
            || self.menu_open(cx);
        let [first, last] = self.beside.each_ref().map(Option::is_none);
        let by = match event.delta {
            skaera::ScrollDelta::Pixels(by) => by.map(f32::from),
            skaera::ScrollDelta::Lines(by) => {
                let plain = !event.modifiers.shift && !event.modifiers.control && by.x == 0.;
                if plain && self.notch(by.y, w, cx) {
                    return true;
                }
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
            _ if self.page.is_read() => down(&self.page.scroll) < 1.,
            _ => true,
        };
        let along = self.goes_along(event.position, cx) || self.flight.is_along();
        let free = Free {
            down,
            first,
            last,
            along,
        };
        let taken = self.flight.swiped(by, free);
        if self.flight.is_along() {
            self.fingers_along(by.x, w, cx);
        }
        if taken {
            cx.notify();
        } else if self.page.is_read() {
            // Which page it's at is told as it goes by.
            self.wake(w, cx);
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
        if matches!(self.hold, Some(Hold::Finger(_) | Hold::Fingers)) {
            self.let_hold_go(cx);
        }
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
        // Nothing goes on behind a menu.
        if self.menu_open(cx) {
            return false;
        }
        #[cfg(not(target_os = "ios"))]
        if self.finger_edits(event, w, cx) {
            return true;
        }
        if !event.modifiers.control && self.along_table(event, cx) {
            return true;
        }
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
        let scrolls = self.page.is_read();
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
        if self.hold.is_some() {
            return true;
        }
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
    /// Let a quick second press go straight to zoom or seek.
    fn tap_media(
        &mut self,
        at: Point<Pixels>,
        pressed: Instant,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put_away = Some(at);
        let deadline = pressed + skaera::widgets::picture::MEDIA_TAP_DELAY;
        self.tapped = Some(cx.spawn_in(w, async move |this, cx| {
            let executor = cx.background_executor();
            executor
                .timer(deadline.saturating_duration_since(executor.now()))
                .await;
            let _ = this.update_in(cx, |view, w, cx| {
                if view.zoom.is_in() {
                    let shown = view.bare.to() == 0. && view.controls.to() == 1.;
                    if !shown {
                        view.wake(w, cx);
                    }
                    view.bare
                        .head_for(if shown { 1. } else { 0. }, motion::animate(cx));
                    cx.notify();
                } else if view.controls.to() > 0. {
                    view.leave(w, cx);
                } else {
                    view.wake(w, cx);
                }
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

    fn pages(&self) -> impl Iterator<Item = &Page> {
        std::iter::once(&self.page).chain(self.beside.iter().flatten())
    }
    /// A page, `at` from the one that shows, with a gap between them.
    fn page_at(&self, at: i32, page: &Page, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = self.body(page, w, cx);
        if at == 0 {
            body = self.carried(body, w);
        }
        if page.is_read() {
            body = self.under_header(page, at == 0, body);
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
    /// What's read goes under a header that's as black as what's behind it.
    fn under_header(&self, page: &Page, shows: bool, body: AnyElement) -> AnyElement {
        let gone = self
            .bare
            .sample()
            .0
            .max(1. - self.flight.controls(self.room.height));
        let seen = if shows { 1. - gone } else { 1. };
        let handle = &page.scroll.handle;
        let over = f32::from(handle.offset_now().y) < -1.;
        handle.offset_as(move |at| (f32::from(at.y) < -1.) == over);
        let strip = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEADER))
            .opacity(seen)
            .bg(skaera::black())
            .when(over, |strip| {
                strip.border_b_1().border_color(white().opacity(0.1))
            });
        div()
            .relative()
            .size_full()
            .child(body)
            .child(strip)
            .into_any_element()
    }
    fn body(&self, page: &Page, w: &Window, cx: &mut Context<Self>) -> AnyElement {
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
                #[cfg(target_os = "ios")]
                return place
                    .child(whole(page.still.as_ref().unwrap().frame.clone(), 0, placed))
                    .into_any_element();
                #[cfg(not(target_os = "ios"))]
                {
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
            Content::Text(text) => {
                self.lines(text, std::ptr::eq(page, &self.page), &page.scroll, &style)
            }
            Content::Locked(lock) => {
                let shows = std::ptr::eq(page, &self.page);
                self.lock(lock, shows, place, &style, w, cx)
            }
            Content::Leaves(leaves) => self.leaves(leaves, small, &page.scroll, &style, cx),
            Content::Playing(playing) if playing.picture().is_some() => {
                #[cfg(not(target_os = "ios"))]
                let frame = Some({
                    let (view, item) = (cx.entity().downgrade(), page.item.clone());
                    let frame = canvas(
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
                                    let (area, corners) =
                                        cut.unwrap_or((looked(bounds, look), Corners::default()));
                                    playing.paint(area, corners, cut.is_some(), w);
                                }
                            });
                        },
                    )
                    .size_full()
                    .into_any_element();
                    frame
                });
                #[cfg(target_os = "ios")]
                let frame = playing
                    .last
                    .frame
                    .clone()
                    .map(|image| whole(image, 0, placed));
                // Until its first frame's here, which comes from under it.
                let (sharp, _) = page.sharp.sample();
                let still = page.cover.clone().or(small).filter(|_| sharp < 1.);
                let still = still.map(|still| {
                    let still = whole(still, 0, placed).absolute().inset_0();
                    still.opacity(1. - sharp)
                });
                place
                    .debug_selector(|| "quick-video-frame".into())
                    .relative()
                    .children(frame)
                    .children(still)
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
                let named = playing.is_named();
                let edge = self.sleeve() * look.scale;
                // Over its bar and its buttons, all of it in the middle.
                place
                    .flex_col()
                    .justify_end()
                    .gap(px(20.))
                    .pt(px(HEADER))
                    .pb(px(foot::SONG_FOOT + 16. + self.under_song(page)))
                    .child(match &page.cover {
                        Some(cover) => img(cover.clone())
                            .map(|image| {
                                // Whole, whatever its shape.
                                let size = cover.size(0).map(|side| i32::from(side) as f32);
                                let scale = edge / size.width.max(size.height).max(1.);
                                image.w(px(size.width * scale)).h(px(size.height * scale))
                            })
                            .rounded(px(skaera::widgets::style::radius::CONTROL))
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
            Content::Rows(rows) => {
                self.rows_shown(rows, std::ptr::eq(page, &self.page), page, &style, cx)
            }
            Content::Table(table) => {
                self.table_shown(table, std::ptr::eq(page, &self.page), page, &style, cx)
            }
            Content::Package(name, about, version) => {
                let status = StatusPage::new("quick-status", name.clone())
                    .icon("package")
                    .description(format!("{about}\n{version}"));
                self.told(place, status, page, &style, cx)
            }
            Content::Nothing(title, why) => {
                let status = StatusPage::new("quick-status", *title)
                    .icon(view::kind(&page.item.entry))
                    .description(why.clone());
                self.told(place, status, page, &style, cx)
            }
        }
    }

    /// What's said of a file instead of showing it, and a way to open it.
    #[cfg_attr(target_os = "ios", allow(unused_variables))]
    fn told(
        &self,
        place: Div,
        status: StatusPage,
        page: &Page,
        style: &Style,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        #[cfg(target_os = "ios")]
        let opens: Option<AnyElement> = None;
        #[cfg(not(target_os = "ios"))]
        let opens = {
            let entry = &page.item.entry;
            let opens =
                !entry.directory && !matches!(page.item.kind(), "video" | "music" | "image");
            let shows = std::ptr::eq(page, &self.page);
            let open = Cmd::Launch(entry.clone(), true);
            opens.then(|| self.does("Open with", open, shows, cx))
        };
        place
            .flex_col()
            .gap(px(20.))
            .child(status.compact(true).build(style))
            .children(opens)
            .into_any_element()
    }

    /// A control's glass, over what's looked at. Over what's read there's none:
    /// the header has its own black there. From one to the other as a swipe
    /// goes between them.
    fn glass(&self, radius: f32) -> Div {
        let looked = |page: &Page| page.is_looked_at() as u8 as f32;
        let (here, there) = (looked(&self.page), self.next().map_or(0., looked));
        let gone = self.pager.offset().abs().min(1.);
        glass::seen(radius, here + (there - here) * gone)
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
    /// Lays out the text there is about the view.
    fn step_text(&mut self, w: &mut Window) {
        let (room, now) = (self.room, self.zoom.now().scale);
        let pages = std::iter::once((now, &mut self.page));
        let beside = self.beside.iter_mut().flatten().map(|page| (1., page));
        for (scale, page) in pages.chain(beside) {
            let Content::Text(lines) = &mut page.content else {
                continue;
            };
            let size = skaera::widgets::text::SECONDARY.px() * scale;
            let prose = lines.prose;
            let font = text_font(w, prose);
            let fonts = w.text_system();
            let id = fonts.resolve_font(&font.font());
            let letter = fonts.advance(id, size, 'm');
            let letter = letter.map_or(8., |step| f32::from(step.width)).max(1.);
            let width = (room.width - 2. * MARGIN).min(TEXT * scale).max(1.);
            let shape = Shape {
                width,
                row: crate::design::SECONDARY_LINE * scale,
                letters: (width / letter).floor(),
            };
            let from = down(&page.scroll) - HEADER;
            let now = lines.look(shape, from, room.height - HEADER, |text| {
                rows(text, &shape, prose, w)
            });
            if now != from {
                let to = skaera::point(px(0.), px(-(now + HEADER).max(0.)));
                page.scroll.handle.set_offset(to);
            }
        }
    }
    /// A text's lines, those near the view.
    fn lines(&self, lines: &Lines, shows: bool, scroll: &Scroll, style: &Style) -> AnyElement {
        let room = self.room;
        // As for a PDF's pages.
        let step = (room.height / 4.).max(1.);
        scroll
            .handle
            .offset_as(move |at| (f32::from(at.y) / step).round() as i32);
        let from = down(scroll) - HEADER;
        let Shape { width, row, .. } = lines.shape;
        let left = ((room.width - width) / 2. * room.scale).round() / room.scale;
        let size = letters(row);
        let find = self.find.as_ref().filter(|_| shows);
        let place = |top: f32| {
            let place = div().absolute().left(px(left)).w(px(width));
            place.top(px(HEADER + top))
        };
        let near = lines.near(from, room.height - HEADER).map(|at| {
            place(lines.top(at))
                .h(px(lines.tall(at)))
                .child(match find {
                    Some(find) => StyledText::new(lines.block(at))
                        .with_highlights(find.lit(at, style.accent))
                        .into_any_element(),
                    None => lines.block(at).into_any_element(),
                })
        });
        let more = lines.cut.then(|| {
            let says = format!("Only the first {} MB is shown", text::MOST >> 20);
            place(lines.height() + row)
                .text_color(style.muted)
                .font_family(style.font.clone())
                .child(says)
        });
        let height = lines.height() + if lines.cut { 2. * row } else { 0. };
        div()
            .size_full()
            .relative()
            .child(
                scroll.attach(div().id("quick-text")).size_full().child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(height + 2. * HEADER))
                        .text_size(size)
                        .line_height(px(row))
                        .when(!lines.prose, |text| text.font_family(MONOSPACE))
                        .text_color(style.text)
                        .children(near)
                        .children(more),
                ),
            )
            .children(
                scroll
                    .bar
                    .overlay(scroll.handle.clone(), "quick-scrollbar", style),
            )
            .into_any_element()
    }
    /// The keyboard comes back from what's no longer there: a link that's been
    /// scrolled away from, or a PDF's password.
    fn step_focus(&mut self, w: &mut Window) {
        let had = std::mem::replace(&mut self.held_by, self.holding.take());
        let on = |handle: &FocusHandle| handle.is_focused(w);
        if had.iter().any(on) && !self.held_by.iter().any(on) {
            self.focus.focus(w);
        }
    }
    /// Whether a password's being typed.
    pub(crate) fn password(&self, w: &Window, cx: &App) -> bool {
        match &self.page.content {
            Content::Locked(lock) => lock.field.read(cx).focus_handle(cx).is_focused(w),
            _ => false,
        }
    }
    /// The first letter of a password, typed with the keyboard elsewhere: it
    /// goes there. Whether one's asked for.
    pub(crate) fn type_password(&mut self, typed: &str, w: &mut Window, cx: &mut App) -> bool {
        let Content::Locked(lock) = &self.page.content else {
            return false;
        };
        lock.field.update(cx, |field, cx| {
            let text = format!("{}{typed}", field.text());
            field.set_text(text, cx);
            field.focus_handle(cx).focus(w);
        });
        true
    }
    /// Tries the password that's typed.
    pub(crate) fn unlock(&mut self, cx: &mut Context<Self>) {
        let Content::Locked(lock) = &mut self.page.content else {
            return;
        };
        let password = lock.field.read(cx).text().to_string();
        if password.is_empty() || lock.trying {
            return;
        }
        (lock.trying, lock.wrong) = (true, false);
        self.page.password = password.into();
        self.page.open_leaves(cx);
        cx.notify();
    }
    /// The ring a file's own controls have. Those of the files beside the one
    /// shown are called the same, so the focus would be on them too: they
    /// have one that's never drawn.
    fn ring_for(&self, shows: bool) -> skaera::widgets::focus::Ring {
        match shows {
            true => self.ring.clone(),
            false => skaera::widgets::focus::Ring::default(),
        }
    }
    /// A PDF's password, asked for in its place.
    fn lock(
        &self,
        lock: &Lock,
        shows: bool,
        place: Div,
        style: &Style,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ring = self.ring_for(shows);
        let field = PasswordEntry::new("quick-password", lock.field.clone())
            .error(
                lock.wrong
                    .then_some("That password isn’t right. Try again."),
            )
            .touch(self.touch)
            .focus_ring(&ring)
            .build(style, w, cx);
        let empty = lock.field.read(cx).text().is_empty();
        let open = Button::new("quick-unlock")
            .role(ButtonRole::Primary)
            .label("Open")
            .disabled(empty || lock.trying)
            .touch(self.touch)
            .on_click(cx.listener(|view, _, _, cx| view.unlock(cx)))
            .build(style)
            .debug_selector(|| "quick-unlock".into());
        let open = ring.control(open, "quick-unlock".into(), 10., cx);
        let button = ring.handle("quick-unlock".into(), cx);
        let typed = lock.field.read(cx).focus_handle(cx);
        if shows {
            self.holding.borrow_mut().extend([button, typed]);
        }
        let form = div()
            .w(px((self.room.width - 2. * MARGIN).min(300.)))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(field)
            .child(open.w_full());
        let page = StatusPage::new("quick-locked", "Password required")
            .icon("lock")
            .compact(true)
            .child(form);
        place.child(page.build(style)).into_any_element()
    }
    /// Lays out the PDFs there are, and asks for the pages in view.
    fn step_leaves(&mut self, cx: &mut Context<Self>) {
        let room = self.room;
        let look = self.zoom.now();
        if let Content::Leaves(leaves) = &mut self.page.content {
            leaves.fit(room, look.scale);
            leaves.aside = look.x;
            if let Some(was) = leaves.sketched.take() {
                self.flight.nudge(was - over(leaves, room));
            }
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
    /// A link on a PDF's page: the hand over it, its address in a tooltip, and
    /// Tab comes to it after the controls.
    fn link(
        &self,
        (number, area): (usize, Area),
        leads: Leads,
        view: &WeakEntity<Self>,
        style: &Style,
        cx: &App,
    ) -> skaera::Stateful<Div> {
        let (name, address) = match &leads {
            Leads::Web(address) => (address.clone(), Some(address.clone())),
            Leads::Page(page, _) => (format!("Page {}", page + 1), None),
        };
        let id = skaera::ElementId::from(("quick-link", number));
        let handle = self.ring.handle(id.clone(), cx).tab_index(1);
        self.holding.borrow_mut().push(handle.clone());
        let view = view.clone();
        let link = div()
            .id(id.clone())
            .debug_selector(move || format!("quick-link-{number}"))
            .role(skaera::Role::Link)
            .aria_label(name)
            .absolute()
            .left(px(area.left))
            .top(px(area.top))
            .w(px(area.right - area.left))
            .h(px(area.bottom - area.top))
            .track_focus(&handle)
            .child(self.ring.marker(id, 4., Some(handle)))
            // They press it, rather than open the file or close it.
            .on_key_down(|event, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                }
            })
            .on_click(move |event, w, cx| {
                let _ = view.update(cx, |view, cx| {
                    // Not at the end of choosing text over it.
                    if view.chosen_text().is_none() {
                        view.follow_link(&leads, cx);
                    }
                    // Space closes the preview, as before the click.
                    if matches!(event, skaera::ClickEvent::Mouse(_)) {
                        view.focus.focus(w);
                    }
                });
            });
        match address {
            Some(address) => Tooltip::new(address).palette(style).attach(link),
            None => link,
        }
    }
    /// A PDF's pages, those near the view.
    fn leaves(
        &self,
        leaves: &Leaves,
        small: Option<Arc<RenderImage>>,
        scroll: &Scroll,
        style: &Style,
        cx: &Context<Self>,
    ) -> AnyElement {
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
        let view = cx.entity().downgrade();
        let shows =
            matches!(&self.page.content, Content::Leaves(on) if std::ptr::eq(&**on, leaves));
        let find = self.find.as_ref().filter(|_| shows);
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
            // Not those far from view, on a page that's all links.
            let top = over + places.top(page);
            let seen = from - room.height..from + 2. * room.height;
            let links = leaves.links(page).enumerate();
            let links = links.filter(|(_, (area, _))| seen.contains(&(top + area.top)));
            let links: Vec<_> = links
                .filter(|_| shows)
                .map(|(at, (area, leads))| {
                    let id = (page * LINKS + at, area);
                    self.link(id, leads.clone(), &view, style, cx)
                })
                .collect();
            // The folder's picture of the first, until it's drawn.
            let small = small.clone().filter(|_| page == 0 && strips.is_none());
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
                .children(small.map(|small| {
                    img(small)
                        .absolute()
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                }))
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
                .children(find.into_iter().flat_map(|find| {
                    let found = find.in_part(page).flat_map(|(letters, on)| {
                        let areas = leaves.areas(page, letters).into_iter();
                        areas.map(move |area| (area, on))
                    });
                    found.map(|(mark, on)| {
                        div()
                            .absolute()
                            .left(px(mark.left))
                            .top(px(mark.top))
                            .w(px(mark.right - mark.left))
                            .h(px(mark.bottom - mark.top))
                            .bg(find::shade(style.accent, on))
                    })
                }))
                .children(links)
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
            div()
                .debug_selector(|| "quick-count".into())
                .h(px(32.))
                .flex_none()
                .px(px(12.))
                .rounded(px(skaera::widgets::style::radius::STRIP))
                .bg(dark(cx).raised().surface)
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
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let style = dark(cx);
        let button = Button::new(id)
            .flat()
            .circular()
            .size(skaera::widgets::ButtonSize::Large)
            .icon(symbol)
            .label(label)
            .on_click(cx.listener(move |view, _, w, cx| on_click(view, w, cx)))
            .build(&style)
            .size(px(INSIDE))
            .debug_selector(move || id.into());
        let glass = self
            .glass(radius::BUTTON)
            .size(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center();
        self.holds(glass, button, id, cx).into_any_element()
    }
    /// A flat button with nothing behind it.
    fn flat(
        &self,
        (id, symbol): (&'static str, &'static str),
        (label, keys): (&'static str, Option<&'static str>),
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let button = Button::new(id)
            .flat()
            .circular()
            .size(skaera::widgets::ButtonSize::Large)
            .icon(symbol)
            .label(label)
            .when_some(keys, |button, keys| button.shortcut(keys))
            .on_click(cx.listener(move |view, _, w, cx| on_click(view, w, cx)))
            .build(&dark(cx))
            .size(px(44.))
            .flex_none()
            .debug_selector(move || id.into());
        self.ring
            .control(button, id.into(), radius::HIGHLIGHT, cx)
            .into_any_element()
    }
    /// `glass` with a button filling it. The focus ring goes round the glass,
    /// which is what's seen, not round the button inside its rim.
    fn holds(&self, glass: Div, button: skaera::Stateful<Div>, id: &'static str, cx: &App) -> Div {
        self.holds_round(glass, button, id, radius::BUTTON, cx)
    }
    /// The same, with corners of `radius`.
    fn holds_round(
        &self,
        glass: Div,
        button: skaera::Stateful<Div>,
        id: &'static str,
        radius: f32,
        cx: &App,
    ) -> Div {
        let handle = self.ring.handle(id.into(), cx);
        glass.relative().child(button.track_focus(&handle)).child(
            div().absolute().inset(-px(1.)).child(self.ring.marker(
                id.into(),
                radius,
                Some(handle),
            )),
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
        glass::title(w, self.room.width, name, suffix.as_deref())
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
        let looked = if page.is_looked_at() { 1. } else { 0. };
        let glass = glass::seen(radius::BUTTON, looked)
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
    /// What there is to do with this file.
    fn header_start(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.page.is_read() {
            let find = self.round("quick-find", "system-search", "Find", cx, |view, w, cx| {
                view.find(w, cx);
            });
            return Some(find);
        }
        #[cfg(target_os = "ios")]
        return None;
        #[cfg(not(target_os = "ios"))]
        {
            let edits = self.page.edits == Some(true);
            let button = edits.then(|| {
                self.round("quick-edit", "pencil", "Edit", cx, |view, w, cx| {
                    view.start_edit(w, cx);
                })
            })?;
            Some(
                div()
                    .opacity(self.shown[1])
                    .child(button)
                    .into_any_element(),
            )
        }
    }
    fn header(&self, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let finding = self
            .find
            .as_ref()
            .map_or(0., |find| find.opening.sample().0);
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
            .justify_between()
            .children((finding < 1.).then(|| {
                let start = div().children(self.header_start(cx));
                div()
                    .absolute()
                    .inset_0()
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .opacity(1. - finding)
                    .children(titles)
                    .child(start)
            }))
            .children((finding > 0.).then(|| {
                let field = self.find_header(cx);
                div().absolute().inset_0().opacity(finding).children(field)
            }))
            .child(div())
            // While words are looked for, it's that it closes.
            .child(self.round(
                "quick-close",
                "window-close",
                if self.finds() { "Close find" } else { "Close" },
                cx,
                |view, w, cx| match view.finds() {
                    true => view.stop_find(w, cx),
                    false => view.send(Cmd::Close, w, cx),
                },
            ))
            .into_any_element()
    }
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
            let path = item.file().to_owned();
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
    #[cfg(not(target_os = "ios"))]
    fn ask_if_edits(&mut self, cx: &mut Context<QuickView>) {
        let video = match &self.content {
            Content::Playing(_) if self.is_sound() => return,
            Content::Playing(_) => true,
            Content::Picture(image) if image.frame_count() == 1 => false,
            _ => return,
        };
        let item = self.item.clone();
        // A link isn't replaced by what it leads to.
        if self.edits.is_some() || item.fixed || item.entry.link {
            return;
        }
        self.edits = Some(false);
        cx.spawn(async move |this, cx| {
            let path = item.file().to_owned();
            let edits = cx
                .background_executor()
                .spawn(async move {
                    let kind = match video {
                        true => std::fs::File::open(&path)
                            .is_ok_and(|file| jellyfiche_player::trim::can(&file)),
                        false => {
                            path.file_name().is_some_and(edited::turns) && !edited::moves(&path)
                        }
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
    /// It's read, and scrolls under the header, rather than looked at.
    fn is_read(&self) -> bool {
        matches!(
            self.content,
            Content::Leaves(_) | Content::Text(_) | Content::Rows(_) | Content::Table(_)
        )
    }
    /// It's a picture, still or moving, that the controls are over.
    fn is_looked_at(&self) -> bool {
        match &self.content {
            Content::Picture(_) => true,
            Content::Playing(playing) => playing.picture().is_some(),
            Content::Waiting | Content::Loading => matches!(self.item.kind(), "image" | "video"),
            _ => false,
        }
    }
    /// Finds the app it opens in.
    #[cfg(not(target_os = "ios"))]
    fn load_app(&mut self, cx: &mut Context<QuickView>) {
        let unknown = self.item.entry.link && self.item.leads.is_none();
        if self._app.is_some() || self.item.entry.directory || unknown {
            return;
        }
        let item = self.item.clone();
        self._app = Some(cx.spawn(async move |this, cx| {
            let path = item.file().to_owned();
            let found = cx
                .background_executor()
                .spawn(async move { app::default_for(&path) })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| page.app = Some(found));
            });
        }));
    }
    /// Whether it's a link of which it isn't known yet where it leads: that's
    /// found out, and it loads then.
    #[cfg(not(target_os = "ios"))]
    fn follows(&mut self, cx: &mut Context<QuickView>) -> bool {
        if !self.item.entry.link || self.item.leads.is_some() {
            return false;
        }
        if self._task.is_none() {
            let item = self.item.clone();
            self._task = Some(cx.spawn(async move |this, cx| {
                let path = item.path.clone();
                let leads = cx
                    .background_executor()
                    .spawn(async move { follow(&path) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.set(&item, cx, |page, cx| {
                        if let Some(done) = page._task.take() {
                            done.detach();
                        }
                        match leads {
                            Ok(file) => page.item.leads = Some(file),
                            Err(why) => page.content = Content::Nothing("No preview", why.into()),
                        }
                        #[cfg(not(target_os = "ios"))]
                        page.load_app(cx);
                    });
                });
            }));
        }
        true
    }
    // Only the current page may ask a provider to download a file.
    #[cfg(target_os = "ios")]
    fn follows(&mut self, cx: &mut Context<QuickView>) -> bool {
        if self.snapshot.is_some() {
            return false;
        }
        if self._task.is_none() {
            let item = self.item.clone();
            self._task = Some(cx.spawn(async move |this, cx| {
                let source = item.source.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { crate::storage::preview(source) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let opened = result.is_ok() && view.page.item == item && !view.is_closing();
                    view.set(&item, cx, |page, _| {
                        if let Some(done) = page._task.take() {
                            done.detach()
                        }
                        match result {
                            Ok((temp, path)) => {
                                page.snapshot = Some(temp);
                                page.item.leads = Some(path);
                            }
                            Err(e) => page.content = Content::Nothing("No preview", e.to_string()),
                        }
                    });
                    if opened {
                        let _ = view.browser.update(cx, |s, _| {
                            s.library.opened(item.source.location);
                            s.save();
                        });
                    }
                });
            }));
        }
        true
    }
    fn waiting(item: Item) -> Self {
        Page {
            item,
            #[cfg(target_os = "ios")]
            snapshot: None,
            password: "".into(),
            content: Content::Waiting,
            frame: 0,
            cover: None,
            scroll: Default::default(),
            drive: Drive::default(),
            left: None,
            set: None,
            still: None,
            edits: None,
            app: None,
            _app: None,
            sharp: Fade::new(motion::LOAD, 0.),
            finer: None,
            _finer: None,
            _task: None,
        }
    }
    /// Whether it shows a PDF whose first page is in the folder too.
    fn is_paper(&self) -> bool {
        matches!(self.content, Content::Leaves(_)) && self.item.small.is_some()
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
            let path = item.file().to_owned();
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
            let picture = match picture {
                Ok(pixels) => {
                    let frame = image::Frame::new(pixels);
                    Content::Picture(Arc::new(RenderImage::new([frame])))
                }
                Err(error) => Content::Nothing("Can’t show a preview", error.to_string()),
            };
            let of = item.clone();
            let _ = this.update(cx, |view, cx| {
                view.once_there(&item, cx, move |view, cx| {
                    view.set(&of, cx, |page, cx| {
                        page.sharp.head_for(1., motion::animate(cx));
                        page.content = picture;
                    });
                });
            });
            let key = item.key();
            if !shown || !matches!(key.as_str(), "GIF" | "WEBP" | "PNG" | "APNG") {
                return;
            }
            // Its first frame shows already. Now the rest, if it moves.
            let path = item.file().to_owned();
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
            let of = item.clone();
            let there = this.update(cx, |view, cx| {
                view.once_there(&item, cx, move |view, cx| {
                    view.set(&of, cx, |page, cx| {
                        if let Content::Picture(still) =
                            std::mem::replace(&mut page.content, Content::Picture(moving))
                        {
                            cx.drop_image(still, None);
                        }
                    });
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
            let path = item.file().to_owned();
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
    /// Asks for a PDF's password, again if the one it was given isn't right.
    fn ask_password(&mut self, cx: &mut Context<QuickView>) {
        if let Content::Locked(lock) = &mut self.content {
            (lock.wrong, lock.trying) = (true, false);
            lock.field.update(cx, |field, cx| field.select_all(cx));
            return;
        }
        let field = cx.new(|cx| {
            let field = crate::fields::new_field(String::new(), 0, true, cx);
            field.label("Password")
        });
        field.update(cx, |field, cx| field.set_placeholder("Enter password", cx));
        // The button wakes with the first letter.
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        let lock = Content::Locked(Lock {
            field,
            wrong: false,
            trying: false,
        });
        std::mem::replace(&mut self.content, lock).let_go(cx);
    }
    /// Opens a PDF, or opens it again, and draws the pages it's asked for.
    fn open_leaves(&mut self, cx: &mut Context<QuickView>) {
        if !matches!(self.content, Content::Leaves(_) | Content::Locked(_)) {
            // Its first page is there from the start, small as it is.
            self.content = match &self.item.small {
                Some(small) => {
                    let shape = small.size(0).map(|side| i32::from(side) as f32);
                    let sketch = Leaves::sketch((shape.width, shape.height));
                    Content::Leaves(Box::new(sketch))
                }
                None => Content::Loading,
            };
        }
        let (item, password) = (self.item.clone(), self.password.clone());
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.file().to_owned();
            let with = password.clone();
            let opened = cx
                .background_executor()
                .spawn(async move { open_pdf(&path, with) })
                .await;
            let mut pdf = match opened {
                Ok(pdf) => pdf,
                Err(why) => {
                    let _ = this.update(cx, |view, cx| {
                        view.set(&item, cx, |page, cx| {
                            let instead = match why {
                                Closed::Locked => return page.ask_password(cx),
                                Closed::Unreadable => Content::Nothing("No preview", "PDF".into()),
                            };
                            std::mem::replace(&mut page.content, instead).let_go(cx);
                        });
                    });
                    return;
                }
            };
            // Scans are read by a worker of their own, so pages never wait.
            #[cfg(not(target_os = "ios"))]
            let (scans, scanned) = async_channel::unbounded();
            #[cfg(not(target_os = "ios"))]
            let _reading = this.update(cx, |_, cx| read_scans(item.clone(), password, scanned, cx));
            let (asks, asked) = async_channel::bounded(1);
            let _ = this.update(cx, |view, cx| {
                let room = view.room;
                view.set(&item, cx, |page, _| {
                    // Seen beside another, its first page is there already.
                    match &page.content {
                        Content::Leaves(leaves) if leaves.sketch => {
                            let over = over(leaves, room);
                            let opened = Leaves::after(pdf.sizes(), leaves, over);
                            page.content = Content::Leaves(Box::new(opened));
                        }
                        Content::Leaves(_) => {}
                        _ => page.content = Content::Leaves(Box::new(Leaves::new(pdf.sizes()))),
                    }
                    if let Content::Leaves(leaves) = &mut page.content {
                        leaves.opened(asks);
                        #[cfg(not(target_os = "ios"))]
                        for page in leaves.unread_scans() {
                            #[cfg(not(target_os = "ios"))]
                            let _ = scans.try_send(page);
                        }
                    }
                });
            });
            #[cfg(not(target_os = "ios"))]
            let mut told = std::collections::HashSet::new();
            loop {
                while asked.is_empty() {
                    let next = this.update(cx, |view, _| {
                        view.leaves_of(&item).and_then(|leaves| leaves.unread())
                    });
                    let Ok(Some(page)) = next else {
                        break;
                    };
                    let reading = cx.background_executor().spawn(async move {
                        let words = pdf.words(page).unwrap_or_default();
                        let links = pdf.links(page).unwrap_or_default();
                        (pdf, words, links)
                    });
                    let (words, links);
                    (pdf, words, links) = reading.await;
                    let there = this.update(cx, |view, cx| {
                        let finds = view.finds() && view.page.item == item;
                        let leaves = view.leaves_of(&item)?;
                        leaves.read(page, words, links);
                        let text = leaves.ready();
                        // One that's only read to be copied changes nothing.
                        let shows = leaves.drawn.contains_key(&page) || finds;
                        if finds {
                            view.find_in(page);
                        }
                        if shows {
                            cx.notify();
                        }
                        cx.write_to_clipboard(ClipboardItem::new_string(text?));
                        Some(())
                    });
                    if there.is_err() {
                        return;
                    }
                    #[cfg(not(target_os = "ios"))]
                    let _ = scans.try_send(page);
                }
                let Ok(wanted) = asked.recv().await else {
                    return;
                };
                #[cfg(not(target_os = "ios"))]
                {
                    // Something's looked for: in scans gone by unread too. Asked
                    // each time, as word of it may have been overtaken.
                    let sought = this.update(cx, |view, _| {
                        view.leaves_of(&item).map(|leaves| leaves.sought_scans())
                    });
                    let sought = sought.ok().flatten().unwrap_or_default();
                    if sought.is_empty() {
                        told.clear();
                    }
                    for page in sought {
                        if told.insert(page) {
                            #[cfg(not(target_os = "ios"))]
                            let _ = scans.try_send(page);
                        }
                    }
                }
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
                    // Gone by before it was read, it may be back.
                    #[cfg(not(target_os = "ios"))]
                    let _ = scans.try_send(page);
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
        let (item, password) = (self.item.clone(), self.password.clone());
        self._task = Some(cx.spawn(async move |this, cx| {
            let path = item.file().to_owned();
            let drawn = cx
                .background_executor()
                .spawn(async move {
                    let mut pdf = open_pdf(&path, password).ok()?;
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
            self.set = Some(playing.as_set());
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
        }
    }
}

/// Reads the scans among a PDF's pages as they're drawn, the last one first.
#[cfg(not(target_os = "ios"))]
fn read_scans(
    item: Item,
    password: Arc<str>,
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
            let (path, password) = (item.file().to_owned(), password.clone());
            let mut pdf: Option<Pdf> = open.take();
            let reading = cx.background_executor().spawn(async move {
                if pdf.is_none() {
                    pdf = open_pdf(&path, password).ok();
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
                if view.page.item == item {
                    view.find_in(page);
                }
            });
        }
    })
}

/// How far down something is scrolled. What's drawn by it says when that
/// matters (`ScrollHandle::offset_as`).
fn down(scroll: &Scroll) -> f32 {
    -f32::from(scroll.handle.offset_now().y)
}
/// How large a text's letters are, by how tall a row is.
fn letters(row: f32) -> Pixels {
    skaera::widgets::text::SECONDARY.px() * (row / crate::design::SECONDARY_LINE)
}
/// How a text is written.
fn text_font(w: &Window, prose: bool) -> skaera::TextStyle {
    let mut font = w.text_style();
    if !prose {
        font.font_family = MONOSPACE.into();
    }
    font
}
/// How many rows part of a text takes.
fn rows(text: &skaera::SharedString, shape: &Shape, prose: bool, w: &Window) -> usize {
    let runs = [text_font(w, prose).to_run(text.len())];
    let (size, width) = (letters(shape.row), Some(px(shape.width)));
    let laid = w
        .text_system()
        .shape_text(text.clone(), size, &runs, width, None);
    let laid = laid.unwrap_or_default();
    laid.iter()
        .map(|line| 1 + line.wrap_boundaries().len())
        .sum()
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

/// A picture, as large as fits. In a div, as a canvas takes no notice of its
/// own opacity.
fn whole(image: Arc<RenderImage>, frame: usize, placed: Placed) -> skaera::Div {
    let picture = canvas(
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
    );
    div().size_full().child(picture.size_full())
}

use glass::dark;

impl Render for QuickView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(all(target_os = "ios", target_abi = "sim"))]
        if std::env::args().any(|arg| arg.starts_with("--preview=")) {
            static LOGGED: std::sync::Once = std::sync::Once::new();
            let kind = match self.page.content {
                Content::Picture(_) => Some("picture"),
                Content::Table(_) => Some("table"),
                Content::Locked(_) => Some("password"),
                Content::Text(_) => Some("text"),
                _ => None,
            };
            if let Some(kind) = kind {
                LOGGED.call_once(|| eprintln!("Quick Look rendered {kind}"));
            }
        }
        // Closed, it gives the keyboard back to what opened it.
        if !self.is_closing() {
            w.return_focus_after(&self.focus);
        }
        let inset = w.client_inset().map_or(0., f32::from);
        let width = f32::from(w.viewport_size().width) - 2. * inset;
        let animate = motion::animate(cx);
        let (seen, fading) = self.controls.sample();
        self.measure(w);
        let (flying, forgotten) = self.flight.step(animate);
        if forgotten {
            self.let_pull_go(w, cx);
        }
        if flying {
            w.request_animation_frame();
        }
        if self.flight.has_landed() {
            for does in std::mem::take(&mut self.waiting) {
                does(self, cx);
            }
            self.load_beside_once_here(cx);
        }
        if self.begins && !self.is_closing() {
            let (near, there) = (self.flight.is_about_there(), !self.flight.is_opening());
            self.begins = !there;
            if let Some(playing) = self.playing() {
                // Its sound takes a moment to start: by then it's there.
                if near {
                    playing.begin();
                }
                if there {
                    playing.spread();
                }
            }
        }
        let tall = self.room.height;
        // From its first frame on, too faint to see: the glass takes a while to
        // make, which would hold up the growing later.
        let faint = if self.flight.is_opening() { 0.01 } else { 0. };
        let clear = self.flight.controls(tall).max(faint);
        let clear = (1. - self.bare.sample().0) * clear;
        let seen = seen * clear;
        // It goes while a video is gone through, and stays over what's read.
        let telling = match self.page.is_looked_at() {
            true => self.telling.sample().0,
            false => 0.,
        };
        let header_seen = match self.page.is_read() && !self.editing() {
            true => clear,
            // The time takes its place: one is gone before the other comes.
            false => seen * (1. - 2. * telling).max(0.),
        };
        self.step_came(w, cx);
        self.bar = None;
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
        // A link's been followed.
        if matches!(self.page.content, Content::Waiting) && self.page.item.leads.is_some() {
            self.load(w, cx);
        }
        self.land();
        self.step_zoom(w, cx);
        self.step_drive(w);
        self.step_choosing(w);
        self.step_leaves(cx);
        self.step_text(w);
        self.step_find(w, cx);
        #[cfg(not(target_os = "ios"))]
        self.step_edit(w, cx);
        #[cfg(target_os = "ios")]
        let editing: Option<AnyElement> = None;
        #[cfg(not(target_os = "ios"))]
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
        let above = self.foot_room() + 12.;
        let above = 28. + (above - 28.) * seen;
        let saying = match &self.page.content {
            Content::Playing(playing) if !self.editing() => playing.saying.clone(),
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
                        .rounded(px(skaera::widgets::style::radius::STRIP))
                        .bg(skaera::black().opacity(0.6))
                        .text_center()
                        .text_color(white())
                        .text_size(px((width / 46.).clamp(17., 34.)))
                        .line_height(skaera::relative(1.3))
                        .font_weight(FontWeight::MEDIUM)
                        .child(words),
                )
        });
        self.step_focus(w);
        let controls = (seen > 0. || header_seen > 0.).then(|| {
            // From the one to the other as it goes in or out of editing.
            #[cfg(target_os = "ios")]
            let open = 0.;
            #[cfg(not(target_os = "ios"))]
            let open = self
                .edit
                .as_ref()
                .map_or(0., |edit| edit.opening.sample().0);
            let layer = |share: f32, header, foot| {
                let part = |shown: f32, part: AnyElement| {
                    let all = div().absolute().inset_0().opacity(shown * share);
                    (shown > 0.).then(|| all.child(part))
                };
                div()
                    .absolute()
                    .inset_0()
                    .children(part(header_seen, header))
                    .children(part(seen, foot))
            };
            let view = (open < 1.).then(|| {
                let (header, foot) = (self.header(w, cx), self.foot(width, w, cx));
                layer(1. - open, header, foot)
            });
            #[cfg(target_os = "ios")]
            let edit: Option<Div> = None;
            #[cfg(not(target_os = "ios"))]
            let edit = (open > 0.).then(|| {
                let (header, foot) = (self.edit_header(cx), self.edit_foot(width, cx));
                layer(open, header, foot)
            });
            let turners = self.turners(w, cx);
            div()
                .absolute()
                .inset_0()
                .children(
                    (seen > 0.).then(|| div().absolute().inset_0().opacity(seen).children(turners)),
                )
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
                        let _ = pressed.update(cx, |view, _| {
                            view.tapped = None;
                            view.keyboard = false;
                            // In use, they stay a while longer.
                            view.moved = motion::now();
                        });
                        let _ = browser.update(cx, |browser, cx| {
                            if std::mem::take(&mut browser.keyboard) {
                                cx.notify();
                            }
                        });
                    }
                });
                let gone = view.clone();
                // The finger that chose some text lifted, and didn't move.
                w.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    let _ = gone.update(cx, |view, _| {
                        if let Content::Leaves(leaves) = &mut view.page.content
                            && leaves.pick()
                        {
                            leaves.release();
                        }
                    });
                });
                let let_go = view.clone();
                w.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() {
                        let _ = view.update(cx, |view, cx| {
                            let from = view.leaves_from.get();
                            if let Some(leaves) = view.choosing() {
                                match event.pressed_button {
                                    Some(MouseButton::Left) => {
                                        leaves.drag(event.position - from);
                                        // So a finger goes on with it, and
                                        // doesn't scroll.
                                        w.prevent_default();
                                    }
                                    _ => leaves.release(),
                                }
                                cx.notify();
                            }
                            view.drag_zoomed(event, cx);
                            if view.pointer_moved(event, w, cx) {
                                // It's the video's to go with.
                                w.prevent_default();
                            }
                            if !view.is_fingered(cx)
                                && skaera::widgets::picture::reveals_controls(
                                    event,
                                    w,
                                    view.put_away,
                                )
                            {
                                view.tapped = None;
                                view.put_away = None;
                                view.wake(w, cx);
                            }
                        });
                    }
                });
                w.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        let _ = let_go.update(cx, |view, cx| {
                            if matches!(view.hold, Some(Hold::Bar)) {
                                view.let_hold_go(cx);
                            }
                            if let Some(leaves) = view.choosing() {
                                leaves.release();
                            }
                        });
                    }
                });
            },
        )
        .absolute();
        let held = canvas(
            |bounds, w, _| w.insert_hitbox(bounds, skaera::HitboxBehavior::Normal),
            {
                let view = cx.entity().downgrade();
                move |_, page: skaera::Hitbox, w, _| {
                    w.on_mouse_event(move |event: &TouchHoldEvent, phase, w, cx| {
                        if !phase.bubble() || event.phase != TouchHold::Held || !page.is_hovered(w)
                        {
                            return;
                        }
                        let held = view.update(cx, |view, cx| {
                            if view.finger_held(event.position, w, cx) {
                                return true;
                            }
                            let at = event.position - view.leaves_from.get();
                            cx.notify();
                            match &mut view.page.content {
                                Content::Leaves(leaves) => leaves.hold(at),
                                _ => false,
                            }
                        });
                        if held.unwrap_or(false) {
                            // It moves on to choose more, not to scroll.
                            w.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                }
            },
        )
        .absolute()
        .size_full();
        let page = div()
            .id("quick-page")
            .size_full()
            .child(held)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, w, cx| {
                    view.pressed = Some((event.position, cx.background_executor().now()));
                    let at = event.position;
                    let (mut reads, from) = (false, view.leaves_from.get());
                    if let Content::Leaves(leaves) = &mut view.page.content
                        && leaves.pick()
                    {
                        view.picking = true;
                        return;
                    }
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
                        && !view.editing()
                        && view.page.item.kind() == "video"
                        && !view.zoom.is_in()
                    {
                        view.tapped = None;
                        view.skip(f32::from(event.position.x) > view.room.width / 2., w, cx);
                        return;
                    }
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
                    if view.leaf_menu(event.position, cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, event: &MouseUpEvent, w, cx| {
                    let Some((at, pressed)) = view.pressed.take() else {
                        return;
                    };
                    if std::mem::take(&mut view.picking) {
                        view.leaf_menu(event.position, cx);
                        return;
                    }
                    let still = (event.position - at).magnitude() < 6.;
                    view.dragged = None;
                    if let Content::Leaves(leaves) = &mut view.page.content
                        && still
                    {
                        let link = leaves.link(at - view.leaves_from.get()).is_some();
                        // A tap lets go of what a finger chose.
                        let lets_go = view.touch && leaves.is_chosen();
                        if lets_go {
                            leaves.choose_none();
                            cx.notify();
                        }
                        if link || lets_go {
                            return;
                        }
                    }
                    if view.zoom.is_in() || event.click_count > 1 {
                        if still && event.click_count == 1 {
                            view.tap_media(event.position, pressed, w, cx);
                        }
                        return;
                    }
                    // A tap on the picture shows the controls, or puts them away.
                    let in_use = view.editing() || view.finds();
                    let hides = !in_use && (view.touch || view.page.is_picture());
                    if still
                        && hides
                        && (view.page.is_picture() || view.page.item.kind() == "video")
                    {
                        view.tap_media(event.position, pressed, w, cx);
                    } else if still && hides && view.controls.to() > 0. {
                        view.put_away = Some(event.position);
                        view.leave(w, cx);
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
            .children(self.settings_popover(cx))
    }
}

impl Browser {
    /// The quick view, covering the window. It opens and closes by itself.
    pub(crate) fn quick_view(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let quick = self.quick.clone()?;
        let (phone, touch, keyboard) = (self.phone, self.touch, self.keyboard);
        quick.update(cx, |quick, cx| {
            (quick.phone, quick.touch, quick.keyboard) = (phone, touch, keyboard);
            // On its way back, the folder under it can be used already.
            let quick = motion::layer(cx.entity()).inert(quick.is_closing());
            let place = div().absolute().inset_0().child(quick);
            Some(place.into_any_element())
        })
    }

    pub(crate) fn present_quick(
        &mut self,
        item: Item,
        beside: [Option<Item>; 2],
        from: Option<Origin>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.quick.take();
        let (browser, ring) = (cx.entity().downgrade(), self.ring.clone());
        let quick = cx.new(|cx| {
            let mut view = QuickView::new(browser, ring, item, beside, from, w, cx);
            if let Some(gone) = &open {
                view.turn_back(gone.read(cx));
            }
            view
        });
        if let Some(gone) = open {
            gone.update(cx, |gone, cx| gone.drop_pictures(cx));
        }
        quick.read(cx).focus.clone().focus(w);
        self.quick = Some(quick);
    }
}

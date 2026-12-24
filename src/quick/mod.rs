//! The quick view: a file filling the window, over plain black, with its
//! controls on glass. A swipe or the arrow keys go to the next one.
//!
//! It's a view of its own over the folder's, which it covers. A video's
//! frames, and the seek bar's, are painted by themselves as they come, and
//! nothing of either view is made again for them.
mod app;
mod crisp;
mod edit;
mod glass;
mod leaves;
mod playing;
mod scrub;
mod seek;
mod trim;

use crate::{Browser, Cmd, design::icon, label, media, view, view::Scroll};

use edit::Editing;
use glass::glass;
use jellyfiche_core::{
    catalog::Entry,
    edited,
    pdf::{Closed, Pdf},
};
use leaves::{Leaves, Room};
use playing::Playing;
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
use std::{path::PathBuf, sync::Arc, time::Duration, time::Instant};

/// The controls go this long after the last move.
const LEAVE: Duration = Duration::from_millis(2600);
const HEADER: f32 = 72.;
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
    /// Where it was when it was left, in seconds.
    left: Option<f64>,
    /// Whether it can be trimmed or turned, once that's known.
    edits: Option<bool>,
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
    /// How large the window is, for laying pages out.
    room: Room,
    app: Option<app::App>,
    _app: Option<Task<()>>,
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
            room: Room::default(),
            app: None,
            _app: None,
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
    #[cfg(test)]
    pub(crate) fn set_text(&mut self, text: String) {
        self.page.content = Content::Text(text.into());
    }

    /// A PDF, as though it had been opened, with pages of these sizes.
    #[cfg(test)]
    pub(crate) fn set_pdf(&mut self, sizes: &[(f32, f32)]) {
        self.page.content = Content::Leaves(Box::new(Leaves::new(sizes)));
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
        // One left behind plays no more, and holds no picture.
        for page in about {
            page.let_go(cx);
        }
        for page in self.beside.iter_mut().flatten() {
            if let Content::Playing(playing) = &page.content {
                playing.player.pause();
            }
        }
        self.settings = Fade::new(motion::MOVE, 0.);
        (self.dialled, self.scrolled, self.fingered) = (None, None, false);
        let speed = self.playing().map_or(1., |playing| playing.speed);
        self.dial = motion::Glide::new(speed_at(speed));
        self.load(w, cx);
        self.wake(w, cx);
        cx.notify();
    }
    /// It's closing: what plays stops, and pictures are let go of.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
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
        self.close(cx);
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
        self.app = None;
        let item = self.page.item.clone();
        self._app = (!item.entry.directory).then(|| {
            let path = item.path.clone();
            cx.spawn(async move |this, cx| {
                let found = cx
                    .background_executor()
                    .spawn(async move { app::default_for(&path) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    if view.page.item == item {
                        view.app = found;
                        cx.notify();
                    }
                });
            })
        });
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
    /// Finds out whether the file can be trimmed or turned, and saved.
    fn ask_if_edits(&mut self, cx: &mut Context<Self>) {
        let video = match &self.page.content {
            Content::Playing(_) if self.page.is_sound() => return,
            Content::Playing(_) => true,
            Content::Picture(image) if image.frame_count() == 1 => false,
            _ => return,
        };
        let item = self.page.item.clone();
        if self.page.edits.is_some() || item.fixed {
            return;
        }
        self.page.edits = Some(false);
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
    fn load_beside(&mut self, cx: &mut Context<Self>) {
        for page in self.beside.iter_mut().flatten() {
            if !matches!(page.content, Content::Waiting) || page.item.entry.directory {
                continue;
            }
            match view::kind(&page.item.entry) {
                "image" => page.load_picture(cx),
                _ if is_pdf(&page.item.entry) && page._task.is_none() => {
                    page.load_first_leaf(self.room, cx);
                }
                "video" if page.cover.is_none() && page._task.is_none() => page.load_still(cx),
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
            if shows {
                self.ask_if_edits(cx);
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
        picture: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        let page = std::iter::once(&mut self.page)
            .chain(self.beside.iter_mut().flatten())
            .find(|page| page.item == *item);
        if let Some(Content::Leaves(leaves)) = page.map(|page| &mut page.content) {
            if let Some(old) = leaves.turn_up(leaf, wide, picture) {
                cx.drop_image(old, None);
            }
            cx.notify();
        }
    }
    fn open_playing(&mut self, sound: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.page.content = Content::Loading;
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

    /// Presses and drags on the seek bar.
    fn bar_moved(&mut self, cx: &mut Context<Self>) {
        self.moved = motion::now();
        cx.notify();
    }

    fn pages(&self) -> impl Iterator<Item = &Page> {
        std::iter::once(&self.page).chain(self.beside.iter().flatten())
    }
    fn body(&self, page: &Page, cx: &mut Context<Self>) -> AnyElement {
        let style = dark(cx);
        let place = div().size_full().flex().items_center().justify_center();
        match &page.content {
            Content::Waiting | Content::Loading => match &page.cover {
                Some(still) => place.child(whole(still.clone(), 0)).into_any_element(),
                None => place.into_any_element(),
            },
            Content::Picture(image) => place
                .child(whole(image.clone(), page.frame))
                .into_any_element(),
            Content::Text(text) => place
                .items_start()
                .child(
                    page.scroll
                        .attach(div().id("quick-text"))
                        .size_full()
                        .pt(px(HEADER))
                        .pb(px(HEADER))
                        .px(px(20.))
                        .text_size(skaera::widgets::text::SECONDARY.px())
                        .line_height(px(crate::design::SECONDARY_LINE))
                        .font_family("monospace")
                        .text_color(style.text)
                        .child(div().mx_auto().max_w(px(920.)).child(text.clone())),
                )
                .into_any_element(),
            Content::Leaves(leaves) => self.leaves(leaves, &page.scroll, &style),
            Content::Playing(playing) if playing.picture().is_some() => {
                let (view, item) = (cx.entity().downgrade(), page.item.clone());
                // Until its first frame's here.
                let still = page.cover.clone();
                let still = still.filter(|_| playing.last.frame.is_none());
                place
                    .relative()
                    .children(still.map(|still| whole(still, 0).absolute().inset_0()))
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
                                        playing.paint(bounds, Corners::default(), false, w);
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
                let edge = if self.phone { 240. } else { 300. };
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
        match self.page.content {
            Content::Leaves(_) => glass::over_paper(radius),
            _ => glass(radius),
        }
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
        for page in std::iter::once(&mut self.page).chain(self.beside.iter_mut().flatten()) {
            if let Content::Leaves(leaves) = &mut page.content {
                leaves.fit(room);
                for gone in leaves.look(down(&page.scroll) - HEADER) {
                    cx.drop_image(gone, None);
                }
            }
        }
    }
    /// A PDF's pages, those near the view.
    fn leaves(&self, leaves: &Leaves, scroll: &Scroll, style: &Style) -> AnyElement {
        let (places, room) = (&leaves.places, self.room);
        let from = down(scroll);
        let near = places.between(from - room.height, from + 2. * room.height);
        let count = leaves.count();
        // One that fits is in the middle.
        let over = ((room.height - places.height()) / 2.).max(HEADER);
        let pages = near.map(|page| {
            let picture = leaves.drawn.get(&page).map(|(_, picture)| picture.clone());
            let (width, height) = (places.width(page), places.tall(page));
            div()
                .id(("quick-leaf", page))
                .debug_selector(move || format!("quick-leaf-{page}"))
                .role(skaera::Role::Image)
                .aria_label(format!("Page {} of {count}", page + 1))
                .absolute()
                .top(px(over + places.top(page)))
                .left(px(
                    ((room.width - width) / 2. * room.scale).round() / room.scale
                ))
                .w(px(width))
                .h(px(height))
                // Paper, until it's drawn.
                .bg(white())
                .children(picture.map(|picture| whole(picture, 0)))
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
        let middle = down(&self.page.scroll) + self.room.height / 2. - HEADER;
        let page = leaves.places.at(middle) + 1;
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
            .size(skaera::widgets::ButtonSize::Large)
            .icon(symbol)
            .label(label)
            .on_click(cx.listener(move |view, _, w, cx| on_click(view, w, cx)))
            .build(&style)
            .size(px(INSIDE))
            .debug_selector(move || id.into());
        self.glass(22.)
            .size(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when(lit, |glass| glass.bg(white()))
            .child(self.ring.control(button, id.into(), 22., cx))
            .into_any_element()
    }

    /// The file's own name, cut in the middle where it's too long for the
    /// header. Out of its folder, as in Recent, an entry's name is its path.
    pub(crate) fn title(&self, w: &Window) -> String {
        let mut entry = self.page.item.entry.clone();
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
    fn header(&self, w: &Window, cx: &mut Context<Self>) -> AnyElement {
        let style = dark(cx);
        let name = self.title(w);
        let named = Button::new("quick-name")
            .flat()
            .pill()
            .size(skaera::widgets::ButtonSize::Large)
            .label(name)
            .chevron(true)
            .on_click(cx.listener(|view, _, w, cx| {
                let browser = view.browser.clone();
                w.defer(cx, move |_, cx| {
                    let _ = browser.update(cx, |browser, cx| browser.quick_menu(cx));
                });
            }))
            .build(&style)
            .h(px(INSIDE))
            .debug_selector(|| "quick-name".into());
        let browser = self.browser.clone();
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(HEADER))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().w(px(44.)).flex_none())
            .child(
                div().flex_1().min_w_0().flex().justify_center().child(
                    self.glass(22.)
                        .h(px(44.))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .relative()
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    let _ = browser.update(cx, |browser, _| {
                                        browser
                                            .menu_buttons
                                            .borrow_mut()
                                            .insert("quick-name", bounds);
                                    });
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .child(self.ring.control(named, "quick-name".into(), 22., cx)),
                ),
            )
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

    fn app_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = &self.page.item.entry;
        if entry.directory {
            return None;
        }
        let style = dark(cx);
        let name = match &self.app {
            Some(app) => app.name.clone(),
            None => "Open".into(),
        };
        let item = entry.clone();
        let picture = self.app.as_ref().and_then(|app| app.icon.clone());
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
            .aria_label(match &self.app {
                Some(_) => format!("Open in {name}"),
                None => name,
            })
            .h(px(INSIDE))
            // Room for the app's picture, over its start.
            .when(picture.is_some(), |button| button.pl(px(APP)))
            .debug_selector(|| "quick-open".into());
        Some(
            self.glass(22.)
                .h(px(44.))
                .flex_none()
                .flex()
                .items_center()
                .relative()
                .child(self.ring.control(button, "quick-open".into(), 22., cx))
                .children(picture.map(|path| {
                    let picture = img(path).size(px(28.));
                    div().absolute().left(px(8.)).top(px(7.)).child(picture)
                }))
                .into_any_element(),
        )
    }

    fn foot(&mut self, width: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
            true => (bar.or(count), settings),
            false => (bar, settings.or(count)),
        };
        let app = self.app_pill(cx);
        let pencil = (self.page.edits == Some(true)).then(|| {
            self.round("quick-edit", "pencil", "Edit", false, cx, |view, w, cx| {
                view.start_edit(w, cx);
            })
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
            .child(settings.unwrap_or_else(|| blank().into_any_element()))
            .child(div().flex().gap(px(12.)).children(app).children(pencil))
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
                        // The play button is over its left end.
                        let on_strip = move |at: Point<Pixels>| at.x >= bounds.left() + px(54.);
                        let along = move |at: Point<Pixels>| {
                            f64::from(f32::from(at.x - bounds.left()) - seek::BEGINS)
                        };
                        let (down, hold, moved) = (paints.clone(), paints.clone(), paints.clone());
                        let (up, left, wheel) = (paints.clone(), paints.clone(), paints);
                        let (pressed, held) = (hitbox.clone(), hitbox.clone());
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
                                let _ = moved.update(cx, |view, cx| {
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
                                None => {}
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
    fn waiting(item: Item) -> Self {
        Page {
            item,
            content: Content::Waiting,
            frame: 0,
            cover: None,
            scroll: Default::default(),
            left: None,
            edits: None,
            _task: None,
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
                view.set(&item, cx, |page, _| {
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
            let (asks, asked) = async_channel::bounded(1);
            let _ = this.update(cx, |view, cx| {
                view.set(&item, cx, |page, _| {
                    // Seen beside another, its first page is there already.
                    if !matches!(page.content, Content::Leaves(_)) {
                        page.content = Content::Leaves(Box::new(Leaves::new(pdf.sizes())));
                    }
                    if let Content::Leaves(leaves) = &mut page.content {
                        leaves.opened(asks);
                    }
                });
            });
            while let Ok(wanted) = asked.recv().await {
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
            self._task = None;
            std::mem::replace(&mut self.content, Content::Waiting).let_go(cx);
        }
        playing
    }
    fn let_go(self, cx: &mut App) {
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
            for (_, picture) in leaves.drawn.into_values() {
                cx.drop_image(picture, None);
            }
        } else if let Content::Playing(playing) = self {
            for image in playing.small.into_values() {
                cx.drop_image(image, None);
            }
        }
    }
}

/// How far down something is scrolled.
fn down(scroll: &Scroll) -> f32 {
    -f32::from(scroll.handle.offset().y)
}

/// A picture, as large as fits.
fn whole(image: Arc<RenderImage>, frame: usize) -> skaera::Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, (), w, _| {
            let at = ObjectFit::Contain.get_bounds(bounds, image.size(frame));
            let _ = w.paint_image(at, Corners::default(), image, frame, false);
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
        w.return_focus_after(&self.focus);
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
        self.measure(w);
        self.step_leaves(cx);
        self.step_edit(w, cx);
        let editing = self.edited(cx);
        // While it's edited, no swipe goes to the next.
        let still = editing.is_some();
        if !still {
            let body = self.body(&self.page, cx);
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
                    let body = self.body(page, cx);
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
        let moves = canvas(
            |_, _, _| {},
            move |_, (), w, _| {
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
                w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() {
                        let _ = view.update(cx, |view, cx| view.wake(w, cx));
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
                cx.listener(|view, event: &MouseDownEvent, _, _| {
                    view.pressed = Some(event.position);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, event: &MouseUpEvent, w, cx| {
                    let Some(at) = view.pressed.take() else {
                        return;
                    };
                    let still = (event.position - at).magnitude() < 6.;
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
            .on_key_down(cx.listener(|view, event: &skaera::KeyDownEvent, w, cx| {
                let held = event.keystroke.modifiers;
                if event.keystroke.key == "tab" && !held.control && !held.alt {
                    cx.stop_propagation();
                    view.wake(w, cx);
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
            .bg(skaera::black())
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

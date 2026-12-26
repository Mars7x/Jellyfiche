//! The file picker other apps open files and save them with, when the
//! desktop's portal asks Jellyfiche ([`service`]).
//!
//! Opening is a window without a sidebar: a row of places, starting on
//! Recent, over a grid of large pictures, and what's chosen on a card that
//! rises at the foot with the one button that finishes ([`view`]). Saving is
//! a small card with the name and a few folders, which grows into the same
//! window to look for another ([`card`]).
//!
//! What an app may ask, and how it's answered, is in [`request`]; which files
//! its types take in, in [`types`]; and reading the files, in [`found`].
mod card;
mod found;
mod request;
mod service;
mod types;
mod view;

use crate::drives::Volume;
use crate::{
    Preview, Thumbnail,
    catalog::Entry,
    fields::TextInput,
    jobs::{Jobs, PREVIEW_BYTES, ResultMsg},
    places, preferences, recent,
};
use found::{Look, Place};
use jellyfiche_core::usual;
use request::{Answer, Ask, Kind};
use service::Reply;
use skaera::widgets::{
    LazyRows, ScrollBar, TextInputEvent,
    focus::Ring,
    motion::{EXIT, SNAP, Track},
};
use skaera::{prelude::*, *};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use types::Types;

pub(crate) use service::Asked;

/// The browsing window, and the save card's width.
const WINDOW: (f32, f32) = (900., 620.);
const CARD_WIDTH: f32 = 400.;
/// How soon a second click on a file finishes with it.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// What the picker knows of the desktop, read before its window opens.
#[derive(Clone)]
pub(crate) struct Setup {
    pub home: PathBuf,
    pub places: Vec<places::Place>,
    pub histories: Vec<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub preferences: preferences::Preferences,
    pub types: Arc<Types>,
    /// Folders used lately, newest first.
    pub lately: Vec<PathBuf>,
    /// Where the app's folders are remembered; None with the file history
    /// off.
    pub memory: Option<PathBuf>,
    /// The folder the app usually uses ([`usual`]).
    pub usual: Option<PathBuf>,
    /// The folder the app suggests, if it's there.
    pub suggested: Option<PathBuf>,
}

/// The drives there are, kept up to date for as long as the picker runs.
#[derive(Default)]
pub(crate) struct Drives(pub Vec<Volume>);
impl Global for Drives {}
impl Drives {
    /// Those plugged in, that can be opened: one still locked asks for its
    /// passphrase in Jellyfiche.
    fn external(cx: &App) -> impl Iterator<Item = &Volume> {
        let all = cx
            .try_global::<Drives>()
            .map_or(&[][..], |drives| &drives.0);
        all.iter().filter(|drive| !drive.internal && !drive.locked)
    }
    /// Those inside the computer, in use.
    fn internal(cx: &App) -> impl Iterator<Item = &Volume> {
        let all = cx
            .try_global::<Drives>()
            .map_or(&[][..], |drives| &drives.0);
        all.iter()
            .filter(|drive| drive.internal && drive.mount.is_some())
    }
}

impl Setup {
    /// Reads it all for a request, off the UI thread; `lately` only to save,
    /// as only that's offered it.
    pub fn read(types: Arc<Types>, ask: &Ask) -> Self {
        let home = jellyfiche_core::dirs::home_dir().unwrap_or_else(|| "/".into());
        let mut setup = Setup {
            places: places::discover(&home, None),
            histories: recent::histories(&home),
            downloads: jellyfiche_core::dirs::download_dir(),
            preferences: preferences::path()
                .ok()
                .and_then(|path| preferences::load(&path).ok())
                .unwrap_or_default(),
            types,
            lately: Vec::new(),
            memory: usual::file(),
            usual: None,
            suggested: ask.folder.clone().filter(|folder| folder.is_dir()),
            home,
        };
        if recent::history_enabled() == Some(false)
            && let Some(file) = setup.memory.take()
        {
            let _ = std::fs::remove_file(file);
        }
        if let Some(file) = &setup.memory {
            setup.usual = usual::usual(file, &ask.app, ask.saving())
                .filter(|folder| !setup.preferences.hidden_from_recent(folder));
        }
        if ask.saving() {
            setup.lately = setup.lately();
        }
        setup
    }
    /// The folders of recent files.
    pub fn lately(&self) -> Vec<PathBuf> {
        let look = Look {
            place: Place::Recent,
            query: String::new(),
            hidden: false,
            order: Default::default(),
            folders: true,
            filter: None,
            home: self.home.clone(),
            histories: self.histories.clone(),
            downloads: self.downloads.clone(),
            kept_out: self.preferences.recent_hidden().cloned().collect(),
        };
        let folders = look.recent(&self.types).unwrap_or_default();
        folders.into_iter().map(|entry| entry.name.into()).collect()
    }
    /// The standard folder that's `at` in [`places::STANDARD`].
    fn standard(&self, at: usize) -> Option<&places::Place> {
        self.places.iter().find(|place| place.standard == Some(at))
    }
}

/// What a message over the window says.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Notice {
    /// The file saving would replace.
    Replace(PathBuf),
    Trouble(String, String),
    /// Naming a new folder.
    NewFolder,
}

/// The size and date the card gives what's chosen.
struct Facts {
    of: Vec<PathBuf>,
    text: SharedString,
}

pub(crate) struct Picker {
    ask: Ask,
    reply: Option<Reply>,
    setup: Setup,
    /// Saving, whether it's the small card rather than the whole window.
    card: bool,

    place: Place,
    back: Vec<Place>,
    entries: Vec<Entry>,
    /// Whether what's being looked for has come, at least in part.
    listed: bool,
    trouble: Option<String>,
    looking: Option<(Arc<AtomicBool>, Task<()>)>,
    order: preferences::SortOrder,
    hidden: bool,
    search: Option<Entity<TextInput>>,
    search_watch: Option<Subscription>,

    chosen: Vec<PathBuf>,
    cursor: Option<usize>,
    anchor: Option<usize>,
    /// The file last clicked, for a second click to finish with.
    clicked: Option<(PathBuf, Instant)>,
    facts: Option<Facts>,
    /// The card at the foot, rising.
    foot: Track,
    /// What it last showed, for as long as it's going.
    parting: Vec<Entry>,

    name: Option<Entity<TextInput>>,
    /// The folder a new file is saved in, and those the card offers.
    folder: PathBuf,
    folders: Vec<PathBuf>,
    new_folder: Option<Entity<TextInput>>,
    notice: Option<Notice>,

    jobs: Jobs,
    generation: u64,
    previews: HashMap<OsString, Preview>,
    /// What was drawn this frame, and so keeps its picture.
    drawn: HashSet<OsString>,
    /// Where the drives plugged in are, to know one that goes.
    mounts: Vec<PathBuf>,

    scroll: ScrollHandle,
    lazy: LazyRows,
    bar: ScrollBar,
    focus: FocusHandle,
    ring: Ring,
    keyboard: bool,
    _tasks: Vec<Task<()>>,
    _watches: Vec<Subscription>,
}

impl Picker {
    pub(crate) fn new(
        asked: Asked,
        setup: Setup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Asked {
            ask,
            reply,
            withdrawn,
        } = asked;
        let (jobs, results) = Jobs::new();
        let pictures = cx.spawn(async move |this, cx| {
            while let Ok((generation, result)) = results.recv().await {
                let took = this.update(cx, |s: &mut Self, cx| s.receive(generation, result, cx));
                if took.is_err() {
                    break;
                }
            }
        });
        // The app took its request back, or went.
        let gone = cx.spawn_in(window, async move |this, cx| {
            let _ = withdrawn.recv().await;
            let _ = this.update_in(cx, |s: &mut Self, window, cx| s.cancel(window, cx));
        });
        let folder = setup
            .suggested
            .clone()
            .or_else(|| setup.usual.clone())
            .or_else(|| setup.downloads.clone())
            .unwrap_or_else(|| setup.home.clone());
        let mut watches = vec![
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            cx.observe_global_in::<Drives>(window, Self::drives_changed),
        ];
        let name = match &ask.kind {
            Kind::Save { name } => {
                let stem = crate::file_types::stem(std::ffi::OsStr::new(name)).len();
                let name = name.clone();
                let field = cx.new(|cx| {
                    TextInput::new(name, "", cx)
                        .with_selection(0..stem)
                        .label("Name")
                });
                watches.push(cx.subscribe_in(
                    &field,
                    window,
                    |s: &mut Self, _, event: &TextInputEvent, window, cx| match event {
                        TextInputEvent::Changed => cx.notify(),
                        TextInputEvent::Submitted => s.finish(window, cx),
                        TextInputEvent::Cancelled => s.escape(window, cx),
                    },
                ));
                Some(field)
            }
            _ => None,
        };
        let focus = cx.focus_handle();
        let mut folders: Vec<PathBuf> = Vec::new();
        let drive = Drives::external(cx).find_map(|drive| drive.mount.clone());
        let offered = [Some(folder.clone()), setup.usual.clone(), drive]
            .into_iter()
            .flatten()
            .chain(setup.lately.iter().take(2).cloned())
            .chain(
                [2, 1, 3]
                    .into_iter()
                    .filter_map(|at| Some(setup.standard(at)?.path.clone())),
            );
        for path in offered {
            if folders.len() < 4 && !folders.contains(&path) {
                folders.push(path);
            }
        }
        let card = ask.saving();
        let mut picker = Picker {
            place: if card {
                Place::Folder(folder.clone())
            } else {
                Place::Recent
            },
            card,
            back: Vec::new(),
            entries: Vec::new(),
            listed: false,
            trouble: None,
            looking: None,
            order: Default::default(),
            hidden: setup.preferences.show_hidden,
            search: None,
            search_watch: None,
            chosen: Vec::new(),
            cursor: None,
            anchor: None,
            clicked: None,
            facts: None,
            foot: Track::new(SNAP, EXIT, 0.),
            parting: Vec::new(),
            name,
            folder,
            folders,
            new_folder: None,
            notice: None,
            generation: jobs.new_previews(),
            jobs,
            previews: HashMap::new(),
            drawn: HashSet::new(),
            mounts: Drives::external(cx)
                .filter_map(|d| d.mount.clone())
                .collect(),
            scroll: ScrollHandle::new(),
            lazy: LazyRows::default(),
            bar: ScrollBar::default(),
            focus,
            ring: Ring::default(),
            keyboard: false,
            _tasks: vec![pictures, gone],
            _watches: watches,
            ask,
            reply: Some(reply),
            setup,
        };
        if card {
            picker.focus_name(window, cx);
        } else {
            window.focus(&picker.focus);
            picker.look(cx);
        }
        picker
    }

    fn focus_name(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = &self.name {
            window.focus(&name.read(cx).focus_handle(cx));
        }
    }

    // Where it is.

    /// Reads what the place holds, or what's searched for in it.
    fn look(&mut self, cx: &mut Context<Self>) {
        if let Some((stop, _)) = self.looking.take() {
            stop.store(true, Ordering::Relaxed);
        }
        let look = Look {
            place: self.place.clone(),
            query: self.query(cx),
            hidden: self.hidden,
            order: self.order,
            folders: self.ask.folders(),
            filter: self.ask.filters.get(self.ask.filter).cloned(),
            home: self.setup.home.clone(),
            histories: self.setup.histories.clone(),
            downloads: self.setup.downloads.clone(),
            kept_out: self.setup.preferences.recent_hidden().cloned().collect(),
        };
        let types = self.setup.types.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (found, finds) = async_channel::bounded(2);
        self.listed = false;
        self.trouble = None;
        // On a thread of its own: a folder on a drive that's stopped
        // answering holds up nothing else.
        std::thread::spawn(move || {
            let cancelled = || stopped.load(Ordering::Relaxed);
            let result = look.find(&types, cancelled, |entries| {
                !cancelled() && found.send_blocking(Ok(entries)).is_ok()
            });
            if let Err(error) = result {
                let _ = found.send_blocking(Err(error));
            }
        });
        let task = cx.spawn(async move |this, cx| {
            while let Ok(result) = finds.recv().await {
                let took = this.update(cx, |s, cx| {
                    s.show(result);
                    cx.notify();
                });
                if took.is_err() {
                    break;
                }
            }
        });
        self.looking = Some((stop, task));
        cx.notify();
    }
    fn show(&mut self, result: std::io::Result<Vec<Entry>>) {
        self.listed = true;
        match result {
            Ok(entries) => {
                let at = self
                    .cursor
                    .and_then(|at| self.entries.get(at))
                    .map(|e| e.name.clone());
                self.entries = entries;
                self.cursor = at.and_then(|name| self.entries.iter().position(|e| e.name == name));
            }
            Err(error) => {
                self.entries.clear();
                self.cursor = None;
                self.trouble = Some(error.to_string());
            }
        }
        self.anchor = self.cursor;
    }
    fn query(&self, cx: &App) -> String {
        self.search
            .as_ref()
            .map(|field| field.read(cx).text().to_owned())
            .unwrap_or_default()
    }

    fn go(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if place != self.place {
            self.back.push(self.place.clone());
        }
        self.arrive(place, window, cx);
    }
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.back.pop() {
            self.arrive(place, window, cx);
        }
    }
    fn arrive(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.search_watch = None;
        if let Place::Folder(path) = &place {
            self.order = self.setup.preferences.for_directory(path);
            if self.ask.saving() {
                self.folder = path.clone();
            }
        }
        self.place = place;
        self.entries.clear();
        self.cursor = None;
        self.anchor = None;
        self.clicked = None;
        self.drop_previews(cx);
        // One file chosen goes with its folder; several are kept, gathered
        // from as many as it takes.
        if !self.ask.several() {
            self.choose(Vec::new(), cx);
        }
        self.scroll.set_offset(Default::default());
        window.focus(&self.focus);
        self.look(cx);
        self.raise_foot(cx);
    }

    fn open_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let field = match &self.search {
            Some(field) => field.clone(),
            None => {
                let text = text.to_owned();
                let field = cx.new(|cx| {
                    let end = text.len();
                    TextInput::new(text, "Search", cx).with_selection(end..end)
                });
                self.search_watch = Some(cx.subscribe_in(
                    &field,
                    window,
                    |s: &mut Self, field, event: &TextInputEvent, window, cx| match event {
                        TextInputEvent::Changed => {
                            s.cursor = None;
                            s.scroll.set_offset(Default::default());
                            s.look(cx);
                        }
                        TextInputEvent::Submitted => {
                            s.cursor = (!s.entries.is_empty()).then_some(0);
                            window.focus(&s.focus);
                            cx.notify();
                        }
                        TextInputEvent::Cancelled => {
                            if skaera::widgets::input::search::escape(field, cx) {
                                s.close_search(window, cx);
                            }
                        }
                    },
                ));
                field
            }
        };
        window.focus(&field.read(cx).focus_handle(cx));
        self.search = Some(field);
        if !text.is_empty() {
            self.look(cx);
        }
        cx.notify();
    }
    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.search_watch = None;
        self.cursor = None;
        window.focus(&self.focus);
        self.look(cx);
    }

    // What's chosen.

    fn path(&self, at: usize) -> Option<PathBuf> {
        self.entries.get(at).map(|entry| entry.name.clone().into())
    }
    /// Whether the item can be chosen, rather than only opened to look in.
    fn choosable(&self, entry: &Entry) -> bool {
        !self.ask.saving()
            && entry.directory == self.ask.folders()
            && (!self.ask.folders() || self.ask.several())
    }
    fn is_chosen(&self, entry: &Entry) -> bool {
        self.chosen
            .iter()
            .any(|path| path.as_os_str() == entry.name)
    }
    fn choose(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.chosen == paths {
            return;
        }
        self.chosen = paths;
        self.raise_foot(cx);
        let of = self.chosen.clone();
        if of.is_empty() {
            return cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let facts = cx
                .background_executor()
                .spawn(async move {
                    Facts {
                        text: described(&of).into(),
                        of,
                    }
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.chosen == facts.of {
                    s.facts = Some(facts);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    fn toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(path) = self.path(at) else { return };
        let mut chosen = self.chosen.clone();
        match chosen.iter().position(|p| *p == path) {
            Some(at) => drop(chosen.remove(at)),
            None => chosen.push(path),
        }
        self.anchor = Some(at);
        self.choose(chosen, cx);
    }
    /// The files from the anchor to `to`, added to what's chosen.
    fn choose_through(&mut self, to: usize, cx: &mut Context<Self>) {
        let from = self.anchor.unwrap_or(to);
        let mut chosen = self.chosen.clone();
        let had: HashSet<_> = self.chosen.iter().map(|path| path.as_os_str()).collect();
        for entry in self
            .entries
            .iter()
            .take(from.max(to) + 1)
            .skip(from.min(to))
        {
            if self.choosable(entry) && !had.contains(&*entry.name) {
                chosen.push(entry.name.clone().into());
            }
        }
        self.choose(chosen, cx);
    }
    fn choose_all(&mut self, cx: &mut Context<Self>) {
        let mut chosen = self.chosen.clone();
        let had: HashSet<_> = chosen.iter().cloned().collect();
        let all = self.entries.iter().filter(|entry| self.choosable(entry));
        chosen.extend(
            all.map(|e| PathBuf::from(&e.name))
                .filter(|path| !had.contains(path)),
        );
        self.choose(chosen, cx);
    }

    /// What an item's click does: a folder opens; a file is chosen, and with
    /// a second click finished with; saving, a file gives its name.
    fn click(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(at).cloned() else {
            return;
        };
        let path = PathBuf::from(&entry.name);
        self.cursor = Some(at);
        if entry.directory {
            return self.go(Place::Folder(path), window, cx);
        }
        if self.ask.saving() {
            return self.take_name(&path, window, cx);
        }
        let again = self
            .clicked
            .take()
            .is_some_and(|(last, when)| last == path && when.elapsed() < DOUBLE_CLICK);
        if again && self.chosen.iter().all(|chosen| *chosen == path) {
            self.choose(vec![path], cx);
            return self.finish(window, cx);
        }
        self.clicked = Some((path.clone(), Instant::now()));
        if !self.ask.several() {
            self.choose(vec![path], cx);
        } else if window.modifiers().shift {
            self.choose_through(at, cx);
        } else {
            self.toggle(at, cx);
        }
    }
    /// Saving, an existing file's name, to save another like it or over it.
    fn take_name(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(field), Some(name)) = (&self.name, path.file_name()) else {
            return;
        };
        let name = request::written(name);
        field.update(cx, |field, cx| field.set_text(name, cx));
        self.focus_name(window, cx);
        cx.notify();
    }
    /// The keyboard came to an item: with one file to choose, it's chosen.
    fn come_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.cursor = Some(at);
        if !self.ask.several() {
            self.anchor = Some(at);
            let file = self.entries.get(at).filter(|entry| self.choosable(entry));
            let chosen = file
                .map(|entry| entry.name.clone().into())
                .into_iter()
                .collect();
            self.choose(chosen, cx);
        } else if self.anchor.is_none() {
            self.anchor = Some(at);
        }
        cx.notify();
    }
    /// Enter on the item at the cursor.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.cursor.and_then(|at| self.entries.get(at)).cloned();
        match entry {
            Some(entry) if entry.directory => self.go(Place::Folder(entry.name.into()), window, cx),
            Some(entry) if self.ask.saving() => self.take_name(Path::new(&entry.name), window, cx),
            Some(entry) => {
                if !self.is_chosen(&entry) {
                    let mut chosen = self.chosen.clone();
                    chosen.push(entry.name.into());
                    self.choose(chosen, cx);
                }
                self.finish(window, cx);
            }
            None => self.finish(window, cx),
        }
    }

    /// What finishing gives the app, if there's enough chosen to finish.
    /// Folders not ticked one by one are chosen by being in them.
    fn result(&self) -> Vec<PathBuf> {
        if self.ask.folders() && self.chosen.is_empty() {
            return self
                .place
                .folder()
                .map(Path::to_owned)
                .into_iter()
                .collect();
        }
        self.chosen.clone()
    }
    fn raise_foot(&mut self, cx: &mut Context<Self>) {
        let shown = self.ask.saving() || !self.result().is_empty();
        self.foot.set(shown, cx.animations_enabled());
        cx.notify();
    }

    // How it ends.

    fn file_name(&self, cx: &App) -> String {
        self.name
            .as_ref()
            .map(|field| field.read(cx).text().to_owned())
            .unwrap_or_default()
    }
    fn can_finish(&self, cx: &App) -> bool {
        if self.ask.saving() {
            request::valid_name(&self.file_name(cx))
        } else {
            !self.result().is_empty()
        }
    }
    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_finish(cx) || self.notice.is_some() {
            return;
        }
        match &self.ask.kind {
            Kind::Open { .. } => self.answer(self.result(), window, cx),
            Kind::Save { .. } => {
                let path = self.folder.join(self.file_name(cx));
                self.check(window, cx, move || save_check(&path));
            }
            Kind::SaveInto { names } => {
                let (names, folder) = (names.clone(), self.result().swap_remove(0));
                self.check(window, cx, move || match unwritable(&folder) {
                    Some(notice) => Err(notice),
                    None => Ok(request::free_paths(&folder, &names, |path| {
                        path.symlink_metadata().is_ok()
                    })),
                });
            }
        }
    }
    /// Looks at the disk before answering, off the UI thread, and says what
    /// it found if that's in the way.
    fn check(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        look: impl FnOnce() -> Result<Vec<PathBuf>, Notice> + Send + 'static,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_executor().spawn(async move { look() }).await;
            let _ = this.update_in(cx, |s, window, cx| match result {
                Ok(paths) => s.answer(paths, window, cx),
                Err(notice) => {
                    s.notice = Some(notice);
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn answer(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.remember(&paths, cx);
        if let Some(mut reply) = self.reply.take() {
            reply.send(Answer {
                paths,
                filter: self.ask.filters.get(self.ask.filter).cloned(),
                choices: self
                    .ask
                    .choices
                    .iter()
                    .map(|choice| (choice.id.clone(), choice.value.clone()))
                    .collect(),
            });
        }
        self.leave(window, cx);
    }
    /// Notes the folder these were in, for the app's next time.
    fn remember(&self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let Some(file) = self.setup.memory.clone() else {
            return;
        };
        let mut folders = paths.iter().filter_map(|path| path.parent());
        let Some(folder) = folders.next().map(Path::to_owned) else {
            return;
        };
        // From several, it's no one folder's habit.
        if folders.any(|other| other != folder)
            || self.setup.preferences.hidden_from_recent(&folder)
        {
            return;
        }
        let (app, saving) = (self.ask.app.clone(), self.ask.saving());
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = usual::note(&file, &app, saving, &folder) {
                    eprintln!("Couldn't remember the folder: {error}");
                }
            })
            .detach();
    }
    /// A drive has come or gone. One that's gone takes what was chosen on
    /// it along, and the window out of it.
    fn drives_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now: Vec<_> = Drives::external(cx)
            .filter_map(|d| d.mount.clone())
            .collect();
        let gone: Vec<_> = std::mem::take(&mut self.mounts)
            .into_iter()
            .filter(|mount| !now.contains(mount))
            .collect();
        self.mounts = now;
        let lost = |path: &Path| gone.iter().any(|mount| path.starts_with(mount));
        if self.chosen.iter().any(|path| lost(path)) {
            let left = self
                .chosen
                .iter()
                .filter(|path| !lost(path))
                .cloned()
                .collect();
            self.choose(left, cx);
        }
        self.folders.retain(|folder| !lost(folder));
        self.back.retain(|place| !place.folder().is_some_and(lost));
        if lost(&self.folder) {
            self.folder = self.setup.home.clone();
            if !self.folders.contains(&self.folder) {
                self.folders.insert(0, self.folder.clone());
            }
        }
        if self.place.folder().is_some_and(lost) {
            let place = match self.ask.saving() {
                true => Place::Folder(self.setup.home.clone()),
                false => Place::Recent,
            };
            self.arrive(place, window, cx);
        }
        cx.notify();
    }
    /// Opens a drive that isn't in use yet.
    fn mount(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mounted = crate::drives::mount(id).await;
            let _ = this.update_in(cx, |s, window, cx| match mounted {
                Ok(path) => {
                    s.back.clear();
                    s.arrive(Place::Folder(path), window, cx);
                }
                Err(error) => {
                    s.notice = Some(Notice::Trouble(
                        "Couldn’t open the drive".into(),
                        crate::drives::describe(&error),
                    ));
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Dropped unanswered, it says so.
        self.reply = None;
        self.leave(window, cx);
    }
    fn leave(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if let Some((stop, _)) = self.looking.take() {
            stop.store(true, Ordering::Relaxed);
        }
        window.remove_window();
    }
    /// Escape: out of what's open, the innermost first.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.notice.is_some() {
            self.close_notice(window, cx);
        } else if self.search.is_some() {
            self.close_search(window, cx);
        } else {
            self.cancel(window, cx);
        }
    }
    fn close_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.new_folder = None;
        if self.ask.saving() {
            self.focus_name(window, cx);
        } else {
            window.focus(&self.focus);
        }
        cx.notify();
    }

    fn set_filter(&mut self, to: usize, cx: &mut Context<Self>) {
        self.ask.filter = to;
        if let Some(field) = &self.name {
            let name = request::retyped(field.read(cx).text(), &self.ask.filters, to);
            field.update(cx, |field, cx| field.set_text(name, cx));
        }
        if !self.card {
            self.look(cx);
        }
        cx.notify();
    }
    fn set_choice(&mut self, id: &str, value: &str, cx: &mut Context<Self>) {
        if let Some(choice) = self.ask.choices.iter_mut().find(|choice| choice.id == id) {
            choice.value = value.into();
        }
        cx.notify();
    }

    fn name_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| {
            let text = "New folder".to_owned();
            let end = text.len();
            TextInput::new(text, "", cx)
                .with_selection(0..end)
                .label("Folder name")
        });
        cx.subscribe_in(
            &field,
            window,
            |s: &mut Self, _, event: &TextInputEvent, window, cx| match event {
                TextInputEvent::Changed => cx.notify(),
                TextInputEvent::Submitted => s.make_folder(window, cx),
                TextInputEvent::Cancelled => s.close_notice(window, cx),
            },
        )
        .detach();
        window.focus(&field.read(cx).focus_handle(cx));
        self.new_folder = Some(field);
        self.notice = Some(Notice::NewFolder);
        cx.notify();
    }
    fn make_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(field), Place::Folder(into)) = (&self.new_folder, &self.place) else {
            return;
        };
        let name = field.read(cx).text().trim().to_owned();
        if !request::valid_name(&name) {
            return;
        }
        let path = into.join(name);
        cx.spawn_in(window, async move |this, cx| {
            let made = {
                let path = path.clone();
                let make = async move { std::fs::create_dir(path) };
                cx.background_executor().spawn(make).await
            };
            let _ = this.update_in(cx, |s, window, cx| {
                s.close_notice(window, cx);
                match made {
                    Ok(()) => s.go(Place::Folder(path), window, cx),
                    Err(error) => {
                        let error = match error.kind() {
                            std::io::ErrorKind::AlreadyExists => {
                                "Something there already has that name.".into()
                            }
                            _ => error.to_string(),
                        };
                        let title = "Couldn’t make the folder".into();
                        s.notice = Some(Notice::Trouble(title, error));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // Pictures.

    fn receive(&mut self, generation: u64, result: ResultMsg, cx: &mut Context<Self>) {
        if generation != self.generation {
            return;
        }
        let animate = cx.animations_enabled();
        match result {
            ResultMsg::Folder(name, _, entries) => {
                let basis = crate::FolderBasis {
                    hidden: self.hidden,
                    order: Default::default(),
                };
                let preview = match entries {
                    Ok(entries) => Preview::Folder(entries, Instant::now(), basis, None),
                    Err(error) => Preview::Failed(error.to_string()),
                };
                self.previews.insert(name, preview);
            }
            ResultMsg::Image(name, _, picture) => {
                let preview = match picture {
                    Ok(picture) => {
                        let mut image = Thumbnail::upload(picture);
                        image.reveal_start = animate.then(Instant::now);
                        Preview::Image(image)
                    }
                    Err(error) => Preview::Failed(error.to_string()),
                };
                self.previews.insert(name, preview);
                self.trim_previews(cx);
            }
            ResultMsg::Batch(_) | ResultMsg::Done(_) => return,
        }
        cx.notify();
    }
    /// Lets go of pictures out of view once there are more than fit.
    fn trim_previews(&mut self, cx: &mut Context<Self>) {
        let mut held: usize = self.previews.values().map(Preview::reserved_bytes).sum();
        if held <= PREVIEW_BYTES {
            return;
        }
        let away: Vec<OsString> = self
            .previews
            .iter()
            .filter(|(name, preview)| {
                matches!(preview, Preview::Image(_)) && !self.drawn.contains(*name)
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in away {
            if held <= PREVIEW_BYTES {
                break;
            }
            if let Some(Preview::Image(image)) = self.previews.remove(&name) {
                held = held.saturating_sub(image.bytes);
                image.release(cx);
            }
        }
    }
    /// Going elsewhere: nothing's asked for from here any more. What's chosen
    /// keeps its picture, for the card.
    fn drop_previews(&mut self, cx: &mut Context<Self>) {
        self.generation = self.jobs.new_previews();
        for (name, preview) in std::mem::take(&mut self.previews) {
            match preview {
                Preview::Image(_) if self.chosen.iter().any(|path| *path == name) => {
                    self.previews.insert(name, preview);
                }
                Preview::Image(image) => image.release(cx),
                _ => {}
            }
        }
        self.drawn.clear();
    }
    /// Asks for an item's picture, unless it's had or on its way.
    fn picture(&mut self, entry: &Entry, sharp: bool) {
        self.drawn.insert(entry.name.clone());
        let visual = entry.directory
            || crate::file_types::may_have_thumbnail(&crate::file_types::type_key(&entry.name));
        if self.previews.contains_key(&entry.name)
            || !visual
            || self.setup.preferences.hide_thumbnails && !entry.directory
        {
            return;
        }
        let order = self.setup.preferences.for_directory(Path::new(&entry.name));
        let asked = self.jobs.preview(
            self.generation,
            "/".into(),
            self.hidden,
            order,
            entry.clone(),
            sharp,
        );
        // With no room to ask, it's asked for again as the next one comes.
        if asked {
            self.previews
                .insert(entry.name.clone(), Preview::pending(sharp));
        }
    }
}

/// The size of the file at the paths, all together, and for one its date:
/// "14.1 kB, yesterday".
fn described(paths: &[PathBuf]) -> String {
    use std::os::unix::fs::MetadataExt;
    let metas: Vec<_> = paths
        .iter()
        .filter_map(|path| path.metadata().ok())
        .collect();
    if metas.iter().any(std::fs::Metadata::is_dir) {
        return String::new();
    }
    let size = crate::properties::human_size(metas.iter().map(std::fs::Metadata::len).sum());
    match metas.as_slice() {
        [one] => {
            let date = crate::properties::short_date(one.mtime(), found::now());
            let date = if date == "Yesterday" {
                "yesterday".into()
            } else {
                date
            };
            format!("{size}, {date}")
        }
        _ => size,
    }
}
/// What stands in the way of saving in `folder`, if anything does.
fn unwritable(folder: &Path) -> Option<Notice> {
    use rustix::fs::{Access, access};
    access(folder, Access::WRITE_OK | Access::EXEC_OK)
        .err()
        .map(|error| {
            let name = crate::names::label(folder.file_name().unwrap_or(folder.as_os_str()));
            let reason = match error {
                rustix::io::Errno::NOENT => "The folder is gone.".into(),
                rustix::io::Errno::ACCESS | rustix::io::Errno::ROFS => {
                    "You can’t change what’s in this folder.".into()
                }
                error => error.to_string(),
            };
            Notice::Trouble(format!("Couldn’t save in {name}"), reason)
        })
}
fn save_check(path: &Path) -> Result<Vec<PathBuf>, Notice> {
    if let Ok(meta) = path.metadata() {
        if meta.is_dir() {
            return Err(Notice::Trouble(
                "Couldn’t save the file".into(),
                "A folder there already has that name.".into(),
            ));
        }
        return Err(Notice::Replace(path.to_owned()));
    }
    match path.parent().and_then(unwritable) {
        Some(notice) => Err(notice),
        None => Ok(vec![path.to_owned()]),
    }
}

impl Focusable for Picker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

// The service.

/// How long it stays, with nothing asked, before it stops.
const IDLE: Duration = Duration::from_secs(300);

/// Opens the window for a request.
fn open(asked: Asked, setup: Setup, cx: &mut App) -> skaera::Result<WindowHandle<Picker>> {
    let (width, height) = if asked.ask.saving() {
        (CARD_WIDTH, card::height(&asked.ask, 4))
    } else {
        WINDOW
    };
    let room = 2. * skaera::widgets::style::size::RESIZE_INSET;
    let size = size(px(width + room), px(height + room));
    let options = WindowOptions {
        app_id: Some("jellyfiche".into()),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(skaera::size(px(360.), px(320.))),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
        is_minimizable: false,
        titlebar: Some(TitlebarOptions {
            title: Some(asked.ask.title.clone().into()),
        }),
        foreign_parent: asked.ask.parent.clone(),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        cx.new(|cx| Picker::new(asked, setup, window, cx))
    })
}

/// `jellyfiche --portal`: answers the desktop's file chooser until nothing
/// has asked for a while.
pub(crate) fn run() {
    let (scheme, accent) = crate::startup_appearance();
    Application::new()
        .with_assets(crate::design::Assets)
        .run(move |cx: &mut App| {
            let font = crate::design::register_fonts(cx);
            skaera::widgets::Style::for_scheme(
                font,
                scheme != ashpd::desktop::settings::ColorScheme::PreferDark,
                accent.unwrap_or(crate::design::DEFAULT_ACCENT),
            )
            .install(cx);
            crate::fields::sync_style(cx);
            skaera::widgets::desktop::follow_window_settings(cx);
            cx.set_global(Drives::default());
            cx.spawn(async move |cx| {
                if let Err(error) = answer_all(cx).await {
                    eprintln!("Jellyfiche can't be the file picker: {error}");
                }
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        });
}

/// Keeps [`Drives`], once it has the first of them, or has waited long
/// enough for the first window.
async fn follow_drives(cx: &mut AsyncApp) {
    let (found, drives) = async_channel::bounded(1);
    cx.background_executor()
        .spawn(async move {
            loop {
                let _ = crate::drives::monitor(found.clone()).await;
                if found.send(Vec::new()).await.is_err() {
                    return;
                }
                async_io::Timer::after(Duration::from_secs(60)).await;
            }
        })
        .detach();
    let late = cx.background_executor().timer(Duration::from_millis(400));
    let first = futures_lite::future::or(async { drives.recv().await.ok() }, async {
        late.await;
        None
    })
    .await;
    if let Some(first) = first {
        let _ = cx.update(|cx| cx.set_global(Drives(first)));
    }
    cx.spawn(async move |cx| {
        while let Ok(now) = drives.recv().await {
            let set = cx.update(|cx| {
                if cx.global::<Drives>().0 != now {
                    cx.set_global(Drives(now));
                }
            });
            if set.is_err() {
                return;
            }
        }
    })
    .detach();
}

async fn answer_all(cx: &mut AsyncApp) -> zbus::Result<()> {
    let connection = zbus::Connection::session().await?;
    let requests = service::serve(&connection).await?;
    let types = cx
        .background_executor()
        .spawn(async { Arc::new(Types::system()) })
        .await;
    follow_drives(cx).await;
    loop {
        let idle = cx.background_executor().timer(IDLE);
        let asked = futures_lite::future::or(async { requests.recv().await.ok() }, async {
            idle.await;
            None
        })
        .await;
        let Some(asked) = asked else {
            let busy = cx.update(|cx| !cx.windows().is_empty()).unwrap_or(false);
            if busy {
                continue;
            }
            // Its name goes first: from then on a request starts another.
            // One that came just before is still answered.
            connection.release_name(service::NAME).await?;
            match requests.try_recv() {
                Ok(asked) => {
                    connection.request_name(service::NAME).await?;
                    show(asked, &types, cx).await;
                    continue;
                }
                Err(_) => return Ok(()),
            }
        };
        show(asked, &types, cx).await;
    }
}

async fn show(asked: Asked, types: &Arc<Types>, cx: &mut AsyncApp) {
    let (types, ask) = (types.clone(), asked.ask.clone());
    // The desktop may have changed its colours since the last one.
    let (setup, (scheme, accent)) = cx
        .background_executor()
        .spawn(async move { (Setup::read(types, &ask), crate::startup_appearance()) })
        .await;
    let opened = cx.update(|cx| {
        let light = scheme != ashpd::desktop::settings::ColorScheme::PreferDark;
        crate::design::set_scheme(light, accent.unwrap_or(crate::design::DEFAULT_ACCENT), cx);
        open(asked, setup, cx).map(drop)
    });
    // Its request, dropped with it, is told it was cancelled.
    if let Ok(Err(error)) = opened {
        eprintln!("Couldn't open the file picker: {error}");
    }
}

#[cfg(all(test, feature = "ui-tests"))]
mod ui_tests;

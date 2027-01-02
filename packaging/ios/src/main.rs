//! The iOS entry point shares Jellyfiche's drawing code and browser model.
#[path = "../../../src/app_info.rs"]
mod app_info;
#[allow(dead_code, unused_imports)]
#[path = "../../../src/design.rs"]
mod design;
#[allow(dead_code)]
#[path = "../../../src/fields.rs"]
mod fields;
mod media;
mod panels;
#[path = "../../../src/phone.rs"]
mod phone;
mod playback;
mod preview;
#[path = "../../../src/settings_page.rs"]
mod settings_page;
use jellyfiche_core::{file_types, names::label};
use preview::Cmd;
use quick::quick_text;
use skaera::widgets::motion;
#[allow(dead_code)]
#[path = "../../../src/quick/mod.rs"]
mod quick;
mod storage;
mod view;

use anyhow::{Context as _, Result, ensure};
use jellyfiche_core::{
    names,
    navigation::{History, Navigation, Visit},
};
use jellyfiche_ios::{Library, Place};
use skaera::ios::{files, media as photos};
use skaera::widgets::{ScrollBar, Style, TextInput};
use skaera::{
    App, Application, Context, Entity, PathPromptOptions, Subscription, UniformListScrollHandle,
    WindowOptions, prelude::*,
};
use std::{fs, path::PathBuf, rc::Rc};
use storage::{Listing, Source};

#[derive(Clone)]
enum Edit {
    Create,
    Rename(Place),
    Delete(Place, u64),
}

struct Browser {
    library: Library,
    state: PathBuf,
    folder: Option<Place>,
    parents: History<UniformListScrollHandle, Option<Place>>,
    // Only retain a few adjacent pages for interactive swipe previews.
    adjacent: std::collections::VecDeque<(Place, Rc<Listing>)>,
    swipe: skaera::widgets::navigation::SwipeState,
    tab_turns: u32,
    rest_search: Entity<TextInput>,
    panels: panels::Panels,
    browse_scroll: view::Scroll,
    other_scroll: UniformListScrollHandle,
    listing: Option<Rc<Listing>>,
    recent: bool,
    search: Entity<TextInput>,
    field: Entity<TextInput>,
    edit: Option<Edit>,
    selected: Option<view::FileMenu>,
    clipboard: Option<(Place, bool)>,
    scroll: UniformListScrollHandle,
    bar: ScrollBar,
    busy: bool,
    message: Option<String>,
    _watch: Subscription,
    quick: Option<Entity<quick::QuickView>>,
    previews: preview::Session,
    frames: preview::Frames,
    keyboard: bool,
    fingered: bool,
    phone: bool,
    touch: bool,
    ring: skaera::widgets::focus::Ring,
    menu_buttons:
        std::cell::RefCell<std::collections::HashMap<&'static str, skaera::Bounds<skaera::Pixels>>>,
}

impl Browser {
    fn new(cx: &mut Context<Self>) -> Self {
        let state = files::application_support()
            .expect("iOS app support")
            .join("Browser.json");
        let result = Library::load(&state);
        let (library, message) = match result {
            Ok(lib) => (lib, None),
            Err(e) => (
                Library::default(),
                Some(format!("Could not open saved locations. {e}")),
            ),
        };
        let search = cx.new(|cx| TextInput::new("", "Search", cx));
        let watch = cx.subscribe(&search, |s, _, e: &skaera::widgets::TextInputEvent, cx| {
            if *e == skaera::widgets::TextInputEvent::Changed {
                s.scroll = Default::default();
                cx.notify()
            }
        });
        Self {
            library,
            state,
            search,
            _watch: watch,
            field: cx.new(|cx| TextInput::new("", "Name", cx)),
            folder: None,
            parents: Default::default(),
            adjacent: Default::default(),
            swipe: Default::default(),
            tab_turns: 0,
            rest_search: cx.new(|cx| TextInput::new("", "Search", cx)),
            panels: panels::Panels::new(cx),
            browse_scroll: Default::default(),
            other_scroll: Default::default(),
            listing: None,
            recent: false,
            edit: None,
            selected: None,
            clipboard: None,
            scroll: Default::default(),
            bar: Default::default(),
            busy: false,
            message,
            quick: None,
            frames: Default::default(),
            previews: Default::default(),
            keyboard: false,
            fingered: true,
            phone: true,
            touch: true,
            ring: Default::default(),
            menu_buttons: Default::default(),
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.library.save(&self.state) {
            self.message = Some(format!("Could not save locations. {e}"))
        }
    }

    fn clear_search(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |f, cx| f.set_text("", cx));
        self.scroll = Default::default();
    }

    fn run<T: 'static>(
        &mut self,
        cx: &mut Context<Self>,
        job: impl Future<Output = Result<T>> + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) -> Result<()> + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |s, cx| {
                s.busy = false;
                if let Err(err) = result.and_then(|value| done(s, value, cx)) {
                    // A rejected provider request must release a completed
                    // swipe, leaving the still-current page interactive.
                    s.swipe = Default::default();
                    s.message = Some(format!("{err:#}"));
                }
                cx.notify()
            });
        })
        .detach();
    }

    fn navigate(&mut self, to: Place, direction: Navigation, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let source = Source::new(&to, &self.library);
        let hidden = self.library.hidden;
        let (sort, reversed) = (self.library.sort, self.library.reversed);
        let job =
            cx.background_spawn(async move { storage::list(source?, hidden, sort, reversed) });
        self.run(cx, job, move |s, mut listing, cx| {
            if let Some(bytes) = listing.renewal.take()
                && let Some(g) = s.library.grants.iter_mut().find(|g| g.id == to.root)
            {
                g.bookmark = bytes;
                s.save();
            }
            s.arrive(Some(to), Some(Rc::new(listing)), direction, cx);
            #[cfg(target_abi = "sim")]
            if let Some(name) =
                std::env::args().find_map(|a| a.strip_prefix("--preview=").map(str::to_owned))
            {
                let files = s.visible(cx).context("Missing preview folder")?;
                let at = files.position(&name).context("Missing preview file")?;
                s.open(files, at, cx);
            }
            Ok(())
        })
    }

    #[cfg(target_abi = "sim")]
    fn check_flight(&mut self, window: skaera::AnyWindowHandle, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut before = None;
            for step in 0..3 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if step == 0 {
                        2500
                    } else {
                        1400
                    }))
                    .await;
                cx.update_window(window, |_, w, cx| {
                    this.update(cx, |s, cx| {
                        let files = s.visible(cx).unwrap();
                        let at = files.position("Jellyfiche.png").unwrap();
                        let place = files.item(at).unwrap().0;
                        let image = s
                            .frames
                            .borrow()
                            .get(&place)
                            .and_then(|f| f.image.clone())
                            .expect("Visible thumbnail");
                        if let Some(old) = &before {
                            assert!(
                                std::sync::Arc::ptr_eq(old, &image),
                                "Thumbnail was reloaded"
                            );
                        }
                        match step {
                            0 => {
                                before = Some(image);
                                s.open(files, at, cx);
                            }
                            1 => {
                                assert!(s.preview_origin().is_some());
                                assert!(!s.quick.as_ref().unwrap().read(cx).is_opening());
                                s.dispatch(Cmd::Close, w, cx);
                            }
                            _ => {
                                assert!(s.quick.as_ref().is_none_or(|v| v.read(cx).is_gone()));
                                eprintln!("Thumbnail survived Quick Look");
                            }
                        }
                    })
                    .unwrap()
                })
                .unwrap();
            }
        })
        .detach();
    }

    #[cfg(target_abi = "sim")]
    fn check_navigation(&mut self, window: skaera::AnyWindowHandle, cx: &mut Context<Self>) {
        // Exercise hit testing on the initial phone layout before testing history.
        // Send the same input sequence as a short tap in skaera-ios.
        use skaera::{
            PlatformInput, Point, ScrollDelta, ScrollWheelEvent, TouchPhase,
            platform::touch::{self, Gesture},
            point, px,
        };
        use std::{cell::RefCell, time::Instant};
        // Run as a separate simulator launch so preview fixtures stay independent.
        cx.spawn(async move |this, cx| {
            for step in 0..=6 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(if step == 0 {
                        1800
                    } else {
                        600
                    }))
                    .await;
                if step < 3 {
                    cx.update_window(window, |_, w, cx| {
                        let size = w.viewport_size();
                        // The floating pill is 56pt high and 28pt above the physical edge.
                        let center = size.height + w.kept_below() - px(56.);
                        let position = match step {
                            0 => point(size.width * 0.28, center),
                            1 => point(size.width * 0.72, center),
                            _ => point(size.width * 0.5, px(178.)),
                        };
                        let mut finger = touch::Touch::default();
                        let now = Instant::now();
                        assert!(finger.down(0, position, now));
                        let started = w.dispatch_event(
                            PlatformInput::ScrollWheel(ScrollWheelEvent {
                                position,
                                delta: ScrollDelta::Pixels(Point::default()),
                                modifiers: Default::default(),
                                touch_phase: TouchPhase::Started,
                            }),
                            cx,
                        );
                        assert!(!started.default_prevented, "tap {step} caught at rest");
                        eprintln!(
                            "Tap {step} at {position:?} in {size:?}, slide target {}",
                            w.handles_slide(position)
                        );
                        let dispatch = RefCell::new(|input| w.dispatch_event(input, cx));
                        let send = |gesture| {
                            touch::give(gesture, Default::default(), |input| {
                                (dispatch.borrow_mut())(input)
                            })
                        };
                        let down = Gesture::Touch { position };
                        finger.answered(down, send(down));
                        send(
                            finger
                                .up(0, now + std::time::Duration::from_millis(45))
                                .unwrap(),
                        );
                    })
                    .expect("Dispatch tap");
                }
                this.update(cx, |s, cx| {
                    assert!(
                        (step == 2 || !s.busy) && s.message.is_none(),
                        "navigation step {step}: {:?}",
                        s.message
                    );
                    match step {
                        0 => assert!(s.recent, "Recent tap"),
                        1 => {
                            assert!(!s.recent, "Browse tap");
                        }
                        2 => {
                            assert_eq!(s.tab_turns, 2);
                            assert!(s.busy || s.folder.is_some(), "Location tap");
                        }
                        3 => {
                            assert!(s.listing.is_some());
                            s.travel(false, cx)
                        }
                        4 => {
                            assert!(s.folder.is_none());
                            s.travel(true, cx)
                        }
                        5 => {
                            assert_eq!(s.folder, Some(Place::default()));
                            s.refresh(cx)
                        }
                        _ => {
                            assert_eq!(s.tab_turns, 2);
                            assert_eq!((s.parents.back_len(), s.parents.forward_len()), (1, 0));
                            eprintln!("Navigation round trip complete");
                        }
                    }
                })
                .expect("Navigation window");
            }
        })
        .detach();
    }

    fn tab(&mut self, recent: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if recent != self.recent {
            self.recent = recent;
            self.tab_turns = self.tab_turns.wrapping_add(1);
            self.search.update(cx, |field, cx| field.set_text("", cx));
            std::mem::swap(&mut self.scroll, &mut self.other_scroll);
        } else if !recent && self.folder.is_some() {
            self.parents = Default::default();
            self.adjacent.clear();
            self.folder = None;
            self.listing = None;
            self.clear_search(cx);
        }
        cx.notify();
    }

    // Commit only after the provider accepted the destination. Failed
    // navigation and refreshes must not consume or branch the history.
    fn arrive(
        &mut self,
        to: Option<Place>,
        listing: Option<Rc<Listing>>,
        direction: Navigation,
        cx: &mut Context<Self>,
    ) {
        if self.recent && self.folder != to {
            self.tab(false, cx);
        }
        if self.folder != to {
            let restore = match direction {
                Navigation::Back => self.parents.take_back(),
                Navigation::Forward => self.parents.take_forward(),
                Navigation::Open => None,
            };
            if let (Some(p), Some(old)) = (&self.folder, self.listing.take()) {
                self.adjacent.retain(|(place, _)| place != p);
                self.adjacent.push_front((p.clone(), old));
                self.adjacent.truncate(4);
            }
            self.parents.record(
                Visit {
                    location: self.folder.take(),
                    restore: self.scroll.clone(),
                },
                direction,
            );
            self.clear_search(cx);
            if let Some(restore) = restore {
                self.scroll = restore.restore;
            }
            self.folder = to;
        }
        self.listing = listing;
        cx.notify();
    }

    fn travel(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.busy || self.recent {
            return;
        }
        let (visit, dir) = if forward {
            (self.parents.next(), Navigation::Forward)
        } else {
            (self.parents.previous(), Navigation::Back)
        };
        if let Some(visit) = visit {
            match visit.location.clone() {
                Some(target) => self.navigate(target, dir, cx),
                None => self.arrive(None, None, dir, cx),
            }
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.folder.clone() {
            self.navigate(p, Navigation::Open, cx)
        }
        cx.notify()
    }

    fn add(&mut self, expected: Option<&'static str>, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        self.run(
            cx,
            async move {
                let folders = if expected.is_some() {
                    files::choose_folder().await?.into_iter().collect()
                } else {
                    files::choose_folders().await?
                };
                executor
                    .spawn(async move {
                        folders
                            .into_iter()
                            .map(|grant| {
                                let path = grant.path()?;
                                let name = names::label(
                                    path.file_name().context("Choose a named folder")?,
                                );
                                if let Some(expected) = expected {
                                    jellyfiche_ios::check_selection(expected, &name)?;
                                }
                                Ok((name, grant.bookmark()?))
                            })
                            .collect::<Result<Vec<_>>>()
                    })
                    .await
            },
            |s, folders, cx| {
                if !folders.is_empty() {
                    let open = s.library.add_locations(folders);
                    s.save();
                    if let Some(p) = open {
                        s.navigate(p, Navigation::Open, cx);
                    }
                }
                Ok(())
            },
        )
    }

    fn import(&mut self, photos: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let to = if self.recent {
            Place::default()
        } else {
            self.folder.clone().unwrap_or_default()
        };
        let place = Source::new(&to, &self.library);
        let executor = cx.background_executor().clone();
        let prompt = (!photos).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: None,
            })
        });
        self.run(
            cx,
            async move {
                let destination = executor.spawn(async move { place?.resolve() }).await?;
                let mut imported = Vec::new();
                if let Some(prompt) = prompt {
                    let picked = prompt.await??.unwrap_or_default();
                    imported = executor
                        .spawn(async move {
                            picked
                                .into_iter()
                                .map(|p| storage::import(&p, &destination.path))
                                .collect::<Result<Vec<_>>>()
                        })
                        .await?;
                } else {
                    for item in photos::pick_photos().await? {
                        let dir = destination.path.clone();
                        imported.push(item.read(move |p| storage::import(p, &dir)).await?);
                    }
                }
                Ok(imported)
            },
            move |s, items, cx| {
                if !items.is_empty() {
                    for path in items {
                        if let Some(name) = path.file_name() {
                            s.library.opened(to.child(name)?)
                        }
                    }
                    s.save();
                    s.navigate(to, Navigation::Open, cx);
                }
                Ok(())
            },
        )
    }

    fn begin(&mut self, edit: Edit, cx: &mut Context<Self>) {
        let name = match &edit {
            Edit::Rename(p) => p.name(),
            _ => String::new(),
        };
        self.field.update(cx, |f, cx| {
            f.set_text(name, cx);
            f.select_all(cx)
        });
        self.edit = Some(edit);
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) -> Result<()> {
        ensure!(!self.busy, "Wait for the current operation to finish");
        let Some(edit) = self.edit.take() else {
            return Ok(());
        };
        let name = self.field.read(cx).text().to_owned();
        match edit {
            Edit::Create => {
                let folder = Source::new(
                    self.folder.as_ref().context("Choose a folder")?,
                    &self.library,
                )?;
                let job = cx.background_spawn(async move { storage::create(folder, name) });
                self.run(cx, job, |s, _, cx| {
                    s.refresh(cx);
                    Ok(())
                })
            }
            Edit::Delete(p, inode) => {
                let file = Source::new(&p, &self.library)?;
                let job = cx.background_spawn(async move { storage::delete(file, inode) });
                self.run(cx, job, move |s, _, cx| {
                    s.library.relocate(&p, None);
                    s.save();
                    s.refresh(cx);
                    Ok(())
                })
            }
            Edit::Rename(p) => {
                let to = p.parent().context("Choose a file")?.child(name.as_ref())?;
                if to != p {
                    self.transfer(p, to, true, cx)?
                }
            }
        }
        Ok(())
    }
    fn paste(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let (p, moving) = self.clipboard.clone().context("Select a file first")?;
        let to = self
            .folder
            .as_ref()
            .context("Choose a destination")?
            .child(p.relative.file_name().context("Missing name")?)?;
        self.transfer(p, to, moving, cx)
    }
    fn transfer(
        &mut self,
        p: Place,
        to: Place,
        moving: bool,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        ensure!(p != to, "Choose a different folder");
        let src = Source::new(&p, &self.library)?;
        let dst = Source::new(&to, &self.library)?;
        let job = cx.background_spawn(async move { storage::paste(src, dst, moving) });
        self.run(cx, job, move |s, _, cx| {
            if moving {
                s.library.relocate(&p, Some(&to));
                s.save();
            }
            s.clipboard = None;
            s.refresh(cx);
            Ok(())
        });
        Ok(())
    }
}

fn main() {
    skaera::sandbox::dispatch();
    Application::new()
        .with_assets(design::Assets)
        .run(|cx: &mut App| {
            skaera::widgets::init(cx, skaera::widgets::Desktop::read());
            fields::sync_style(cx);
            if let Ok(dir) = files::application_support() {
                let _ = fs::create_dir_all(dir);
            }
            cx.open_window(WindowOptions::default(), |_window, cx| {
                cx.new(|cx| {
                    let mut browser = Browser::new(cx);
                    #[cfg(target_abi = "sim")]
                    if std::env::args().any(|s| s == "--recent") {
                        browser.recent = true;
                    }
                    #[cfg(target_abi = "sim")]
                    for (flag, panel) in [
                        ("--about", panels::Panel::About),
                        ("--settings", panels::Panel::Settings),
                        ("--privacy", panels::Panel::Settings),
                    ] {
                        if std::env::args().any(|s| s == flag) {
                            browser.show_panel(panel, cx);
                            if flag == "--privacy" {
                                browser.panels.shown = 1;
                            }
                        }
                    }
                    #[cfg(target_abi = "sim")]
                    if std::env::args().any(|s| s == "--navigation") {
                        browser.check_navigation(_window.window_handle(), cx);
                    }
                    #[cfg(target_abi = "sim")]
                    if std::env::args().any(|s| s == "--flight") {
                        browser.check_flight(_window.window_handle(), cx);
                        browser.navigate(Place::default(), Navigation::Open, cx)
                    }
                    if cfg!(target_abi = "sim")
                        && std::env::args()
                            .any(|s| s == "--documents" || s.starts_with("--preview="))
                    {
                        #[cfg(target_abi = "sim")]
                        if std::env::args().any(|s| s == "--documents") {
                            storage::smoke().expect("File operations");
                        }
                        browser.navigate(Place::default(), Navigation::Open, cx)
                    }
                    browser
                })
            })
            .expect("Open Jellyfiche");
        });
}

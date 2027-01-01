//! The iOS entry point shares Jellyfiche's drawing code and browser model.
#[allow(dead_code, unused_imports)]
#[path = "../../../src/design.rs"]
mod design;
#[allow(dead_code)]
#[path = "../../../src/fields.rs"]
mod fields;
mod media;
#[path = "../../../src/phone.rs"]
mod phone;
mod playback;
mod preview;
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
    parents: History<(), Place>,
    listing: Option<Rc<Listing>>,
    recent: bool,
    search: Entity<TextInput>,
    field: Entity<TextInput>,
    edit: Option<Edit>,
    selected: Option<(Place, u64)>,
    clipboard: Option<(Place, bool)>,
    scroll: UniformListScrollHandle,
    bar: ScrollBar,
    busy: bool,
    message: Option<String>,
    _watch: Subscription,
    quick: Option<Entity<quick::QuickView>>,
    previews: preview::Session,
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
                    s.message = Some(format!("{err:#}"));
                }
                cx.notify()
            });
        })
        .detach();
    }

    fn navigate(&mut self, to: Place, back: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let source = Source::new(&to, &self.library);
        let hidden = self.library.hidden;
        let job = cx.background_spawn(async move { storage::list(source?, hidden) });
        self.run(cx, job, move |s, mut listing, cx| {
            if let Some(bytes) = listing.grant.renewal.take()
                && let Some(g) = s.library.grants.iter_mut().find(|g| g.id == to.root)
            {
                g.bookmark = bytes;
                s.save();
            }
            if back {
                s.parents.take_back();
            } else if let Some(current) = s.folder.as_ref().filter(|p| **p != to) {
                s.parents.record(
                    Visit {
                        location: current.clone(),
                        restore: (),
                    },
                    Navigation::Open,
                );
            }
            if s.folder.as_ref() != Some(&to) || s.recent {
                s.clear_search(cx)
            }
            s.recent = false;
            s.folder = Some(to);
            s.listing = Some(Rc::new(listing));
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

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if let Some(parent) = self.parents.previous().map(|v| v.location.clone()) {
            self.navigate(parent, true, cx);
        } else {
            self.folder = None;
            self.listing = None;
            self.clear_search(cx);
            cx.notify();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.folder.clone() {
            self.navigate(p, false, cx)
        }
        cx.notify()
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        self.run(
            cx,
            async move {
                let Some(grant) = files::choose_folder().await? else {
                    return Ok(None);
                };
                executor
                    .spawn(async move {
                        let path = grant.path()?;
                        let name = names::label(path.file_name().context("Choose a named folder")?);
                        let bookmark = grant.bookmark()?;
                        Ok(Some((name, bookmark)))
                    })
                    .await
            },
            |s, picked, cx| {
                if let Some((name, bookmark)) = picked {
                    let p = s.library.add(name, bookmark);
                    s.save();
                    s.navigate(p, false, cx);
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
                    s.navigate(to, false, cx);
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
            cx.open_window(WindowOptions::default(), |_, cx| {
                cx.new(|cx| {
                    let mut browser = Browser::new(cx);
                    #[cfg(target_abi = "sim")]
                    if std::env::args().any(|s| s == "--recent") {
                        browser.recent = true;
                    }
                    if cfg!(target_abi = "sim")
                        && std::env::args()
                            .any(|s| s == "--documents" || s.starts_with("--preview="))
                    {
                        #[cfg(target_abi = "sim")]
                        if std::env::args().any(|s| s == "--documents") {
                            storage::smoke().expect("File operations");
                        }
                        browser.navigate(Place::default(), false, cx)
                    }
                    browser
                })
            })
            .expect("Open Jellyfiche");
        });
}

//! Quick Look owns every preview, regardless of which location supplied the file.
use super::*;
mod find;
use crate::playback::{self, Playback};
use jellyfiche_core::file_types;
use skaera::widgets::SearchEntry;
use skaera::widgets::{
    Button, ButtonRole, ButtonSize, Menu, MenuButton, MenuItem, Pager, PagerState,
    motion::Phase,
    picture::{PictureView, Swipe},
};
use skaera::{Div, ListAlignment, ListState, ObjectFit, Window, div, img, list, px, rgb};
#[path = "../../../src/quick/glass.rs"]
mod surface;
pub(super) use surface::glass;
#[allow(dead_code)]
#[path = "../../../src/quick/text.rs"]
mod text;

pub fn supported(key: &str) -> bool {
    matches!(key, "JPEG" | "JPG" | "PNG" | "WEBP" | "GIF" | "JXL")
}

enum Content {
    Picture(PathBuf),
    Text(std::sync::Arc<text::Lines>),
    Media(PathBuf),
    Other,
}
struct Page {
    content: Content,
    number: usize,
    count: usize,
    _temp: tempfile::TempDir,
}

fn prepare(source: Source, number: usize) -> Result<Page> {
    let (temp, path) = storage::preview(source)?;
    let key = file_types::type_key(path.file_name().context("No name")?);
    let mut count = 1;
    let content = match file_types::icon(&key) {
        "video" | "music" => Content::Media(path),
        "image" if supported(&key) => Content::Picture(path),
        _ if key == "PDF" || file_types::icon(&key) == "image" => {
            let output = temp.path().join("rendered.png");
            count = playback::render_page(
                &path,
                &output,
                if key == "PDF" { number as isize } else { -1 },
            )?;
            Content::Picture(output)
        }
        _ => match text::quick_text(&path) {
            Ok((value, cut)) => Content::Text(std::sync::Arc::new(text::Lines::new(&value, cut))),
            Err(_) => Content::Other,
        },
    };
    Ok(Page {
        content,
        number,
        count,
        _temp: temp,
    })
}

#[derive(Default)]
pub struct Viewer {
    pending: Option<(usize, usize)>,
    lines: Option<ListState>,
    find: Option<find::Find>,
    player: Option<Playback>,
    recent: bool,
    pager: PagerState,
    positions: std::collections::HashMap<usize, (f64, bool)>,
    items: Vec<Place>,
    at: usize,
    page: Option<Page>,
    viewer: PictureView,
}
impl Browser {
    pub fn player(&mut self) -> Option<&mut Playback> {
        self.quick.as_mut()?.player.as_mut()
    }
    pub fn open(&mut self, p: Place, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let query = self.search.read(cx).text().to_lowercase();
        let items: Vec<_> = if self.recent {
            self.library
                .recent
                .iter()
                .filter(|p| p.name().to_lowercase().contains(&query))
                .cloned()
                .collect()
        } else if let (Some(folder), Some(list)) = (&self.folder, &self.listing) {
            list.entries
                .iter()
                .filter(|e| {
                    !e.directory
                        && !e.link
                        && (query.is_empty() || names::matches_query(&e.name, &query))
                })
                .filter_map(|e| folder.child(&e.name).ok())
                .collect()
        } else {
            vec![p.clone()]
        };
        let Some(at) = items.iter().position(|v| v == &p) else {
            return;
        };
        self.quick = Some(Viewer {
            recent: self.recent,
            items,
            at,
            ..Default::default()
        });
        self.jump(at, 0, cx)
    }
    fn jump(&mut self, i: usize, number: usize, cx: &mut Context<Self>) {
        let Some(q) = self.quick.as_mut() else { return };
        if self.busy {
            if i < q.items.len() {
                q.pending = Some((i, number))
            }
            return;
        }
        let Some(p) = q.items.get(i).cloned() else {
            return;
        };
        if let Some(player) = &q.player {
            q.positions.insert(q.at, player.position());
        }
        q.at = i;
        q.lines = None;
        q.find = None;
        q.player = None;
        q.page = None;
        q.viewer.change();
        let source = Source::new(&p, &self.library);
        let job =
            cx.background_spawn(async move { Ok(source.and_then(|src| prepare(src, number))) });
        self.run(cx, job, move |s, result, cx| {
            let Some(q) = s.quick.as_mut() else {
                return Ok(());
            };
            if let Some((next, n)) = q.pending.take()
                && (next, n) != (i, number)
            {
                s.jump(next, n, cx);
                return Ok(());
            }
            let page = match result {
                Ok(v) => v,
                Err(e) => {
                    s.quick = None;
                    return Err(e);
                }
            };
            if let Content::Media(path) = &page.content {
                q.player = Playback::new(path, q.positions.get(&i).copied()).ok();
            }
            q.page = Some(page);
            s.library.opened(p);
            s.save();
            Ok(())
        })
    }
}

impl Viewer {
    pub fn render(&mut self, w: &mut Window, cx: &mut Context<Browser>) -> Div {
        let at = self.at;
        let place = &self.items[at];
        let style = &surface::dark(cx);
        let mut page = div()
            .relative()
            .size_full()
            .bg(rgb(0))
            .text_color(rgb(0xffffff))
            .font_family(style.font.clone())
            .flex()
            .items_center()
            .justify_center();
        let mut controls = 1.;
        let mut overlay = None;
        let mut pdf = None;
        let mut text_file = false;
        if let Some(active) = &mut self.page {
            match &mut active.content {
                Content::Picture(path) => {
                    controls = self
                        .viewer
                        .frame(Phase::SHOWN, None, None, [0., 0.], w, cx)
                        .controls;
                    let owner = cx.entity().downgrade();
                    page = page.child(
                        self.viewer
                            .immersive_surface(
                                img(path.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .decode_size(w.viewport_size())
                                    .with_fallback(|| {
                                        div()
                                            .flex()
                                            .size_full()
                                            .justify_center()
                                            .items_center()
                                            .child("Cannot load picture")
                                            .into_any_element()
                                    }),
                                move |swipe, _, cx| {
                                    let _ = owner.update(cx, |s, cx| match swipe {
                                        Swipe::Dismiss => {
                                            s.quick = None;
                                            cx.notify()
                                        }
                                        _ => {} // The horizontal pager owns file changes.
                                    });
                                },
                            )
                            .absolute()
                            .size_full(),
                    );
                    if active.count > 1 {
                        let n = active.number;
                        let count = active.count;
                        let turn = |id, icon, label, i: usize| {
                            Button::new(id)
                                .size(ButtonSize::Icon)
                                .icon(icon)
                                .label(label)
                                .touch(true)
                                .flat()
                                .on_click(cx.listener(move |s, _, _, cx| s.jump(at, i, cx)))
                                .build(style)
                        };
                        pdf = Some(
                            glass(24.)
                                .absolute()
                                .bottom(px(16.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .opacity(controls)
                                .child(turn(
                                    "prev",
                                    "go-previous",
                                    "Previous page",
                                    n.saturating_sub(1),
                                ))
                                .child(format!("{} / {count}", n + 1))
                                .child(turn(
                                    "next",
                                    "go-next",
                                    "Next page",
                                    (n + 1).min(count - 1),
                                )),
                        );
                    }
                }
                Content::Media(_) if self.player.is_some() => {
                    let player = self.player.as_mut().unwrap();
                    let frame = player.frame(w);
                    if player.video() {
                        controls = self
                            .viewer
                            .frame(Phase::SHOWN, None, None, [0., 0.], w, cx)
                            .controls;
                        let owner = cx.entity().downgrade();
                        page = page.child(
                            self.viewer
                                .immersive_surface(frame, move |swipe, _, cx| {
                                    if swipe == Swipe::Dismiss {
                                        let _ = owner.update(cx, |s, cx| {
                                            s.quick = None;
                                            cx.notify()
                                        });
                                    }
                                })
                                .absolute()
                                .size_full(),
                        );
                    } else {
                        page = page.child(frame)
                    }
                    if controls > 0. {
                        overlay = Some(player.controls(w, style, cx).opacity(controls));
                    }
                }
                Content::Text(lines) => {
                    text_file = true;
                    let lines = lines.clone();
                    let highlights = self.find.as_ref().map(|f| (f.matches.clone(), f.selected));
                    let accent = style.accent;
                    let state = self.lines.get_or_insert_with(|| {
                        ListState::new(
                            lines.count() + usize::from(lines.cut),
                            ListAlignment::Top,
                            px(500.),
                        )
                    });
                    page = page.child(
                        div().absolute().top(px(64.)).bottom_0().w_full().child(
                            list(state.clone(), move |i, _, _| {
                                let block = if i < lines.count() {
                                    lines.block(i)
                                } else {
                                    "Preview truncated".into()
                                };
                                div()
                                    .w_full()
                                    .px(px(16.))
                                    .line_height(px(22.))
                                    .child(find::highlight(block, i, &highlights, accent))
                                    .into_any_element()
                            })
                            .size_full(),
                        ),
                    );
                }
                _ => page = page.child("No preview available"),
            }
        } else {
            page = page.child("Opening…")
        }
        let width = f32::from(w.viewport_size().width);
        self.pager.ends(Some(at), Some(self.items.len() - 1 - at));
        if !self.viewer.zoomed() {
            let owner = cx.entity().downgrade();
            let mut pager = Pager::new("quick-pager", &self.pager)
                .page(0, page)
                .on_turn(move |by, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if let Some(q) = &s.quick {
                            if let Some(i) = q.at.checked_add_signed(*by as isize) {
                                s.jump(i, 0, cx)
                            }
                        }
                    });
                });
            if self.pager.is_moving() {
                for by in [-1i32, 1] {
                    let Some(item) = at
                        .checked_add_signed(by as isize)
                        .and_then(|i| self.items.get(i))
                    else {
                        continue;
                    };
                    // A provider may need to download its data. Only open it once the swipe lands.
                    let key = file_types::type_key(item.name().as_ref());
                    let neighbour = div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(12.))
                        .child(design::icon(file_types::icon(&key), 44.))
                        .child(item.name());
                    pager = pager.page(by, neighbour);
                }
            }
            page = div()
                .relative()
                .size_full()
                .flex()
                .justify_center()
                .bg(rgb(0))
                .text_color(rgb(0xffffff))
                .font_family(style.font.clone())
                .child(pager.build(w));
        } else {
            self.pager.rest()
        }
        page = page.children(overlay).children(pdf);
        if controls > 0. {
            let owner = cx.entity().downgrade();
            let p = place.clone();
            let mut menu = Menu::new();
            for (id, label) in [
                ("copy", "Copy"),
                ("move", "Move"),
                ("rename", "Rename"),
                ("delete", "Delete"),
            ] {
                if id != "copy" && self.recent {
                    continue;
                }
                let owner = owner.clone();
                let p = p.clone();
                menu = menu.item(MenuItem::new(id, label).on_activate(move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.busy {
                            return;
                        }
                        let inode = s
                            .listing
                            .as_ref()
                            .and_then(|l| {
                                l.entries
                                    .iter()
                                    .find(|e| Some(e.name.as_os_str()) == p.relative.file_name())
                            })
                            .map(|e| e.inode);
                        s.quick = None;
                        match id {
                            "copy" | "move" => s.clipboard = Some((p.clone(), id == "move")),
                            "rename" => s.begin(Edit::Rename(p.clone()), cx),
                            "delete" => {
                                if let Some(ino) = inode {
                                    s.begin(Edit::Delete(p.clone(), ino), cx)
                                }
                            }
                            _ => {}
                        }
                        cx.notify()
                    });
                }));
            }
            let name = names::label(file_types::stem(
                place.relative.file_name().unwrap_or_default(),
            ));
            let title = surface::title(w, width, name, None);
            let named = MenuButton::new("quick-name")
                .label(title)
                .role(ButtonRole::Flat)
                .pill()
                .touch(true)
                .menu(menu)
                .build(style, w, cx)
                .h(px(42.));
            let finding = self.find.is_some();
            let close = Button::new("quick-close")
                .flat()
                .circular()
                .pill()
                .size(ButtonSize::Large)
                .icon("window-close")
                .label(if finding { "Close find" } else { "Close" })
                .on_click(cx.listener(|s, _, _, cx| {
                    if let Some(q) = s.quick.as_mut()
                        && q.find.take().is_none()
                    {
                        s.quick = None;
                    }
                    cx.notify()
                }))
                .build(style)
                .size(px(42.));
            let header = div()
                .absolute()
                .top_0()
                .w_full()
                .h(px(64.))
                .flex()
                .items_center()
                .justify_center()
                .opacity(controls)
                .when(!finding, |d| {
                    d.child(glass(22.).h(px(44.)).flex().items_center().child(named))
                })
                .when(text_file && !finding, |d| {
                    d.child(
                        glass(22.)
                            .absolute()
                            .left(px(16.))
                            .size(px(44.))
                            .flex()
                            .justify_center()
                            .items_center()
                            .child(
                                Button::new("quick-find")
                                    .flat()
                                    .circular()
                                    .pill()
                                    .size(ButtonSize::Large)
                                    .icon("system-search")
                                    .label("Find")
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        if let Some(q) = s.quick.as_mut() {
                                            q.find = Some(find::Find::new(w, cx));
                                            cx.notify()
                                        }
                                    }))
                                    .build(style)
                                    .size(px(42.)),
                            ),
                    )
                })
                .when_some(self.find.as_ref(), |d, f| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(16.))
                            .right(px(70.))
                            .flex()
                            .items_center()
                            .child(div().flex_1().min_w_0().child(
                                SearchEntry::new("quick-search", f.field.clone()).build(style, cx),
                            ))
                            .child(f.turn_button(false, style, cx))
                            .child(f.turn_button(true, style, cx)),
                    )
                })
                .child(
                    glass(22.)
                        .absolute()
                        .right(px(16.))
                        .size(px(44.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(close),
                );
            page = page.child(header);
        }
        page
    }
}

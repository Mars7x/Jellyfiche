//! Quick Look owns every preview, regardless of which location supplied the file.
use super::*;
use crate::playback::{self, Playback};
use jellyfiche_core::file_types;
use skaera::widgets::{
    Button, ButtonSize,
    filmstrip::{Filmstrip, Tile},
    focus::Ring,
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
    player: Option<Playback>,
    local: Option<PathBuf>,
    items: Vec<Place>,
    at: usize,
    page: Option<Page>,
    viewer: PictureView,
    strip: Filmstrip,
    ring: Ring,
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
        let local = self
            .listing
            .as_ref()
            .filter(|_| !self.recent && p.root == 0)
            .map(|l| l.grant.path.clone());
        self.quick = Some(Viewer {
            items,
            at,
            local,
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
        q.at = i;
        q.lines = None;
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
                q.player = Playback::new(path).ok();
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
                                        Swipe::Next => s.jump(at + 1, 0, cx),
                                        Swipe::Previous => s.jump(at.saturating_sub(1), 0, cx),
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
                        page = page.child(
                            glass(24.)
                                .absolute()
                                .bottom(px(84.))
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
                    page = page.child(self.player.as_mut().unwrap().draw(w, style, cx))
                }
                Content::Text(lines) => {
                    let lines = lines.clone();
                    let state = self.lines.get_or_insert_with(|| {
                        ListState::new(
                            lines.count() + usize::from(lines.cut),
                            ListAlignment::Top,
                            px(500.),
                        )
                    });
                    page = page.child(
                        div()
                            .absolute()
                            .top(px(64.))
                            .bottom(px(80.))
                            .w_full()
                            .child(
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
                                        .child(block)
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
        if controls > 0. {
            let owner = cx.entity().downgrade();
            let strip = self.strip.build(
                self.at,
                self.items.len(),
                true,
                style,
                &self.ring,
                |i| {
                    let p = &self.items[i];
                    let key = file_types::type_key(p.name().as_ref());
                    let thumbnail = if i == at
                        && let Some(Page {
                            content: Content::Picture(path),
                            ..
                        }) = &self.page
                    {
                        img(path.clone())
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else if let Some(dir) = &self.local
                        && supported(&key)
                    {
                        img(dir.join(p.relative.file_name().unwrap()))
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        let (fill, ink) = design::fallback_colours(&key);
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(fill)
                            .child(
                                skaera::widgets::icon(file_types::icon(&key), 22.).text_color(ink),
                            )
                            .into_any_element()
                    };
                    Tile {
                        label: p.name(),
                        thumbnail,
                        duration: None,
                    }
                },
                move |i, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.quick.as_ref().is_some_and(|q| q.at != i) {
                            s.jump(i, 0, cx)
                        }
                    });
                },
                w,
                cx,
            );
            page = page
                .child(
                    surface::seen(24., controls)
                        .absolute()
                        .top(px(8.))
                        .left(px(12.))
                        .right(px(12.))
                        .opacity(controls)
                        .flex()
                        .items_center()
                        .pl(px(16.))
                        .child(design::filename_caption(place.name(), true, None, 0.))
                        .child(
                            Button::new("close-photo")
                                .size(ButtonSize::Icon)
                                .mobile_header()
                                .icon("window-close")
                                .label("Close")
                                .touch(true)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.quick = None;
                                    cx.notify()
                                }))
                                .build(style),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(8.))
                        .w_full()
                        .opacity(controls)
                        .child(strip),
                );
        }
        page
    }
}

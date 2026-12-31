//! The folder supplies order, identity, decoded images and video metadata.
//! Only visible gaps in the folder's preview cache are read, one at a time.
use super::*;
use skaera::widgets::filmstrip::{Filmstrip, Tile};

#[derive(Default)]
pub(super) struct Rail {
    pub(super) film: Filmstrip,
    files: Rc<Vec<(usize, Item)>>,
    indices: std::collections::HashMap<PathBuf, usize>,
    times: Vec<(Item, f64)>,
    previews: std::collections::VecDeque<Preview>,
    pending: Option<Task<()>>,
}
struct Preview {
    index: usize,
    image: Option<Arc<RenderImage>>,
    duration: Option<String>,
}
impl Rail {
    pub(super) fn cancel(&mut self) {
        self.pending = None;
        self.film.cancel();
    }
    pub(super) fn remember(&mut self, item: &Item, at: f64) {
        self.times.retain(|(file, _)| file != item);
        let mut file = item.clone();
        file.small = None;
        self.times.push((file, at));
    }
    pub(super) fn time(&self, item: &Item) -> Option<f64> {
        self.times
            .iter()
            .find(|(file, _)| file == item)
            .map(|(_, at)| *at)
    }
    fn selected(&self, item: &Item) -> Option<usize> {
        self.indices.get(&item.path).copied()
    }
}
impl QuickView {
    pub(crate) fn set_media(&mut self, files: Vec<(usize, Item)>) {
        if *self.rail.files != files {
            self.rail.pending = None;
            self.rail.previews.clear();
            self.rail.film.reset();
            self.rail.indices = files
                .iter()
                .enumerate()
                .map(|(i, (_, file))| (file.path.clone(), i))
                .collect();
            self.rail.files = Rc::new(files);
        }
    }
    pub(super) fn film_height(&self) -> f32 {
        if self.rail.files.len() > 1 && self.rail.selected(&self.page.item).is_some() {
            Filmstrip::height(self.phone)
        } else {
            0.
        }
    }
    pub(super) fn film_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let files = self.rail.files.clone();
        let order = files.clone();
        let selected = self.rail.selected(&self.page.item).unwrap();
        let browser = self.browser.clone();
        let owner = cx.entity().downgrade();
        let mut load = None;
        let strip = self.rail.film.build(
            selected,
            files.len(),
            self.phone,
            &dark(cx),
            &self.ring,
            |i| {
                let item = &files[i].1;
                let cached = self.rail.previews.iter().find(|p| p.index == i);
                let video = item.kind() == "video";
                if cached.is_none()
                    && load.is_none()
                    && (video || item.small.is_none())
                    && !jellyfiche_core::watch::gvfs(&item.path)
                {
                    load = Some((i, item.path.clone(), video, item.small.is_none()));
                }
                let image = item
                    .small
                    .clone()
                    .or_else(|| cached.and_then(|p| p.image.clone()));
                let thumbnail = match image {
                    Some(image) => img(image)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    None => div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(item.kind(), 18.))
                        .into_any_element(),
                };
                let duration = cached.and_then(|p| p.duration.clone());
                let name = item.entry.name.to_string_lossy();
                let label = match &duration {
                    Some(time) => format!("{name}, {time}"),
                    None => name.into_owned(),
                };
                Tile {
                    label,
                    thumbnail,
                    duration,
                }
            },
            move |i, w, cx| {
                let (owner, browser, order) = (owner.clone(), browser.clone(), order.clone());
                w.defer(cx, move |w, cx| {
                    let Some(view) = owner.upgrade() else { return };
                    let Some(browser) = browser.upgrade() else {
                        return;
                    };
                    if !Rc::ptr_eq(&view.read(cx).rail.files, &order)
                        || view.read(cx).is_closing()
                        || browser.read(cx).quick.as_ref() != Some(&view)
                    {
                        return;
                    }
                    let (at, item) = &order[i];
                    browser.update(cx, |browser, cx| {
                        browser.quick_select(
                            *at,
                            item.entry.clone(),
                            if i > selected { 1 } else { -1 },
                            false,
                            w,
                            cx,
                        )
                    });
                });
            },
            w,
            cx,
        );
        if !self.is_closing()
            && self.rail.pending.is_none()
            && let Some((index, path, video, missing)) = load
        {
            self.rail.pending = Some(cx.spawn(async move |this, cx| {
                let (pixels, duration) = cx
                    .background_executor()
                    .spawn(async move {
                        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                            return (None, None);
                        }
                        let pixels = if missing && !cfg!(test) {
                            media::decode(&path, || false).ok()
                        } else {
                            None
                        };
                        let duration = if video {
                            std::fs::File::open(path)
                                .ok()
                                .and_then(|file| {
                                    jellyfiche_player::source::Source::open(Arc::new(file)).ok()
                                })
                                .filter(|source| source.length > 0)
                                .map(|source| scrub::clock(source.length as f64 / 1e9, 0., false))
                        } else {
                            None
                        };
                        (pixels, duration)
                    })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    let rail = &mut view.rail;
                    rail.pending = None;
                    if !Rc::ptr_eq(&files, &rail.files) {
                        return;
                    }
                    let image = pixels.map(|p| Arc::new(RenderImage::new([image::Frame::new(p)])));
                    rail.previews.push_front(Preview {
                        index,
                        image,
                        duration,
                    });
                    rail.previews.truncate(64);
                    cx.notify();
                });
            }));
        }
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .child(strip)
            .into_any_element()
    }
}

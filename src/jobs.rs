use crate::{
    catalog::{self, Entry},
    media,
};
use async_channel::{Receiver, Sender};
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc, Once,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};
/// The tile rendition: twice the 144 x 117 frame, for a 2x display at 100%,
/// or for a 1x display up to 200%.
pub const TILE_PIXELS: (u32, u32) = (288, 234);
/// The picture a drag shows outside the window, in pixels.
pub const DRAG_PIXELS: (u32, u32) = (192, 156);
pub const MINIATURE_EDGE: u32 = 96;
/// Sharp renditions are twice as large, for tiles shown beyond that: a 2x
/// display above 100%, up to 200%.
pub const SHARP: u32 = 2;
/// Bytes one picture may take, reserved while it decodes.
pub const fn picture_bytes(sharp: bool) -> usize {
    let s = if sharp { SHARP as usize } else { 1 };
    (crate::media::EDGE as usize * crate::media::EDGE as usize
        + TILE_PIXELS.0 as usize * TILE_PIXELS.1 as usize * s * s
        + MINIATURE_EDGE as usize * MINIATURE_EDGE as usize * s * s)
        * 4
}
pub const PREVIEW_BYTES: usize = 96 << 20;
pub struct Pictures {
    pub original: image::RgbaImage,
    pub tile: image::RgbaImage,
    pub miniature: image::RgbaImage,
    /// Renditions at the sharp size, for large tiles.
    pub sharp: bool,
    /// Whether the tile covers its frame: a picture with transparent parts
    /// fades its frame's fill out as it fades in, so what's behind shows
    /// through it at once rather than snapping in at the end.
    pub opaque: bool,
}
/// How far each item behind a dragged one peeks out, and how far under the
/// stack the pill naming the count sits, in points at the drag's size. The
/// window draws the same stack.
pub const DRAG_STACK_STEP: f32 = 8.;
pub const DRAG_LABEL_GAP: f32 = 8.;

/// A drag of several items, outside the window: `front` (the dragged
/// item's picture), up to two of `behind` at its size, dimmed toward `dim`
/// (the window's colour, `0xRRGGBB`) and up and to the right, and the pill
/// naming the count, `label`, centred under it. Padded the same on every side so `front` stays
/// centred where the compositor centres the image. `scale` is pixels per
/// point. Channels are in `front`'s order (BGRA for a drag image) and
/// straight, not premultiplied.
pub fn stack_drag_picture(
    front: &image::RgbaImage,
    behind: &[image::RgbaImage],
    label: Option<&image::RgbaImage>,
    dim: u32,
    scale: f32,
) -> image::RgbaImage {
    use image::imageops::{FilterType, resize};
    let (width, height) = front.dimensions();
    // Room for the stack's peek above and the label below, the same on
    // every side.
    let below = label.map_or(0, |l| l.height()) as f32 + DRAG_LABEL_GAP * scale;
    let pad = ((DRAG_STACK_STEP * 2. * scale).max(below)).ceil() as u32;
    let mut out = image::RgbaImage::new(width + 2 * pad, height + 2 * pad);
    // `dim` as the pictures store it: blue first.
    let dim = [(dim & 255) as u8, (dim >> 8 & 255) as u8, (dim >> 16) as u8];
    for (k, picture) in behind.iter().enumerate().take(2).rev() {
        let mut picture = if picture.dimensions() == (width, height) {
            picture.clone()
        } else {
            resize(picture, width, height, FilterType::Triangle)
        };
        for p in picture.pixels_mut() {
            for i in 0..3 {
                p.0[i] = ((p.0[i] as u16 + dim[i] as u16) / 2) as u8;
            }
        }
        let d = (DRAG_STACK_STEP * scale * (k + 1) as f32).round() as i64;
        over(&mut out, &picture, pad as i64 + d, pad as i64 - d);
    }
    over(&mut out, front, pad as i64, pad as i64);
    if let Some(label) = label {
        let x = pad as i64 + (width as i64 - label.width() as i64) / 2;
        let y = (pad + height) as i64 + (DRAG_LABEL_GAP * scale).round() as i64;
        over(&mut out, label, x, y);
    }
    out
}

/// `source` drawn over `target` with its top left at (`x`, `y`), straight
/// alpha.
fn over(target: &mut image::RgbaImage, source: &image::RgbaImage, x: i64, y: i64) {
    for (sx, sy, s) in source.enumerate_pixels() {
        let (tx, ty) = (x + sx as i64, y + sy as i64);
        if tx < 0 || ty < 0 || tx >= target.width() as i64 || ty >= target.height() as i64 {
            continue;
        }
        let t = target.get_pixel_mut(tx as u32, ty as u32);
        let (sa, ta) = (s.0[3] as f32 / 255., t.0[3] as f32 / 255.);
        let a = sa + ta * (1. - sa);
        if a <= 0. {
            continue;
        }
        for i in 0..3 {
            let c = (s.0[i] as f32 * sa + t.0[i] as f32 * ta * (1. - sa)) / a;
            t.0[i] = c.round().clamp(0., 255.) as u8;
        }
        t.0[3] = (a * 255.).round() as u8;
    }
}

/// What every file drags as: its frame as the grid draws it, at the drag
/// size and twice that for sharpness (192 x 156), opaque with the frame's
/// rounded corners. `tile` is its picture or, for an icon, its glow, with the `icon`
/// itself centred on it at the grid's 72 points; a video carries its play
/// marker. The same for every kind of file, so none drags smaller, larger or
/// see-through than another.
pub fn drag_picture(
    tile: &image::RgbaImage,
    icon: Option<&image::RgbaImage>,
    video: bool,
) -> image::RgbaImage {
    use image::imageops::{FilterType, overlay, resize};
    let k = crate::design::DRAG_PICTURE_SCALE;
    let (width, height) = DRAG_PIXELS;
    let mut out = if tile.dimensions() == (width, height) {
        tile.clone()
    } else {
        resize(tile, width, height, FilterType::Triangle)
    };
    if let Some(icon) = icon {
        let edge = (72. * k).round() as u32;
        let (w, h) = icon.dimensions();
        if w > 0 && h > 0 {
            let scale = (edge as f32 / w as f32).min(edge as f32 / h as f32);
            let (iw, ih) = (
                ((w as f32 * scale).round() as u32).clamp(1, edge),
                ((h as f32 * scale).round() as u32).clamp(1, edge),
            );
            let sized = resize(icon, iw, ih, FilterType::Lanczos3);
            overlay(
                &mut out,
                &sized,
                ((width - iw) / 2) as i64,
                ((height - ih) / 2) as i64,
            );
        }
    }
    // Coverage of a shape at a pixel, from 4 x 4 samples.
    let coverage = |x: u32, y: u32, inside: &dyn Fn(f32, f32) -> bool| {
        let mut n = 0;
        for sy in 0..4 {
            for sx in 0..4 {
                if inside(
                    x as f32 + (sx as f32 + 0.5) / 4.,
                    y as f32 + (sy as f32 + 0.5) / 4.,
                ) {
                    n += 1;
                }
            }
        }
        n as f32 / 16.
    };
    if video {
        // The grid's marker: a 40-point dark disc with a 20-point play mark.
        let (cx, cy, r) = (width as f32 / 2., height as f32 / 2., 20. * k);
        let disc = |x: f32, y: f32| (x - cx).powi(2) + (y - cy).powi(2) <= r * r;
        // Lucide's play triangle in its 24-unit box, drawn 20 points across.
        let span = 20. * k;
        let (ox, oy) = (cx - span / 2., cy - span / 2.);
        let k = span / 24.;
        let (ax, ay, bx, by, tx, ty) = (
            ox + 7.4 * k,
            oy + 4.4 * k,
            ox + 7.4 * k,
            oy + 19.6 * k,
            ox + 20.2 * k,
            oy + 12. * k,
        );
        let play = |x: f32, y: f32| {
            let side =
                |px: f32, py: f32, qx: f32, qy: f32| (qx - px) * (y - py) - (qy - py) * (x - px);
            let (d1, d2, d3) = (
                side(ax, ay, tx, ty),
                side(tx, ty, bx, by),
                side(bx, by, ax, ay),
            );
            (d1 >= 0. && d2 >= 0. && d3 >= 0.) || (d1 <= 0. && d2 <= 0. && d3 <= 0.)
        };
        for y in (cy - r - 1.) as u32..(cy + r + 2.) as u32 {
            for x in (cx - r - 1.) as u32..(cx + r + 2.) as u32 {
                let p = out.get_pixel_mut(x, y);
                let dark = coverage(x, y, &disc) * 0.65;
                let light = coverage(x, y, &play);
                for channel in &mut p.0[..3] {
                    let v = *channel as f32 * (1. - dark);
                    *channel = (v + (255. - v) * light).round() as u8;
                }
            }
        }
    }
    // The frame's 18-point corners.
    let radius = 18. * k;
    let corner = |x: f32, y: f32| {
        let dx = (radius - x).max(x - (width as f32 - radius)).max(0.);
        let dy = (radius - y).max(y - (height as f32 - radius)).max(0.);
        dx * dx + dy * dy <= radius * radius
    };
    for y in 0..height {
        for x in 0..width {
            let near = |v: u32, max: u32| v < radius as u32 + 1 || v + radius as u32 + 1 >= max;
            if near(x, width) && near(y, height) {
                let p = out.get_pixel_mut(x, y);
                p.0[3] = (p.0[3] as f32 * coverage(x, y, &corner)).round() as u8;
            } else {
                out.get_pixel_mut(x, y).0[3] = 255;
            }
        }
    }
    out
}
impl Pictures {
    /// For an icon drawn whole on its tile (a program, an AppImage, an SVG):
    /// the tile and miniature renditions are its glow, the icon enlarged to
    /// fill them, blurred well past recognition and dimmed onto the tile
    /// colour, so the sharp icon sits in its own light.
    /// It glows onto the `light` tile colour or the dark one.
    pub fn icon(original: image::RgbaImage, light: bool) -> Self {
        Self {
            tile: media::thumbnail_glow(&original, TILE_PIXELS.0, TILE_PIXELS.1, light),
            miniature: media::thumbnail_glow(&original, MINIATURE_EDGE, MINIATURE_EDGE, light),
            sharp: false,
            // The glow is solid.
            opaque: true,
            original,
        }
    }
    pub fn from_pixels(original: image::RgbaImage) -> Self {
        Self::photo(original, false)
    }
    /// A picture's renditions, at the sharp size when `sharp`. A sharp
    /// source keeps at most `EDGE` on its long side once the tile and
    /// miniature are made from it, so only those cost more memory.
    pub fn photo(original: image::RgbaImage, sharp: bool) -> Self {
        let s = if sharp { SHARP } else { 1 };
        Self::cut(original, sharp, |original, width, height| {
            media::cover_thumbnail(original, width * s, height * s)
        })
    }
    /// A document's page, of which a tile shows the top: that's where it says
    /// what it is.
    pub fn page(original: image::RgbaImage, sharp: bool) -> Self {
        let s = if sharp { SHARP } else { 1 };
        Self::cut(original, sharp, |original, width, height| {
            let (wide, tall) = original.dimensions();
            let tall = tall.min((wide * height).div_ceil(width));
            let top = image::imageops::crop_imm(original, 0, 0, wide, tall).to_image();
            media::cover_thumbnail(&top, width * s, height * s)
        })
    }
    fn cut(
        original: image::RgbaImage,
        sharp: bool,
        cover: impl Fn(&image::RgbaImage, u32, u32) -> image::RgbaImage,
    ) -> Self {
        let tile = cover(&original, TILE_PIXELS.0, TILE_PIXELS.1);
        let miniature = cover(&original, MINIATURE_EDGE, MINIATURE_EDGE);
        let edge = crate::media::EDGE;
        let original = if original.width().max(original.height()) > edge {
            let (w, h) = original.dimensions();
            let k = edge as f32 / w.max(h) as f32;
            image::imageops::resize(
                &original,
                ((w as f32 * k).round() as u32).max(1),
                ((h as f32 * k).round() as u32).max(1),
                image::imageops::FilterType::Triangle,
            )
        } else {
            original
        };
        Self {
            opaque: tile.pixels().all(|p| p.0[3] == u8::MAX),
            tile,
            miniature,
            sharp,
            original,
        }
    }
}

pub enum ResultMsg {
    Batch(Vec<Entry>),
    Done(std::io::Result<Vec<Entry>>),
    Folder(
        OsString,
        Option<catalog::Version>,
        std::io::Result<Vec<Entry>>,
    ),
    Image(
        OsString,
        Option<catalog::Version>,
        std::io::Result<Pictures>,
    ),
}
struct Job {
    epoch_id: u64,
    path: PathBuf,
    hidden: bool,
    kind: Option<Entry>,
    stream: bool,
    warm: catalog::WarmSet,
    sort: crate::sorting::Sort,
    reversed: bool,
    /// A preview at the sharp size.
    sharp: bool,
    /// Whether an icon's glow is for the light theme: read on the UI
    /// thread, where the palette is (`design::light`), as the job's made.
    light: bool,
}
pub struct Jobs {
    epoch: Arc<AtomicU64>,
    /// Previews' own generation: a new folder starts one
    /// ([`Jobs::new_previews`]); the same folder scanned again (a change
    /// seen, or the scan the watch starts with) keeps its previews going.
    /// On a phone or camera a preview can't be stopped once its file is
    /// being fetched, so cancelling them with each scan wasted the fetch and
    /// held the next ones behind it.
    previews: Arc<AtomicU64>,
    nav: Sender<Job>,
    old: Receiver<Job>,
    preview: Sender<Job>,
    stale: Receiver<Job>,
    /// Folder previews: quick listings with a worker of their own, so a
    /// folder's tray never waits behind pictures being decoded.
    folders: Sender<Job>,
    folders_queue: Receiver<Job>,
    results: Sender<(u64, ResultMsg)>,
    spare: Once,
    preview_worker: Once,
    folder_worker: Once,
}
/// Begin enumeration while Skaera initializes the platform, fonts and window.
pub struct InitialScan {
    pub hidden: bool,
    pub order: crate::preferences::SortOrder,
    pub jobs: Jobs,
    pub rx: Receiver<(u64, ResultMsg)>,
    pub epoch: u64,
}
impl InitialScan {
    #[cfg(all(test, feature = "ui-tests"))]
    pub fn start(path: &std::path::Path) -> Self {
        Self::sorted(path, Default::default())
    }
    #[cfg(all(test, feature = "ui-tests"))]
    pub fn sorted(path: &std::path::Path, order: crate::preferences::SortOrder) -> Self {
        Self::configured(path, order, false)
    }
    pub fn configured(
        path: &std::path::Path,
        order: crate::preferences::SortOrder,
        hidden: bool,
    ) -> Self {
        let (jobs, rx) = Jobs::new();
        let epoch = jobs.scan_sorted(
            path.to_owned(),
            hidden,
            true,
            Default::default(),
            order.key,
            order.reversed,
        );
        Self {
            jobs,
            rx,
            epoch,
            order,
            hidden,
        }
    }
}
impl Jobs {
    pub fn new() -> (Self, Receiver<(u64, ResultMsg)>) {
        let (tx, rx) = async_channel::bounded(4);
        let (nav, old) = async_channel::bounded::<Job>(1);
        let (preview, stale) = async_channel::bounded::<Job>(24);
        let (folders, folders_queue) = async_channel::bounded::<Job>(64);
        let epoch = Arc::new(AtomicU64::new(0));
        Self::worker(old.clone(), tx.clone(), epoch.clone());
        (
            Self {
                epoch,
                previews: Arc::new(AtomicU64::new(0)),
                nav,
                old,
                preview,
                stale,
                folders,
                folders_queue,
                results: tx,
                spare: Once::new(),
                preview_worker: Once::new(),
                folder_worker: Once::new(),
            },
            rx,
        )
    }
    fn worker(queue: Receiver<Job>, tx: Sender<(u64, ResultMsg)>, epoch: Arc<AtomicU64>) {
        thread::spawn(move || {
            while let Ok(job) = queue.recv_blocking() {
                let cancelled = || epoch.load(Ordering::Acquire) != job.epoch_id;
                if cancelled() {
                    continue;
                }
                let send = |m| !cancelled() && tx.send_blocking((job.epoch_id, m)).is_ok();
                match job.kind {
                    None => {
                        let result = catalog::list_cached(
                            &job.path,
                            job.hidden,
                            cancelled,
                            |v| send(ResultMsg::Batch(v)),
                            &job.warm,
                            job.stream && job.sort == crate::sorting::Sort::Name && !job.reversed,
                        )
                        .and_then(|mut entries| {
                            crate::sorting::apply(
                                &mut entries,
                                &job.path,
                                job.sort,
                                job.reversed,
                                cancelled,
                            )?;
                            Ok(entries)
                        });
                        send(ResultMsg::Done(result));
                    }
                    Some(entry) => {
                        let path = job.path.join(&entry.name);
                        let version = catalog::Version::readable(&path);
                        if entry.directory {
                            let v = crate::folder_preview::first_sorted(
                                &path,
                                job.hidden,
                                job.sort,
                                job.reversed,
                                cancelled,
                            );
                            send(ResultMsg::Folder(entry.name, version, v));
                        } else {
                            let key = crate::file_types::type_key(&entry.name);
                            let sharp = job.sharp;
                            let made = match key == "PDF" {
                                true => Pictures::page,
                                false => Pictures::photo,
                            };
                            let v = if crate::file_types::centred_art(&key) {
                                media::decode(&path, cancelled)
                                    .map(|icon| Pictures::icon(icon, job.light))
                            } else if sharp {
                                media::decode_sharp(&path, cancelled).map(|p| made(p, true))
                            } else {
                                media::decode(&path, cancelled).map(|p| made(p, false))
                            };
                            if catalog::Version::readable(&path) == version {
                                send(ResultMsg::Image(entry.name, version, v));
                            } else {
                                send(ResultMsg::Image(
                                    entry.name,
                                    None,
                                    Err(std::io::Error::other("Source changed")),
                                ));
                            }
                        }
                    }
                }
            }
        });
    }
    pub fn scan_sorted(
        &self,
        path: PathBuf,
        hidden: bool,
        stream: bool,
        warm: catalog::WarmSet,
        sort: crate::sorting::Sort,
        reversed: bool,
    ) -> u64 {
        let gen_id = self.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        if gen_id > 1 {
            // A replacement must be able to pass a first scan blocked inside the kernel.
            self.spare.call_once(|| {
                Self::worker(self.old.clone(), self.results.clone(), self.epoch.clone())
            });
        }
        let _ = self.old.try_recv();
        let _ = self.nav.try_send(Job {
            epoch_id: gen_id,
            path,
            hidden,
            kind: None,
            stream,
            warm,
            sort,
            reversed,
            sharp: false,
            light: crate::design::light(),
        });
        gen_id
    }
    /// Starts previews' next generation, for a folder newly shown: queued
    /// previews for the last are dropped, and any still running give up.
    /// Returns the generation to ask for previews in.
    pub fn new_previews(&self) -> u64 {
        while self.stale.try_recv().is_ok() {}
        while self.folders_queue.try_recv().is_ok() {}
        self.previews.fetch_add(1, Ordering::AcqRel) + 1
    }
    /// Drop queued offscreen work; running decoders keep their deadlines.
    pub fn prune_previews(&self, visible: &std::collections::HashSet<OsString>) -> Vec<OsString> {
        let mut keep = Vec::new();
        let mut dropped = Vec::new();
        for _ in 0..24 {
            let Ok(job) = self.stale.try_recv() else {
                break;
            };
            if let Some(entry) = &job.kind {
                if visible.contains(&entry.name) {
                    keep.push(job);
                } else {
                    dropped.push(entry.name.clone());
                }
            }
        }
        for job in keep {
            // Only this UI thread submits jobs; draining created enough capacity.
            let _ = self.preview.try_send(job);
        }
        dropped
    }
    /// Queues a preview of `entry`; a folder's lists its first items in
    /// `order`, the folder's own sort order.
    pub fn preview(
        &self,
        gen_id: u64,
        path: PathBuf,
        hidden: bool,
        order: crate::preferences::SortOrder,
        entry: Entry,
        sharp: bool,
    ) -> bool {
        let job = Job {
            epoch_id: gen_id,
            path,
            hidden,
            kind: Some(entry),
            stream: false,
            warm: Default::default(),
            sort: order.key,
            reversed: order.reversed,
            sharp,
            light: crate::design::light(),
        };
        if job.kind.as_ref().is_some_and(|e| e.directory) {
            self.folder_worker.call_once(|| {
                Self::worker(
                    self.folders_queue.clone(),
                    self.results.clone(),
                    self.previews.clone(),
                )
            });
            return self.folders.try_send(job).is_ok();
        }
        self.preview_worker.call_once(|| {
            // Each preview runs in its own single-threaded worker process, so
            // a few in parallel fill a screen of tiles several times faster.
            for _ in 0..jellyfiche_core::media::thumbnail_parallelism() {
                Self::worker(
                    self.stale.clone(),
                    self.results.clone(),
                    self.previews.clone(),
                )
            }
        });
        self.preview.try_send(job).is_ok()
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        self.epoch.fetch_add(1, Ordering::Release);
        self.nav.close();
        self.preview.close();
        self.folders.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn several_dragged_items_stack_around_the_front_one() {
        let solid = |c: [u8; 4]| image::RgbaImage::from_pixel(192, 156, image::Rgba(c));
        let front = solid([0, 0, 255, 255]);
        let behind = [solid([255, 0, 0, 255]), solid([0, 255, 0, 255])];
        let label = image::RgbaImage::from_pixel(100, 48, image::Rgba([255, 255, 255, 255]));
        let out = stack_drag_picture(&front, &behind, Some(&label), 0x000000, 2.);
        // Padded evenly, room for the label below: the front stays centred.
        let pad = 48 + 16;
        assert_eq!(out.dimensions(), (192 + 2 * pad, 156 + 2 * pad));
        assert_eq!(out.get_pixel(pad + 96, pad + 78).0, [0, 0, 255, 255]);
        // The first behind it peeks out up and to the right, dimmed by half.
        assert_eq!(out.get_pixel(pad + 192 + 6, pad + 40).0, [127, 0, 0, 255]);
        // The second further still.
        assert_eq!(out.get_pixel(pad + 192 + 18, pad + 40).0, [0, 127, 0, 255]);
        // Nothing beneath and to the left of the front.
        assert_eq!(out.get_pixel(pad - 2, pad + 150).0[3], 0);
        // The count named under it, centred.
        assert_eq!(
            out.get_pixel(pad + 96, pad + 156 + 16 + 24).0,
            [255, 255, 255, 255]
        );
        assert_eq!(out.get_pixel(pad + 96 - 51, pad + 156 + 16 + 24).0[3], 0);
        // One alone needs no label, but is drawn the same.
        let alone = stack_drag_picture(&front, &[], None, 0, 2.);
        let pad = 32;
        assert_eq!(alone.get_pixel(pad + 1, pad + 1).0, [0, 0, 255, 255]);
    }
    #[test]
    fn folder_previews_never_wait_behind_pictures() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("box")).unwrap();
        std::fs::write(dir.path().join("box/inside.txt"), b"x").unwrap();
        let (jobs, rx) = Jobs::new();
        let entry = |name: &str, directory| Entry {
            name: name.into(),
            inode: 0,
            directory,
            link: false,
            version: None,
        };
        // Fill the picture queue past what it holds.
        let accepted = (0..60)
            .filter(|i| {
                jobs.preview(
                    0,
                    dir.path().into(),
                    false,
                    Default::default(),
                    entry(&format!("{i}.png"), false),
                    false,
                )
            })
            .count();
        assert!(accepted < 60, "the picture queue is full");
        // A folder's preview still goes, in its own lane, and comes back.
        assert!(jobs.preview(
            0,
            dir.path().into(),
            false,
            Default::default(),
            entry("box", true),
            false
        ));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let folder = loop {
            assert!(std::time::Instant::now() < deadline, "no folder preview");
            if let Ok((_, ResultMsg::Folder(name, _, v))) = rx.recv_blocking() {
                break (name, v.unwrap());
            }
        };
        assert_eq!(folder.0, "box");
        assert_eq!(folder.1.len(), 1);
    }
    #[test]
    fn icon_glow_fills_the_tile_dimly_in_the_icons_colours() {
        // A dark icon with one vivid blue bar, and transparent corners.
        let mut icon = image::RgbaImage::from_pixel(64, 64, image::Rgba([12, 12, 12, 255]));
        for x in 0..64 {
            for y in 0..4 {
                icon.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
            for y in 28..36 {
                icon.put_pixel(x, y, image::Rgba([40, 90, 230, 255]));
            }
        }
        let p = Pictures::icon(icon.clone(), false);
        assert_eq!(p.tile.dimensions(), TILE_PIXELS);
        assert_eq!(p.miniature.dimensions(), (MINIATURE_EDGE, MINIATURE_EDGE));
        assert_eq!(p.original, icon);
        // It drags as its frame: the glow with the icon centred on it, the
        // same size and shape as any other file, and opaque.
        let drag = drag_picture(&p.tile, Some(&p.original), false);
        assert_eq!(drag.dimensions(), DRAG_PIXELS);
        assert_eq!(drag.get_pixel(96, 78).0, [40, 90, 230, 255]);
        assert_eq!(drag.get_pixel(96, 3).0[3], 255, "opaque, not see-through");
        assert_eq!(drag.get_pixel(0, 0).0[3], 0, "rounded corners");
        // A photo, at either rendition, drags at the same size.
        for sharp in [false, true] {
            let photo = Pictures::photo(icon.clone(), sharp);
            assert_eq!(
                drag_picture(&photo.tile, None, false).dimensions(),
                DRAG_PIXELS
            );
        }
        // A video carries its play marker: white at its centre.
        let video = drag_picture(&Pictures::photo(icon.clone(), false).tile, None, true);
        let centre = video.get_pixel(96, 78).0;
        assert!(centre[..3].iter().all(|&c| c > 200), "{centre:?}");
        for frame in [&p.tile, &p.miniature] {
            assert!(frame.pixels().all(|q| q.0[3] == 255), "opaque");
            assert!(
                frame.pixels().all(|q| q.0[..3].iter().all(|&c| c <= 110)),
                "dim"
            );
            // The bar's blue carries the glow, despite the dark body.
            let middle = frame.get_pixel(frame.width() / 2, frame.height() / 2).0;
            assert!(middle[2] > middle[0] + 15, "{middle:?}");
        }
        // On a light tile the glow is a pale wash of the same hue.
        let light = Pictures::icon(icon.clone(), true);
        assert!(
            light
                .tile
                .pixels()
                .all(|q| q.0[..3].iter().all(|&c| c >= 150)),
            "pale"
        );
        let middle = light.tile.get_pixel(TILE_PIXELS.0 / 2, TILE_PIXELS.1 / 2).0;
        assert!(middle[2] > middle[0] + 15, "{middle:?}");
    }
    #[test]
    fn thumbnails_fill_frames_without_extended_backgrounds() {
        for (w, h) in [(40, 200), (200, 40), (1, 4096), (4096, 1)] {
            let color = image::Rgba([180, 90, 60, 255]);
            let p = Pictures::from_pixels(image::RgbaImage::from_pixel(w, h, color));
            assert_eq!(p.tile.dimensions(), TILE_PIXELS);
            assert_eq!(p.miniature.dimensions(), (MINIATURE_EDGE, MINIATURE_EDGE));
            for frame in [&p.tile, &p.miniature] {
                assert!(frame.pixels().all(|p| *p == color));
            }
        }
    }
    #[test]
    fn cover_crops_edges_and_keeps_center_for_both_orientations() {
        for (w, h) in [(400, 100), (100, 400)] {
            let source = image::RgbaImage::from_fn(w, h, |x, y| {
                let axis = if w > h { x } else { y };
                if (125..275).contains(&axis) {
                    image::Rgba([30, 180, 90, 255])
                } else {
                    image::Rgba([220, 20, 40, 255])
                }
            });
            let p = Pictures::from_pixels(source.clone());
            assert_eq!(p.original, source, "inspector source must stay uncropped");
            for frame in [&p.tile, &p.miniature] {
                assert!(frame.pixels().all(|p| p.0 == [30, 180, 90, 255]));
            }
        }
    }
    #[test]
    fn a_page_is_cut_to_its_top() {
        let source = image::RgbaImage::from_fn(300, 900, |_, y| match y < 200 {
            true => image::Rgba([30, 180, 90, 255]),
            false => image::Rgba([220, 20, 40, 255]),
        });
        let p = Pictures::page(source, false);
        for frame in [&p.tile, &p.miniature] {
            assert_eq!(frame.get_pixel(5, 0).0, [30, 180, 90, 255]);
        }
        let last = p.miniature.height() - 1;
        assert_eq!(p.miniature.get_pixel(5, last).0, [220, 20, 40, 255]);
    }
    #[test]
    fn transparent_content_keeps_its_alpha_without_synthetic_fill() {
        let p = Pictures::from_pixels(image::RgbaImage::from_pixel(
            100,
            400,
            image::Rgba([30, 180, 90, 0]),
        ));
        for frame in [&p.tile, &p.miniature] {
            assert!(frame.pixels().all(|p| p[3] == 0));
        }
    }
}

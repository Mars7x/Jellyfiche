//! AVFoundation supplies frames. Jellyfiche owns playback, gestures and drawing.
use super::*;
use skaera::widgets::{
    Button, Menu, MenuButton, MenuItem,
    motion::{self, Fade},
    scrub::{self, Scrub},
};
use skaera::{Div, ObjectFit, RenderImage, TouchPhase, Window, canvas, div, img, px};
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
    sync::Arc,
    time::Instant,
};

unsafe extern "C" {
    fn jf_render(path: *const c_char, to: *const c_char, page: isize) -> isize;
    fn jf_open(path: *const c_char) -> *mut c_void;
    fn jf_rate(session: *mut c_void, rate: f32);
    fn jf_close(session: *mut c_void);
    fn jf_seek(session: *mut c_void, seconds: f64, play: bool);
    fn jf_frame(
        session: *mut c_void,
        data: *mut u8,
        edge: i32,
        width: *mut i32,
        height: *mut i32,
        time: *mut f64,
        length: *mut f64,
    ) -> i32;
}
pub fn render_page(path: &std::path::Path, output: &std::path::Path, page: isize) -> Result<usize> {
    let path = CString::new(path.as_os_str().as_encoded_bytes())?;
    let output = CString::new(output.as_os_str().as_encoded_bytes())?;
    // SAFETY: both terminated paths remain live during the synchronous decode.
    let n = unsafe { jf_render(path.as_ptr(), output.as_ptr(), page) };
    ensure!(n > 0, "This file cannot be previewed");
    Ok(n as usize)
}

const EDGE: usize = 1280;
const FRAME: f64 = 1. / 30.;
pub struct Playback {
    session: NonNull<c_void>,
    playing: bool,
    rate: f32,
    video: bool,
    failed: bool,
    pixels: Vec<u8>,
    image: Option<Arc<RenderImage>>,
    length: f64,
    bar: Scrub,
    thickness: Fade,
    refresh_until: Option<Instant>,
    finger: (f64, f64),
    origin: f32,
    width: f32,
}
impl Drop for Playback {
    fn drop(&mut self) {
        // SAFETY: the single retained player is released exactly once on the UI thread.
        unsafe { jf_close(self.session.as_ptr()) }
    }
}
impl Playback {
    pub fn new(path: &std::path::Path, restore: Option<(f64, bool)>) -> Result<Self> {
        let video = jellyfiche_core::file_types::icon(&jellyfiche_core::file_types::type_key(
            path.file_name().unwrap_or_default(),
        )) == "video";
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        // SAFETY: jf_open reads this path before returning its retained session.
        let session =
            NonNull::new(unsafe { jf_open(path.as_ptr()) }).context("Cannot play this file")?;
        let mut player = Self {
            session,
            playing: restore.is_none_or(|(_, playing)| playing),
            rate: 1.,
            video,
            failed: false,
            pixels: vec![0; EDGE * EDGE * 4],
            image: None,
            length: 0.,
            bar: Scrub::new(0., FRAME),
            thickness: Fade::new(motion::SNAP, 0.),
            refresh_until: None,
            finger: (0., 0.),
            origin: 0.,
            width: 1.,
        };
        if let Some((at, _)) = restore {
            player.seek(at)
        }
        Ok(player)
    }
    pub fn position(&self) -> (f64, bool) {
        (self.bar.at(), self.playing)
    }
    pub fn video(&self) -> bool {
        self.video
    }
    fn seek(&mut self, at: f64) {
        // A paused seek completes asynchronously. Don't keep the window animating
        // indefinitely for audio files or a seek back to the same frame.
        if at >= 0. {
            self.refresh_until = Some(Instant::now() + std::time::Duration::from_secs(1));
        }

        // SAFETY: session is retained until Drop. A negative time changes rate only.
        unsafe { jf_seek(self.session.as_ptr(), at, self.playing && !self.bar.held()) }
    }
    fn update(&mut self, w: &mut Window) {
        let (mut width, mut height, mut pos, mut length) = (0, 0, 0., 0.);
        // SAFETY: the decoder bounds both BGRA dimensions to EDGE and retains no pointers.
        let state = unsafe {
            jf_frame(
                self.session.as_ptr(),
                self.pixels.as_mut_ptr(),
                EDGE as i32,
                &mut width,
                &mut height,
                &mut pos,
                &mut length,
            )
        };
        if state < 0 {
            self.failed = true;
            return;
        }
        if state == 1 {
            self.refresh_until = None;
            let bytes = &self.pixels[..width as usize * height as usize * 4];
            if let Some(image) =
                image::RgbaImage::from_raw(width as u32, height as u32, bytes.to_vec())
            {
                #[cfg(target_abi = "sim")]
                if self.image.is_none() {
                    eprintln!("Quick Look decoded a video frame");
                }
                self.image = Some(Arc::new(RenderImage::new([image::Frame::new(image)])));
            }
        }
        if length.is_finite() && length > 0. && self.length != length {
            self.length = length;
            self.bar = Scrub::new(length, FRAME);
            self.bar.measure(self.width as f64);
        }
        if pos.is_finite() && self.length > 0. {
            self.bar.follow(pos);
            if pos >= self.length {
                self.playing = false;
            }
        }
        if self.playing || self.bar.held() || self.refresh_until.is_some_and(|t| Instant::now() < t)
        {
            w.request_animation_frame()
        }
    }

    pub fn frame(&mut self, w: &mut Window) -> Div {
        self.update(w);
        let mut surface = div()
            .size_full()
            .relative()
            .flex()
            .justify_center()
            .items_center();
        if self.failed {
            return surface.child("Cannot play this format");
        }
        if let Some(frame) = &self.image {
            surface = surface.child(
                img(frame.clone())
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        }
        surface
    }
    pub fn controls(&mut self, w: &mut Window, style: &Style, cx: &mut Context<Browser>) -> Div {
        if self.failed {
            return div();
        }
        let button = |id, label, symbol: &'static str, delta: i32| {
            let (edge, size) = if self.video {
                (68., 30.)
            } else if delta == 0 {
                (80., 32.)
            } else {
                (56., 26.)
            };
            Button::new(id)
                .circular()
                .pill()
                .size(skaera::widgets::ButtonSize::Large)
                .label(label)
                .touch(true)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if let Some(p) = s.player() {
                        if delta == 0 {
                            p.playing = !p.playing;
                            p.seek(if p.bar.at() >= p.length { 0. } else { -1. });
                        } else {
                            p.bar.go(p.bar.at() + delta as f64);
                            p.seek(p.bar.at());
                        }
                        cx.notify()
                    }
                }))
                .build(style)
                .size(px(edge))
                .rounded(px(edge / 2.))
                .bg(skaera::rgba(0x101010a8))
                .child(
                    design::icon(symbol, size)
                        .relative()
                        .text_color(skaera::white()),
                )
        };
        let owner = cx.entity().downgrade();
        let accent = style.accent;
        self.thickness
            .head_for(if self.bar.held() { 1. } else { 0. }, motion::animate(cx));
        let (thick, moving) = self.thickness.sample();
        if moving {
            w.request_animation_frame()
        }
        let bar = div()
            .id("quick-seek")
            .flex_1()
            .h(px(48.))
            .role(skaera::Role::Slider)
            .aria_label("Position")
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(self.length)
            .aria_numeric_value(self.bar.at())
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if let Some(p) = s.player() {
                                p.origin = bounds.left().into();
                                p.width = bounds.size.width.into();
                                p.bar.measure(p.width as f64);
                                let x = p.bar.place() as f32;
                                scrub::paint(
                                    bounds,
                                    &p.bar,
                                    move || (x, false),
                                    // The second value is waveform opacity. With no waveform
                                    // the regular progress line must remain visible.
                                    (None, 0.),
                                    thick,
                                    accent,
                                    w,
                                    cx,
                                );
                            }
                        });
                    },
                )
                .size_full(),
            )
            .on_click(cx.listener(|s, e: &skaera::ClickEvent, _, cx| {
                if let Some(p) = s.player() {
                    let x = f32::from(e.position().x) - p.origin;
                    p.bar.go((x / p.width) as f64 * p.length);
                    p.seek(p.bar.at());
                    cx.notify()
                }
            }))
            .on_scroll_wheel(cx.listener(|s, e: &skaera::ScrollWheelEvent, w, cx| {
                if let Some(p) = s.player() {
                    let x = (f32::from(e.position.x) - p.origin) as f64;
                    match e.touch_phase {
                        TouchPhase::Started => {
                            w.take_finger();
                            p.finger = (x, 0.);
                            p.bar.press(x, 0., 18., Instant::now());
                        }
                        TouchPhase::Moved => {
                            if !p.bar.held() {
                                p.bar.press(x, 0., 0., Instant::now())
                            }
                            // Skaera reports the first contact and incremental motion.
                            let delta = e.delta.pixel_delta(px(1.));
                            p.finger.0 += f32::from(delta.x) as f64;
                            p.finger.1 -= f32::from(delta.y) as f64;
                            p.bar.drag(p.finger.0, p.finger.1)
                        }
                        TouchPhase::Ended if skaera::platform::touch::pan_cancelled() => {
                            p.bar.cancel()
                        }
                        TouchPhase::Ended => p.bar.release(Instant::now()),
                    }
                    p.seek(p.bar.at());
                    cx.stop_propagation();
                    cx.notify()
                }
            }));
        let mut settings = Menu::new();
        for (id, rate) in [
            ("half", 0.5f32),
            ("normal", 1.),
            ("quarter", 1.25),
            ("faster", 1.5),
            ("double", 2.),
        ] {
            let owner = cx.entity().downgrade();
            let label = if self.rate == rate {
                format!("✓  {rate}×")
            } else {
                format!("{rate}×")
            };
            settings = settings.item(MenuItem::new(id, label).on_activate(move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if let Some(p) = s.player() {
                        p.rate = rate;
                        // SAFETY: the session is retained for the lifetime of the player.
                        unsafe { jf_rate(p.session.as_ptr(), rate) }
                        cx.notify()
                    }
                });
            }));
        }
        let playing = button(
            "quick-play",
            if self.playing { "Pause" } else { "Play" },
            if self.playing { "pause" } else { "play" },
            0,
        );
        let buttons = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(24.))
            .when(!self.video, |row| {
                row.child(button("quick-back", "Back 10 seconds", "ten-back", -10))
            })
            .child(playing)
            .when(!self.video, |row| {
                row.child(button("quick-on", "Forward 10 seconds", "ten-on", 10))
            });
        let speed = MenuButton::new("quick-settings")
            .icon("sliders")
            .label("Playback speed")
            .touch(true)
            .menu(settings)
            .build(style, w, cx);
        let time = |value: String| {
            div()
                .flex_none()
                .text_size(px(13.))
                .font_weight(skaera::FontWeight::MEDIUM)
                .child(value)
        };
        let mut overlay = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center();
        if !self.bar.held() {
            overlay = overlay.child(buttons.when(!self.video, |b| b.absolute().bottom(px(16.))));
        }
        overlay.child(
            super::quick::glass(26.)
                .absolute()
                .bottom(px(if self.video { 12. } else { 108. }))
                .left(px(12.))
                .right(px(12.))
                .h(px(52.))
                .pl(px(20.))
                .pr(px(4.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(time(scrub::clock(self.bar.at(), FRAME, false)))
                .child(bar)
                .when(self.length < 3600., |d| {
                    d.child(time(format!(
                        "-{}",
                        scrub::clock((self.length - self.bar.at()).max(0.), FRAME, false)
                    )))
                })
                .child(speed),
        )
    }
}

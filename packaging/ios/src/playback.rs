//! AVFoundation supplies frames. Jellyfiche owns playback, gestures and drawing.
use super::*;
use skaera::widgets::{
    Button,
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
    failed: bool,
    pixels: Vec<u8>,
    image: Option<Arc<RenderImage>>,
    length: f64,
    bar: Scrub,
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
    pub fn new(path: &std::path::Path) -> Result<Self> {
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        // SAFETY: jf_open reads this path before returning its retained session.
        let session =
            NonNull::new(unsafe { jf_open(path.as_ptr()) }).context("Cannot play this file")?;
        Ok(Self {
            session,
            playing: true,
            failed: false,
            pixels: vec![0; EDGE * EDGE * 4],
            image: None,
            length: 0.,
            bar: Scrub::new(0., FRAME),
            origin: 0.,
            width: 1.,
        })
    }
    fn seek(&self, at: f64) {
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
            let bytes = &self.pixels[..width as usize * height as usize * 4];
            if let Some(image) =
                image::RgbaImage::from_raw(width as u32, height as u32, bytes.to_vec())
            {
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
        if self.playing || self.bar.held() {
            w.request_animation_frame()
        }
    }

    pub fn draw(&mut self, w: &mut Window, style: &Style, cx: &mut Context<Browser>) -> Div {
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
        let button = |id, label, delta: i32| {
            Button::new(id)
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
        };
        let owner = cx.entity().downgrade();
        let accent = style.accent;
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
                                    (None, 1.),
                                    if p.bar.held() { 1. } else { 0. },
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
            .on_scroll_wheel(cx.listener(|s, e: &skaera::ScrollWheelEvent, _, cx| {
                if let Some(p) = s.player() {
                    let x = (f32::from(e.position.x) - p.origin) as f64;
                    match e.touch_phase {
                        TouchPhase::Started => p.bar.press(x, 0., 18., Instant::now()),
                        TouchPhase::Moved => {
                            if !p.bar.held() {
                                p.bar.press(x, 0., 0., Instant::now())
                            }
                            p.bar.drag(x, 0.)
                        }
                        TouchPhase::Ended => p.bar.release(Instant::now()),
                    }
                    p.seek(p.bar.at());
                    cx.stop_propagation();
                    cx.notify()
                }
            }));
        surface
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(button("back-ten", "−10", -10))
                    .child(button(
                        "play",
                        if self.playing { "Pause" } else { "Play" },
                        0,
                    ))
                    .child(button("next-ten", "+10", 10)),
            )
            .child(
                super::quick::glass(26.)
                    .absolute()
                    .bottom(px(80.))
                    .left(px(14.))
                    .right(px(14.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.))
                    .child(scrub::clock(self.bar.at(), FRAME, false))
                    .child(bar)
                    .child(scrub::clock(self.length, FRAME, false)),
            )
    }
}

//! AVFoundation adapter. QuickView owns playback policy, scrubbing and controls.
use skaera::RenderImage;
use std::{
    cell::{Cell, RefCell},
    ffi::{CString, c_char, c_void},
    io,
    path::Path,
    ptr::NonNull,
    sync::Arc,
    time::{Duration, Instant},
};
const EDGE: usize = 1280;
const SECOND: f64 = 1e9;
unsafe extern "C" {
    fn jf_metadata(
        path: *const c_char,
        width: *mut i32,
        height: *mut i32,
        fps: *mut f64,
        audio: *mut bool,
    ) -> f64;
    fn jf_open(path: *const c_char) -> *mut c_void;
    fn jf_rate(ptr: *mut c_void, rate: f32);
    fn jf_mute(ptr: *mut c_void, mute: bool);
    fn jf_close(ptr: *mut c_void);
    fn jf_seek(ptr: *mut c_void, seconds: f64, play: bool);
    fn jf_frame(
        ptr: *mut c_void,
        data: *mut u8,
        edge: i32,
        width: *mut i32,
        height: *mut i32,
        time: *mut f64,
        length: *mut f64,
    ) -> i32;
}
#[derive(Clone)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub frame: i64,
    pub turn: u8,
}
#[derive(Clone, Default)]
pub struct Song {
    pub title: Option<String>,
    pub artist: Option<String>,
}
pub struct About {
    pub picture: Option<Picture>,
    pub length: i64,
    pub audio: bool,
    pub song: Song,
}
#[derive(Default)]
pub struct Shown {
    pub at: i64,
    pub playing: bool,
    pub going: bool,
    pub failed: bool,
    pub ended: bool,
    pub seeking: bool,
    pub frame: Option<Arc<RenderImage>>,
}
pub struct Opened {
    path: CString,
    about: About,
    wake: Box<dyn Fn() + Send>,
}
impl Opened {
    pub fn open(path: &Path, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        let (mut width, mut height, mut fps, mut audio) = (0, 0, 0., false);
        // SAFETY: the worker reads the path and fills stack outputs synchronously.
        let length =
            unsafe { jf_metadata(path.as_ptr(), &mut width, &mut height, &mut fps, &mut audio) };
        if !length.is_finite() || length <= 0. || (!audio && width <= 0) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let picture = (width > 0 && height > 0).then(|| Picture {
            width,
            height,
            frame: (SECOND / if fps > 0. { fps } else { 30. }) as i64,
            turn: 0,
        });
        Ok(Self {
            path,
            about: About {
                picture,
                length: (length * SECOND) as i64,
                audio,
                song: Song::default(),
            },
            wake: Box::new(wake),
        })
    }
}
pub struct Player {
    pub about: About,
    session: NonNull<c_void>,
    wake: Box<dyn Fn() + Send>,
    playing: Cell<bool>,
    target: Cell<Option<(i64, Instant)>>,
    pixels: RefCell<Vec<u8>>,
    frame: RefCell<Option<Arc<RenderImage>>>,
    at: Cell<i64>,
}
impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: the UI thread owns the retained session exclusively until Drop.
        unsafe { jf_close(self.session.as_ptr()) }
    }
}
impl Player {
    pub fn new(opened: Opened) -> Self {
        let Opened { path, about, wake } = opened;
        // SAFETY: jf_open retains its own player and copies the path before returning.
        let session = NonNull::new(unsafe { jf_open(path.as_ptr()) }).expect("AVPlayer session");
        Self {
            about,
            session,
            wake,
            playing: Cell::default(),
            target: Cell::default(),
            pixels: RefCell::new(vec![]),
            frame: RefCell::default(),
            at: Cell::default(),
        }
    }
    pub fn pause(&self) {
        self.playing.set(false);
        self.command(-1.)
    }
    pub fn play(&self) {
        self.playing.set(true);
        if self.at.get() >= self.about.length {
            self.go(0)
        } else {
            self.command(-1.)
        }
    }
    fn command(&self, seconds: f64) {
        // SAFETY: all calls use the UI thread's live retained session.
        unsafe { jf_seek(self.session.as_ptr(), seconds, self.playing.get()) };
        (self.wake)()
    }
    pub fn go(&self, to: i64) {
        let to = to.clamp(0, self.about.length);
        self.target.set(Some((to, Instant::now())));
        self.command(to as f64 / SECOND)
    }
    pub fn go_near(&self, to: i64, _within: i64) {
        self.go(to)
    }
    pub fn pass(&self, to: i64) {
        self.go(to)
    }
    pub fn pass_near(&self, to: i64, _within: i64) {
        self.go(to)
    }
    pub fn aimed(&self) -> Option<i64> {
        self.target.get().map(|v| v.0)
    }
    pub fn speed(&self, speed: f64) {
        unsafe { jf_rate(self.session.as_ptr(), speed as f32) }
    }
    pub fn mute(&self, mute: bool) {
        unsafe { jf_mute(self.session.as_ptr(), mute) }
    }
    pub fn shown(&self) -> Shown {
        let (mut w, mut h, mut pos, mut length) = (0, 0, 0., 0.);
        let mut pixels = self.pixels.borrow_mut();
        if pixels.is_empty() {
            pixels.resize(EDGE * EDGE * 4, 0)
        }
        // SAFETY: jf_frame bounds each dimension to EDGE and retains no output pointers.
        let status = unsafe {
            jf_frame(
                self.session.as_ptr(),
                pixels.as_mut_ptr(),
                EDGE as i32,
                &mut w,
                &mut h,
                &mut pos,
                &mut length,
            )
        };
        if status == 1 {
            let img = image::RgbaImage::from_raw(
                w as u32,
                h as u32,
                pixels[..w as usize * h as usize * 4].to_vec(),
            )
            .unwrap();
            #[cfg(target_abi = "sim")]
            if self.frame.borrow().is_none() {
                eprintln!("Quick Look decoded a video frame");
            }
            self.frame
                .replace(Some(Arc::new(RenderImage::new([image::Frame::new(img)]))));
        }
        let at = if pos.is_finite() {
            (pos * SECOND) as i64
        } else {
            self.at.get()
        };
        let going = at > self.at.replace(at) && self.playing.get();
        if let Some((to, start)) = self.target.get()
            && (start.elapsed() > Duration::from_secs(1)
                || ((at - to).abs() < 50_000_000 && (self.about.picture.is_none() || status == 1)))
        {
            self.target.set(None)
        }
        let seeking = self.target.get().is_some();
        let ended = !seeking && at >= self.about.length - 1_000_000;
        if ended || status < 0 {
            self.playing.set(false)
        }
        let playing = self.playing.get();
        if status >= 0 && (playing || seeking) {
            (self.wake)()
        }
        Shown {
            at,
            playing,
            going,
            ended,
            failed: status < 0,
            seeking,
            frame: self.frame.borrow().clone(),
        }
    }
}

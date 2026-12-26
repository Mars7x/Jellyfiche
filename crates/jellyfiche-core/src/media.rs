use image::{ImageFormat, ImageReader, RgbaImage};
use rustix::{
    fs::{Mode, OFlags, open},
    process::{Resource, Rlimit, setrlimit},
};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule,
};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

pub const EDGE: u32 = 512;

/// Leave CPU time for scrolling and limit concurrent sandbox memory use.
pub fn thumbnail_parallelism() -> usize {
    thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 8))
}

/// Longest side for quick look, which shows one image at a time.
pub(crate) const LARGE_EDGE: u32 = 2048;
/// Longest side for a picture zoomed into: a phone's 12 megapixels, whole.
pub(crate) const FULL_EDGE: u32 = 4096;
/// Longest side for sharp thumbnails, when a tile shows larger than the
/// standard rendition can fill (high zoom on a high-density display).
pub(crate) const SHARP_EDGE: u32 = 1024;
pub(crate) const MAX_INPUT: u64 = 32 << 20;
/// The largest video given a poster through a camera link (GVfs's
/// `gphoto2`): it fetches the whole file before any of it can be read, so a
/// phone's long videos (hundreds of megabytes) took minutes and held up its
/// folders.
const GVFS_VIDEO_MAX: u64 = 40 << 20;

/// How many files are fetched at once from a phone, camera or share (GVfs)
/// for previews. GVfs fetches one file at a time, so everything else there
/// (a folder being listed) waits behind them: two keep the link busy, one
/// fetched while the other is decoded. Thumbnails already made don't count.
const GVFS_FETCHES: usize = 2;

/// Files a phone or camera (GVfs) failed to send, by path, size and
/// modified time: not asked for again while Jellyfiche runs. An iPhone sometimes
/// refuses a file (a Live Photo's clip, say), and GVfs gives up only after
/// 30 seconds, every other fetch waiting behind it, on every visit.
static GVFS_FAILED: std::sync::Mutex<Vec<(PathBuf, u64, i64)>> = std::sync::Mutex::new(Vec::new());

/// Whether `path` is reached through a camera link (GVfs's `gphoto2`),
/// which sends only whole files.
fn camera_link(path: &Path) -> bool {
    crate::watch::gvfs(path)
        && path.components().any(|part| {
            part.as_os_str()
                .to_str()
                .is_some_and(|part| part.starts_with("gphoto2:"))
        })
}

/// The photo a Live Photo's clip at `path` belongs to: a JPEG or HEIC of
/// the same name beside it, if there is one.
fn live_photo(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?;
    ["HEIC", "JPG", "JPEG", "heic", "jpg", "jpeg"]
        .into_iter()
        .map(|extension| path.with_file_name(stem).with_extension(extension))
        .find(|photo| std::fs::symlink_metadata(photo).is_ok_and(|m| m.is_file()))
}

/// `path`, of `size` and modified at `mtime`, as [`GVFS_FAILED`] keys it.
fn gvfs_failure_key(path: &Path, m: &std::fs::Metadata) -> (PathBuf, u64, i64) {
    use std::os::unix::fs::MetadataExt;
    (path.to_path_buf(), m.len(), m.mtime())
}

/// How many are at something, and word of when one's done.
type Going = (std::sync::Mutex<usize>, std::sync::Condvar);
static GVFS_FETCHING: Going = (std::sync::Mutex::new(0), std::sync::Condvar::new());
/// A PDF's worker may take far more memory and time than a picture's.
static PDF_DRAWING: Going = (std::sync::Mutex::new(0), std::sync::Condvar::new());
const PDF_DRAWINGS: usize = 2;

/// A turn at what only so many previews do at once, given back when dropped:
/// fetching from GVfs ([`GVFS_FETCHES`]), or drawing a PDF.
struct Turn(&'static Going);

impl Turn {
    /// Waits for a turn; a preview no longer wanted (its folder left) gives
    /// up waiting rather than fetch for nothing.
    fn acquire(
        going: &'static Going,
        most: usize,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Self> {
        let (count, freed) = going;
        let mut fetching = count.lock().unwrap_or_else(|e| e.into_inner());
        while *fetching >= most {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            fetching = freed
                .wait_timeout(fetching, std::time::Duration::from_millis(100))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        *fetching += 1;
        Ok(Turn(going))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (count, freed) = self.0;
        let mut fetching = count.lock().unwrap_or_else(|e| e.into_inner());
        *fetching = fetching.saturating_sub(1);
        freed.notify_one();
    }
}
const HEADER: usize = 12;
fn sandbox(video: bool, edge: u32) -> Result<(), Box<dyn std::error::Error>> {
    // A large rendition may hold a whole phone photo and the decoder's
    // planes for it. A tile's photo takes as much: Skaera's decoders
    // scale in linear light, through a 16-bit copy of the whole photo
    // (a 24 megapixel one takes about 300 MB in all).
    // It may also decode a whole phone photo: a 24 megapixel HEIC takes
    // about two seconds.
    confine(512 << 20, if video || edge > EDGE { 5 } else { 2 })
}
/// Shuts this process in: from here it can only read what it was given, write
/// its answer, and use so much memory and processor time.
#[allow(unsafe_code)]
pub(crate) fn confine(memory: u64, seconds: u64) -> Result<(), Box<dyn std::error::Error>> {
    // Single-threaded fresh exec, before any source bytes are read. Linux close_range
    // accepts an inclusive fd interval; the worker owns no live Rust file objects here.
    if unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    for (resource, limit) in [
        (Resource::As, memory),
        (Resource::Cpu, seconds),
        (Resource::Core, 0),
        (Resource::Fsize, 0),
        (Resource::Nofile, 3),
    ] {
        setrlimit(
            resource,
            Rlimit {
                current: Some(limit),
                maximum: Some(limit),
            },
        )?;
    }
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = [
        libc::SYS_exit,
        libc::SYS_exit_group,
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_rt_sigreturn,
        libc::SYS_clock_gettime,
        libc::SYS_getrandom,
    ]
    .into_iter()
    .map(|n| (n, vec![]))
    .collect();
    for (call, arg, val) in [
        (libc::SYS_read, 0, 0),
        (libc::SYS_lseek, 0, 0),
        (libc::SYS_write, 0, 1),
        (libc::SYS_mmap, 4, u32::MAX as u64),
    ] {
        rules.insert(
            call,
            vec![SeccompRule::new(vec![SeccompCondition::new(
                arg,
                SeccompCmpArgLen::Dword,
                SeccompCmpOp::Eq,
                val,
            )?])?],
        );
    }
    // And the error output, for why a picture couldn't be made.
    if let Some(write) = rules.get_mut(&libc::SYS_write) {
        write.push(SeccompRule::new(vec![SeccompCondition::new(
            0,
            SeccompCmpArgLen::Dword,
            SeccompCmpOp::Eq,
            2,
        )?])?);
    }
    let code: BpfProgram = SeccompFilter::new(
        rules,
        SeccompAction::Errno(libc::EPERM as u32),
        SeccompAction::Allow,
        std::env::consts::ARCH.try_into()?,
    )?
    .try_into()?;
    seccompiler::apply_filter(&code)?;
    Ok(())
}
pub(crate) fn decode_still(data: Vec<u8>) -> io::Result<image::DynamicImage> {
    decode_oriented(data).map(|(image, _)| image)
}

/// A still image for a picture up to `edge` wide: as `decode_still`, but a
/// HEIC asked for at a tile's size gives its own preview.
pub(crate) fn decode_still_at(data: Vec<u8>, edge: u32) -> io::Result<image::DynamicImage> {
    if data.get(4..8) == Some(b"ftyp") && data.len() as u64 <= MAX_INPUT {
        return decode_heic(&data, edge);
    }
    if data.len() as u64 <= MAX_INPUT
        && let Some(still) = decode_scaled(&data, edge)
    {
        return still;
    }
    decode_still(data)
}

/// A PNG, JPEG, WebP, GIF or JPEG XL up to `edge` wide, through Skaera's
/// decoders: its colour profile converted to sRGB, turned upright, scaled
/// in linear light, and only an animation's first frame decoded. `None`
/// for any other format.
fn decode_scaled(data: &[u8], edge: u32) -> Option<io::Result<image::DynamicImage>> {
    const JXL_CONTAINER: &[u8] = b"\0\0\0\x0cJXL \r\n\x87\n";
    let jxl = data.starts_with(&[0xff, 0x0a]) || data.starts_with(JXL_CONTAINER);
    let raster = matches!(
        image::guess_format(data),
        Ok(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif)
    );
    if !jxl && !raster {
        return None;
    }
    let target = skaera_decode::DecodeTarget::Fit {
        width: edge,
        height: edge,
        cover: false,
    };
    let decoded = match skaera_decode::decode_first_frame(data, target) {
        Ok(decoded) => decoded,
        Err(e) => return Some(Err(io::Error::other(e))),
    };
    let frame = decoded.frames.into_iter().next()?;
    let mut pixels = frame.into_buffer();
    // Skaera's decoders give BGRA; the worker's thumbnails start from RGBA
    // (and are turned to BGRA as they're sent).
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2)
    }
    Some(Ok(image::DynamicImage::ImageRgba8(pixels)))
}

/// The most pixels a HEIC is decoded whole at: a 24 megapixel phone photo
/// fits the worker's memory with room to spare; more falls back to the
/// preview it carries.
const HEIC_FULL_PIXELS: u64 = 32_000_000;
/// The smallest preview worth showing for a tile.
const HEIC_PREVIEW_EDGE: u32 = 256;

/// A HEIC or HEIF for a picture up to `edge` wide. For a tile, the preview
/// a camera stores beside the photo (a phone's is 416 or so wide) is enough,
/// and decodes in a fraction of the time and memory of the photo itself:
/// a whole 24 megapixel photo took the worker past its two seconds. A
/// larger rendition decodes the photo, unless it's too big to, when the
/// preview is the next best.
fn decode_heic(data: &[u8], edge: u32) -> io::Result<image::DynamicImage> {
    let err = |e: heic_rs::Error| io::Error::other(e.to_string());
    let ctx = heic_rs::context::Context::open(data).map_err(err)?;
    let primary = ctx.meta.primary;
    let props = ctx.props(primary).map_err(err)?;
    let (width, height) = ctx.coded_size(primary, &props).map_err(err)?;
    if heic_preview_first(width, height, edge)
        && let Some(preview) = heic_preview(&ctx, primary)?
    {
        return Ok(preview);
    }
    let decoded = heic_rs::decode(
        data,
        &heic_rs::DecodeOptions {
            layout: heic_rs::PixelLayout::Rgba8,
            max_pixels: Some(HEIC_FULL_PIXELS),
            threads: Some(1),
            ..Default::default()
        },
    )
    .map_err(err)?;
    rgba(decoded)
}

/// Whether a `width` by `height` HEIC wanted up to `edge` wide is shown from
/// its preview, when it has one: for a tile, or when the photo is too big
/// to decode whole.
fn heic_preview_first(width: u32, height: u32, edge: u32) -> bool {
    edge <= EDGE || u64::from(width) * u64::from(height) > HEIC_FULL_PIXELS
}

/// The preview stored for `item`, turned as the photo is, when there's one
/// big enough for a tile.
fn heic_preview(
    ctx: &heic_rs::context::Context<'_>,
    item: u32,
) -> io::Result<Option<image::DynamicImage>> {
    use heic_rs::meta::iref::{RefKind, sources};
    let err = |e: heic_rs::Error| io::Error::other(e.to_string());
    for preview in sources(&ctx.meta.refs, item, RefKind::Thmb) {
        let props = ctx.props(preview).map_err(err)?;
        let (width, height) = ctx.coded_size(preview, &props).map_err(err)?;
        if width.max(height) < HEIC_PREVIEW_EDGE
            || u64::from(width) * u64::from(height) > 4_000_000
            || ctx.grid(preview).map_err(err)?.is_some()
        {
            continue;
        }
        let Some(hvcc) = props.hvcc.as_ref() else {
            continue;
        };
        let data = ctx.item_data(preview).map_err(err)?;
        let nals = hvcc.split_nals(&data).map_err(err)?;
        let frame = heic_rs::hevc::decode_still(&hvcc.parameter_sets(), &nals).map_err(err)?;
        let image = heic_rs::color::convert(
            &frame,
            None,
            props.nclx.unwrap_or_default(),
            heic_rs::PixelLayout::Rgba8,
            4_000_000,
            Some(1),
        )
        .map_err(err)?;
        let image = heic_rs::transform::apply_all(image, &props.transforms).map_err(err)?;
        return rgba(image).map(Some);
    }
    Ok(None)
}

fn rgba(image: heic_rs::Image) -> io::Result<image::DynamicImage> {
    RgbaImage::from_raw(image.width, image.height, image.data)
        .map(image::DynamicImage::ImageRgba8)
        .ok_or(io::ErrorKind::InvalidData.into())
}
/// A still image, turned as its own metadata says, and whether it said.
pub(crate) fn decode_oriented(data: Vec<u8>) -> io::Result<(image::DynamicImage, bool)> {
    if data.len() as u64 > MAX_INPUT {
        return Err(io::Error::other("Input exceeds budget"));
    }
    if data.starts_with(b"MZ") {
        return crate::exe_icon::decode(&data).map(|image| (image, false));
    }
    if data.get(4..8) == Some(b"ftyp") {
        return decode_heic(&data, LARGE_EDGE).map(|image| (image, false));
    }
    if [&[0, 1, 0, 0][..], b"OTTO", b"true", b"ttcf"]
        .iter()
        .any(|start| data.starts_with(start))
    {
        return crate::svg_preview::font(data).map(|image| (image, false));
    }
    let text = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);
    if text.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'<') {
        return crate::svg_preview::decode(&data).map(|image| (image, false));
    }
    let mut reader = ImageReader::new(io::Cursor::new(data)).with_guessed_format()?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif)
    ) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().map_err(io::Error::other)?;
    let orientation = decoder.orientation().map_err(io::Error::other)?;
    let mut source = image::DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
    source.apply_orientation(orientation);
    Ok((
        source,
        orientation != image::metadata::Orientation::NoTransforms,
    ))
}
/// The most memory a moving picture's frames take together. One with more to
/// it is shown smaller.
const MOVING: usize = 96 << 20;
/// A moving picture's longest side.
const MOVING_EDGE: u32 = 1600;
/// A frame said to last no time is one for browsers' tenth of a second.
const NO_TIME: u32 = 20;

/// A moving picture's frames, each with how long it lasts, in milliseconds:
/// GIF, WebP and PNG. An error for one that holds still.
fn moving_frames(data: &[u8], room: usize) -> io::Result<Vec<(RgbaImage, u32)>> {
    use image::{AnimationDecoder, codecs};
    let input = io::Cursor::new(data);
    let bad = io::Error::other::<image::ImageError>;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 << 20);
    let still = || io::Error::from(io::ErrorKind::Unsupported);
    let frames = match image::guess_format(data) {
        Ok(ImageFormat::Gif) => {
            let mut decoder = codecs::gif::GifDecoder::new(input).map_err(bad)?;
            image::ImageDecoder::set_limits(&mut decoder, limits).map_err(bad)?;
            decoder.into_frames()
        }
        Ok(ImageFormat::WebP) => {
            let mut decoder = codecs::webp::WebPDecoder::new(input).map_err(bad)?;
            image::ImageDecoder::set_limits(&mut decoder, limits).map_err(bad)?;
            if !decoder.has_animation() {
                return Err(still());
            }
            decoder.into_frames()
        }
        Ok(ImageFormat::Png) => {
            let decoder = codecs::png::PngDecoder::with_limits(input, limits).map_err(bad)?;
            if !decoder.is_apng().map_err(bad)? {
                return Err(still());
            }
            decoder.apng().map_err(bad)?.into_frames()
        }
        _ => return Err(still()),
    };
    let mut kept: Vec<(RgbaImage, u32)> = Vec::new();
    let mut size = None;
    for frame in frames {
        // One cut short still shows what came before.
        let Ok(frame) = frame else { break };
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let lasts = match numerator / denominator.max(1) {
            0..NO_TIME => 100,
            lasts => lasts.min(60_000),
        };
        let picture = frame.into_buffer();
        let (mut width, mut height) = *size.get_or_insert_with(|| {
            let (width, height) = picture.dimensions();
            let share = (f64::from(MOVING_EDGE) / f64::from(width.max(height).max(1))).min(1.);
            let scaled = |edge: u32| ((f64::from(edge) * share) as u32).max(1);
            (scaled(width), scaled(height))
        });
        while (kept.len() + 1) * (width * height * 4) as usize > room {
            if width.max(height) < 32 {
                return Ok(kept);
            }
            (width, height) = ((width / 2).max(1), (height / 2).max(1));
            size = Some((width, height));
            for (picture, _) in &mut kept {
                *picture = image::imageops::thumbnail(picture, width, height);
            }
        }
        let picture = match picture.dimensions() == (width, height) {
            true => picture,
            false => image::imageops::thumbnail(&picture, width, height),
        };
        kept.push((picture, lasts));
    }
    match kept.len() {
        0 | 1 => Err(still()),
        _ => Ok(kept),
    }
}

/// Writes a moving picture out: its size and how many frames, then each
/// one's time and pixels.
fn write_moving(data: &[u8]) -> io::Result<()> {
    let frames = moving_frames(data, MOVING)?;
    let (width, height) = frames[0].0.dimensions();
    let mut output = io::stdout().lock();
    output.write_all(b"STM1")?;
    for number in [width, height, frames.len() as u32] {
        output.write_all(&number.to_le_bytes())?;
    }
    for (mut picture, lasts) in frames {
        for pixel in picture.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        output.write_all(&lasts.to_le_bytes())?;
        output.write_all(&picture)?;
    }
    output.flush()
}
fn read_moving(bytes: &[u8]) -> Option<Vec<(Frame, Duration)>> {
    let number = |at: usize| {
        let four = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(four))
    };
    let (width, height, count) = (number(4)?, number(8)?, number(12)?);
    if !bytes.starts_with(b"STM1") || width.max(height) > MOVING_EDGE || width.min(height) == 0 {
        return None;
    }
    let size = (width * height * 4) as usize;
    let frames = bytes[16..].chunks_exact(4 + size);
    if frames.len() != count as usize || !frames.remainder().is_empty() {
        return None;
    }
    frames
        .map(|frame| {
            let lasts = u32::from_le_bytes(frame[..4].try_into().ok()?);
            let pixels = RgbaImage::from_raw(width, height, frame[4..].to_vec())?;
            Some((Frame::new(pixels), Duration::from_millis(lasts.into())))
        })
        .collect()
}

fn worker(video: bool, cache: Option<Vec<String>>, edge: u32) -> i32 {
    if sandbox(video, edge).is_err() {
        return 70;
    }
    let run = || -> io::Result<()> {
        let head = if video || cache.is_some() {
            Vec::new()
        } else {
            let mut head = [0; 12];
            let n = rustix::io::read(io::stdin(), &mut head)?;
            rustix::fs::seek(io::stdin(), rustix::fs::SeekFrom::Start(0))?;
            head[..n].to_vec()
        };
        let source = if video {
            crate::poster::frame()?
        } else if crate::embedded::sniff(&head) {
            decode_still(crate::embedded::picture(&mut Stdin)?)?
        } else if crate::raw_preview::sniff(&head) {
            crate::raw_preview::decode(&mut Stdin, edge)?
        } else {
            let mut data = Vec::new();
            io::stdin()
                .lock()
                .take(MAX_INPUT + 1)
                .read_to_end(&mut data)?;
            if let Some(expected) = cache
                && !crate::thumbnail_cache::matches(&data, &expected)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            decode_still_at(data, edge)?
        };
        let mut pixels = if source.width() > edge || source.height() > edge {
            source.thumbnail(edge, edge)
        } else {
            source
        }
        .into_rgba8();
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2)
        }
        let mut output = io::stdout().lock();
        output.write_all(b"STL1")?;
        output.write_all(&pixels.width().to_le_bytes())?;
        output.write_all(&pixels.height().to_le_bytes())?;
        output.write_all(&pixels)?;
        output.flush()
    };
    // Why it failed goes to the error output, whose tail Jellyfiche keeps.
    match run() {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::Unsupported => {
            let _ = writeln!(io::stderr(), "{e}");
            72
        }
        Err(e) => {
            let _ = writeln!(io::stderr(), "{e}");
            71
        }
    }
}
fn moving_worker() -> i32 {
    if sandbox(false, LARGE_EDGE).is_err() {
        return 70;
    }
    let mut data = Vec::new();
    let read = io::stdin()
        .lock()
        .take(MAX_INPUT + 1)
        .read_to_end(&mut data);
    match read.and_then(|_| write_moving(&data)) {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::Unsupported => 72,
        Err(e) => {
            let _ = writeln!(io::stderr(), "{e}");
            71
        }
    }
}
/// The worker's input file, read and sought directly: `io::stdin()` keeps a
/// buffer that a seek would leave stale. The poster worker reads it too.
pub(crate) struct Stdin;
impl Read for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Ok(rustix::io::read(io::stdin(), buf)?)
    }
}
impl io::Seek for Stdin {
    fn seek(&mut self, offset: io::SeekFrom) -> io::Result<u64> {
        use rustix::fs::SeekFrom as S;
        Ok(rustix::fs::seek(
            io::stdin(),
            match offset {
                io::SeekFrom::Start(n) => S::Start(n),
                io::SeekFrom::Current(n) => S::Current(n),
                io::SeekFrom::End(n) => S::End(n),
            },
        )?)
    }
}
/// Whether the pinned file begins as a recording does.
fn is_recording(pin: &File) -> io::Result<bool> {
    let mut head = Vec::new();
    File::open(crate::linux::fd_path(pin))?
        .take(3 * 192 + 4)
        .read_to_end(&mut head)?;
    Ok(crate::poster_ts::sniff(&head))
}
/// Containers whose previews come from the poster worker.
pub(crate) fn is_video(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        // Transport streams, under the names they're saved as (not .ts,
        // which is TypeScript as often as not); an .mpeg or .mpg that's an
        // older program stream simply makes no poster.
        [
            "webm", "mkv", "mov", "mp4", "m4v", "m2ts", "mts", "mpeg", "mpg",
        ]
        .iter()
        .any(|s| ext.eq_ignore_ascii_case(s))
    })
}
/// Renditions provided by the sandboxed preview worker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rendition {
    /// A preview up to 512 pixels per side, eligible for the shared disk cache.
    #[default]
    Thumbnail,
    /// A preview up to 1024 pixels per side for enlarged thumbnails.
    SharpThumbnail,
    /// A preview up to 2048 pixels per side for quick look.
    LargePreview,
    /// One up to 4096 pixels per side, to zoom into.
    FullPreview,
}

impl Rendition {
    /// The standard thumbnail supplies two pixels per logical point at
    /// the baseline tile size. Allow a little room for scale rounding.
    pub fn for_thumbnail_scale(pixels_per_point: f32) -> Self {
        if pixels_per_point > 2.01 {
            Self::SharpThumbnail
        } else {
            Self::Thumbnail
        }
    }
}

/// A decoded frame with tightly packed, straight-alpha BGRA8 pixels.
#[derive(Clone, Debug)]
pub struct Frame(Arc<RgbaImage>);

impl Frame {
    fn new(image: RgbaImage) -> Self {
        Self(Arc::new(image))
    }
    pub(crate) fn from_bgra8(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        RgbaImage::from_raw(width, height, pixels).map(Self::new)
    }

    pub fn dimensions(&self) -> (u32, u32) {
        self.0.dimensions()
    }

    pub fn bgra8(&self) -> &[u8] {
        self.0.as_raw()
    }

    pub fn into_bgra8(self) -> Vec<u8> {
        Arc::unwrap_or_clone(self.0).into_raw()
    }
}

/// Crop to the tile's aspect ratio before resampling, so a wide or tall
/// source retains detail at the size it will actually be displayed.
pub fn cover_thumbnail(source: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    cover_with_filter(source, width, height, image::imageops::FilterType::Triangle)
}

fn cover_with_filter(
    source: &RgbaImage,
    width: u32,
    height: u32,
    filter: image::imageops::FilterType,
) -> RgbaImage {
    use image::imageops::{crop_imm, resize};
    let (w, h) = source.dimensions();
    if w == 0 || h == 0 {
        return image::RgbaImage::new(width, height);
    }
    // Crop the source before resizing: even an extreme panorama never
    // allocates an oversized intermediate image. Keep the center and
    // aspect ratio, with only source-pixel rounding at the crop edges.
    let (cw, ch) = if u64::from(w) * u64::from(height) > u64::from(h) * u64::from(width) {
        (
            ((u64::from(h) * u64::from(width) / u64::from(height)) as u32).max(1),
            h,
        )
    } else {
        (
            w,
            ((u64::from(w) * u64::from(height) / u64::from(width)) as u32).max(1),
        )
    };
    let crop = crop_imm(source, (w - cw) / 2, (h - ch) / 2, cw, ch);
    resize(&*crop, width, height, filter)
}

/// An icon's own colours, softened into a backdrop for the unblurred icon.
/// The same calculation works in RGBA and BGRA channel order.
pub fn thumbnail_glow(source: &RgbaImage, width: u32, height: u32, light: bool) -> RgbaImage {
    use image::imageops::{FilterType, fast_blur, resize};
    const GRID: u32 = 12;
    let base = if light { 240. } else { 22. };
    let (w, h) = source.dimensions();
    if w == 0 || h == 0 {
        let base = base as u8;
        return image::RgbaImage::from_pixel(width, height, image::Rgba([base, base, base, 255]));
    }
    // Average the icon into a coarse grid, weighting vivid pixels
    // above grey and black ones, so a dark icon still glows in the
    // colours it has. Shrinking this far does most of the blurring.
    let mut cells = image::RgbaImage::new(GRID, GRID);
    for (cx, cy, cell) in cells.enumerate_pixels_mut() {
        let (x0, x1) = (cx * w / GRID, ((cx + 1) * w / GRID).max(cx * w / GRID + 1));
        let (y0, y1) = (cy * h / GRID, ((cy + 1) * h / GRID).max(cy * h / GRID + 1));
        let (mut sum, mut weight, mut cover, mut n) = ([0f32; 3], 0f32, 0f32, 0f32);
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                let p = source.get_pixel(x, y).0;
                let a = p[3] as f32 / 255.;
                let max = p[..3].iter().copied().max().unwrap() as f32;
                let min = p[..3].iter().copied().min().unwrap() as f32;
                let vivid = 0.08 + (max - min) / 255. * (max / 255.);
                for c in 0..3 {
                    sum[c] += p[c] as f32 * a * vivid;
                }
                weight += a * vivid;
                cover += a;
                n += 1.;
            }
        }
        let colour = sum.map(|v| if weight > 0. { v / weight } else { 0. });
        *cell = image::Rgba([
            colour[0] as u8,
            colour[1] as u8,
            colour[2] as u8,
            (cover / n.max(1.) * 255.) as u8,
        ]);
    }
    let large = resize(&cells, width, height, FilterType::Triangle);
    let mut out = fast_blur(&large, width.max(height) as f32 / 12.);
    for p in out.pixels_mut() {
        let [r, g, b, a] = p.0.map(|v| v as f32);
        // Richer colour, and a brightness held in a dim band: a white
        // icon glows grey, a vivid one glows in its hue, never glaring.
        let mean = (r + g + b) / 3.;
        let rich = [r, g, b].map(|c| (mean + (c - mean) * 1.35).clamp(0., 255.));
        let max = rich.iter().copied().fold(1f32, f32::max);
        let alpha = a / 255. * 0.8;
        for c in 0..3 {
            // On a light tile the glow is a pale wash of the hue
            // instead: the colour's distance from white, softened.
            let tint = if light {
                255. - (255. - rich[c]) * 0.3
            } else {
                rich[c] * (50. + 0.2 * max) / max
            };
            p.0[c] = (base * (1. - alpha) + tint * alpha).round() as u8;
        }
        p.0[3] = 255;
    }
    out
}

/// Uses a sandboxed worker to decode new images. A frontend can ship
/// `jellyfiche-preview-worker` or dispatch the same worker modes in its own binary.
#[derive(Clone, Debug)]
pub struct Decoder {
    executable: PathBuf,
}

impl Decoder {
    /// The path must refer to a trusted executable that implements
    /// [`dispatch_worker`], given whole: a relative one would be looked up
    /// in `PATH` or the current folder, where a planted program would run
    /// in its place, outside the sandbox it is trusted to set up.
    ///
    /// # Panics
    ///
    /// If `executable` is not absolute.
    pub fn new(executable: PathBuf) -> Self {
        assert!(
            executable.is_absolute(),
            "the preview worker must be given by an absolute path, not {executable:?}"
        );
        Self { executable }
    }

    /// A moving picture's frames and how long each lasts, or an error for a
    /// still one. Off the UI thread, as [`Self::decode`] is.
    pub fn decode_moving(&self, path: &Path) -> io::Result<Vec<(Frame, Duration)>> {
        let fd = open(
            path,
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let pin = File::from(fd);
        let about = pin.metadata()?;
        if !about.is_file() || about.len() > MAX_INPUT {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let input = File::open(crate::linux::fd_path(&pin))?;
        // Over its pixels, each frame's time.
        let most = MOVING + (1 << 20);
        let command = Command::new(&self.executable);
        let args = ["--moving-worker-v1"];
        let bytes = run_for_bytes(command, input, &args, most, 5, &|| false)?;
        read_moving(&bytes).ok_or_else(|| io::Error::other("Invalid worker reply"))
    }

    /// Decode off the UI thread. The cancellation callback is checked while
    /// the worker is running. Each output row is exactly four bytes per pixel.
    pub fn decode(
        &self,
        path: &Path,
        rendition: Rendition,
        cancelled: impl Fn() -> bool,
    ) -> io::Result<Frame> {
        let edge = match rendition {
            Rendition::Thumbnail => EDGE,
            Rendition::SharpThumbnail => SHARP_EDGE,
            Rendition::LargePreview => LARGE_EDGE,
            Rendition::FullPreview => FULL_EDGE,
        };
        decode_at(&self.executable, path, cancelled, edge)
    }
}

/// Dispatch the worker command before initializing a GUI or reading input.
/// Returns None for other commands and leaves their arguments available.
pub fn dispatch_worker(
    mode: Option<&OsStr>,
    mut args: impl Iterator<Item = OsString>,
) -> Option<i32> {
    let video = match mode.and_then(OsStr::to_str)? {
        "--cache-worker-v1" => {
            return Some(worker(
                false,
                Some(args.filter_map(|arg| arg.into_string().ok()).collect()),
                EDGE,
            ));
        }
        "--moving-worker-v1" => return Some(moving_worker()),
        crate::pdf::MODE => return Some(crate::pdf::worker()),
        crate::reading::MODE => return Some(crate::reading::worker(args.next())),
        "--image-worker-v1" => false,
        "--poster-worker-v1" => true,
        _ => return None,
    };
    let edge = match args.next().as_deref().and_then(OsStr::to_str) {
        Some("--large") => LARGE_EDGE,
        Some("--full") => FULL_EDGE,
        Some("--sharp") => SHARP_EDGE,
        _ => EDGE,
    };
    Some(worker(video, None, edge))
}

fn decode_at(
    executable: &Path,
    path: &Path,
    cancelled: impl Fn() -> bool,
    edge: u32,
) -> io::Result<Frame> {
    // Only standard thumbnails go through the cache.
    let large = edge != EDGE;
    let fd = open(
        path,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let pin = File::from(fd);
    let before = pin.metadata()?;
    if !before.is_file() {
        return Err(io::Error::other("Not a regular file"));
    }
    let key = crate::file_types::type_key(path.file_name().unwrap_or_default());
    // TypeScript's names end as recordings' do: only what's in it tells.
    // From a phone or camera, looking would fetch all of it.
    if key == "TS" && (crate::watch::gvfs(path) || !is_recording(&pin)?) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let video = is_video(path) || key == "TS";
    // A Live Photo's clip on a phone (a video beside a photo of the same
    // name) shows its photo: an iPhone doesn't send those clips over the
    // camera link, and asking for one held every other fetch for the 30
    // seconds GVfs waits before giving up.
    if video
        && crate::watch::gvfs(path)
        && let Some(photo) = live_photo(path)
    {
        return decode_at(executable, &photo, cancelled, edge);
    }
    // Music, AppImages and camera raws can be large; the worker reads only
    // their picture.
    let embedded = crate::file_types::embedded_art(&key) || crate::file_types::camera_raw(&key);
    let pdf = key == "PDF";
    if !video && !embedded && !pdf && before.len() > MAX_INPUT {
        return Err(io::Error::other("Preview exceeds input budget"));
    }
    let gvfs = crate::watch::gvfs(path);
    // A PDF is read all over, which fetches it from anywhere.
    if (video && camera_link(path) || pdf && gvfs) && before.len() > GVFS_VIDEO_MAX {
        return Err(io::Error::other("Too large to fetch for a preview"));
    }
    let failure = gvfs.then(|| gvfs_failure_key(path, &before));
    if let Some(key) = &failure
        && GVFS_FAILED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(key)
    {
        return Err(io::Error::other("The device couldn't send it"));
    }
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let version = crate::catalog::Version::at(path, &before);
    let cache = (!large)
        .then(|| crate::thumbnail_cache::Source::new(path, &before))
        .flatten();
    let mut hit = None;
    if !large
        && let Some(key) = &cache
        && let Some(file) = key.open()
    {
        let args = [
            "--cache-worker-v1",
            &key.uri,
            &key.mtime,
            &key.size,
            &key.version,
        ];
        hit = run_command(
            Command::new(executable),
            file,
            &args,
            false,
            EDGE,
            &cancelled,
        )
        .ok();
        if hit.is_some() {
            key.touch();
        }
    }
    let fresh = hit.is_none();
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let pixels = match hit {
        Some(p) => p,
        None => {
            // Opened only now, once the cache has missed: on a phone or
            // camera (GVfs), opening a file fetches all of it, so a
            // thumbnail already made cost the whole photo again.
            let _fetching = if gvfs {
                Some(Turn::acquire(&GVFS_FETCHING, GVFS_FETCHES, &cancelled)?)
            } else {
                None
            };
            // A file the device couldn't send is remembered, so it isn't
            // asked for, and waited on, again.
            let remember = |error: io::Error| {
                if let Some(key) = failure.clone()
                    && error.kind() != io::ErrorKind::Interrupted
                {
                    GVFS_FAILED
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(key);
                }
                error
            };
            let input = File::open(crate::linux::fd_path(&pin)).map_err(remember)?;
            let mode = if video {
                "--poster-worker-v1"
            } else {
                "--image-worker-v1"
            };
            let args = match edge {
                LARGE_EDGE => &[mode, "--large"][..],
                FULL_EDGE => &[mode, "--full"][..],
                SHARP_EDGE => &[mode, "--sharp"][..],
                _ => &[mode][..],
            };
            // From a phone or camera, the file is fetched once opened: its
            // preview is finished and kept even if no longer wanted, so the
            // fetch isn't wasted, and coming back shows it at once.
            let stop = || !gvfs && cancelled();
            match pdf {
                true => {
                    let _drawing = Turn::acquire(&PDF_DRAWING, PDF_DRAWINGS, &cancelled)?;
                    first_page(executable, path, edge)?
                }
                false => run_command(Command::new(executable), input, args, video, edge, &stop)
                    .map_err(remember)?,
            }
        }
    };
    check_source_version(path, version)?;
    if fresh
        && !large
        && (gvfs || !cancelled())
        && let Some(key) = cache
    {
        let _ = key.store(&pixels);
    }
    Ok(Frame::new(pixels))
}

/// A PDF's first page, up to `edge` long, drawn by the worker that draws them
/// all.
fn first_page(executable: &Path, path: &Path, edge: u32) -> io::Result<RgbaImage> {
    let unreadable = |_| io::Error::other("The PDF can't be read");
    let mut pdf =
        crate::pdf::Pdf::open(executable.to_owned(), path, "".into()).map_err(unreadable)?;
    let (width, height) = pdf.sizes()[0];
    let wide = edge as f32 * (width / height).min(1.);
    let page = pdf.draw(0, wide as u32)?;
    let (width, height) = page.dimensions();
    RgbaImage::from_raw(width, height, page.into_bgra8())
        .ok_or_else(|| io::Error::other("Invalid page"))
}

fn check_source_version(path: &Path, version: crate::catalog::Version) -> io::Result<()> {
    if crate::catalog::Version::at(path, &std::fs::symlink_metadata(path)?) != version {
        return Err(io::Error::other("Source changed"));
    }
    Ok(())
}
fn run_command(
    command: Command,
    input: File,
    args: &[&str],
    video: bool,
    edge: u32,
    cancelled: &impl Fn() -> bool,
) -> io::Result<RgbaImage> {
    let most = HEADER + edge as usize * edge as usize * 4;
    // A large rendition may decode a whole photo: it has as long as a
    // video's poster.
    let seconds = if video || edge > EDGE { 5 } else { 2 };
    let bytes = run_for_bytes(command, input, args, most, seconds, cancelled)?;
    if bytes.len() < HEADER || &bytes[..4] != b"STL1" {
        return Err(io::Error::other("Invalid worker reply"));
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let h = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if w == 0 || h == 0 || w > edge || h > edge || bytes.len() != HEADER + (w * h * 4) as usize {
        return Err(io::Error::other("Invalid pixel dimensions"));
    }
    RgbaImage::from_raw(w, h, bytes[HEADER..].to_vec())
        .ok_or_else(|| io::Error::other("Invalid pixels"))
}
/// What a worker writes out, `most` bytes of it at the most, in `seconds`.
pub(crate) fn run_for_bytes(
    mut command: Command,
    input: File,
    args: &[&str],
    most: usize,
    seconds: u64,
    cancelled: &impl Fn() -> bool,
) -> io::Result<Vec<u8>> {
    let mut proc = command
        .args(args)
        .env_clear()
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut errors = proc.stderr.take().unwrap();
    // Preserve a small tail for actionable containment/driver failures. Draining
    // prevents a verbose worker blocking on stderr; storage stays bounded.
    let diagnostics = thread::spawn(move || {
        let mut tail = std::collections::VecDeque::with_capacity(4096);
        let mut chunk = [0; 1024];
        while let Ok(n) = errors.read(&mut chunk) {
            if n == 0 {
                break;
            }
            for byte in &chunk[..n] {
                if tail.len() == 4096 {
                    tail.pop_front();
                }
                tail.push_back(*byte);
            }
        }
        String::from_utf8_lossy(&tail.into_iter().collect::<Vec<_>>()).into_owned()
    });
    let output = proc.stdout.take().unwrap();
    let read = thread::spawn(move || {
        let mut bytes = Vec::new();
        output
            .take(most as u64 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    use rustix::{
        event::{PollFd, PollFlags, Timespec, poll},
        process::{Pid, PidfdFlags, pidfd_open},
    };
    // A pidfd becomes readable on exit. Keep the short cancellation interval
    // even on kernels that do not expose pidfds.
    let mut exit_fd = pidfd_open(Pid::from_child(&proc), PidfdFlags::empty()).ok();
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 5_000_000,
    };
    let start = Instant::now();
    let status = loop {
        if let Some(status) = proc.try_wait()? {
            break status;
        }
        if cancelled() || start.elapsed() >= Duration::from_secs(seconds) {
            let _ = proc.kill();
            let _ = proc.wait();
            let _ = read.join();
            let _ = diagnostics.join();
            return Err(io::Error::other("Preview cancelled or timed out"));
        }
        if let Some(fd) = &exit_fd {
            if poll(&mut [PollFd::new(fd, PollFlags::IN)], Some(&timeout)).is_err() {
                exit_fd = None;
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    };
    let bytes = read
        .join()
        .map_err(|_| io::Error::other("Preview reader stopped"))??;
    let diagnostic = diagnostics.join().unwrap_or_default();
    if !status.success() {
        let summary = match status.code() {
            Some(70) => "Preview containment unavailable",
            Some(72) => "Unsupported container, codec or image variant",
            _ => "Preview decode failed or exceeded its budget",
        };
        let detail: String = diagnostic
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        let detail = detail
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        let detail: String = detail.chars().take(512).collect();
        return Err(io::Error::other(if detail.is_empty() {
            summary.to_owned()
        } else {
            format!("{summary}: {detail}")
        }));
    }
    match bytes.len() > most {
        true => Err(io::Error::other("Invalid worker reply")),
        false => Ok(bytes),
    }
}

#[cfg(test)]
mod moving_tests {
    use super::*;

    fn gif(frames: u8, edge: u32) -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut data);
        for i in 0..frames {
            let shade = image::Rgba([i * 40, 0, 200, 255]);
            let picture = RgbaImage::from_pixel(edge, edge, shade);
            let lasts = image::Delay::from_numer_denom_ms(u32::from(i) * 50, 1);
            let frame = image::Frame::from_parts(picture, 0, 0, lasts);
            encoder.encode_frame(frame).unwrap();
        }
        drop(encoder);
        data
    }

    #[test]
    fn each_frame_comes_with_its_time() {
        let frames = moving_frames(&gif(3, 40), 1 << 20).unwrap();
        let times: Vec<_> = frames.iter().map(|(_, lasts)| *lasts).collect();
        // No time at all is a tenth of a second, as browsers have it.
        assert_eq!(times, [100, 50, 100]);
        assert!(
            frames
                .iter()
                .all(|(picture, _)| picture.dimensions() == (40, 40))
        );
        assert_ne!(frames[0].0, frames[2].0);
    }
    #[test]
    fn one_too_large_is_shown_smaller_and_whole() {
        // Room for two of its six frames at full size.
        let frames = moving_frames(&gif(6, 100), 2 * 40_000).unwrap();
        assert_eq!(frames.len(), 6);
        assert!(
            frames
                .iter()
                .all(|(picture, _)| picture.dimensions() == (50, 50))
        );
    }
    #[test]
    fn a_still_one_isnt_moving() {
        let error = moving_frames(&gif(1, 10), 1 << 20).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        assert!(moving_frames(b"no picture", 1 << 20).is_err());
    }
    #[test]
    fn a_reply_that_doesnt_add_up_is_refused() {
        let mut reply = b"STM1".to_vec();
        for number in [1u32, 1, 2] {
            reply.extend(number.to_le_bytes());
        }
        for lasts in [50u32, 60] {
            reply.extend(lasts.to_le_bytes());
            reply.extend([1, 2, 3, 255]);
        }
        let frames = read_moving(&reply).unwrap();
        assert_eq!(frames[1].1, Duration::from_millis(60));
        assert!(read_moving(&reply[..reply.len() - 1]).is_none());
        reply[12] = 3;
        assert!(read_moving(&reply).is_none());
    }
}

#[cfg(test)]
mod rendition_tests {
    use super::Rendition;

    #[test]
    fn sharp_thumbnails_are_for_high_density_displays() {
        assert_eq!(Rendition::for_thumbnail_scale(2.0), Rendition::Thumbnail);
        assert_eq!(
            Rendition::for_thumbnail_scale(2.25),
            Rendition::SharpThumbnail
        );
    }
}

#[cfg(test)]
mod gvfs_fetch_tests {
    use super::{GVFS_FETCHES, GVFS_FETCHING, Turn, live_photo};

    #[test]
    fn a_live_photos_clip_is_shown_by_its_photo() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["IMG_0021.JPG", "IMG_0021.MOV", "IMG_0018.MOV"] {
            std::fs::write(folder.path().join(name), b"").unwrap();
        }
        assert_eq!(
            live_photo(&folder.path().join("IMG_0021.MOV")),
            Some(folder.path().join("IMG_0021.JPG"))
        );
        // A video on its own is fetched as itself.
        assert_eq!(live_photo(&folder.path().join("IMG_0018.MOV")), None);
    }

    #[test]
    fn fetches_from_a_phone_go_a_few_at_a_time_and_give_up_once_unwanted() {
        let held: Vec<_> = (0..GVFS_FETCHES)
            .map(|_| Turn::acquire(&GVFS_FETCHING, GVFS_FETCHES, &|| false).unwrap())
            .collect();
        // Every turn taken: one no longer wanted gives up rather than wait.
        let error = Turn::acquire(&GVFS_FETCHING, GVFS_FETCHES, &|| true)
            .err()
            .unwrap();
        assert_eq!(error.kind(), std::io::ErrorKind::Interrupted);
        // One given back, the next gets its turn.
        drop(held);
        let again = Turn::acquire(&GVFS_FETCHING, GVFS_FETCHES, &|| false);
        assert!(again.is_ok());
    }
}

#[cfg(test)]
mod containment_tests {
    #[test]
    fn worker_failure_keeps_bounded_actionable_diagnostics() {
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.args(["-c", "i=0; while [ $i -lt 2000 ]; do printf 'driver diagnostic\n' >&2; i=$((i+1)); done; printf 'decoder unavailable\n' >&2; exit 1"]);
        let error = super::run_command(
            cmd,
            tempfile::tempfile().unwrap(),
            &[],
            true,
            super::EDGE,
            &|| false,
        )
        .unwrap_err()
        .to_string();
        assert!(error.ends_with("decoder unavailable"));
        assert!(error.len() < 600);
    }
    // Install the irreversible worker policy only in a subprocess of the test harness.
    #[test]
    fn policy_denies_additional_authority() {
        const MARKER: &str = "JELLYFICHE_TEST_POLICY_CHILD";
        if std::env::var_os(MARKER).is_some() {
            super::sandbox(false, super::EDGE).unwrap();
            let denied = std::fs::File::open("/etc/passwd").is_err()
                && std::net::TcpListener::bind(("127.0.0.1", 0)).is_err()
                && std::process::Command::new("/bin/true").status().is_err();
            std::process::exit(if denied { 0 } else { 1 });
        }
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "media::containment_tests::policy_denies_additional_authority",
                "--nocapture",
            ])
            .env(MARKER, "1")
            .status()
            .unwrap();
        assert!(result.success());
    }
}

#[cfg(test)]
mod heic_tests {
    use super::*;

    #[test]
    fn tiles_come_from_the_preview_and_large_ones_from_the_photo() {
        // A 24 megapixel phone photo: its preview for a tile, the photo
        // itself for quick look and large tiles.
        assert!(heic_preview_first(5712, 4284, EDGE));
        assert!(!heic_preview_first(5712, 4284, SHARP_EDGE));
        assert!(!heic_preview_first(5712, 4284, LARGE_EDGE));
        // A 48 megapixel one is too big to decode whole: its preview always.
        assert!(heic_preview_first(8064, 6048, LARGE_EDGE));
    }
}

#[cfg(test)]
mod decoder_tests {
    #[test]
    #[should_panic(expected = "absolute path")]
    fn a_worker_named_without_its_whole_path_is_refused() {
        // Looked up in PATH or the current folder, a planted program would
        // run in the worker's place, unsandboxed.
        let _ = super::Decoder::new("jellyfiche-preview-worker".into());
    }

    #[test]
    fn a_worker_given_whole_is_taken() {
        let _ = super::Decoder::new("/proc/self/exe".into());
    }
}

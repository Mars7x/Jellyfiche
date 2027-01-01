//! Decode coordinated snapshots into the BGRA buffers expected by Quick Look.
use image::{AnimationDecoder, RgbaImage};
use std::{
    ffi::{CString, c_char},
    io,
    path::Path,
};
unsafe extern "C" {
    fn jf_poster(path: *const c_char, to: *const c_char, edge: i32, fraction: f64) -> bool;
    fn jf_render(path: *const c_char, to: *const c_char, edge: i32) -> bool;
}
// Use the same sampling positions and flat-frame rejection as the desktop.
#[path = "../../../crates/jellyfiche-core/src/poster_choice.rs"]
mod poster_choice;

pub enum Kind {
    Image,
    Video,
    Pdf,
}

pub fn thumbnail(source: crate::Source, kind: Kind) -> anyhow::Result<skaera::RenderImage> {
    use skaera::ios::files::{Access, coordinate};
    let grant = source.resolve()?;
    coordinate(&grant.path, Access::Read, |path| {
        anyhow::ensure!(
            path.symlink_metadata()?.is_file(),
            "Expected a regular file"
        );
        let pixels = match kind {
            Kind::Pdf => {
                let pdf = jellyfiche_core::pdf::Pdf::open(path, "".into())
                    .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
                let (w, h) = pdf.sizes()[0];
                let width = (384. * w / w.max(h)).round().max(1.) as u32;
                let (width, bytes) = pdf.draw(0, width)?;
                let height = bytes.len() as u32 / (width * 4);
                RgbaImage::from_raw(width, height, bytes)
                    .ok_or(io::Error::from(io::ErrorKind::InvalidData))?
            }
            Kind::Video => {
                let temp = tempfile::tempdir()?;
                let dest = temp.path().join("poster.png");
                let from = CString::new(path.as_os_str().as_encoded_bytes())?;
                let to = CString::new(dest.as_os_str().as_encoded_bytes())?;
                let candidates = poster_choice::POSITIONS
                    .into_iter()
                    .chain([0.])
                    .map(|fraction| {
                        // SAFETY: both strings live through this synchronous frame extraction.
                        if !unsafe { jf_poster(from.as_ptr(), to.as_ptr(), 384, fraction) } {
                            return Err(io::ErrorKind::InvalidData.into());
                        }
                        image::open(&dest).map_err(io::Error::other)
                    });
                let mut frame = poster_choice::pick(candidates)?.into_rgba8();
                bgra(&mut frame);
                frame
            }
            Kind::Image => decode_at(path, 384)?,
        };
        Ok(skaera::RenderImage::new([image::Frame::new(pixels)]))
    })
}
fn bgra(image: &mut RgbaImage) {
    for p in image.pixels_mut() {
        p.0.swap(0, 2)
    }
}
fn decode_at(path: &Path, edge: i32) -> io::Result<RgbaImage> {
    let temp = tempfile::tempdir()?;
    let dest = temp.path().join("frame.png");
    let from = CString::new(path.as_os_str().as_encoded_bytes())?;
    let to = CString::new(dest.as_os_str().as_encoded_bytes())?;
    // SAFETY: both terminated paths remain live during the synchronous decode.
    if !unsafe { jf_render(from.as_ptr(), to.as_ptr(), edge) } {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut image = image::open(dest).map_err(io::Error::other)?.into_rgba8();
    bgra(&mut image);
    Ok(image)
}
pub fn decode(path: &Path, _: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, 640)
}
pub fn decode_large(path: &Path, _: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, 3072)
}
pub fn decode_full(path: &Path, _: impl Fn() -> bool) -> io::Result<RgbaImage> {
    decode_at(path, 4096)
}
pub fn decode_moving(path: &Path) -> io::Result<Vec<image::Frame>> {
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut frames =
        match crate::file_types::type_key(path.file_name().unwrap_or_default()).as_str() {
            "GIF" => image::codecs::gif::GifDecoder::new(file)
                .map_err(io::Error::other)?
                .into_frames(),
            "WEBP" => image::codecs::webp::WebPDecoder::new(file)
                .map_err(io::Error::other)?
                .into_frames(),
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
    let mut bytes = 0;
    let mut out = vec![];
    for frame in frames.by_ref() {
        let mut frame = frame.map_err(io::Error::other)?;
        bytes += frame.buffer().len();
        if bytes > 48 << 20 || out.len() >= 500 {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        bgra(frame.buffer_mut());
        out.push(frame);
    }
    if out.len() < 2 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(out)
}

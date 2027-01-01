//! Decode coordinated snapshots into the BGRA buffers expected by Quick Look.
use image::{AnimationDecoder, RgbaImage};
use std::{
    ffi::{CString, c_char},
    io,
    path::Path,
};
unsafe extern "C" {
    fn jf_render(path: *const c_char, to: *const c_char, edge: i32) -> bool;
}
pub fn supported(key: &str) -> bool {
    matches!(key, "JPEG" | "JPG" | "PNG" | "WEBP" | "GIF" | "JXL")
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

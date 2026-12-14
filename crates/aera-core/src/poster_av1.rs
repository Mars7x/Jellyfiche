//! AV1 posters through rav1d, the Rust port of dav1d. rav1d exports only
//! dav1d's C-compatible API, so this module holds the `unsafe` calls; each
//! object it creates is released by a guard, including on errors. Runs in
//! the sandboxed poster worker: one thread, since it cannot create threads.
#![allow(unsafe_code)]
use rav1d::include::dav1d::{
    data::Dav1dData,
    dav1d::{Dav1dContext, Dav1dSettings},
    headers::{
        DAV1D_MC_BT709, DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422,
        DAV1D_PIXEL_LAYOUT_I444,
    },
    picture::Dav1dPicture,
};
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data,
};
use std::{io, mem::MaybeUninit, ptr::NonNull};

fn failed(code: i32) -> io::Error {
    io::Error::other(format!("AV1 decode failed ({code})"))
}

/// Owns the decoder context; `dav1d_close` releases it.
struct Decoder(Option<Dav1dContext>);
impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the context came from `dav1d_open` and is closed once.
        unsafe { dav1d_close(Some(NonNull::from(&mut self.0))) }
    }
}
/// Owns the input buffer while the decoder has not consumed it.
struct Input(Dav1dData);
impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: the buffer came from `dav1d_data_create`; unref of an
        // emptied buffer is a no-op.
        unsafe { dav1d_data_unref(Some(NonNull::from(&mut self.0))) }
    }
}
/// Owns a decoded picture; `dav1d_picture_unref` releases it.
struct Picture(Dav1dPicture);
impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: the picture is default (no-op) or filled by `dav1d_get_picture`.
        unsafe { dav1d_picture_unref(Some(NonNull::from(&mut self.0))) }
    }
}

/// Decodes one AV1 keyframe: the sequence header OBUs from the container
/// configuration (`av1C`, Matroska CodecPrivate) followed by one temporal unit.
pub fn decode(config: &[u8], sample: &[u8]) -> io::Result<image::DynamicImage> {
    if sample.len() > 4 << 20 {
        return Err(io::Error::other("Keyframe exceeds budget"));
    }
    let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
    // SAFETY: writes a complete, valid default settings value.
    let mut settings = unsafe {
        dav1d_default_settings(NonNull::new(settings.as_mut_ptr()).unwrap());
        settings.assume_init()
    };
    settings.n_threads = 1;
    settings.max_frame_delay = 1;
    settings.apply_grain = 0;
    settings.frame_size_limit = 16_777_216;
    let mut decoder = Decoder(None);
    // SAFETY: both pointers are valid for the call; the context is owned by
    // `decoder` from here on.
    let code = unsafe {
        dav1d_open(
            Some(NonNull::from(&mut decoder.0)),
            Some(NonNull::from(&mut settings)),
        )
    }
    .0;
    if code < 0 {
        return Err(failed(code));
    }
    let context = decoder.0.ok_or_else(|| failed(0))?;

    let mut input = Input(Dav1dData::default());
    let length = config.len() + sample.len();
    // SAFETY: allocates `length` bytes owned by `input`.
    let buffer = unsafe { dav1d_data_create(Some(NonNull::from(&mut input.0)), length) };
    if buffer.is_null() {
        return Err(io::ErrorKind::OutOfMemory.into());
    }
    // SAFETY: `buffer` holds exactly `length` writable bytes.
    let buffer = unsafe { std::slice::from_raw_parts_mut(buffer, length) };
    buffer[..config.len()].copy_from_slice(config);
    buffer[config.len()..].copy_from_slice(sample);

    let mut picture = Picture(Dav1dPicture::default());
    // A keyframe needs no references: feed it, then take the one picture.
    for _ in 0..16 {
        if input.0.sz > 0 {
            // SAFETY: `context` is open and `input` is a valid buffer.
            let code =
                unsafe { dav1d_send_data(Some(context), Some(NonNull::from(&mut input.0))) }.0;
            if code < 0 && code != -libc::EAGAIN {
                return Err(failed(code));
            }
        }
        // SAFETY: `context` is open; `picture` receives ownership.
        let code =
            unsafe { dav1d_get_picture(Some(context), Some(NonNull::from(&mut picture.0))) }.0;
        if code == 0 {
            return convert(&picture.0);
        }
        if code != -libc::EAGAIN || input.0.sz == 0 {
            return Err(failed(code));
        }
    }
    Err(failed(-libc::EAGAIN))
}

/// Converts a decoded picture, reducing high bit depths to 8 bits.
fn convert(picture: &Dav1dPicture) -> io::Result<image::DynamicImage> {
    let p = &picture.p;
    let (w, h) = (u32::try_from(p.w).ok(), u32::try_from(p.h).ok());
    let (Some(w), Some(h)) = (w, h) else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let shift = match p.layout {
        DAV1D_PIXEL_LAYOUT_I420 => Some((1, 1)),
        DAV1D_PIXEL_LAYOUT_I422 => Some((1, 0)),
        DAV1D_PIXEL_LAYOUT_I444 => Some((0, 0)),
        DAV1D_PIXEL_LAYOUT_I400 => None,
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    let wide = match p.bpc {
        8 => false,
        10 | 12 => true,
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    let stride = [picture.stride[0], picture.stride[1]].map(|s| usize::try_from(s).ok());
    let [Some(luma_stride), Some(chroma_stride)] = stride else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    // SAFETY: a decoded picture's sequence header outlives the picture.
    let (full_range, bt709) = picture.seq_hdr.map_or((false, true), |seq| {
        let seq = unsafe { seq.as_ref() };
        (seq.color_range != 0, seq.mtrx == DAV1D_MC_BT709)
    });
    let rows = |sub: u32| ((h + sub) >> sub) as usize;
    // SAFETY: dav1d planes span `stride * rows` bytes for the picture's
    // lifetime, which the caller's guard holds.
    let plane = |index: usize, stride: usize, rows: usize| -> io::Result<&[u8]> {
        let data = picture.data[index].ok_or(io::ErrorKind::InvalidData)?;
        Ok(unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), stride * rows) })
    };
    let luma = plane(0, luma_stride, h as usize)?;
    let chroma = match shift {
        Some((_, sy)) => Some([
            plane(1, chroma_stride, rows(sy))?,
            plane(2, chroma_stride, rows(sy))?,
        ]),
        None => None,
    };
    if !wide {
        let chroma = shift
            .zip(chroma)
            .map(|(shift, planes)| crate::poster::Chroma {
                planes,
                stride: [chroma_stride; 2],
                shift,
            });
        return crate::poster::yuv(w, h, (luma, luma_stride), chroma, full_range, bt709);
    }
    // 10/12-bit samples are little-endian u16: keep the high 8 bits.
    let down = (p.bpc - 8) as u32;
    let narrow = |plane: &[u8]| -> Vec<u8> {
        plane
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| (u16::from_le_bytes(b) >> down).min(255) as u8)
            .collect()
    };
    let luma = narrow(luma);
    let chroma = chroma.map(|[u, v]| [narrow(u), narrow(v)]);
    let chroma = shift
        .zip(chroma.as_ref())
        .map(|(shift, [u, v])| crate::poster::Chroma {
            planes: [u.as_slice(), v.as_slice()],
            stride: [chroma_stride / 2; 2],
            shift,
        });
    crate::poster::yuv(w, h, (&luma, luma_stride / 2), chroma, full_range, bt709)
}

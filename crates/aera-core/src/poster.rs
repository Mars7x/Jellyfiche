//! Video posters, read with bounded random access: picks the container (MP4
//! and MOV, Matroska and WebM, MPEG transport streams), finds a keyframe at a
//! good position and hands it to the codec's decoder (H.264, HEVC, Motion
//! JPEG, VP8, VP9 or AV1).
use crate::poster_choice::{POSITIONS, pick};
use std::{
    cell::Cell,
    io::{self, Read, Seek, SeekFrom},
    rc::Rc,
};
/// Read allowance for one attempt: parsing the header, or locating and
/// reading one candidate frame. Every attempt starts with a full allowance,
/// so a failed attempt never starves the first-keyframe fallback.
const BUDGET: u64 = 8 << 20;
/// Read allowance for parsing a movie's header: its index plus room for the
/// boxes around it. A phone's hour-long recording indexes in about 5 MB.
fn header_budget(moov: Option<(u64, u64)>) -> u64 {
    BUDGET.max(moov.map_or(0, |(start, end)| end - start) + (1 << 20))
}
struct Input {
    remaining: Rc<Cell<u64>>,
}
impl Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.remaining.get();
        if remaining == 0 {
            return Err(io::Error::other("Container inspection budget exhausted"));
        }
        let size = buf.len().min(remaining as usize);
        let n = crate::media::Stdin.read(&mut buf[..size])?;
        self.remaining.set(remaining - n as u64);
        Ok(n)
    }
}
impl Seek for Input {
    fn seek(&mut self, offset: SeekFrom) -> io::Result<u64> {
        crate::media::Stdin.seek(offset)
    }
}
pub fn frame() -> io::Result<image::DynamicImage> {
    let budget = Rc::new(Cell::new(BUDGET));
    let mut input = std::io::BufReader::new(Input {
        remaining: budget.clone(),
    });
    let mut sig = [0; 3 * 192 + 4];
    let n = input.read(&mut sig)?;
    input.rewind()?;
    if crate::poster_ts::sniff(&sig[..n]) {
        return crate::poster_ts::frame(input, &budget, BUDGET);
    }
    if sig[..4] != [0x1a, 0x45, 0xdf, 0xa3] {
        return mp4_frame(input, &budget);
    }
    let mut movie = matroska_demuxer::MatroskaFile::open(input).map_err(io::Error::other)?;
    let t = movie
        .tracks()
        .iter()
        .find(|t| {
            t.flag_enabled()
                && matches!(codec_id(t), "V_VP8" | "V_VP9" | "V_AV1" | "V_MPEG4/ISO/AVC")
                && t.video().is_some()
        })
        .ok_or(io::ErrorKind::Unsupported)?;
    let video = t.video().unwrap();
    if t.content_encodings().is_some()
        || video.alpha_mode().unwrap_or(0) != 0
        || video
            .display_width()
            .is_some_and(|n| n != video.pixel_width())
        || video
            .display_height()
            .is_some_and(|n| n != video.pixel_height())
        || [
            video.pixel_crop_left(),
            video.pixel_crop_top(),
            video.pixel_crop_right(),
            video.pixel_crop_bottom(),
        ]
        .into_iter()
        .flatten()
        .any(|n| n > 0)
    {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let codec = codec_id(t).to_owned();
    let private = t.codec_private().unwrap_or_default().to_vec();
    let track = t.track_number().get();
    // Seek positions in the segment's timestamp units, then the first keyframe.
    let duration = movie.info().duration().filter(|d| d.is_finite() && *d > 0.);
    let targets = duration
        .into_iter()
        .flat_map(|d| POSITIONS.map(|f| Some((d * f) as u64)))
        .chain([None]);
    pick(targets.map(|target| {
        budget.set(BUDGET);
        let Some(target) = target else {
            // The fallback reads from a fresh demuxer exactly as before seeking
            // existed: a seek resumes after its timestamp and could skip frame 0.
            let mut input = std::io::BufReader::new(Input {
                remaining: budget.clone(),
            });
            input.rewind()?;
            let mut first =
                matroska_demuxer::MatroskaFile::open(input).map_err(io::Error::other)?;
            return matroska_keyframe(&mut first, track, &codec, &private, false);
        };
        // Seeking uses the Cues index when present; without it the demuxer
        // walks clusters, bounded by the read allowance.
        movie.seek(target).map_err(io::Error::other)?;
        matroska_keyframe(&mut movie, track, &codec, &private, true)
    }))
}

/// Matroska strings may be NUL-padded (GStreamer writes `V_VP8\0`); readers
/// must ignore the padding.
fn codec_id(track: &matroska_demuxer::TrackEntry) -> &str {
    track.codec_id().trim_end_matches('\0')
}

/// Decodes the next displayed keyframe of `track`. After a seek the demuxer
/// resumes just past the cue point, so the next keyframe may be a GOP away.
fn matroska_keyframe(
    movie: &mut matroska_demuxer::MatroskaFile<io::BufReader<Input>>,
    track: u64,
    codec: &str,
    private: &[u8],
    seeking: bool,
) -> io::Result<image::DynamicImage> {
    let mut frame = matroska_demuxer::Frame::default();
    // Start at a random-access point. Never request an unbounded fallback seek.
    for _ in 0..if seeking { 1024 } else { 32 } {
        if !movie.next_frame(&mut frame).map_err(io::Error::other)? {
            break;
        }
        let data = &frame.data;
        if frame.track != track || frame.is_invisible || frame.is_keyframe == Some(false) {
            continue;
        }
        if data.len() > 4 << 20 {
            return Err(io::Error::other("Keyframe exceeds budget"));
        }
        if codec == "V_VP9" {
            return vp9(data);
        }
        if codec == "V_AV1" {
            // CodecPrivate is an `av1C` record: 4 header bytes, then OBUs.
            return crate::poster_av1::decode(private.get(4..).unwrap_or_default(), data);
        }
        if codec == "V_MPEG4/ISO/AVC" {
            let conf = rust_h264::nal::parse_avcc_config(private).map_err(io::Error::other)?;
            return avc(
                conf.sps_nals.into_iter().chain(conf.pps_nals),
                data,
                conf.length_size,
            );
        }
        if data.len() < 10 || data[0] & 0x11 != 0x10 || data[3..6] != [0x9d, 0x01, 0x2a] {
            continue;
        }
        let size = data.len() as u32;
        let pad = size % 2;
        let mut riff = Vec::with_capacity(20 + data.len() + pad as usize);
        riff.extend(b"RIFF");
        riff.extend((12 + size + pad).to_le_bytes());
        riff.extend(b"WEBPVP8 ");
        riff.extend(size.to_le_bytes());
        riff.extend(data);
        if pad != 0 {
            riff.push(0)
        }
        return crate::media::decode_still(riff);
    }
    Err(io::Error::other("No display keyframe in inspection budget"))
}

/// Payload start and end of the top-level `moov` box, found from box
/// headers alone. A fragmented file has hundreds of `moof`/`mdat` pairs after
/// it; parsing those would spend the read allowance before the first frame.
fn moov_bounds(input: &mut (impl Read + Seek), size: u64) -> io::Result<Option<(u64, u64)>> {
    let mut found = None;
    crate::poster_mov::top_level_boxes(input, 0, size, |kind, start, header, end| {
        if kind == b"moov" {
            found = Some((start + header, end));
            false
        } else {
            true
        }
    })?;
    Ok(found)
}

/// QuickTime poster time in seconds, when the file sets one. Read from the
/// raw `mvhd`, whose poster field the mp4 crate skips.
fn poster_seconds(input: &mut (impl Read + Seek), moov: (u64, u64)) -> Option<f64> {
    input.seek(SeekFrom::Start(moov.0)).ok()?;
    let mut head = vec![0; (moov.1 - moov.0).min(512) as usize];
    input.read_exact(&mut head).ok()?;
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?))
    };
    let mut at = 0;
    while at + 8 <= head.len() {
        let length = word(at)? as usize;
        if &head[at + 4..at + 8] == b"mvhd" {
            let body = at + 8;
            // Offsets of timescale, duration and poster time in v0 and v1.
            let (scale, duration, poster) = match head.get(body)? {
                0 => (
                    word(body + 12)?,
                    u64::from(word(body + 16)?),
                    word(body + 80)?,
                ),
                1 => (
                    word(body + 20)?,
                    u64::from(word(body + 24)?) << 32 | u64::from(word(body + 28)?),
                    word(body + 92)?,
                ),
                _ => return None,
            };
            return (scale != 0 && poster != 0 && u64::from(poster) < duration)
                .then(|| f64::from(poster) / f64::from(scale));
        }
        if length < 8 {
            return None;
        }
        at += length;
    }
    None
}

/// Sync sample (1-based) at or before `time` in track timescale units, from
/// the `stts` runs as `(sample_count, sample_delta)` and the `stss` list
/// (empty when every sample is a sync sample).
fn keyframe_at(deltas: &[(u32, u32)], sync: &[u32], time: u64) -> u32 {
    let time_of = |sample: u32| {
        let mut left = sample.saturating_sub(1);
        let mut t = 0u64;
        for &(count, delta) in deltas {
            let take = left.min(count);
            t += u64::from(take) * u64::from(delta);
            left -= take;
            if left == 0 {
                break;
            }
        }
        t
    };
    if !sync.is_empty() {
        let after = sync.partition_point(|&n| time_of(n) <= time);
        return sync[after.saturating_sub(1)];
    }
    // Every sample is a sync sample: take the one playing at `time`.
    let (mut t, mut sample) = (0u64, 1u32);
    for &(count, delta) in deltas {
        let span = u64::from(count) * u64::from(delta);
        if delta > 0 && t + span > time {
            return sample + ((time - t) / u64::from(delta)) as u32;
        }
        t += span;
        sample += count;
    }
    sample.saturating_sub(1).max(1)
}

fn mp4_frame(
    mut input: io::BufReader<Input>,
    budget: &Rc<Cell<u64>>,
) -> io::Result<image::DynamicImage> {
    let size = input.seek(SeekFrom::End(0))?;
    // Box headers are read unbuffered: seeks are free, headers are 8-16 bytes.
    let moov = moov_bounds(input.get_mut(), size)?;
    if moov.is_some_and(|(start, end)| end - start > crate::poster_mov::MOOV_MAX) {
        return Err(io::Error::other("MOV metadata exceeds poster budget"));
    }
    let header_end = moov.map_or(size, |(_, end)| end);
    let poster_time = moov.and_then(|bounds| poster_seconds(input.get_mut(), bounds));
    budget.set(header_budget(moov));
    input.rewind()?;
    let movie = mp4::Mp4Reader::read_header(&mut input, header_end).map_err(io::Error::other)?;
    // Cover art the author chose takes precedence over any frame.
    {
        use mp4::Metadata;
        if let Some(art) = movie.metadata().poster()
            && let Ok(image) = crate::media::decode_still(art.to_vec())
        {
            return Ok(image);
        }
    }
    let (id, track) = movie
        .tracks()
        .iter()
        .filter(|(_, t)| matches!(t.track_type(), Ok(mp4::TrackType::Video)))
        .min_by_key(|(id, t)| (t.trak.mdia.minf.stbl.stsd.avc1.is_none(), **id))
        .ok_or(io::ErrorKind::Unsupported)?;
    let mut sets = Vec::new();
    let mut len = 0;
    if let Some(avc) = &track.trak.mdia.minf.stbl.stsd.avc1 {
        let avcc = &avc.avcc;
        len = usize::from(avcc.length_size_minus_one) + 1;
        for nal in avcc
            .sequence_parameter_sets
            .iter()
            .chain(&avcc.picture_parameter_sets)
        {
            sets.extend([0, 0, 0, 1]);
            sets.extend_from_slice(&nal.bytes);
        }
    }
    let matrix = &track.trak.tkhd.matrix;
    let rot = match (matrix.a, matrix.b, matrix.c, matrix.d) {
        (65536, 0, 0, 65536) => 0,
        (0, 65536, -65536, 0) => 90,
        (-65536, 0, 0, -65536) => 180,
        (0, -65536, 65536, 0) => 270,
        _ => return Err(io::ErrorKind::Unsupported.into()),
    };
    let id = *id;
    // Fragments after `moov` are not parsed; `mvex` declares them.
    let fragmented = movie.is_fragmented() || movie.moov.mvex.is_some();
    // Candidate sync samples: the poster time, positions through the
    // duration, then the first keyframe; duplicates removed in order.
    let mut samples: Vec<u32> = Vec::new();
    if !fragmented {
        let mdhd = &track.trak.mdia.mdhd;
        let stbl = &track.trak.mdia.minf.stbl;
        let deltas: Vec<(u32, u32)> = stbl
            .stts
            .entries
            .iter()
            .map(|e| (e.sample_count, e.sample_delta))
            .collect();
        let sync = stbl.stss.as_ref().map_or(&[][..], |s| &s.entries[..]);
        let scale = f64::from(mdhd.timescale);
        let times = poster_time
            .map(|seconds| seconds * scale)
            .into_iter()
            .chain(POSITIONS.map(|f| mdhd.duration as f64 * f))
            .map(|t| keyframe_at(&deltas, sync, t as u64))
            .chain([keyframe_at(&deltas, sync, 0)]);
        for sample in times {
            if sample != 0 && !samples.contains(&sample) {
                samples.push(sample);
            }
        }
    }
    drop(movie);
    let codec = if len == 0 {
        budget.set(header_budget(moov));
        Some(crate::poster_mov::description(&mut input, size, id)?)
    } else {
        None
    };
    let decode = |bytes: &[u8]| match &codec {
        None => avc(rust_h264::nal::parse_annex_b(&sets).into_iter(), bytes, len),
        Some(codec) => codec.decode(bytes),
    };
    let pic = if fragmented {
        budget.set(BUDGET);
        let points = crate::poster_mov::random_access_points(input.get_mut(), size, id);
        let last = points.last().map(|&(time, _)| time);
        let mut walk = crate::poster_mov::FragmentWalk::new(header_end);
        let mut tried = Vec::new();
        // Each position is located only when reached: usually the first
        // candidate is detailed and the rest are never looked up.
        let candidates = POSITIONS.into_iter().map(Some).chain([None]);
        pick(candidates.map(|position| {
            budget.set(BUDGET);
            let start = match (position, last) {
                // The first fragment, found by walking from the start as before.
                (None, _) => Some(0),
                // An `mfra` index gives real keyframe times.
                (Some(f), Some(last)) => {
                    let target = (last as f64 * f) as u64;
                    let at = points.partition_point(|&(time, _)| time <= target);
                    at.checked_sub(1).map(|i| points[i].1)
                }
                // Otherwise byte position stands in for time; bitrate is
                // roughly constant.
                (Some(f), None) => walk.before(input.get_mut(), size, (size as f64 * f) as u64),
            }
            .ok_or(io::ErrorKind::NotFound)?;
            if tried.contains(&start) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            tried.push(start);
            decode(&crate::poster_mov::fragment_sample_at(
                &mut input, size, id, start,
            )?)
        }))?
    } else {
        budget.set(header_budget(moov));
        input.rewind()?;
        let mut movie =
            mp4::Mp4Reader::read_header(&mut input, header_end).map_err(io::Error::other)?;
        pick(samples.into_iter().map(|n| {
            budget.set(BUDGET);
            let sample = movie
                .read_sample(id, n)
                .map_err(io::Error::other)?
                .ok_or_else(|| io::Error::other("No sync sample in poster budget"))?;
            if !sample.is_sync {
                return Err(io::ErrorKind::Unsupported.into());
            }
            decode(&sample.bytes)
        }))?
    };
    Ok(match rot {
        90 => pic.rotate90(),
        180 => pic.rotate180(),
        270 => pic.rotate270(),
        _ => pic,
    })
}
fn avc<'a>(
    sets: impl Iterator<Item = rust_h264::nal::NalUnit<'a>>,
    sample: &[u8],
    len: usize,
) -> io::Result<image::DynamicImage> {
    use rust_h264::nal::parse_avcc;
    if sample.len() > 4 << 20 || !matches!(len, 1 | 2 | 4) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    avc_nals(sets, parse_avcc(sample, len))
}
/// A picture from H.264 parameter sets `sets` and one access unit's NAL
/// units `nals`, from whichever container they came.
pub(crate) fn avc_nals<'a>(
    sets: impl Iterator<Item = rust_h264::nal::NalUnit<'a>>,
    nals: Vec<rust_h264::nal::NalUnit<'_>>,
) -> io::Result<image::DynamicImage> {
    use rust_h264::{decoder::Decoder, nal::NalUnitType};
    let mut d = Decoder::new();
    let mut matrix = 2;
    // Phones and many cameras record full range (0-255) rather than video
    // range; both convert.
    let mut full_range = false;
    for nal in sets {
        if nal.nal_unit_type == NalUnitType::Sps {
            let info = rust_h264::nal::parse_sps_info(&nal)
                .map_err(|e| io::Error::other(e.to_string()))?;
            if !matches!(info.matrix, 1 | 2 | 5 | 6)
                || info.coded_width.saturating_mul(info.coded_height) > 16_777_216
            {
                return Err(io::ErrorKind::Unsupported.into());
            }
            matrix = info.matrix;
            full_range = info.full_range;
        }
        d.decode_nal(&nal)
            .map_err(|e| io::Error::other(e.to_string()))?;
    }
    if !nals
        .iter()
        .any(|n| n.nal_unit_type == NalUnitType::SliceIdr)
    {
        return Err(io::ErrorKind::Unsupported.into());
    }
    for nal in nals {
        d.decode_nal(&nal)
            .map_err(|e| io::Error::other(e.to_string()))?;
    }
    let f = d.flush().ok_or(io::ErrorKind::InvalidData)?;
    if f.bit_depth != 8
        || f.chroma_height() != f.height.div_ceil(2)
        || f.chroma_width() != f.width.div_ceil(2)
    {
        return Err(io::ErrorKind::Unsupported.into());
    }
    yuv420(
        f.width,
        f.height,
        [&f.y, &f.u, &f.v],
        [
            f.width as usize,
            f.chroma_width() as usize,
            f.chroma_width() as usize,
        ],
        full_range,
        matrix == 1,
    )
}
fn vp9(data: &[u8]) -> io::Result<image::DynamicImage> {
    let header =
        rusty_vp9::parse_uncompressed_header(&mut rusty_vp9::BitReader::new(data), &[(0, 0); 8])
            .map_err(io::Error::other)?;
    if !header.key_frame
        || !header.show_frame
        || header.profile != 0
        || header.width.saturating_mul(header.height) > 16_777_216
    {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut d = rusty_vp9::Vp9Decoder::new();
    d.push(data, None).map_err(io::Error::other)?;
    let f = d.next_frame().map_err(io::Error::other)?;
    yuv420(
        f.width,
        f.height,
        [&f.planes[0], &f.planes[1], &f.planes[2]],
        f.strides
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidData)?,
        false,
        header.color_space == 2,
    )
}
fn yuv420(
    w: u32,
    h: u32,
    planes: [&[u8]; 3],
    stride: [usize; 3],
    full_range: bool,
    bt709: bool,
) -> io::Result<image::DynamicImage> {
    let chroma = Chroma {
        planes: [planes[1], planes[2]],
        stride: [stride[1], stride[2]],
        shift: (1, 1),
    };
    yuv(
        w,
        h,
        (planes[0], stride[0]),
        Some(chroma),
        full_range,
        bt709,
    )
}

/// Chroma planes of a YUV picture: `[U, V]`, their strides, and the
/// horizontal and vertical subsampling shifts: (1, 1) is 4:2:0, (1, 0)
/// 4:2:2 and (0, 0) 4:4:4.
pub(crate) struct Chroma<'a> {
    pub planes: [&'a [u8]; 2],
    pub stride: [usize; 2],
    pub shift: (u32, u32),
}

/// Planar 8-bit YUV to RGB. Without `chroma` the picture is monochrome;
/// `full_range` means 0-255 luma rather than video range 16-235.
pub(crate) fn yuv(
    w: u32,
    h: u32,
    (luma, luma_stride): (&[u8], usize),
    chroma: Option<Chroma>,
    full_range: bool,
    bt709: bool,
) -> io::Result<image::DynamicImage> {
    if w == 0 || h == 0 || w.saturating_mul(h) > 16_777_216 {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let fits = |plane: &[u8], stride: usize, width: u32, height: u32| {
        stride >= width as usize && stride.saturating_mul(height as usize) <= plane.len()
    };
    if !fits(luma, luma_stride, w, h) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if let Some(c) = &chroma {
        let (sx, sy) = c.shift;
        if sx > 1 || sy > 1 {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let (cw, ch) = ((w + sx) >> sx, (h + sy) >> sy);
        if !(0..2).all(|i| fits(c.planes[i], c.stride[i], cw, ch)) {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    // Fixed-point (x256) YUV to RGB coefficients for V->R, U->G, V->G, U->B.
    let [vr, ug, vg, ub] = match (full_range, bt709) {
        (false, true) => [459, 55, 136, 541],
        (false, false) => [409, 100, 208, 516],
        (true, true) => [403, 48, 120, 475],
        (true, false) => [359, 88, 183, 454],
    };
    // Posters end at most `EDGE` pixels wide: convert at about twice that,
    // averaging luma over each block, instead of converting every source
    // pixel and discarding most of them in the final resize.
    let step = (w.max(h) / (2 * crate::media::EDGE)).clamp(1, 8) as usize;
    let (ow, oh) = ((w as usize / step).max(1), (h as usize / step).max(1));
    let area = (step * step) as i32;
    let img = image::RgbImage::from_fn(ow as u32, oh as u32, |x, y| {
        let (x, y) = (x as usize * step, y as usize * step);
        // `ow`/`oh` round down, so every block lies inside the plane.
        let mut sum = 0i32;
        for dy in 0..step {
            let row = (y + dy) * luma_stride + x;
            sum += luma[row..row + step]
                .iter()
                .map(|&p| i32::from(p))
                .sum::<i32>();
        }
        let l = if full_range {
            256 * (sum / area)
        } else {
            298 * (sum / area - 16)
        };
        let (u, v) = chroma.as_ref().map_or((0, 0), |c| {
            let (cx, cy) = ((x + step / 2) >> c.shift.0, (y + step / 2) >> c.shift.1);
            let at = |i: usize| i32::from(c.planes[i][cy * c.stride[i] + cx]) - 128;
            (at(0), at(1))
        });
        let (r, g, b) = (vr * v, -ug * u - vg * v, ub * u);
        image::Rgb([r, g, b].map(|c| ((l + c + 128) >> 8).clamp(0, 255) as u8))
    });
    Ok(image::DynamicImage::ImageRgb8(img))
}

#[cfg(test)]
mod tests {
    use super::keyframe_at;
    #[test]
    fn a_long_recording_index_fits_its_budget() {
        // An hour of iPhone video: a 4.9 MB index, which once exceeded 2 MB.
        let moov = Some((1000, 1000 + 4_877_662));
        assert!(super::header_budget(moov) > 4_877_662);
        const { assert!(4_877_662 <= crate::poster_mov::MOOV_MAX) };
        assert_eq!(super::header_budget(None), super::BUDGET);
    }
    #[test]
    fn keyframe_lookup_uses_decode_times() {
        // 100 samples of 10 units, keyframes every 25 samples.
        let deltas = [(100, 10)];
        let sync = [1, 26, 51, 76];
        assert_eq!(keyframe_at(&deltas, &sync, 0), 1);
        assert_eq!(keyframe_at(&deltas, &sync, 249), 1);
        assert_eq!(keyframe_at(&deltas, &sync, 250), 26);
        assert_eq!(keyframe_at(&deltas, &sync, 333), 26);
        assert_eq!(keyframe_at(&deltas, &sync, 10_000), 76);
        // Varying frame durations.
        assert_eq!(keyframe_at(&[(10, 100), (10, 10)], &[1, 11, 16], 1_040), 11);
        assert_eq!(keyframe_at(&[(10, 100), (10, 10)], &[1, 11, 16], 1_050), 16);
        // All-sync tracks pick the sample playing at the time.
        assert_eq!(keyframe_at(&deltas, &[], 0), 1);
        assert_eq!(keyframe_at(&deltas, &[], 335), 34);
        assert_eq!(keyframe_at(&deltas, &[], 99_999), 100);
    }
}

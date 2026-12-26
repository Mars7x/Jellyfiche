//! Decoding by the processor, for what no video chip here takes: the codecs
//! from before H.264, and those since in forms chips don't know.
//!
//! It's asked for frames as [`Chip`](crate::chip::Chip) is, and gives the
//! same: each is written to memory the graphics chip reads as it is. The
//! decoders are Rust, on a thread of their own, so one that gives up on a
//! broken file ends that thread and nothing else.
use crate::{
    Time,
    chip::{Back, Frame, Shape, configuration, kernel as k, write},
    decode::Times,
    source::{Codec, Packet, Picture, bad, header},
};
use std::{
    collections::VecDeque,
    io,
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

/// Packets given and frames not taken yet, together.
const AHEAD: usize = 6;
/// Memory for the frames kept about.
const KEPT: usize = 72 << 20;

/// A buffer the graphics chip reads frames from.
pub(crate) struct Memory {
    pub(crate) bytes: k::Mapped,
    pub(crate) shared: Arc<OwnedFd>,
    pub(crate) key: u64,
    length: usize,
}
/// Buffers to use again.
#[derive(Default)]
pub(crate) struct Pool(Mutex<Vec<Memory>>);
impl Pool {
    pub(crate) fn take(&self, length: usize) -> io::Result<Memory> {
        let mut free = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        free.retain(|memory| memory.length == length);
        // Not one that's still being drawn: whoever draws has it open.
        let idle = free.iter().position(|m| Arc::strong_count(&m.shared) == 1);
        if let Some(at) = idle {
            return Ok(free.swap_remove(at));
        }
        drop(free);
        let (bytes, shared) = k::memory(length)?;
        let key = rustix::fs::fstat(&shared)?.st_ino;
        Ok(Memory {
            bytes,
            shared: Arc::new(shared),
            key,
            length,
        })
    }
    pub(crate) fn back(&self, memory: Option<Memory>) {
        let mut free = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        free.extend(memory);
    }
}

/// A packet for the thread, or word that there are no more.
struct Given {
    packet: Option<Packet>,
    seen: bool,
}
enum Made {
    /// A packet's been decoded.
    Room,
    Frame(Frame),
    /// The last frame's out.
    Done,
    Failed(io::Error),
}

pub struct Soft {
    picture: Picture,
    pool: Arc<Pool>,
    to: Sender<Given>,
    from: Receiver<Made>,
    /// What the thread's said and nobody's asked for yet.
    ready: VecDeque<Frame>,
    failed: Option<io::Error>,
    /// Packets given and not decoded.
    inside: usize,
    fresh: bool,
    draining: bool,
    done: bool,
    stop: Arc<AtomicBool>,
}
impl Soft {
    pub fn open(picture: &Picture) -> io::Result<Self> {
        // Before anything's begun: whether this computer can show them.
        let pool = Arc::new(Pool::default());
        pool.back(Some(pool.take(4096)?));
        Self::begin(picture, pool)
    }
    fn begin(picture: &Picture, pool: Arc<Pool>) -> io::Result<Self> {
        let ((to, given), (made, from)) = (channel::<Given>(), channel());
        let stop = Arc::new(AtomicBool::new(false));
        let mut work = Work {
            decoder: Decoder::new(picture)?,
            picture: picture.clone(),
            pool: pool.clone(),
            made,
            times: Times::default(),
            first: None,
            references: 0,
            some: false,
            missed: 0,
        };
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("video decoder".into())
            .spawn(move || {
                while let Ok(given) = given.recv() {
                    if stopped.load(Relaxed) {
                        return;
                    }
                    let last = given.packet.is_none();
                    let said = match work.decode(given) {
                        Ok(()) if last => Made::Done,
                        Ok(()) => Made::Room,
                        Err(error) => Made::Failed(error),
                    };
                    if work.made.send(said).is_err() {
                        return;
                    }
                }
            })?;
        Ok(Soft {
            picture: picture.clone(),
            pool,
            to,
            from,
            ready: VecDeque::new(),
            failed: None,
            inside: 0,
            fresh: true,
            draining: false,
            done: false,
            stop,
        })
    }

    fn heard(&mut self, made: Made) {
        match made {
            Made::Room => self.inside -= 1,
            Made::Frame(frame) => self.ready.push_back(frame),
            Made::Done => self.done = true,
            Made::Failed(error) => self.failed = Some(error),
        }
    }
    fn hear(&mut self) -> io::Result<()> {
        loop {
            match self.from.try_recv() {
                Ok(made) => self.heard(made),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                // It gave up on the file, on its own thread.
                Err(_) => return Err(bad("The decoder stopped")),
            }
        }
        self.failed.take().map_or(Ok(()), Err)
    }
    pub fn hungry(&mut self) -> io::Result<bool> {
        self.hear()?;
        Ok(!self.draining && self.inside + self.ready.len() < AHEAD)
    }
    pub fn give(&mut self, packet: Packet, seen: bool) -> io::Result<()> {
        self.fresh = false;
        self.inside += 1;
        let packet = Some(packet);
        let given = self.to.send(Given { packet, seen });
        given.map_err(|_| bad("The decoder stopped"))
    }
    pub fn finish(&mut self) -> io::Result<()> {
        if !std::mem::replace(&mut self.draining, true) {
            let last = Given {
                packet: None,
                seen: true,
            };
            self.to.send(last).map_err(|_| bad("The decoder stopped"))?;
        }
        Ok(())
    }
    pub fn spare(&self) -> usize {
        let size = self.picture.width as usize * self.picture.height as usize * 3 / 2;
        (KEPT / size.max(1)).clamp(5, 12)
    }
    pub fn finished(&self) -> bool {
        self.done && self.ready.is_empty()
    }
    pub fn frame(&mut self) -> io::Result<Option<Frame>> {
        self.hear()?;
        Ok(self.ready.pop_front())
    }
    pub fn wait(&mut self, longest: Duration) -> io::Result<()> {
        if self.done || !self.ready.is_empty() {
            std::thread::sleep(longest.min(Duration::from_millis(2)));
            return Ok(());
        }
        match self.from.recv_timeout(longest) {
            Ok(made) => self.heard(made),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(bad("The decoder stopped")),
        }
        Ok(())
    }
    /// The next packet is a keyframe from elsewhere.
    pub fn flush(&mut self) -> io::Result<()> {
        if !self.fresh {
            *self = Self::begin(&self.picture, self.pool.clone())?;
        }
        Ok(())
    }
}
impl Drop for Soft {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

enum Decoder {
    H264 {
        decoder: Box<rust_h264::decoder::OrderedDecoder<Time>>,
        sets: Vec<u8>,
        prefix: usize,
    },
    Hevc {
        decoder: Box<rust_h265::Decoder>,
        sets: Vec<u8>,
        prefix: usize,
    },
    Vp9(Box<rusty_vp9::Vp9Decoder>),
    Vp8(Box<vp8_decoder::Decoder>),
    /// MPEG-1 and MPEG-2.
    Family(Box<dyn oxideav_core::Decoder>, Vec<u8>),
    Mpeg4(Box<oxideav_mpeg4video::decoder::Mpeg4VideoDecoder>, Vec<u8>),
    ProRes(Option<Box<filmcraft_prores::Frame>>),
    Jpeg,
}
/// Threads of the few decoders that share their work out: one's left for
/// the window, and more than four help little.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() - 1).clamp(1, 4))
}
impl Decoder {
    fn new(picture: &Picture) -> io::Result<Self> {
        Ok(match picture.codec {
            Codec::H264 => {
                let (prefix, sets, _) = configuration(picture)?;
                Decoder::H264 {
                    decoder: Box::default(),
                    sets,
                    prefix,
                }
            }
            Codec::Hevc => {
                let (prefix, sets, _) = configuration(picture)?;
                let decoder = rust_h265::Decoder::new()
                    .with_display_order()
                    .with_threads(threads());
                Decoder::Hevc {
                    decoder: Box::new(decoder),
                    sets,
                    prefix,
                }
            }
            Codec::Vp9 => Decoder::Vp9(Box::new(rusty_vp9::Vp9Decoder::new())),
            Codec::Av1 => return Err(io::ErrorKind::Unsupported.into()),
            Codec::Vp8 => Decoder::Vp8(Box::new(vp8_decoder::Decoder::new())),
            Codec::Mpeg4 => {
                let options = oxideav_mpeg4video::compat::DecodeOptions::default()
                    .with_ecosystem_compat(true)
                    .with_error_concealment(true);
                let mut decoder =
                    oxideav_mpeg4video::decoder::Mpeg4VideoDecoder::with_options(options);
                decoder.set_threads(threads());
                Decoder::Mpeg4(Box::new(decoder), picture.config.clone())
            }
            Codec::Mpeg2 => {
                let mut codecs = oxideav_core::CodecRegistry::new();
                oxideav_mpeg12video::register_codecs(&mut codecs);
                let id = oxideav_core::CodecId::new(oxideav_mpeg12video::MPEG2_CODEC_ID_STR);
                let mut about = oxideav_core::CodecParameters::video(id);
                (about.width, about.height) = (Some(picture.width), Some(picture.height));
                let decoder = codecs.first_decoder(&about).map_err(io::Error::other)?;
                Decoder::Family(decoder, picture.config.clone())
            }
            Codec::ProRes => Decoder::ProRes(None),
            Codec::Jpeg => Decoder::Jpeg,
        })
    }
}

/// The thread's side.
struct Work {
    decoder: Decoder,
    picture: Picture,
    pool: Arc<Pool>,
    made: Sender<Made>,
    times: Times,
    /// When the keyframe begun at shows.
    first: Option<Time>,
    /// How many frames others are made from it's had, up to two.
    references: u8,
    /// A frame has come out.
    some: bool,
    /// How many packets have been too damaged to read.
    missed: u32,
}
impl Work {
    fn decode(&mut self, given: Given) -> io::Result<()> {
        let mut decoder = std::mem::replace(&mut self.decoder, Decoder::Jpeg);
        let done = self.with(&mut decoder, given);
        self.decoder = decoder;
        done
    }
    /// A packet was too damaged to read. That's a blemish, unless nothing
    /// has come of the first few.
    fn gives_up(&mut self) -> bool {
        self.missed += 1;
        !self.some && self.missed >= 8
    }
    fn with(&mut self, decoder: &mut Decoder, given: Given) -> io::Result<()> {
        let Some(packet) = given.packet else {
            return self.end(decoder);
        };
        let at = packet.at;
        if at < *self.first.get_or_insert(at) {
            // One that shows before the keyframe begun at needs those before
            // that, which it hasn't had.
            return Ok(());
        }
        self.times.give(at, given.seen);
        // The same, where all that's known is when each is decoded: it takes
        // the keyframe's place, which shows after it.
        if self.picture.codec == Codec::Mpeg4 && self.references < 2 {
            let kind = header(&packet.bytes, 0xb6).and_then(|h| h.first().map(|b| b >> 6));
            if kind == Some(2) {
                self.times.take(None);
                return Ok(());
            }
            self.references += 1;
        }
        match decoder {
            Decoder::H264 {
                decoder,
                sets,
                prefix,
            } => {
                for unit in rust_h264::nal::parse_annex_b(&units(sets, *prefix, &packet)?) {
                    // A broken part is a blemish, not the end.
                    let frames = match decoder.decode_nal_with_meta(&unit, at) {
                        Ok(frames) => frames,
                        // But one written in a way it can't read never shows.
                        Err(rust_h264::error::DecodeError::Unsupported(_)) if !self.some => {
                            return Err(io::ErrorKind::Unsupported.into());
                        }
                        Err(_) => continue,
                    };
                    for (frame, at) in frames {
                        self.h264(&frame, at)?;
                    }
                }
            }
            Decoder::Hevc {
                decoder,
                sets,
                prefix,
            } => {
                for unit in rust_h265::parse_annex_b(&units(sets, *prefix, &packet)?) {
                    let _ = decoder.decode_nal(&unit);
                    while let Some(frame) = decoder.next_output() {
                        self.hevc(&frame)?;
                    }
                }
            }
            Decoder::Vp9(decoder) => {
                let pushed = decoder.push(&packet.bytes, Some(at));
                if pushed.is_err() && self.gives_up() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                while let Ok(frame) = decoder.next_frame() {
                    self.vp9(&frame)?;
                }
            }
            Decoder::Vp8(decoder) => {
                if let Ok(Some(frame)) = decoder.decode(&packet.bytes) {
                    let planes = [
                        Plane::bytes(frame.y, frame.y_stride),
                        Plane::bytes(frame.u, frame.uv_stride),
                        Plane::bytes(frame.v, frame.uv_stride),
                    ];
                    let size = (frame.width as usize, frame.height as usize);
                    self.out(Some(at), size, (1, 1), planes)?;
                }
            }
            Decoder::Mpeg4(decoder, config) => {
                if !config.is_empty() {
                    let _ = decoder.decode(&std::mem::take(config));
                }
                let frames = decoder.decode_with_pts(&packet.bytes, Some(at));
                for frame in frames.unwrap_or_default() {
                    self.mpeg4(&frame)?;
                }
            }
            Decoder::Family(decoder, config) => {
                let clock = oxideav_core::TimeBase::new(1, 1_000_000_000);
                // What some files keep apart goes before the first.
                let mut bytes = std::mem::take(config);
                bytes.extend(packet.bytes);
                let packet = oxideav_core::Packet::new(0, clock, bytes).with_pts(at);
                let _ = decoder.send_packet(&packet);
                while let Ok(oxideav_core::Frame::Video(frame)) = decoder.receive_frame() {
                    self.family(&frame)?;
                }
            }
            Decoder::ProRes(kept) => {
                use filmcraft_prores as prores;
                let options = prores::DecodeOptions {
                    bit_depth: Some(10),
                    threads: false,
                };
                let made = match kept {
                    Some(frame) => prores::decode_frame_into(&packet.bytes, &options, frame),
                    None => prores::decode_frame_with(&packet.bytes, &options)
                        .map(|frame| *kept = Some(Box::new(frame))),
                };
                if let Err(error) = made {
                    return match self.gives_up() {
                        true => Err(io::Error::other(error)),
                        false => Ok(()),
                    };
                }
                if let Some(frame) = kept {
                    let across = usize::from(frame.chroma == prores::ChromaFormat::Yuv422);
                    let wide = frame.chroma_width() as usize;
                    let planes = [
                        Plane::deep(&frame.y, frame.width as usize, 10),
                        Plane::deep(&frame.cb, wide, 10),
                        Plane::deep(&frame.cr, wide, 10),
                    ];
                    let size = (frame.width as usize, frame.height as usize);
                    self.out(Some(at), size, (across, 0), planes)?;
                }
            }
            Decoder::Jpeg => self.jpeg(at, &packet.bytes)?,
        }
        Ok(())
    }

    /// What the decoder has left, at the end.
    fn end(&mut self, decoder: &mut Decoder) -> io::Result<()> {
        match decoder {
            Decoder::H264 { decoder, .. } => {
                for (frame, at) in decoder.flush_with_meta() {
                    self.h264(&frame, at)?;
                }
            }
            Decoder::Hevc { decoder, .. } => {
                while let Some(frame) = decoder.flush() {
                    self.hevc(&frame)?;
                }
            }
            Decoder::Vp9(decoder) => {
                decoder.flush();
                while let Ok(frame) = decoder.next_frame() {
                    self.vp9(&frame)?;
                }
            }
            Decoder::Family(decoder, _) => {
                let _ = decoder.flush();
                while let Ok(oxideav_core::Frame::Video(frame)) = decoder.receive_frame() {
                    self.family(&frame)?;
                }
            }
            Decoder::Mpeg4(decoder, _) => {
                for frame in decoder.flush() {
                    self.mpeg4(&frame)?;
                }
            }
            // These give each frame as they're given its packet.
            Decoder::Vp8(_) | Decoder::ProRes(_) | Decoder::Jpeg => {}
        }
        Ok(())
    }

    fn h264(&mut self, frame: &rust_h264::decoder::Frame, at: Time) -> io::Result<()> {
        let (wide, across) = (frame.width as usize, frame.chroma_width() as usize);
        let down = usize::from(frame.chroma_height() < frame.height);
        let plane = |bytes, stride| match frame.bit_depth {
            8 => Plane::bytes(bytes, stride),
            depth => Plane::pairs(bytes, stride, depth.into()),
        };
        let planes = [
            plane(&frame.y, wide),
            plane(&frame.u, across),
            plane(&frame.v, across),
        ];
        self.out(Some(at), (wide, frame.height as usize), (1, down), planes)
    }
    fn hevc(&mut self, frame: &rust_h265::Frame) -> io::Result<()> {
        use rust_h265::PixelData;
        let (wide, high) = (frame.width as usize, frame.height as usize);
        let (across, down) = match frame.chroma_format_idc {
            1 => (1, 1),
            2 => (1, 0),
            3 => (0, 0),
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        let depth = frame.bit_depth.into();
        let colour = wide.div_ceil(1 << across);
        let [y, u, v] =
            [(&frame.y, wide), (&frame.u, colour), (&frame.v, colour)].map(|(data, stride)| {
                match data {
                    PixelData::U8(bytes) => Plane::bytes(bytes, stride),
                    PixelData::U16(samples) => Plane::deep(samples, stride, depth),
                }
            });
        self.out(None, (wide, high), (across, down), [y, u, v])
    }
    fn vp9(&mut self, frame: &rusty_vp9::DecodedFrame) -> io::Result<()> {
        let [y, u, v] = &frame.planes[..] else {
            return Err(bad("A picture without colour"));
        };
        let plane = |bytes, i: usize| match frame.bit_depth {
            8 => Plane::bytes(bytes, frame.strides[i]),
            depth => Plane::pairs(bytes, frame.strides[i] / 2, depth),
        };
        let planes = [plane(y, 0), plane(u, 1), plane(v, 2)];
        let size = (frame.width as usize, frame.height as usize);
        let less = (frame.subsampling_x as usize, frame.subsampling_y as usize);
        self.out(frame.pts, size, less, planes)
    }
    fn family(&mut self, frame: &oxideav_core::VideoFrame) -> io::Result<()> {
        let [y, u, v, ..] = &frame.planes[..] else {
            return Err(bad("A picture without colour"));
        };
        let rows = |plane: &oxideav_core::VideoPlane| plane.data.len() / plane.stride.max(1);
        let less = (
            usize::from(u.stride < y.stride),
            usize::from(rows(u) < rows(y)),
        );
        let planes = [y, u, v].map(|plane| Plane::bytes(&plane.data, plane.stride));
        let size = (self.picture.width as usize, self.picture.height as usize);
        self.out(None, size, less, planes)
    }
    fn mpeg4(&mut self, frame: &oxideav_mpeg4video::framestore::DecodedFrame) -> io::Result<()> {
        let (wide, high) = (frame.width(), frame.height());
        let across = wide.div_ceil(2);
        let planes = [
            Plane::bytes(frame.luma_samples(), wide),
            Plane::bytes(frame.cb_samples(), across),
            Plane::bytes(frame.cr_samples(), across),
        ];
        self.out(frame.pts(), (wide, high), (1, 1), planes)
    }
    fn jpeg(&mut self, at: Time, bytes: &[u8]) -> io::Result<()> {
        use zune_jpeg::zune_core::{
            bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions,
        };
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::YCbCr);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        // One broken frame is a blemish: the one before stays up.
        let Ok(pixels) = decoder.decode() else {
            return Ok(());
        };
        let Some((wide, high)) = decoder.dimensions() else {
            return Ok(());
        };
        let planes = [0, 1, 2].map(|i| Plane {
            samples: Samples::Every(&pixels[i..], 3),
            stride: wide * 3,
            depth: 8,
        });
        self.out(Some(at), (wide, high), (0, 0), planes)
    }

    /// A frame that's come out: `at`, or else the earliest of those given.
    /// Its colour has half as many samples across and down as `less` says.
    fn out(
        &mut self,
        at: Option<Time>,
        size: (usize, usize),
        less: (usize, usize),
        planes: [Plane; 3],
    ) -> io::Result<()> {
        self.some = true;
        // Where the packets' times aren't when they show, the order says.
        let Some(at) = self.times.take(at.filter(|_| !self.picture.unordered)) else {
            return Ok(());
        };
        // Blocks past the picture's edge aren't it.
        let trimmed = |whole: usize, said: u32| match whole.checked_sub(said as usize) {
            Some(past) if past < 16 => said as usize,
            _ => whole,
        };
        let size = (
            trimmed(size.0, self.picture.width),
            trimmed(size.1, self.picture.height),
        );
        let deep = planes[0].depth > 8;
        let stride = (size.0.next_multiple_of(2) << usize::from(deep)).next_multiple_of(256);
        let rows = size.1.next_multiple_of(2);
        let mut memory = self.pool.take(stride * rows / 2 * 3)?;
        k::writing(&memory.shared, true)?;
        fill(memory.bytes.bytes(), stride, rows, size, less, &planes)
            .ok_or_else(|| bad("A frame smaller than it says"))?;
        k::writing(&memory.shared, false)?;
        let frame = Frame {
            at,
            shape: Shape {
                width: size.0 as u32,
                height: size.1 as u32,
                stride: stride as u32,
                chroma: (stride * rows) as u32,
                deep,
            },
            buffer: memory.shared.clone(),
            key: memory.key,
            lent: Back::Pool(self.pool.clone(), Some(memory)),
        };
        let _ = self.made.send(Made::Frame(frame));
        Ok(())
    }
}

/// A packet with a start code before each part.
fn units(sets: &[u8], prefix: usize, packet: &Packet) -> io::Result<Vec<u8>> {
    let mut room = vec![0; sets.len() + packet.bytes.len() * 4 + 16];
    let used = write(&mut room, sets, prefix, packet).ok_or_else(|| bad("An odd packet"))?;
    room.truncate(used);
    Ok(room)
}

#[derive(Clone, Copy)]
struct Plane<'a> {
    samples: Samples<'a>,
    /// Samples a row.
    stride: usize,
    depth: u32,
}
#[derive(Clone, Copy)]
enum Samples<'a> {
    Bytes(&'a [u8]),
    /// One in so many bytes.
    Every(&'a [u8], usize),
    /// Two bytes each, the lower first.
    Pairs(&'a [u8]),
    Deep(&'a [u16]),
}
impl<'a> Plane<'a> {
    fn bytes(bytes: &'a [u8], stride: usize) -> Self {
        Plane {
            samples: Samples::Bytes(bytes),
            stride,
            depth: 8,
        }
    }
    fn pairs(bytes: &'a [u8], stride: usize, depth: u32) -> Self {
        Plane {
            samples: Samples::Pairs(bytes),
            stride,
            depth,
        }
    }
    fn deep(samples: &'a [u16], stride: usize, depth: u32) -> Self {
        Plane {
            samples: Samples::Deep(samples),
            stride,
            depth,
        }
    }
    /// The first `count` samples of a row.
    fn row(&self, row: usize, count: usize, mut each: impl FnMut(usize, u16)) -> Option<()> {
        let from = row * self.stride;
        match self.samples {
            Samples::Bytes(bytes) => {
                let row = bytes.get(from..from + count)?;
                row.iter()
                    .enumerate()
                    .for_each(|(i, s)| each(i, (*s).into()));
            }
            Samples::Every(bytes, step) => {
                let row = bytes.get(from..from + (count - 1) * step + 1)?;
                let row = row.iter().step_by(step);
                row.enumerate().for_each(|(i, s)| each(i, (*s).into()));
            }
            Samples::Pairs(bytes) => {
                let row = bytes.get(from * 2..(from + count) * 2)?;
                let row = row.as_chunks::<2>().0.iter();
                row.enumerate()
                    .for_each(|(i, s)| each(i, u16::from_le_bytes(*s)));
            }
            Samples::Deep(samples) => {
                let row = samples.get(from..from + count)?;
                row.iter().enumerate().for_each(|(i, s)| each(i, *s));
            }
        }
        Some(())
    }
}

/// Writes a frame as NV12, or P010 with more than eight bits: its brightness,
/// then its colour at half the size each way. `None` if the planes are short.
fn fill(
    out: &mut [u8],
    stride: usize,
    rows: usize,
    (wide, high): (usize, usize),
    (across, down): (usize, usize),
    planes: &[Plane; 3],
) -> Option<()> {
    let [y, colours @ ..] = planes;
    let (light, colour) = out.split_at_mut_checked(stride * rows)?;
    let up = 16 - y.depth.clamp(8, 16);
    for row in 0..high {
        let to = &mut light[row * stride..][..stride];
        match y.samples {
            Samples::Bytes(bytes) => {
                let from = row * y.stride;
                to[..wide].copy_from_slice(bytes.get(from..from + wide)?);
            }
            _ if y.depth <= 8 => y.row(row, wide, |i, sample| to[i] = sample as u8)?,
            _ => {
                let to = to.as_chunks_mut::<2>().0;
                y.row(row, wide, |i, s| to[i] = (s << up).to_le_bytes())?;
            }
        }
    }
    // Each sample is of all those it stands for: one, two, or four.
    let (half, most) = (wide.div_ceil(2), wide.div_ceil(1 << across));
    let mut sums = vec![0u32; most.max(half * 2)];
    for row in 0..high.div_ceil(2) {
        let to = &mut colour.get_mut(row * stride..)?[..stride];
        for (which, plane) in colours.iter().enumerate() {
            let step = 2 - down;
            let last = high.div_ceil(1 << down) - 1;
            if across == 1 && step == 1 {
                match y.depth {
                    8 => plane.row(row, half, |i, s| to[i * 2 + which] = s as u8)?,
                    _ => {
                        let to = to.as_chunks_mut::<2>().0;
                        plane.row(row, half, |i, s| {
                            to[i * 2 + which] = (s << up).to_le_bytes();
                        })?;
                    }
                }
                continue;
            }
            sums.fill(0);
            for line in 0..step {
                plane.row((row * step + line).min(last), most, |i, s| {
                    sums[i] += u32::from(s);
                })?;
            }
            if across == 0 && most % 2 == 1 {
                sums[most] = sums[most - 1];
            }
            for i in 0..half {
                let sum = match across {
                    0 => (sums[i * 2] + sums[i * 2 + 1]) / (2 * step as u32),
                    _ => sums[i] / step as u32,
                };
                match y.depth {
                    8 => to[i * 2 + which] = sum as u8,
                    _ => {
                        let at = (i * 2 + which) * 2;
                        to[at..at + 2].copy_from_slice(&((sum as u16) << up).to_le_bytes());
                    }
                }
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame four wide and two high, its colour in each of the shapes.
    #[test]
    fn every_shape_of_colour_becomes_a_quarter() {
        let light: Vec<u8> = (0..8).collect();
        let whole = [10, 20, 30, 50, 30, 40, 50, 70];
        let half = [15, 40, 35, 60];
        let quarter = [25, 50];
        for (less, colour) in [
            ((0, 0), &whole[..]),
            ((1, 0), &half[..]),
            ((1, 1), &quarter[..]),
        ] {
            let wide = 4 >> less.0;
            let mut out = vec![0; 8 * 3];
            let planes = [
                Plane::bytes(&light, 4),
                Plane::bytes(colour, wide),
                Plane::bytes(colour, wide),
            ];
            fill(&mut out, 8, 2, (4, 2), less, &planes).unwrap();
            assert_eq!(out[..4], [0, 1, 2, 3]);
            assert_eq!(out[8..12], [4, 5, 6, 7]);
            assert_eq!(out[16..20], [25, 25, 50, 50], "{less:?}");
        }
    }
    #[test]
    fn ten_bits_go_at_the_top_of_sixteen() {
        let (light, colour) = ([1023u16, 0, 512, 1], [4u16, 8]);
        let mut out = vec![0; 8 * 3];
        let planes = [
            Plane::deep(&light, 2, 10),
            Plane::deep(&colour[..1], 1, 10),
            Plane::deep(&colour[1..], 1, 10),
        ];
        fill(&mut out, 8, 2, (2, 2), (1, 1), &planes).unwrap();
        let at = |i: usize| u16::from_le_bytes([out[i], out[i + 1]]) >> 6;
        assert_eq!([at(0), at(2), at(8), at(10)], [1023, 0, 512, 1]);
        assert_eq!([at(16), at(18)], [4, 8]);
    }
    #[test]
    fn a_frame_shorter_than_it_says_is_turned_away() {
        let mut out = vec![0; 8 * 3];
        let planes = [Plane::bytes(&[0; 3], 4); 3];
        assert!(fill(&mut out, 8, 2, (4, 2), (1, 1), &planes).is_none());
    }
}

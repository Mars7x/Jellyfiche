//! The computer's own video chip, asked to decode through the kernel (V4L2's
//! stateful decoders). It's given packets and gives frames back with the
//! time each packet had, so a frame is known exactly, never counted.
//!
//! A frame is lent: it stays in one of the chip's few buffers, shared as a
//! DMA-BUF, and the chip has the buffer back once the [`Frame`] is dropped.
use crate::{
    Time,
    soft::{Memory, Pool},
    source::{Codec, Packet, Picture},
};
use kernel as k;
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io,
    os::fd::{AsFd, OwnedFd},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
    time::Duration,
};

/// Memory for frames over those the chip needs to refer back to: the one on
/// screen, some decoded ahead, and some kept to step back through.
const KEPT: u32 = 72 << 20;
/// Packets the chip may have waiting.
const PACKETS: u32 = 6;

/// Packets the chip may have whose frames haven't come out: more than the
/// sixteen a frame can wait for those before it. Given many more,
/// Snapdragon's decoder now and then ends a VP9 video in the middle.
const INSIDE: i64 = 20;
/// How many given after a frame can come out before it.
const LATEST: i64 = 16;

/// What the chip gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The picture's size, without the rows and columns decoded past it.
    pub width: u32,
    pub height: u32,
    /// Bytes a row, in both planes.
    pub stride: u32,
    /// Where the colour plane starts, after the brightness plane.
    pub chroma: u32,
    /// Ten bits, in sixteen-bit samples (P010), or eight (NV12).
    pub deep: bool,
}

/// A decoded frame.
pub struct Frame {
    pub at: Time,
    pub shape: Shape,
    /// The buffer it's in, brightness first, then colour at half size.
    pub buffer: Arc<OwnedFd>,
    /// The same for the same buffer.
    pub key: u64,
    pub(crate) lent: Back,
}
/// Where a frame's buffer goes once nobody has the frame.
pub(crate) enum Back {
    Chip(Sender<Lent>, Lent),
    Pool(Arc<Pool>, Option<Memory>),
}
/// A buffer, and which set of them it's from: a video whose size changes
/// has a new set.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Lent {
    index: u32,
    set: u32,
}
impl Frame {
    /// Its bytes, to read: the brightness plane, then the colour's.
    pub(crate) fn read<T>(&self, with: impl FnOnce(&[u8]) -> T) -> io::Result<T> {
        let shape = self.shape;
        let length = shape.chroma + shape.stride * shape.height.div_ceil(2);
        let mapped = k::view(&self.buffer, length as usize)?;
        Ok(with(mapped.seen()))
    }
}
impl Frame {
    /// Its picture alone, as NV12 with eight bits: for checking it by.
    pub fn plain(&self) -> io::Result<Vec<u8>> {
        let shape = self.shape;
        let (wide, high) = (shape.width as usize, shape.height as usize);
        let step = 1 + usize::from(shape.deep);
        self.read(|bytes| {
            let mut out = Vec::with_capacity(wide * high * 3 / 2);
            let light = (0..high).map(|row| (row * shape.stride as usize, wide));
            let colour = (0..high.div_ceil(2)).map(|row| {
                let from = shape.chroma as usize + row * shape.stride as usize;
                (from, wide.next_multiple_of(2))
            });
            for (from, count) in light.chain(colour) {
                let row = &bytes[from..from + count * step];
                out.extend(row.iter().skip(step - 1).step_by(step));
            }
            out
        })
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        match &mut self.lent {
            Back::Chip(back, lent) => _ = back.send(*lent),
            Back::Pool(pool, memory) => pool.back(memory.take()),
        }
    }
}

pub struct Chip {
    device: File,
    picture: Picture,
    deep: bool,
    /// Length prefixes' size, and what goes before each keyframe.
    prefix: usize,
    sets: Vec<u8>,
    input: Vec<k::Mapped>,
    free: VecDeque<u32>,
    output: Vec<(Arc<OwnedFd>, u64)>,
    shape: Option<Shape>,
    spare: usize,
    set: u32,
    /// Every packet has a number, which its frame comes back with: the times
    /// of those whose frames are wanted.
    times: HashMap<i64, Time>,
    number: i64,
    /// How many have come back.
    returned: i64,
    /// Buffers with whoever has the frames.
    lent: Vec<u32>,
    back: Receiver<Lent>,
    lend: Sender<Lent>,
    /// The last packet's been given, and the last frame come out.
    draining: bool,
    drained: bool,
}

impl Chip {
    /// The first chip that decodes `picture`'s codec at its size.
    pub fn open(picture: &Picture) -> io::Result<Self> {
        let coded = match picture.codec {
            Codec::H264 => *b"H264",
            Codec::Hevc => *b"HEVC",
            Codec::Vp9 => *b"VP90",
            Codec::Av1 => *b"AV01",
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        if beyond(picture) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // The one that did it last first: a laptop's cameras are among them,
        // and looking at those wakes them.
        static LAST: AtomicU32 = AtomicU32::new(0);
        let last = LAST.load(Relaxed);
        let (n, device) = std::iter::once(last)
            .chain((0..64).filter(|n| *n != last))
            .filter_map(|n| Some((n, k::open(&format!("/dev/video{n}"))?)))
            .find(|(_, device)| k::decodes(device, coded))
            .ok_or(io::ErrorKind::Unsupported)?;
        LAST.store(n, Relaxed);
        let (prefix, sets, deep) = configuration(picture)?;
        let (back_to, back) = channel();
        let mut chip = Chip {
            device,
            picture: picture.clone(),
            deep,
            prefix,
            sets,
            input: Vec::new(),
            free: VecDeque::new(),
            output: Vec::new(),
            shape: None,
            spare: 6,
            set: 0,
            times: HashMap::new(),
            number: 0,
            returned: 0,
            lent: Vec::new(),
            back,
            lend: back_to,
            draining: false,
            drained: false,
        };
        let mut format = k::Format::new(k::PACKETS);
        format.pixels.width = picture.width;
        format.pixels.height = picture.height;
        format.pixels.fourcc = u32::from_le_bytes(coded);
        format.pixels.planes = 1;
        // Room for a keyframe hardly squeezed at all.
        let room = u64::from(picture.width) * u64::from(picture.height) * 3 / 2;
        format.pixels.plane[0].size = room.clamp(1 << 20, 32 << 20) as u32;
        k::set_format(&chip.device, &mut format)?;
        k::listen(&chip.device, k::CHANGED)?;
        k::listen(&chip.device, k::ENDED)?;
        let count = k::ask_buffers(&chip.device, k::PACKETS, PACKETS)?;
        for index in 0..count {
            chip.input.push(k::map(&chip.device, k::PACKETS, index)?);
            chip.free.push_back(index);
        }
        k::stream(&chip.device, k::PACKETS, true)?;
        Ok(chip)
    }

    /// Whether another packet can be given now.
    pub fn hungry(&mut self) -> io::Result<bool> {
        while let Some(done) = k::dequeue(&self.device, k::PACKETS)? {
            self.free.push_back(done.index);
        }
        let inside = self.number - self.returned;
        Ok(!self.free.is_empty() && !self.draining && inside < INSIDE)
    }
    /// Gives it a packet ([`Self::hungry`] first). `seen` is false for one
    /// before the frame wanted: it's decoded, and its frame kept back.
    pub fn give(&mut self, packet: &Packet, seen: bool) -> io::Result<()> {
        let index = self.free.pop_front().ok_or(io::ErrorKind::WouldBlock)?;
        let room = self.input[index as usize].bytes();
        let used = write(room, &self.sets, self.prefix, packet)
            .ok_or_else(|| io::Error::other("A packet larger than its room"))?;
        self.number += 1;
        if seen {
            self.times.insert(self.number, packet.at);
        }
        let (used, room) = (used as u32, room.len() as u32);
        k::queue(&self.device, k::PACKETS, index, used, room, self.number)
    }
    /// No more packets: what's left in the chip comes out.
    pub fn finish(&mut self) -> io::Result<()> {
        if !self.draining {
            self.draining = true;
            k::command(&self.device, k::STOP)?;
        }
        Ok(())
    }
    /// How many frames can be out at once with the chip still at work.
    pub fn spare(&self) -> usize {
        self.spare
    }
    /// After [`Self::finish`], every frame has come out.
    pub fn finished(&self) -> bool {
        self.drained
    }

    /// The next frame, in the order they show, if it's ready.
    pub fn frame(&mut self) -> io::Result<Option<Frame>> {
        loop {
            while let Some(event) = k::event(&self.device)? {
                if event == k::CHANGED {
                    self.reshape()?;
                }
            }
            self.take_back()?;
            let Some(shape) = self.shape else {
                return Ok(None);
            };
            let done = match k::dequeue(&self.device, k::FRAMES) {
                Ok(Some(done)) => done,
                Ok(None) => return Ok(None),
                // Past the last frame.
                Err(error) if error.raw_os_error() == Some(k::PIPE) => {
                    self.last()?;
                    return Ok(None);
                }
                Err(error) => return Err(error),
            };
            if done.used > 0 {
                self.returned += 1;
            }
            // Those long before it aren't coming, whatever became of them.
            self.returned = self.returned.max(done.number - LATEST);
            // Not wanted, or not whole: straight back.
            let at = self.times.remove(&done.number);
            let Some(at) = at.filter(|_| done.used > 0 && !done.broken) else {
                if done.last {
                    self.last()?;
                }
                if !self.drained {
                    self.requeue(done.index)?;
                }
                continue;
            };
            let (buffer, key) = self.output[done.index as usize].clone();
            self.lent.push(done.index);
            if done.last {
                self.last()?;
            }
            let lent = Lent {
                index: done.index,
                set: self.set,
            };
            return Ok(Some(Frame {
                at,
                shape,
                buffer,
                key,
                lent: Back::Chip(self.lend.clone(), lent),
            }));
        }
    }

    /// The chip says that was the last frame.
    fn last(&mut self) -> io::Result<()> {
        self.drained = self.draining;
        match self.drained {
            true => Ok(()),
            false => Err(io::Error::other("The video chip stopped early")),
        }
    }

    /// Waits until there's a frame, room for a packet or something to know.
    pub fn wait(&self, longest: Duration) -> io::Result<()> {
        k::wait(&self.device, longest)
    }

    /// Forgets every packet given: the next is a keyframe from elsewhere.
    /// Frames already handed out stay good.
    ///
    /// It's a new session, not V4L2's own way of seeking (stopping the packets'
    /// queue and starting it again): after that, Snapdragon's decoder gives
    /// H.264 and H.265 no more frames. A new one has its first in 15 to 30 ms.
    pub fn flush(&mut self) -> io::Result<()> {
        if self.number > 0 {
            // Closed first, with the memory shared with it: Snapdragon's has
            // four at once at 4K, and refuses one more.
            self.input.clear();
            self.device = File::open("/dev/null")?;
            *self = Chip::open(&self.picture)?;
        }
        Ok(())
    }

    /// Whether a keyframe from elsewhere can be given as it is, with next to
    /// nothing before it to wait for.
    pub fn ready(&self) -> bool {
        !self.draining && self.number - self.returned <= 2
    }
    /// The frames of those given before aren't wanted.
    pub fn forget(&mut self) {
        self.times.clear();
    }

    fn requeue(&self, index: u32) -> io::Result<()> {
        k::queue(&self.device, k::FRAMES, index, 0, 0, 0)
    }
    fn take_back_only(&mut self) -> Vec<u32> {
        let mut back = Vec::new();
        while let Ok(lent) = self.back.try_recv() {
            if lent.set == self.set {
                self.lent.retain(|index| *index != lent.index);
                back.push(lent.index);
            }
        }
        back
    }
    fn take_back(&mut self) -> io::Result<()> {
        for index in self.take_back_only() {
            self.requeue(index)?;
        }
        Ok(())
    }

    /// The chip knows the picture's size, or found it changed: new buffers.
    /// Frames of the old ones stay good, since each keeps its own open.
    fn reshape(&mut self) -> io::Result<()> {
        if self.shape.take().is_some() {
            k::stream(&self.device, k::FRAMES, false)?;
            self.output.clear();
            self.lent.clear();
            k::ask_buffers(&self.device, k::FRAMES, 0)?;
        }
        self.set += 1;
        let mut format = k::Format::new(k::FRAMES);
        k::get_format(&self.device, &mut format)?;
        self.deep |= &format.pixels.fourcc.to_le_bytes() != b"NV12";
        format.pixels.fourcc = u32::from_le_bytes(if self.deep { *b"P010" } else { *b"NV12" });
        k::set_format(&self.device, &mut format)?;
        let pixels = &format.pixels;
        let deep = match &pixels.fourcc.to_le_bytes() {
            b"NV12" => false,
            b"P010" => true,
            _ => return Err(io::ErrorKind::Unsupported.into()),
        };
        // The file says how much of it is the picture, where the chip gives
        // the whole blocks it was decoded in.
        let trimmed = |whole: u32, said: u32| match whole.checked_sub(said) {
            Some(past) if past < 64 => said,
            _ => whole,
        };
        let (width, height) = k::visible(&self.device).unwrap_or((pixels.width, pixels.height));
        let width = trimmed(width, self.picture.width);
        let height = trimmed(height, self.picture.height);
        let stride = pixels.plane[0].stride;
        let shape = Shape {
            width,
            height,
            stride,
            chroma: stride * pixels.height,
            deep,
        };
        let size = shape.chroma / 2 * 3;
        let spare = (KEPT / size.max(1)).clamp(6, 16);
        let needed = k::needed(&self.device).unwrap_or(8);
        let count = k::ask_buffers(&self.device, k::FRAMES, needed + spare)?;
        self.spare = count.saturating_sub(needed) as usize;
        for index in 0..count {
            let buffer = k::export(&self.device, index)?;
            let key = rustix::fs::fstat(&buffer)?.st_ino;
            self.output.push((Arc::new(buffer), key));
            self.requeue(index)?;
        }
        k::stream(&self.device, k::FRAMES, true)?;
        self.shape = Some(shape);
        Ok(())
    }
}
impl AsFd for Chip {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.device.as_fd()
    }
}

/// Whether it's written in a way chips don't take: H.264 in more than eight
/// bits, or either H.26x with more colour than a quarter of its size.
fn beyond(picture: &Picture) -> bool {
    let config = |at: usize| picture.config.get(at).copied().unwrap_or(0);
    match picture.codec {
        Codec::H264 => matches!(config(1), 110 | 122 | 244 | 44),
        Codec::Hevc => config(16) & 3 > 1,
        _ => false,
    }
}

/// From the codec's configuration: the size of the lengths between a
/// packet's parts, what's put before each keyframe, and whether it's ten
/// bits deep.
pub(crate) fn configuration(picture: &Picture) -> io::Result<(usize, Vec<u8>, bool)> {
    let config = &picture.config;
    let bad = || crate::source::bad("An odd configuration");
    let mut sets = Vec::new();
    let mut add = |at: usize| -> io::Result<usize> {
        let size = config.get(at..at + 2).ok_or_else(bad)?;
        let end = at + 2 + usize::from(size[0]) * 256 + usize::from(size[1]);
        sets.extend([0, 0, 0, 1]);
        sets.extend(config.get(at + 2..end).ok_or_else(bad)?);
        Ok(end)
    };
    if config.is_empty() {
        // Its packets have start codes, and all it needs, as they are.
        return Ok((0, sets, false));
    }
    if matches!(picture.codec, Codec::H264 | Codec::Hevc) && config[0] == 0 {
        // The same, but for what goes first: twice, where a keyframe has it
        // too, does no harm.
        return Ok((0, config.clone(), false));
    }
    match picture.codec {
        Codec::H264 => {
            let head = config.get(..6).ok_or_else(bad)?;
            // High 10 and up: 4:2:2 and 4:4:4 the chip turns away itself.
            let deep = matches!(head[1], 110 | 122 | 244);
            let mut at = 6;
            for _ in 0..head[5] & 31 {
                at = add(at)?;
            }
            let pictures = *config.get(at).ok_or_else(bad)?;
            at += 1;
            for _ in 0..pictures {
                at = add(at)?;
            }
            Ok((usize::from(head[4] & 3) + 1, sets, deep))
        }
        Codec::Hevc => {
            let head = config.get(..23).ok_or_else(bad)?;
            let deep = head[17] & 7 > 0;
            let mut at = 23;
            for _ in 0..head[22] {
                let count = config.get(at + 1..at + 3).ok_or_else(bad)?;
                at += 3;
                for _ in 0..u16::from_be_bytes([count[0], count[1]]) {
                    at = add(at)?;
                }
            }
            Ok((usize::from(head[21] & 3) + 1, sets, deep))
        }
        Codec::Vp9 => {
            // MP4's box says the profile; elsewhere the first frame does.
            let profile = config.get(4).copied().unwrap_or(0);
            Ok((0, sets, config.len() >= 8 && profile >= 2))
        }
        Codec::Av1 => {
            let deep = config.get(2).is_some_and(|flags| flags & 0x40 != 0);
            Ok((0, config.get(4..).unwrap_or_default().to_vec(), deep))
        }
        _ => Ok((0, sets, false)),
    }
}

/// Writes a packet as the chip reads it: H.264's and H.265's parts each
/// after a start code, in place of their length. `None` if it won't fit.
pub(crate) fn write(room: &mut [u8], sets: &[u8], prefix: usize, packet: &Packet) -> Option<usize> {
    let mut used = 0;
    let mut put = |bytes: &[u8]| -> Option<()> {
        room.get_mut(used..used + bytes.len())?
            .copy_from_slice(bytes);
        used += bytes.len();
        Some(())
    };
    if packet.key {
        put(sets)?;
    }
    if prefix == 0 {
        put(&packet.bytes)?;
        return Some(used);
    }
    let mut rest = &packet.bytes[..];
    while let Some((size, after)) = rest.split_at_checked(prefix) {
        let size = size.iter().fold(0, |sum, b| sum << 8 | usize::from(*b));
        let (part, after) = after.split_at(size.min(after.len()));
        if !part.is_empty() {
            put(&[0, 0, 0, 1])?;
            put(part)?;
        }
        rest = after;
    }
    Some(used)
}

/// The kernel's side: `videodev2.h`, as much of it as decoding takes.
#[allow(unsafe_code)]
pub(crate) mod kernel {
    use rustix::{
        event::{PollFd, PollFlags, Timespec, poll},
        fs::{MemfdFlags, Mode, OFlags, SealFlags, fcntl_add_seals, ftruncate, memfd_create},
        io::Errno,
        ioctl::{Ioctl, IoctlOutput, Opcode, Setter, Updater, ioctl, opcode},
        mm::{MapFlags, ProtFlags, mmap, munmap},
    };
    use std::{
        fs::File,
        io,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        time::Duration,
    };

    /// The two queues: packets in, frames out.
    pub const PACKETS: u32 = 10;
    pub const FRAMES: u32 = 9;
    /// Events.
    pub const ENDED: u32 = 2;
    pub const CHANGED: u32 = 5;
    /// A decoder's command to give out what it has left.
    pub const STOP: u32 = 1;
    /// The error for reading past the last frame.
    pub const PIPE: i32 = 32;
    const MMAP: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Plane {
        pub size: u32,
        pub stride: u32,
        reserved: [u16; 6],
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Pixels {
        pub width: u32,
        pub height: u32,
        pub fourcc: u32,
        field: u32,
        colour: u32,
        pub plane: [Plane; 8],
        pub planes: u8,
        flags: u8,
        matrix: u8,
        range: u8,
        transfer: u8,
        reserved: [u8; 7],
    }
    #[repr(C, align(8))]
    pub struct Format {
        queue: u32,
        gap: u32,
        pub pixels: Pixels,
        rest: [u8; 8],
    }
    impl Format {
        pub fn new(queue: u32) -> Self {
            Format {
                queue,
                gap: 0,
                pixels: Pixels::default(),
                rest: [0; 8],
            }
        }
    }
    #[repr(C)]
    #[derive(Default)]
    struct Request {
        count: u32,
        queue: u32,
        memory: u32,
        capabilities: u32,
        flags: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct BufferPlane {
        used: u32,
        length: u32,
        at: u64,
        start: u32,
        reserved: [u32; 11],
    }
    #[repr(C)]
    struct Buffer {
        index: u32,
        queue: u32,
        used: u32,
        flags: u32,
        field: u32,
        seconds: i64,
        micros: i64,
        timecode: [u32; 4],
        sequence: u32,
        memory: u32,
        planes: *mut BufferPlane,
        length: u32,
        reserved: u32,
        request: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Export {
        queue: u32,
        index: u32,
        plane: u32,
        flags: u32,
        fd: i32,
        reserved: [u32; 11],
    }
    #[repr(C)]
    #[derive(Default)]
    struct Event {
        kind: u32,
        inside: [u64; 8],
        pending: u32,
        sequence: u32,
        time: [i64; 2],
        id: u32,
        reserved: [u32; 8],
    }
    #[repr(C)]
    #[derive(Default)]
    struct Subscription {
        kind: u32,
        id: u32,
        flags: u32,
        reserved: [u32; 5],
    }
    #[repr(C)]
    #[derive(Default)]
    struct Selection {
        queue: u32,
        target: u32,
        flags: u32,
        left: i32,
        top: i32,
        width: u32,
        height: u32,
        reserved: [u32; 9],
    }
    #[repr(C, align(8))]
    #[derive(Default)]
    struct Command {
        command: u32,
        flags: u32,
        inside: [u32; 16],
    }
    #[repr(C)]
    #[derive(Default)]
    struct Kind {
        index: u32,
        queue: u32,
        flags: u32,
        name: [u8; 32],
        fourcc: u32,
        bus: u32,
        reserved: [u32; 3],
    }
    const _: () = {
        assert!(size_of::<Format>() == 208);
        assert!(size_of::<Buffer>() == 88);
        assert!(size_of::<BufferPlane>() == 64);
        assert!(size_of::<Export>() == 64);
        assert!(size_of::<Event>() == 136);
        assert!(size_of::<Selection>() == 64);
        assert!(size_of::<Command>() == 72);
        assert!(size_of::<Kind>() == 64);
        assert!(size_of::<Request>() == 20);
    };

    const ENUM: Opcode = opcode::read_write::<Kind>(b'V', 2);
    const GET_FORMAT: Opcode = opcode::read_write::<Format>(b'V', 4);
    const SET_FORMAT: Opcode = opcode::read_write::<Format>(b'V', 5);
    const REQUEST: Opcode = opcode::read_write::<Request>(b'V', 8);
    const QUERY: Opcode = opcode::read_write::<Buffer>(b'V', 9);
    const QUEUE: Opcode = opcode::read_write::<Buffer>(b'V', 15);
    const EXPORT: Opcode = opcode::read_write::<Export>(b'V', 16);
    const DEQUEUE: Opcode = opcode::read_write::<Buffer>(b'V', 17);
    const ON: Opcode = opcode::write::<i32>(b'V', 18);
    const OFF: Opcode = opcode::write::<i32>(b'V', 19);
    const GET_CONTROL: Opcode = opcode::read_write::<[u32; 2]>(b'V', 27);
    const EVENT: Opcode = opcode::read::<Event>(b'V', 89);
    const SUBSCRIBE: Opcode = opcode::write::<Subscription>(b'V', 90);
    const SELECTION: Opcode = opcode::read_write::<Selection>(b'V', 94);
    const COMMAND: Opcode = opcode::read_write::<Command>(b'V', 96);

    /// One request to the kernel.
    macro_rules! ask {
        ($device:expr, $code:ident, $what:expr) => {
            // SAFETY: the structure is the kernel's for this request, whose
            // number is made from the structure's own size, and what a
            // buffer points at outlives the call.
            unsafe { ioctl($device, Updater::<$code, _>::new($what)) }.map_err(io::Error::from)
        };
    }

    pub fn open(path: &str) -> Option<File> {
        let flags = OFlags::RDWR | OFlags::NONBLOCK | OFlags::CLOEXEC;
        rustix::fs::open(path, flags, Mode::empty())
            .ok()
            .map(File::from)
    }
    pub fn decodes(device: &File, coded: [u8; 4]) -> bool {
        let is = |queue, fourcc: &[u8; 4]| {
            (0..64)
                .map_while(|index| {
                    let mut kind = Kind {
                        index,
                        queue,
                        ..Default::default()
                    };
                    ask!(device, ENUM, &mut kind).ok().map(|()| kind.fourcc)
                })
                .any(|found| found == u32::from_le_bytes(*fourcc))
        };
        // Packets of it in, plain frames out: an encoder is the reverse.
        is(PACKETS, &coded) && is(FRAMES, b"NV12")
    }
    pub fn get_format(device: &File, format: &mut Format) -> io::Result<()> {
        ask!(device, GET_FORMAT, format)
    }
    pub fn set_format(device: &File, format: &mut Format) -> io::Result<()> {
        ask!(device, SET_FORMAT, format)
    }
    pub fn ask_buffers(device: &File, queue: u32, count: u32) -> io::Result<u32> {
        let mut request = Request {
            count,
            queue,
            memory: MMAP,
            ..Default::default()
        };
        ask!(device, REQUEST, &mut request)?;
        Ok(request.count)
    }
    pub fn stream(device: &File, queue: u32, on: bool) -> io::Result<()> {
        let queue = queue as i32;
        // SAFETY: both requests read one integer.
        unsafe {
            match on {
                true => ioctl(device, Setter::<ON, _>::new(queue)),
                false => ioctl(device, Setter::<OFF, _>::new(queue)),
            }
        }
        .map_err(io::Error::from)
    }
    pub fn listen(device: &File, kind: u32) -> io::Result<()> {
        let wanted = Subscription {
            kind,
            ..Default::default()
        };
        // SAFETY: the request reads this structure.
        unsafe { ioctl(device, Setter::<SUBSCRIBE, _>::new(wanted)) }.map_err(io::Error::from)
    }
    pub fn event(device: &File) -> io::Result<Option<u32>> {
        let mut event = Event::default();
        match ask!(device, EVENT, &mut event) {
            Ok(()) => Ok(Some(event.kind)),
            Err(error) if none(&error) || error.raw_os_error() == Some(2) => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub fn command(device: &File, command: u32) -> io::Result<()> {
        let mut command = Command {
            command,
            ..Default::default()
        };
        ask!(device, COMMAND, &mut command)
    }
    /// How many frames it refers back to.
    pub fn needed(device: &File) -> Option<u32> {
        let mut control = [0x0098_0927, 0];
        ask!(device, GET_CONTROL, &mut control).ok()?;
        Some(control[1].clamp(1, 24))
    }
    /// The picture in the frame, without the edges decoded past it.
    pub fn visible(device: &File) -> Option<(u32, u32)> {
        let mut selection = Selection {
            // This request takes the plain queue's number.
            queue: 1,
            target: 0x0100,
            ..Default::default()
        };
        if ask!(device, SELECTION, &mut selection).is_err() {
            selection.queue = FRAMES;
            ask!(device, SELECTION, &mut selection).ok()?;
        }
        (selection.width > 0 && selection.height > 0 && selection.left == 0 && selection.top == 0)
            .then_some((selection.width, selection.height))
    }
    pub fn export(device: &File, index: u32) -> io::Result<OwnedFd> {
        let flags = OFlags::RDWR | OFlags::CLOEXEC;
        let mut export = Export {
            queue: FRAMES,
            index,
            flags: flags.bits(),
            ..Default::default()
        };
        ask!(device, EXPORT, &mut export)?;
        // SAFETY: the kernel has just made it, for us alone.
        Ok(unsafe { OwnedFd::from_raw_fd(export.fd) })
    }

    fn with_buffer<T>(
        queue: u32,
        index: u32,
        plane: BufferPlane,
        ask: impl FnOnce(&mut Buffer) -> T,
    ) -> (T, BufferPlane, Buffer) {
        let mut plane = plane;
        let mut buffer = Buffer {
            index,
            queue,
            used: 0,
            flags: 0,
            field: 1,
            seconds: 0,
            micros: 0,
            timecode: [0; 4],
            sequence: 0,
            memory: MMAP,
            planes: &raw mut plane,
            length: 1,
            reserved: 0,
            request: 0,
        };
        let said = ask(&mut buffer);
        (said, plane, buffer)
    }

    fn headless() -> bool {
        #[cfg(feature = "window-tests")]
        {
            static HEADLESS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *HEADLESS.get_or_init(|| !std::path::Path::new("/dev/udmabuf").exists())
        }
        #[cfg(not(feature = "window-tests"))]
        false
    }

    /// Memory shared with the chip.
    pub struct Mapped {
        at: *mut u8,
        length: usize,
    }
    // SAFETY: the memory belongs to this value alone.
    unsafe impl Send for Mapped {}
    // SAFETY: shared, it's only read.
    unsafe impl Sync for Mapped {}
    impl Mapped {
        pub fn bytes(&mut self) -> &mut [u8] {
            // SAFETY: mapped for this length until dropped, and the caller
            // writes only while the chip hasn't got it.
            unsafe { std::slice::from_raw_parts_mut(self.at, self.length) }
        }
    }
    impl Mapped {
        pub fn seen(&self) -> &[u8] {
            // SAFETY: as in `bytes`; a frame's is written only by the chip,
            // which hasn't got it while the frame lives.
            unsafe { std::slice::from_raw_parts(self.at, self.length) }
        }
    }
    impl Drop for Mapped {
        fn drop(&mut self) {
            // SAFETY: mapped by `map`, and nothing refers to it now.
            let _ = unsafe { munmap(self.at.cast(), self.length) };
        }
    }
    /// A frame's memory, to read.
    pub fn view(buffer: &OwnedFd, length: usize) -> io::Result<Mapped> {
        // SAFETY: a new mapping, only read, of a buffer the caller holds.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                length,
                ProtFlags::READ,
                MapFlags::SHARED,
                buffer,
                0,
            )
        }?;
        Ok(Mapped {
            at: at.cast(),
            length,
        })
    }
    /// New memory the graphics chip can read, and the DMA-BUF it's shared as.
    pub fn memory(length: usize) -> io::Result<(Mapped, OwnedFd)> {
        #[repr(C)]
        struct Create {
            memory: u32,
            flags: u32,
            offset: u64,
            size: u64,
        }
        let length = length.next_multiple_of(65_536);
        let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
        let memory = memfd_create("video frame", flags)?;
        ftruncate(&memory, length as u64)?;
        fcntl_add_seals(&memory, SealFlags::SHRINK)?;
        // A headless window test displays no GPU surfaces. It can exercise the
        // CPU decoder and timeline on a runner without the DMA export device.
        let shared = if headless() {
            memory.try_clone()?
        } else {
            let maker = rustix::fs::open(
                "/dev/udmabuf",
                OFlags::RDWR | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            let create = Create {
                memory: memory.as_raw_fd() as u32,
                flags: 1,
                offset: 0,
                size: length as u64,
            };
            const CREATE: Opcode = opcode::write::<Create>(b'u', 0x42);
            // SAFETY: the kernel reads the struct it expects, and gives back a
            // file of ours alone.
            unsafe {
                let shared = ioctl(&maker, Asks::<CREATE, Create>(create))?;
                OwnedFd::from_raw_fd(shared)
            }
        };
        // SAFETY: a new mapping of the memory just made.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                length,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &memory,
                0,
            )
        }?;
        let mapped = Mapped {
            at: at.cast(),
            length,
        };
        Ok((mapped, shared))
    }
    /// An ask whose answer is a number.
    struct Asks<const OPCODE: Opcode, T>(T);
    // SAFETY: the opcode is the caller's, for this struct.
    unsafe impl<const OPCODE: Opcode, T> Ioctl for Asks<OPCODE, T> {
        type Output = i32;
        const IS_MUTATING: bool = false;
        fn opcode(&self) -> Opcode {
            OPCODE
        }
        fn as_ptr(&mut self) -> *mut std::ffi::c_void {
            (&raw mut self.0).cast()
        }
        unsafe fn output_from_ptr(
            out: IoctlOutput,
            _: *mut std::ffi::c_void,
        ) -> rustix::io::Result<i32> {
            Ok(out)
        }
    }
    /// Begins or ends writing to shared memory, so that what the processor
    /// still holds of it reaches the graphics chip.
    pub fn writing(shared: &OwnedFd, begins: bool) -> io::Result<()> {
        if headless() {
            return Ok(());
        }
        const SYNC: Opcode = opcode::write::<u64>(b'b', 0);
        let flags = 2 | if begins { 0 } else { 4 };
        // SAFETY: the kernel reads the number it expects.
        unsafe { ioctl(shared, Setter::<SYNC, u64>::new(flags)) }?;
        Ok(())
    }
    pub fn map(device: &File, queue: u32, index: u32) -> io::Result<Mapped> {
        let (said, plane, _) = with_buffer(queue, index, BufferPlane::default(), |buffer| {
            ask!(device, QUERY, buffer)
        });
        said?;
        let length = plane.length as usize;
        // SAFETY: a new mapping, of the length and place the kernel gave.
        let at = unsafe {
            mmap(
                std::ptr::null_mut(),
                length,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                device,
                // The place is the first half of the field.
                plane.at & 0xffff_ffff,
            )
        }?;
        Ok(Mapped {
            at: at.cast(),
            length,
        })
    }

    pub fn queue(
        device: &File,
        queue: u32,
        index: u32,
        used: u32,
        length: u32,
        number: i64,
    ) -> io::Result<()> {
        let plane = BufferPlane {
            used,
            length,
            ..Default::default()
        };
        let (said, ..) = with_buffer(queue, index, plane, |buffer| {
            // The time goes through as it is, so any number does.
            (buffer.seconds, buffer.micros) = (number / 1_000_000, number % 1_000_000);
            ask!(device, QUEUE, buffer)
        });
        said
    }
    pub struct Done {
        pub index: u32,
        pub used: u32,
        pub number: i64,
        pub last: bool,
        pub broken: bool,
    }
    pub fn dequeue(device: &File, queue: u32) -> io::Result<Option<Done>> {
        let (said, plane, buffer) = with_buffer(queue, 0, BufferPlane::default(), |buffer| {
            ask!(device, DEQUEUE, buffer)
        });
        match said {
            Ok(()) => Ok(Some(Done {
                index: buffer.index,
                used: plane.used,
                number: buffer.seconds * 1_000_000 + buffer.micros,
                last: buffer.flags & 0x0010_0000 != 0,
                broken: buffer.flags & 0x40 != 0,
            })),
            Err(error) if none(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }
    fn none(error: &io::Error) -> bool {
        error.raw_os_error() == Some(Errno::AGAIN.raw_os_error())
    }

    pub fn wait(device: &File, longest: Duration) -> io::Result<()> {
        let events = PollFlags::IN | PollFlags::OUT | PollFlags::PRI;
        let mut on = [PollFd::new(device, events)];
        let longest = Timespec {
            tv_sec: longest.as_secs() as i64,
            tv_nsec: longest.subsec_nanos().into(),
        };
        match poll(&mut on, Some(&longest)) {
            Ok(_) | Err(Errno::INTR) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packets_parts_get_start_codes() {
        let packet = Packet {
            at: 0,
            key: true,
            bytes: vec![0, 0, 0, 2, 7, 8, 0, 0, 0, 1, 9],
        };
        let mut room = [0; 64];
        let used = write(&mut room, &[1, 2], 4, &packet).unwrap();
        assert_eq!(room[..used], [1, 2, 0, 0, 0, 1, 7, 8, 0, 0, 0, 1, 9]);
        assert_eq!(write(&mut [0; 8], &[1, 2], 4, &packet), None);
        // A length that runs past the end takes what there is.
        let cut = Packet {
            bytes: vec![0, 0, 1, 0, 5],
            key: false,
            ..packet
        };
        let used = write(&mut room, &[], 4, &cut).unwrap();
        assert_eq!(room[..used], [0, 0, 0, 1, 5]);
    }
}

//! LZ4: single blocks, as SquashFS keeps them, and the frames of an `.lz4`
//! file, by the format's own description (lz4_Block_format.md and
//! lz4_Frame_format.md).
use std::io::{self, Read};

/// How far back a match may reach.
const REACH: usize = 64 << 10;
const FRAME: u32 = 0x184D_2204;
/// What `lz4 -l` writes, and the Linux kernel: blocks with nothing said of them.
const LEGACY: u32 = 0x184C_2102;
const LEGACY_BLOCK: usize = 8 << 20;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Damaged LZ4 data")
}

/// What `data`, one block, unpacks to: `limit` bytes at most.
pub(crate) fn block(data: &[u8], limit: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    unpack(data, &mut out, limit)?;
    Ok(out)
}

/// Unpacks a block onto the end of `out`, whose bytes so far its matches may
/// reach back to, adding `limit` bytes at most.
fn unpack(mut data: &[u8], out: &mut Vec<u8>, limit: usize) -> io::Result<()> {
    let most = out.len() + limit;
    /// A length: what the token has room for, then bytes for as long as
    /// they're full.
    fn length(data: &mut &[u8], short: u8) -> io::Result<usize> {
        let mut length = short as usize;
        if short == 15 {
            loop {
                let (&more, rest) = data.split_first().ok_or_else(invalid)?;
                *data = rest;
                length += more as usize;
                if more != 255 {
                    break;
                }
            }
        }
        Ok(length)
    }
    loop {
        let (&token, rest) = data.split_first().ok_or_else(invalid)?;
        data = rest;
        let plain = length(&mut data, token >> 4)?;
        let (bytes, rest) = data.split_at_checked(plain).ok_or_else(invalid)?;
        if plain > most - out.len() {
            return Err(invalid());
        }
        out.extend_from_slice(bytes);
        data = rest;
        // The last run has no match after it.
        if data.is_empty() {
            return Ok(());
        }
        let (&back, rest) = data.split_first_chunk().ok_or_else(invalid)?;
        data = rest;
        let back = u16::from_le_bytes(back) as usize;
        let mut left = length(&mut data, token & 15)? + 4;
        if back == 0 || back > out.len() || left > most - out.len() {
            return Err(invalid());
        }
        // A match may run on into what it's writing: each pass has twice as
        // much to copy.
        let from = out.len() - back;
        while left > 0 {
            let n = left.min(out.len() - from);
            out.extend_from_within(from..from + n);
            left -= n;
        }
    }
}

/// Reads what's in an `.lz4` file, one frame after another.
pub(crate) struct Frames<R> {
    input: R,
    frame: Option<Frame>,
    /// Something was read: the end of the input is the end of the file.
    begun: bool,
    /// What the next block can reach back to, then what's unpacked.
    out: Vec<u8>,
    /// How much of `out` has been handed on.
    at: usize,
    packed: Vec<u8>,
}

struct Frame {
    legacy: bool,
    /// A block's matches may reach into the one before.
    linked: bool,
    block_sums: bool,
    most: usize,
    /// The sum of all that's unpacked, where the frame ends with it.
    sum: Option<Sum>,
    /// What the frame says is still to come, where it does.
    left: Option<u64>,
}

impl<R: Read> Frames<R> {
    pub(crate) fn new(input: R) -> Self {
        Frames {
            input,
            frame: None,
            begun: false,
            out: Vec::new(),
            at: 0,
            packed: Vec::new(),
        }
    }

    fn word(&mut self) -> io::Result<u32> {
        let mut bytes = [0; 4];
        self.input.read_exact(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// Four bytes, or nothing where the input ends before them.
    fn word_or_end(&mut self) -> io::Result<Option<u32>> {
        let mut bytes = [0; 4];
        let mut n = 0;
        while n < 4 {
            match self.input.read(&mut bytes[n..]) {
                Ok(0) if n == 0 => return Ok(None),
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(more) => n += more,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Some(u32::from_le_bytes(bytes)))
    }

    /// Reads the start of the frame `magic` begins, or past what isn't one.
    fn begin(&mut self, magic: u32) -> io::Result<()> {
        self.out.clear();
        self.at = 0;
        match magic {
            FRAME => {}
            LEGACY => {
                self.frame = Some(Frame {
                    legacy: true,
                    linked: false,
                    block_sums: false,
                    most: LEGACY_BLOCK,
                    sum: None,
                    left: None,
                });
                return Ok(());
            }
            // Something of another program's, to be passed over.
            0x184D_2A50..=0x184D_2A5F => {
                let length = self.word()? as u64;
                let passed = io::copy(&mut self.input.by_ref().take(length), &mut io::sink())?;
                if passed != length {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                return Ok(());
            }
            _ => return Err(invalid()),
        }
        let mut said = [0; 14];
        self.input.read_exact(&mut said[..2])?;
        let [flags, sizes, ..] = said;
        let most = match (sizes >> 4) & 7 {
            size @ 4..=7 => 1 << (8 + 2 * size),
            _ => return Err(invalid()),
        };
        // Another version, or one that needs a dictionary we haven't got.
        if flags >> 6 != 1 || flags & 1 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Unsupported LZ4 file",
            ));
        }
        let sized = flags & 8 != 0;
        let end = if sized { 10 } else { 2 };
        self.input.read_exact(&mut said[2..=end])?;
        if said[end] != (Sum::of(&said[..end]) >> 8) as u8 {
            return Err(invalid());
        }
        self.frame = Some(Frame {
            legacy: false,
            linked: flags & 0x20 == 0,
            block_sums: flags & 0x10 != 0,
            most,
            sum: (flags & 4 != 0).then(Sum::new),
            left: sized.then(|| u64::from_le_bytes(said[2..10].try_into().unwrap())),
        });
        Ok(())
    }

    /// Unpacks the next block, or goes on to the next frame. Whether there
    /// was either.
    fn more(&mut self) -> io::Result<bool> {
        let Some(legacy) = self.frame.as_ref().map(|frame| frame.legacy) else {
            let magic = match self.word_or_end()? {
                Some(magic) => magic,
                None if self.begun => return Ok(false),
                None => return Err(io::ErrorKind::UnexpectedEof.into()),
            };
            self.begun = true;
            self.begin(magic)?;
            return Ok(true);
        };
        // A legacy frame ends where the file does, or another begins.
        let size = if legacy {
            match self.word_or_end()? {
                None => return Ok(false),
                Some(size) if size as usize > LEGACY_BLOCK + LEGACY_BLOCK / 255 + 16 => {
                    self.frame = None;
                    self.begin(size)?;
                    return Ok(true);
                }
                Some(size) => size,
            }
        } else {
            self.word()?
        };
        if size == 0 && !legacy {
            let frame = self.frame.take().unwrap();
            if frame.left.is_some_and(|left| left != 0) {
                return Err(invalid());
            }
            if let Some(sum) = frame.sum
                && self.word()? != sum.finish()
            {
                return Err(invalid());
            }
            return Ok(true);
        }
        let frame = self.frame.as_mut().unwrap();
        let stored = !legacy && size >> 31 == 1;
        let size = if legacy { size } else { size & 0x7fff_ffff } as usize;
        // A block that didn't get smaller is stored as it is.
        if !legacy && size > frame.most {
            return Err(invalid());
        }
        self.packed.resize(size, 0);
        self.input.read_exact(&mut self.packed)?;
        if frame.block_sums {
            let mut sum = [0; 4];
            self.input.read_exact(&mut sum)?;
            if u32::from_le_bytes(sum) != Sum::of(&self.packed) {
                return Err(invalid());
            }
        }
        let keep = if frame.linked {
            self.out.len().min(REACH)
        } else {
            0
        };
        self.out.drain(..self.out.len() - keep);
        self.at = keep;
        if stored {
            self.out.extend_from_slice(&self.packed);
        } else {
            unpack(&self.packed, &mut self.out, frame.most)?;
        }
        let new = &self.out[keep..];
        if let Some(sum) = &mut frame.sum {
            sum.add(new);
        }
        if let Some(left) = &mut frame.left {
            *left = left.checked_sub(new.len() as u64).ok_or_else(invalid)?;
        }
        Ok(true)
    }
}

impl<R: Read> Read for Frames<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if into.is_empty() {
            return Ok(0);
        }
        while self.at == self.out.len() {
            if !self.more()? {
                return Ok(0);
            }
        }
        let n = into.len().min(self.out.len() - self.at);
        into[..n].copy_from_slice(&self.out[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

const PRIMES: [u32; 5] = [
    0x9E37_79B1,
    0x85EB_CA77,
    0xC2B2_AE3D,
    0x27D4_EB2F,
    0x1656_67B1,
];

/// The sum LZ4 checks itself by: xxHash's of 32 bits, with a seed of 0.
struct Sum {
    lanes: [u32; 4],
    /// What's waiting for a whole stripe.
    rest: Vec<u8>,
    length: u64,
}

impl Sum {
    fn new() -> Self {
        Sum {
            lanes: [
                PRIMES[0].wrapping_add(PRIMES[1]),
                PRIMES[1],
                0,
                0u32.wrapping_sub(PRIMES[0]),
            ],
            rest: Vec::new(),
            length: 0,
        }
    }

    fn of(data: &[u8]) -> u32 {
        let mut sum = Sum::new();
        sum.add(data);
        sum.finish()
    }

    fn add(&mut self, mut data: &[u8]) {
        self.length += data.len() as u64;
        if !self.rest.is_empty() {
            let (more, after) = data.split_at(data.len().min(16 - self.rest.len()));
            self.rest.extend_from_slice(more);
            data = after;
            if self.rest.len() < 16 {
                return;
            }
            let rest = std::mem::take(&mut self.rest);
            self.stripes(rest.as_chunks().0);
        }
        let (stripes, rest) = data.as_chunks();
        self.stripes(stripes);
        self.rest.extend_from_slice(rest);
    }

    fn stripes(&mut self, stripes: &[[u8; 16]]) {
        for stripe in stripes {
            for (lane, word) in self.lanes.iter_mut().zip(stripe.as_chunks().0) {
                *lane = lane
                    .wrapping_add(u32::from_le_bytes(*word).wrapping_mul(PRIMES[1]))
                    .rotate_left(13)
                    .wrapping_mul(PRIMES[0]);
            }
        }
    }

    fn finish(&self) -> u32 {
        let [a, b, c, d] = self.lanes;
        let mut sum = if self.length < 16 {
            PRIMES[4]
        } else {
            a.rotate_left(1)
                .wrapping_add(b.rotate_left(7))
                .wrapping_add(c.rotate_left(12))
                .wrapping_add(d.rotate_left(18))
        };
        sum = sum.wrapping_add(self.length as u32);
        let (words, bytes) = self.rest.as_chunks::<4>();
        for word in words {
            sum = sum
                .wrapping_add(u32::from_le_bytes(*word).wrapping_mul(PRIMES[2]))
                .rotate_left(17)
                .wrapping_mul(PRIMES[3]);
        }
        for &byte in bytes {
            sum = sum
                .wrapping_add((byte as u32).wrapping_mul(PRIMES[4]))
                .rotate_left(11)
                .wrapping_mul(PRIMES[0]);
        }
        sum = (sum ^ (sum >> 15)).wrapping_mul(PRIMES[1]);
        sum = (sum ^ (sum >> 13)).wrapping_mul(PRIMES[2]);
        sum ^ (sum >> 16)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `data` as an `.lz4` file whose blocks are stored as they are.
    pub(crate) fn stored(data: &[u8]) -> Vec<u8> {
        let mut file = FRAME.to_le_bytes().to_vec();
        let said = [0x64, 0x40];
        file.extend(said);
        file.push((Sum::of(&said) >> 8) as u8);
        for block in data.chunks(64 << 10) {
            file.extend((block.len() as u32 | 1 << 31).to_le_bytes());
            file.extend_from_slice(block);
        }
        file.extend([0; 4]);
        file.extend(Sum::of(data).to_le_bytes());
        file
    }

    fn read(file: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        Frames::new(file).read_to_end(&mut out)?;
        Ok(out)
    }

    #[test]
    fn sums_are_xxhashs() {
        assert_eq!(Sum::of(b""), 0x02CC_5D05);
        assert_eq!(Sum::of(b"abc"), 0x32D1_53FF);
        // However it comes.
        let data: Vec<u8> = (0..1000u32).map(|n| (n * 7) as u8).collect();
        for size in [1, 3, 15, 16, 17, 999] {
            let mut sum = Sum::new();
            data.chunks(size).for_each(|part| sum.add(part));
            assert_eq!(sum.finish(), Sum::of(&data), "{size} at a time");
        }
    }

    #[test]
    fn a_block_repeats_what_it_reaches_back_to() {
        // "ab", then 9 bytes from 2 back, then "c".
        assert_eq!(
            block(&[0x25, b'a', b'b', 2, 0, 0x10, b'c'], 64).unwrap(),
            b"abababababac"
        );
        // Too much, from before the start, from nowhere, and cut short.
        assert!(block(&[0x25, b'a', b'b', 2, 0, 0x10, b'c'], 11).is_err());
        assert!(block(&[0x25, b'a', b'b', 3, 0, 0x10, b'c'], 64).is_err());
        assert!(block(&[0x25, b'a', b'b', 0, 0, 0x10, b'c'], 64).is_err());
        assert!(block(&[0x25, b'a', b'b', 2], 64).is_err());
        assert!(block(&[0xf0, 255, 255], 64).is_err());
        assert!(block(&[], 64).is_err());
    }

    #[test]
    fn frames_are_read_one_after_another_and_checked() {
        let data: Vec<u8> = (0..200_000u32).map(|n| (n / 3) as u8).collect();
        let mut file = stored(&data);
        // Another program's note between them is passed over.
        file.extend(0x184D_2A51u32.to_le_bytes());
        file.extend([3, 0, 0, 0, 9, 9, 9]);
        file.extend(stored(b"more"));
        // And what's written with no frame of its own to speak of.
        file.extend(LEGACY.to_le_bytes());
        file.extend([7, 0, 0, 0, 0x25, b'a', b'b', 2, 0, 0x10, b'c']);
        assert_eq!(
            read(&file).unwrap(),
            [&data[..], b"more", b"abababababac"].concat()
        );

        let whole = stored(b"hello");
        for (at, was) in whole.iter().enumerate() {
            let mut damaged = whole.clone();
            damaged[at] = was ^ 0x10;
            assert!(read(&damaged).is_err(), "byte {at}");
            assert!(read(&whole[..at]).is_err(), "cut short at {at}");
        }
    }
}

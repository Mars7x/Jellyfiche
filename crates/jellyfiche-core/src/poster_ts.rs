//! MPEG transport streams (.ts, .m2ts, .mts, and the .mpeg some sites save):
//! a picture from the first H.264 video stream, read a packet at a time from
//! a few places through the file, as the other containers' posters are.
use crate::poster_choice::{POSITIONS, pick};
use std::{
    cell::Cell,
    io::{self, Read, Seek, SeekFrom},
    rc::Rc,
};

/// A transport stream packet's sync byte.
const SYNC: u8 = 0x47;
/// How many packets the stream's tables are looked for in, from the start.
const TABLE_PACKETS: usize = 8192;
/// The most a picture's packets may add up to.
const PICTURE_MAX: usize = 4 << 20;

/// Whether `head`, the file's first bytes, looks like a transport stream:
/// sync bytes a packet apart, with or without M2TS's 4-byte prefix.
pub fn sniff(head: &[u8]) -> bool {
    layout(head).is_some()
}

/// The packet size (188, or 192 with M2TS's timestamps) and where the first
/// sync byte is, from the file's first bytes.
fn layout(head: &[u8]) -> Option<(usize, usize)> {
    [(188, 0), (192, 4)]
        .into_iter()
        .find(|&(size, at)| (0..3).all(|i| head.get(at + i * size) == Some(&SYNC)))
}

/// One packet's PID, whether a PES (or table section) starts in it, and its
/// payload.
fn packet(data: &[u8]) -> io::Result<(u16, bool, &[u8])> {
    if data.first() != Some(&SYNC) {
        return Err(io::Error::other("Transport stream lost sync"));
    }
    let start = data[1] & 0x40 != 0;
    let pid = u16::from(data[1] & 0x1f) << 8 | u16::from(data[2]);
    let payload = match (data[3] >> 4) & 3 {
        1 => &data[4..],
        3 => data.get(5 + usize::from(data[4])..).unwrap_or(&[]),
        _ => &[],
    };
    Ok((pid, start, payload))
}

/// A table section's body, after its pointer field and header, up to its
/// CRC, if it's table `id`.
fn section(payload: &[u8], id: u8) -> Option<&[u8]> {
    let pointer = usize::from(*payload.first()?);
    let s = payload.get(1 + pointer..)?;
    if *s.first()? != id {
        return None;
    }
    let length = usize::from(s.get(1)? & 0x0f) << 8 | usize::from(*s.get(2)?);
    // From after the 8-byte header to before the 4-byte CRC.
    s.get(8..(3 + length).checked_sub(4)?)
}

struct Reader<R> {
    input: R,
    size: usize,
    at: usize,
    buf: Vec<u8>,
}
impl<R: Read + Seek> Reader<R> {
    fn seek(&mut self, offset: u64) -> io::Result<()> {
        self.input.seek(SeekFrom::Start(offset))?;
        Ok(())
    }
    /// The next packet, or None at the file's end.
    fn next(&mut self) -> io::Result<Option<(u16, bool, &[u8])>> {
        match self.input.read_exact(&mut self.buf) {
            Ok(()) => packet(&self.buf[self.at..self.at + 188]).map(Some),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The PID of the first H.264 stream, from the program tables.
fn video_pid<R: Read + Seek>(r: &mut Reader<R>) -> io::Result<u16> {
    r.seek(0)?;
    let mut pmt = None;
    for _ in 0..TABLE_PACKETS {
        let Some((pid, start, payload)) = r.next()? else {
            break;
        };
        if !start {
            continue;
        }
        if pid == 0
            && pmt.is_none()
            && let Some(body) = section(payload, 0)
        {
            // Program number, then the PID of its map; program 0 is the
            // network's.
            pmt = body
                .as_chunks::<4>()
                .0
                .iter()
                .find(|e| u16::from(e[0]) << 8 | u16::from(e[1]) != 0)
                .map(|e| u16::from(e[2] & 0x1f) << 8 | u16::from(e[3]));
        } else if Some(pid) == pmt
            && let Some(body) = section(payload, 2)
        {
            let info = usize::from(body.get(2).copied().unwrap_or(0) & 0x0f) << 8
                | usize::from(body.get(3).copied().unwrap_or(0));
            let mut streams = body.get(4 + info..).unwrap_or(&[]);
            while streams.len() >= 5 {
                let kind = streams[0];
                let pid = u16::from(streams[1] & 0x1f) << 8 | u16::from(streams[2]);
                let more = usize::from(streams[3] & 0x0f) << 8 | usize::from(streams[4]);
                if kind == 0x1b {
                    return Ok(pid);
                }
                streams = streams.get(5 + more..).unwrap_or(&[]);
            }
            return Err(io::ErrorKind::Unsupported.into());
        }
    }
    Err(io::ErrorKind::Unsupported.into())
}

/// The elementary stream bytes of a PES packet: after its header.
fn pes_body(pes: &[u8]) -> &[u8] {
    if pes.len() < 9 || pes[..3] != [0, 0, 1] {
        return &[];
    }
    pes.get(9 + usize::from(pes[8])..).unwrap_or(&[])
}

/// The first picture from `offset` on that starts the video anew (an IDR
/// slice), with the parameter sets seen on the way, as Annex B bytes.
fn picture_from<R: Read + Seek>(
    r: &mut Reader<R>,
    pid: u16,
    offset: u64,
    sets: &mut Vec<rust_h264::nal::NalUnit<'static>>,
) -> io::Result<Vec<u8>> {
    use rust_h264::nal::{NalUnitType, parse_annex_b};
    r.seek(offset)?;
    let mut pes: Option<Vec<u8>> = None;
    loop {
        let next = r.next()?;
        let starts = matches!(next, Some((p, true, _)) if p == pid);
        // A PES ends where the next starts, or at the file's end.
        if (starts || next.is_none())
            && let Some(done) = pes.take()
        {
            let body = pes_body(&done);
            let nals = parse_annex_b(body);
            for nal in &nals {
                if matches!(nal.nal_unit_type, NalUnitType::Sps | NalUnitType::Pps)
                    && !sets
                        .iter()
                        .any(|s| s.nal_unit_type == nal.nal_unit_type && s.rbsp == nal.rbsp)
                {
                    // A later set of the same kind replaces an earlier one.
                    sets.retain(|s| s.nal_unit_type != nal.nal_unit_type);
                    sets.push(rust_h264::nal::NalUnit {
                        nal_ref_idc: nal.nal_ref_idc,
                        nal_unit_type: nal.nal_unit_type,
                        rbsp: std::borrow::Cow::Owned(nal.rbsp.to_vec()),
                    });
                }
            }
            if nals
                .iter()
                .any(|n| n.nal_unit_type == NalUnitType::SliceIdr)
            {
                return Ok(body.to_vec());
            }
        }
        let Some((p, start, payload)) = next else {
            return Err(io::ErrorKind::NotFound.into());
        };
        if p != pid {
            continue;
        }
        if start {
            pes = Some(Vec::new());
        }
        if let Some(pes) = &mut pes {
            if pes.len() + payload.len() > PICTURE_MAX {
                return Err(io::Error::other("Transport stream picture too large"));
            }
            pes.extend_from_slice(payload);
        }
    }
}

/// A poster from a transport stream: a picture from each of a few places
/// through the file in turn (by bytes, as its bitrate is roughly even), the
/// first that isn't nearly all one colour, else the best of them.
pub fn frame<R: Read + Seek>(
    mut input: R,
    budget: &Rc<Cell<u64>>,
    allowance: u64,
) -> io::Result<image::DynamicImage> {
    let size = input.seek(SeekFrom::End(0))? as usize;
    input.rewind()?;
    let mut head = [0; 3 * 192 + 4];
    let n = input.read(&mut head)?;
    let (packet_size, at) = layout(&head[..n]).ok_or(io::ErrorKind::Unsupported)?;
    let mut r = Reader {
        input,
        size,
        at,
        buf: vec![0; packet_size],
    };
    let pid = video_pid(&mut r)?;
    let mut sets = Vec::new();
    let packets = (r.size / packet_size) as u64;
    let candidates = POSITIONS.into_iter().chain([0.]);
    pick(candidates.map(|f| {
        budget.set(allowance);
        let offset = (packets as f64 * f) as u64 * packet_size as u64;
        let picture = picture_from(&mut r, pid, offset, &mut sets)?;
        let nals = rust_h264::nal::parse_annex_b(&picture)
            .into_iter()
            .filter(|n| {
                !matches!(
                    n.nal_unit_type,
                    rust_h264::nal::NalUnitType::Sps | rust_h264::nal::NalUnitType::Pps
                )
            })
            .collect();
        let sets = sets.iter().map(|s| rust_h264::nal::NalUnit {
            nal_ref_idc: s.nal_ref_idc,
            nal_unit_type: s.nal_unit_type,
            rbsp: std::borrow::Cow::Borrowed(&s.rbsp[..]),
        });
        crate::poster::avc_nals(sets, nals)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transport_streams_are_told_by_their_sync_bytes() {
        let mut ts = vec![0u8; 188 * 3];
        for i in 0..3 {
            ts[i * 188] = SYNC;
        }
        assert_eq!(layout(&ts), Some((188, 0)));
        let mut m2ts = vec![0u8; 192 * 3 + 4];
        for i in 0..3 {
            m2ts[4 + i * 192] = SYNC;
        }
        assert_eq!(layout(&m2ts), Some((192, 4)));
        assert!(!sniff(b"\0\0\0\x18ftypmp42"));
    }
}

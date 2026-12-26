//! The icon in a Windows program. Only its resources are looked at: the
//! program is never loaded or run. `image` reads the icon itself.
use std::{collections::BTreeMap, io};
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported EXE icon resource",
    )
}
fn two(data: &[u8], at: usize) -> io::Result<u16> {
    let bytes = data.get(at..).and_then(|data| data.first_chunk());
    Ok(u16::from_le_bytes(*bytes.ok_or_else(invalid)?))
}
fn four(data: &[u8], at: usize) -> io::Result<u32> {
    let bytes = data.get(at..).and_then(|data| data.first_chunk());
    Ok(u32::from_le_bytes(*bytes.ok_or_else(invalid)?))
}
/// A program's file, and what's needed of its headers (Microsoft's "PE
/// Format").
struct Program<'a> {
    data: &'a [u8],
    /// The headers of its sections, 40 bytes each.
    sections: &'a [[u8; 40]],
    /// Its tree of resources, whose offsets count from its own start.
    resources: &'a [u8],
}
/// An entry in the tree: its number, or nothing for one with a name, and
/// where it leads.
type Entry = (Option<u16>, u32);
impl<'a> Program<'a> {
    fn read(data: &'a [u8]) -> io::Result<Self> {
        if !data.starts_with(b"MZ") {
            return Err(invalid());
        }
        let header = data.get(four(data, 0x3c)? as usize..).ok_or_else(invalid)?;
        if !header.starts_with(b"PE\0\0") {
            return Err(invalid());
        }
        let optional = header.get(24..).ok_or_else(invalid)?;
        let (sections, _) = optional
            .get(two(header, 20)? as usize..)
            .ok_or_else(invalid)?
            .as_chunks();
        let sections = sections
            .get(..two(header, 6)? as usize)
            .ok_or_else(invalid)?;
        // Where it says how many places it has, then the places: later in a
        // 64-bit program, whose addresses are longer.
        let count = match two(optional, 0)? {
            0x10b => 92,
            0x20b => 108,
            _ => return Err(invalid()),
        };
        if four(optional, count)? < 3 {
            return Err(invalid());
        }
        let mut program = Program {
            data,
            sections,
            resources: &[],
        };
        // The resources are the third place.
        program.resources = program.at(four(optional, count + 20)?, four(optional, count + 24)?)?;
        Ok(program)
    }
    /// The `size` bytes that would be at `address` with the program loaded.
    fn at(&self, address: u32, size: u32) -> io::Result<&'a [u8]> {
        for section in self.sections {
            let [loaded, start, stored, place] =
                [8, 12, 16, 20].map(|at| four(section, at).unwrap());
            // Some linkers leave its loaded size out.
            let length = if loaded == 0 {
                stored
            } else {
                loaded.min(stored)
            };
            if let Some(into) = address.checked_sub(start)
                && into < length
            {
                let from = place as usize + into as usize;
                let end = from.checked_add(size as usize).ok_or_else(invalid)?;
                return self.data.get(from..end).ok_or_else(invalid);
            }
        }
        Err(invalid())
    }
    /// The entries in the table at `at`: 256 at most.
    fn table(&self, at: u32) -> io::Result<Vec<Entry>> {
        let at = at as usize;
        let count = two(self.resources, at + 12)? as usize + two(self.resources, at + 14)? as usize;
        if count > 256 {
            return Err(invalid());
        }
        (0..count)
            .map(|n| {
                let name = four(self.resources, at + 16 + n * 8)?;
                let to = four(self.resources, at + 20 + n * 8)?;
                Ok(((name >> 31 == 0).then_some(name as u16), to))
            })
            .collect()
    }
    /// The entries in the table an entry leads to.
    fn under(&self, (_, to): Entry) -> io::Result<Vec<Entry>> {
        if to >> 31 == 0 {
            return Err(invalid());
        }
        self.table(to & 0x7fff_ffff)
    }
    /// The resources of a kind.
    fn of_kind(&self, kind: u16) -> io::Result<Vec<Entry>> {
        let mut kinds = self.table(0)?.into_iter();
        self.under(kinds.find(|e| e.0 == Some(kind)).ok_or_else(invalid)?)
    }
    /// What a resource holds: in no language in particular, or in its first.
    fn payload(&self, entry: Entry) -> io::Result<&'a [u8]> {
        let languages = self.under(entry)?;
        let neutral = languages.iter().find(|e| e.0 == Some(0));
        let &(_, to) = neutral.or(languages.first()).ok_or_else(invalid)?;
        if to >> 31 != 0 {
            return Err(invalid());
        }
        let size = four(self.resources, to as usize + 4)?;
        if size == 0 || size > 1 << 20 {
            return Err(invalid());
        }
        self.at(four(self.resources, to as usize)?, size)
    }
}
pub fn decode(data: &[u8]) -> io::Result<image::DynamicImage> {
    let program = Program::read(data)?;
    let mut icons = BTreeMap::new();
    for entry in program.of_kind(3)? {
        if let Some(id) = entry.0
            && let Ok(bytes) = program.payload(entry)
        {
            icons.insert(id, bytes);
        }
    }
    // Stable resource order: use the first decodable icon group, not an
    // arbitrary toolbar/resource image from a later group.
    for entry in program.of_kind(14)?.into_iter().take(64) {
        if let Ok(group) = program.payload(entry)
            && let Ok(image) = decode_group(group, &icons)
        {
            return Ok(image);
        }
    }
    Err(invalid())
}
fn decode_group(group: &[u8], icons: &BTreeMap<u16, &[u8]>) -> io::Result<image::DynamicImage> {
    if group.get(..4) != Some(&[0, 0, 1, 0]) {
        return Err(invalid());
    }
    let count =
        u16::from_le_bytes(group.get(4..6).ok_or_else(invalid)?.try_into().unwrap()) as usize;
    if count == 0 || count > 64 {
        return Err(invalid());
    }
    let entries = group.get(6..6 + count * 14).ok_or_else(invalid)?;
    let mut entries: Vec<_> = entries.as_chunks::<14>().0.iter().collect();
    let edge = |b: u8| if b == 0 { 256u32 } else { b as u32 };
    entries.sort_by_key(|e| {
        std::cmp::Reverse((edge(e[0]) * edge(e[1]), u16::from_le_bytes([e[6], e[7]])))
    });
    for entry in entries {
        let id = u16::from_le_bytes([entry[12], entry[13]]);
        let Some(payload) = icons.get(&id) else {
            continue;
        };
        let declared = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        if declared != payload.len() || declared > 1 << 20 {
            continue;
        }
        let mut ico = Vec::with_capacity(22 + declared);
        ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
        ico.extend_from_slice(&entry[..12]);
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(payload);
        let mut reader =
            image::ImageReader::with_format(io::Cursor::new(ico), image::ImageFormat::Ico);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(256);
        limits.max_image_height = Some(256);
        limits.max_alloc = Some(8 << 20);
        reader.limits(limits);
        if let Ok(image) = reader.decode() {
            return Ok(image);
        }
    }
    Err(invalid())
}

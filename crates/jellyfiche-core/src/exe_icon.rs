//! PE resources only: never load, link or execute the inspected program.
//! `object` parses PE/resource tables; `image` decodes PNG/DIB ICO payloads.
use object::{
    LittleEndian as LE,
    read::pe::{ImageNtHeaders, PeFile, PeFile32, PeFile64, ResourceDirectoryTable},
};
use std::{collections::BTreeMap, io};
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported EXE icon resource",
    )
}
fn bounded(table: ResourceDirectoryTable<'_>) -> io::Result<ResourceDirectoryTable<'_>> {
    if table.entries.len() > 256 {
        return Err(invalid());
    }
    Ok(table)
}
fn extract<'a, P: ImageNtHeaders>(file: PeFile<'a, P>) -> io::Result<image::DynamicImage> {
    let section = file
        .data_directories()
        .resource_directory(file.data(), &file.section_table())
        .map_err(io::Error::other)?
        .ok_or_else(invalid)?;
    let root = bounded(section.root().map_err(io::Error::other)?)?;
    let types = |id| -> io::Result<ResourceDirectoryTable<'a>> {
        let entry = root
            .entries
            .iter()
            .find(|e| e.name_or_id().id() == Some(id))
            .ok_or_else(invalid)?;
        bounded(
            entry
                .data(section)
                .map_err(io::Error::other)?
                .table()
                .ok_or_else(invalid)?,
        )
    };
    let payload = |entry: &object::pe::ImageResourceDirectoryEntry| -> io::Result<&'a [u8]> {
        let languages = bounded(
            entry
                .data(section)
                .map_err(io::Error::other)?
                .table()
                .ok_or_else(invalid)?,
        )?;
        let lang = languages
            .entries
            .iter()
            .find(|e| e.name_or_id().id() == Some(0))
            .or_else(|| languages.entries.first())
            .ok_or_else(invalid)?;
        let data = lang
            .data(section)
            .map_err(io::Error::other)?
            .data()
            .ok_or_else(invalid)?;
        let size = data.size.get(LE) as usize;
        if size == 0 || size > 1 << 20 {
            return Err(invalid());
        }
        file.section_table()
            .pe_data_at(file.data(), data.offset_to_data.get(LE))
            .and_then(|data| data.get(..size))
            .ok_or_else(invalid)
    };
    let mut icons = BTreeMap::new();
    for entry in types(3)?.entries {
        if let Some(id) = entry.name_or_id().id()
            && let Ok(bytes) = payload(entry)
        {
            icons.insert(id, bytes);
        }
    }
    // Stable resource order: use the first decodable icon group, not an
    // arbitrary toolbar/resource image from a later group.
    for entry in types(14)?.entries.iter().take(64) {
        if let Ok(group) = payload(entry)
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
pub fn decode(data: &[u8]) -> io::Result<image::DynamicImage> {
    match object::FileKind::parse(data).map_err(io::Error::other)? {
        object::FileKind::Pe32 => extract(PeFile32::parse(data).map_err(io::Error::other)?),
        object::FileKind::Pe64 => extract(PeFile64::parse(data).map_err(io::Error::other)?),
        _ => Err(invalid()),
    }
}

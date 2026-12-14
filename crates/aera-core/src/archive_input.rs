//! Pinned, seekable archive volumes. Parts are never concatenated into a temporary copy.
use rustix::fs::{self, Mode, OFlags};
use std::{
    ffi::{OsStr, OsString},
    fs::{File, Metadata},
    io::{self, Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
};
fn err(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}
#[derive(Debug)]
pub struct Plan {
    pub name: OsString,
    pub parts: Vec<OsString>,
    pub split_zip: bool,
}
fn numeric(name: &str) -> Option<(&str, usize, usize)> {
    let (base, n) = name.rsplit_once('.')?;
    if n.len() < 3 || n.len() > 6 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((base, n.parse().ok()?, n.len()))
}
fn rar_part(name: &str) -> Option<(&str, usize, usize)> {
    let prefix = name.strip_suffix(".rar")?;
    let (base, n) = prefix.rsplit_once(".part")?;
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((base, n.parse().ok()?, n.len()))
}
pub fn base_name(name: &OsStr) -> std::borrow::Cow<'_, OsStr> {
    use std::borrow::Cow;
    let Some(s) = name.to_str() else {
        return Cow::Borrowed(name);
    };
    if let Some((base, _, _)) = numeric(s) {
        return Cow::Borrowed(OsStr::new(base));
    }
    let Some((base, ext)) = s.rsplit_once('.') else {
        return Cow::Borrowed(name);
    };
    if ext.eq_ignore_ascii_case("rar") {
        // Only multipart RAR candidates need a lowercase scan. Ordinary file
        // labels, including other archive formats, borrow their original name.
        let lower = s.to_ascii_lowercase();
        if let Some((base, _, _)) = rar_part(&lower) {
            return Cow::Owned(format!("{}.rar", &s[..base.len()]).into());
        }
    }
    if ext.len() == 3
        && matches!(ext.as_bytes()[0].to_ascii_lowercase(), b'r' | b'z')
        && ext.as_bytes()[1..].iter().all(u8::is_ascii_digit)
    {
        return Cow::Owned(
            format!(
                "{}.{}",
                base,
                if ext.as_bytes()[0].eq_ignore_ascii_case(&b'r') {
                    "rar"
                } else {
                    "zip"
                }
            )
            .into(),
        );
    }
    Cow::Borrowed(name)
}
pub fn plan(parent: &File, selected: &OsStr, cancel: &dyn Fn() -> bool) -> io::Result<Plan> {
    let base = base_name(selected);
    let Some(text) = selected.to_str() else {
        return Ok(Plan {
            name: base.into_owned(),
            parts: vec![selected.to_owned()],
            split_zip: false,
        });
    };
    let lower = text.to_ascii_lowercase();
    let numeric_part = numeric(&lower);
    let rar = rar_part(&lower);
    let is_zip = lower.ends_with(".zip")
        || lower.rsplit_once('.').is_some_and(|(_, e)| {
            e.len() == 3 && e.starts_with('z') && e[1..].bytes().all(|b| b.is_ascii_digit())
        });
    let is_rar = lower.ends_with(".rar")
        || lower.rsplit_once('.').is_some_and(|(_, e)| {
            e.len() == 3 && e.starts_with('r') && e[1..].bytes().all(|b| b.is_ascii_digit())
        });
    if numeric_part.is_none() && !is_zip && !is_rar {
        return Ok(Plan {
            name: base.into_owned(),
            parts: vec![selected.to_owned()],
            split_zip: false,
        });
    }
    let mut found = std::collections::BTreeMap::<usize, OsString>::new();
    let mut final_zip = None;
    let base_lower = base.to_string_lossy().to_ascii_lowercase();
    for (count, entry) in std::fs::read_dir(crate::linux::fd_path(parent))?.enumerate() {
        if cancel() {
            return Err(err("Extraction cancelled"));
        }
        if count >= 100_000 {
            return Err(err("Too many directory entries to find archive parts"));
        }
        let name = entry?.file_name();
        let Some(s) = name.to_str() else {
            continue;
        };
        let s = s.to_ascii_lowercase();
        let index = if let Some((prefix, _, _)) = numeric_part {
            numeric(&s)
                .filter(|(b, _, _)| *b == prefix)
                .map(|(_, n, _)| n)
        } else if let Some((prefix, _, _)) = rar {
            rar_part(&s)
                .filter(|(b, _, _)| *b == prefix)
                .map(|(_, n, _)| n)
        } else if is_zip {
            if s == base_lower {
                final_zip = Some(name.clone());
                None
            } else {
                s.strip_prefix(&base_lower[..base_lower.len() - 3])
                    .and_then(|e| e.strip_prefix('z'))
                    .filter(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|n| n.parse().ok())
            }
        } else {
            if s == base_lower {
                Some(1)
            } else {
                s.strip_prefix(&base_lower[..base_lower.len() - 3])
                    .and_then(|e| e.strip_prefix('r'))
                    .filter(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|n| n.parse::<usize>().ok())
                    .map(|n| n + 2)
            }
        };
        if let Some(index) = index
            && (index == 0 || index > 512 || found.insert(index, name).is_some())
        {
            return Err(err("Invalid or ambiguous archive part numbering"));
        }
    }
    if found.is_empty() && numeric_part.is_none() && rar.is_none() {
        return Ok(Plan {
            name: base.into_owned(),
            parts: vec![selected.to_owned()],
            split_zip: false,
        });
    }
    let last = found.last_key_value().map(|(n, _)| *n).unwrap_or(1);
    let mut parts = Vec::new();
    for n in 1..=last {
        parts.push(found.remove(&n).ok_or_else(|| {
            err(format!(
                "Archive part {n} is missing. Put every part in the same folder and try again."
            ))
        })?);
    }
    let split_zip = is_zip && numeric_part.is_none();
    if split_zip {
        parts.push(final_zip.ok_or_else(|| {
            err(format!(
                "Final archive part {} is missing",
                base.to_string_lossy()
            ))
        })?);
    }
    if !parts.iter().any(|p| p == selected) {
        return Err(err("Selected file is not part of the archive set"));
    }
    Ok(Plan {
        name: base.into_owned(),
        parts,
        split_zip,
    })
}
struct Part {
    file: File,
    before: Metadata,
    start: u64,
}
pub struct Input {
    parts: Vec<Part>,
    position: u64,
    pub length: u64,
    patches: Vec<(u64, Vec<u8>)>,
}
impl Input {
    pub fn open(parent: &File, plan: &Plan, selected: &OsStr, inode: u64) -> io::Result<Self> {
        let mut parts = Vec::new();
        let mut length = 0u64;
        for name in &plan.parts {
            let file = File::from(fs::openat(
                parent,
                name,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )?);
            let before = file.metadata()?;
            let at = std::fs::read_link(crate::linux::fd_path(parent))
                .map(|dir| dir.join(name))
                .unwrap_or_default();
            if !before.is_file()
                || (name == selected
                    && !crate::catalog::listed_inode_matches(&at, inode, before.ino()))
            {
                return Err(err("Archive part changed or is not a regular file"));
            }
            if before.len() == 0 && plan.parts.len() > 1 {
                return Err(err("An archive part is empty or still downloading"));
            }
            parts.push(Part {
                file,
                before,
                start: length,
            });
            length = length
                .checked_add(parts.last().unwrap().before.len())
                .ok_or_else(|| err("Archive size overflow"))?;
            if length > 32 << 30 {
                return Err(err("Archive input exceeds 32 GiB limit"));
            }
        }
        Ok(Self {
            parts,
            position: 0,
            length,
            patches: Vec::new(),
        })
    }
    pub fn verify(&self) -> io::Result<()> {
        for part in &self.parts {
            let a = &part.before;
            let b = part.file.metadata()?;
            if (
                a.len(),
                a.mtime(),
                a.mtime_nsec(),
                a.ctime(),
                a.ctime_nsec(),
            ) != (
                b.len(),
                b.mtime(),
                b.mtime_nsec(),
                b.ctime(),
                b.ctime_nsec(),
            ) {
                return Err(err("Archive changed during extraction"));
            }
        }
        Ok(())
    }
    pub fn volumes(&self) -> io::Result<Vec<Box<dyn unrar_rs::archive::ReadSeek>>> {
        self.parts
            .iter()
            .map(|p| Ok(Box::new(p.file.try_clone()?) as Box<dyn unrar_rs::archive::ReadSeek>))
            .collect()
    }
    /// Convert traditional ZIP disk-relative directory offsets into this reader's logical offsets.
    pub fn normalize_zip(&mut self) -> io::Result<()> {
        let size = self.length.min(65557) as usize;
        self.seek(SeekFrom::End(-(size as i64)))?;
        let mut tail = vec![0; size];
        self.read_exact(&mut tail)?;
        let at = (0..size.saturating_sub(21))
            .rev()
            .find(|&i| {
                &tail[i..i + 4] == b"PK\x05\x06"
                    && i + 22
                        + u16::from_le_bytes(tail[i + 20..i + 22].try_into().unwrap()) as usize
                        == size
            })
            .ok_or_else(|| err("Missing final ZIP directory or archive part"))?;
        let eocd = self.length - size as u64 + at as u64;
        let disk = u16::from_le_bytes(tail[at + 4..at + 6].try_into().unwrap()) as usize;
        let cd_disk = u16::from_le_bytes(tail[at + 6..at + 8].try_into().unwrap()) as usize;
        let count = u16::from_le_bytes(tail[at + 10..at + 12].try_into().unwrap());
        let cd = u32::from_le_bytes(tail[at + 16..at + 20].try_into().unwrap());
        if disk + 1 != self.parts.len() || cd_disk >= self.parts.len() {
            return Err(err(
                "ZIP parts are missing or do not belong to the same set",
            ));
        }
        if count == u16::MAX || cd == u32::MAX || self.length > u32::MAX as u64 {
            return Err(err(
                "ZIP64 .z01 sets are not supported yet; use .zip.001 splits or open externally",
            ));
        }
        let start = self.parts[cd_disk].start + u64::from(cd);
        let mut position = start;
        let mut patches = Vec::new();
        for _ in 0..count {
            self.seek(SeekFrom::Start(position))?;
            let mut h = [0; 46];
            self.read_exact(&mut h)?;
            if &h[..4] != b"PK\x01\x02" {
                return Err(err("Invalid split ZIP directory"));
            }
            let volume = u16::from_le_bytes(h[34..36].try_into().unwrap()) as usize;
            let local = u32::from_le_bytes(h[42..46].try_into().unwrap());
            if volume >= self.parts.len() || local == u32::MAX {
                return Err(err("Invalid or unsupported ZIP64 split entry"));
            }
            let absolute = self.parts[volume].start + u64::from(local);
            patches.push((position + 34, vec![0; 2]));
            patches.push((position + 42, (absolute as u32).to_le_bytes().to_vec()));
            position += 46
                + u64::from(u16::from_le_bytes(h[28..30].try_into().unwrap()))
                + u64::from(u16::from_le_bytes(h[30..32].try_into().unwrap()))
                + u64::from(u16::from_le_bytes(h[32..34].try_into().unwrap()));
            if position > eocd {
                return Err(err("Split ZIP directory exceeds archive"));
            }
        }
        patches.push((eocd + 4, vec![0; 4]));
        patches.push((eocd + 8, count.to_le_bytes().to_vec()));
        patches.push((eocd + 16, (start as u32).to_le_bytes().to_vec()));
        patches.sort_by_key(|(start, _)| *start);
        self.patches = patches;
        self.rewind()?;
        Ok(())
    }
}
impl Read for Input {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.read_parts(out)?;
        crate::progress::reached(self.position);
        Ok(n)
    }
}
impl Input {
    fn read_parts(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.position >= self.length {
            return Ok(0);
        }
        let mut n = 0usize;
        while n < out.len() && self.position + (n as u64) < self.length {
            let absolute = self.position + n as u64;
            let index = self
                .parts
                .partition_point(|p| p.start <= absolute)
                .saturating_sub(1);
            let part = &mut self.parts[index];
            let offset = absolute - part.start;
            let len = (out.len() - n).min((part.before.len() - offset) as usize);
            part.file.seek(SeekFrom::Start(offset))?;
            let read = part.file.read(&mut out[n..n + len])?;
            if read == 0 {
                return Err(err("Archive part is truncated or still downloading"));
            }
            n += read;
        }
        let first = self
            .patches
            .partition_point(|(start, bytes)| *start + bytes.len() as u64 <= self.position);
        for (start, bytes) in self.patches[first..]
            .iter()
            .take_while(|(start, _)| *start < self.position + n as u64)
        {
            let left = (*start).max(self.position);
            let right = (*start + bytes.len() as u64).min(self.position + n as u64);
            if left < right {
                out[(left - self.position) as usize..(right - self.position) as usize]
                    .copy_from_slice(&bytes[(left - start) as usize..(right - start) as usize]);
            }
        }
        self.position += n as u64;
        Ok(n)
    }
}
impl Seek for Input {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(n) => i128::from(self.length) + i128::from(n),
            SeekFrom::Current(n) => i128::from(self.position) + i128::from(n),
        };
        if position < 0 || position > u64::MAX as i128 {
            return Err(err("Invalid archive seek"));
        }
        self.position = position as u64;
        Ok(self.position)
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    #[test]
    fn ordinary_names_borrow_and_multipart_names_preserve_identity() {
        for name in [
            "photo.JPG",
            "archive.tar.gz",
            "application.exe",
            "日本語.svg",
            ".env",
        ] {
            assert!(matches!(
                base_name(OsStr::new(name)),
                std::borrow::Cow::Borrowed(_)
            ));
        }
        for (input, expected) in [
            ("a.zip.001", "a.zip"),
            ("a.part12.RAR", "a.rar"),
            ("a.R01", "a.rar"),
            ("a.Z02", "a.zip"),
            ("a.rar", "a.rar"),
            ("a.partx.rar", "a.partx.rar"),
        ] {
            assert_eq!(&*base_name(OsStr::new(input)), OsStr::new(expected));
        }
        use std::os::unix::ffi::OsStrExt;
        let bytes = OsStr::from_bytes(b"bad\xff.png");
        assert_eq!(&*base_name(bytes), bytes);
    }
}

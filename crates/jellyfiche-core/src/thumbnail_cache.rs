//! Private PNGs are parsed only in a contained worker. Publication is best effort.
use std::{
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};
pub struct Source {
    pub uri: String,
    pub mtime: String,
    pub size: String,
    pub version: String,
    pub dir: PathBuf,
    pub name: String,
}
/// The most the private cache keeps. Once full, the thumbnails seen longest
/// ago make room down to [`KEEP`], so new ones are always stored: stopping
/// at the limit left every later folder to be decoded again on each visit.
const LIMIT: u64 = 512 << 20;
const KEEP: u64 = LIMIT / 4 * 3;
/// The most entries looked at when trimming, in directory order; any beyond
/// are left for a later trim.
const MAX_ENTRIES: usize = 65536;
fn cache_root(base: &Path) -> PathBuf {
    base.join("jellyfiche/thumbnails/v2")
}
/// Seek bars had small pictures along them once, kept beside the thumbnails:
/// those go.
pub fn drop_strips() {
    if let Some(base) = crate::dirs::cache_dir() {
        let _ = fs::remove_dir_all(cache_root(&base).join("strips"));
    }
}
impl Source {
    pub fn new(path: &Path, m: &fs::Metadata) -> Option<Self> {
        if std::env::var_os("JELLYFICHE_PRIVATE").is_some() {
            return None;
        }
        let root = cache_root(&crate::dirs::cache_dir()?);
        if path.starts_with(&root) {
            return None;
        }
        let uri = url::Url::from_file_path(crate::outside::shown(path))
            .ok()?
            .to_string();
        let name = format!("{}.png", crate::md5::hex(uri.as_bytes()));
        Some(Self {
            uri,
            mtime: m.mtime().to_string(),
            size: m.len().to_string(),
            version: format!(
                "{}:pixels-512-v1{}",
                // On a phone, camera or share (GVfs), its device and inode
                // numbers, and its change time, are new each time it's
                // mounted: by its size and modified time instead, so a
                // phone's thumbnails are still there after it's plugged in
                // again rather than each photo fetched afresh.
                if crate::watch::gvfs(path) {
                    format!("gvfs:{}:{}:{}", m.len(), m.mtime(), m.mtime_nsec())
                } else {
                    format!(
                        "{}:{}:{}:{}:{}",
                        m.dev(),
                        m.ino(),
                        m.mtime_nsec(),
                        m.ctime(),
                        m.ctime_nsec()
                    )
                },
                // Video posters now prefer cover art and frames part-way in;
                // first-frame posters regenerate once.
                if crate::media::is_video(path) {
                    ":poster-v2"
                } else {
                    ""
                },
            ),
            dir: root.join("large"),
            name,
        })
    }
    pub fn store(&self, pixels: &image::RgbaImage) -> io::Result<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.dir)?;
        if !fs::symlink_metadata(&self.dir)?.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Compress independently on each decoder thread. Holding the budget
        // lock during encoding serialized all thumbnail workers.
        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, pixels.width(), pixels.height());
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            for (k, v) in [
                ("Thumb::URI", &self.uri),
                ("Thumb::MTime", &self.mtime),
                ("Thumb::Size", &self.size),
                ("Jellyfiche::Version", &self.version),
            ] {
                encoder.add_text_chunk(k.into(), v.clone())?;
            }
            let mut bytes = pixels.as_raw().clone();
            for px in bytes.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            encoder.write_header()?.write_image_data(&bytes)?;
        }
        // Serialize publication and enforce the limit against the actual
        // encoded size. Unpublished bytes stay in the bounded decoder jobs.
        let bytes = encoded.len() as u64;
        let mut budget = disk_budget(&self.dir)?;
        if budget.1.saturating_add(bytes) > LIMIT {
            budget.1 = evict(&self.dir, KEEP)?;
            budget.0 = Some(std::time::Instant::now());
        }
        if budget.1.saturating_add(bytes) > LIMIT {
            return Ok(());
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(&encoded)?;
        file.persist(self.dir.join(&self.name))?;
        budget.1 = budget.1.saturating_add(bytes);
        Ok(())
    }
    /// Marks the thumbnail just used, so it's kept over those seen longer ago.
    pub fn touch(&self) {
        use rustix::fs::{AtFlags, CWD, Timespec, Timestamps, UTIME_NOW, utimensat};
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: UTIME_NOW,
        };
        let _ = utimensat(
            CWD,
            self.dir.join(&self.name),
            &Timestamps {
                last_access: now,
                last_modification: now,
            },
            AtFlags::SYMLINK_NOFOLLOW,
        );
    }
    pub fn open(&self) -> Option<File> {
        use rustix::fs::{Mode, OFlags, open};
        let pin = File::from(
            open(
                self.dir.join(&self.name),
                OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .ok()?,
        );
        let meta = pin.metadata().ok()?;
        if !meta.is_file() || meta.len() > 2 << 20 {
            return None;
        }

        File::open(crate::linux::fd_path(&pin)).ok()
    }
}
pub fn matches(data: &[u8], expect: &[String]) -> bool {
    if expect.len() != 4 {
        return false;
    }
    let Ok(reader) = png::Decoder::new(io::Cursor::new(data)).read_info() else {
        return false;
    };
    let info = reader.info();
    if info.width > crate::media::EDGE || info.height > crate::media::EDGE {
        return false;
    }
    let value = |key: &str| {
        info.uncompressed_latin1_text
            .iter()
            .find(|x| x.keyword == key)
            .map(|x| x.text.as_str())
    };
    value("Thumb::URI") == Some(&expect[0])
        && value("Thumb::MTime") == Some(&expect[1])
        && value("Thumb::Size").is_none_or(|s| s == expect[2])
        // Those made when it was called Aera are as good.
        && value("Jellyfiche::Version").or_else(|| value("Aera::Version")) == Some(&expect[3])
}

/// Removes the thumbnails used longest ago until those left take at most
/// `keep` bytes, and gives what they take. Only this cache's own PNGs are
/// looked at.
fn evict(dir: &Path, keep: u64) -> io::Result<u64> {
    let mut files = Vec::new();
    for e in fs::read_dir(dir)?.take(MAX_ENTRIES) {
        let entry = e?;
        let meta = entry.metadata()?;
        if meta.is_file() && entry.path().extension().is_some_and(|x| x == "png") {
            files.push((meta.mtime(), meta.mtime_nsec(), meta.len(), entry.path()));
        }
    }
    let mut total: u64 = files.iter().map(|f| f.2).sum();
    files.sort_unstable_by_key(|f| (f.0, f.1));
    for (_, _, len, path) in files {
        if total <= keep {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
    Ok(total)
}

type Budget = (Option<std::time::Instant>, u64);
fn disk_budget(dir: &Path) -> io::Result<std::sync::MutexGuard<'static, Budget>> {
    static BUDGET: std::sync::Mutex<Budget> = std::sync::Mutex::new((None, 0));
    let mut b = BUDGET
        .lock()
        .map_err(|_| io::Error::other("Cache accounting unavailable"))?;
    if b.0.is_none_or(|t| t.elapsed().as_secs() >= 60) {
        let mut total = 0u64;
        for (i, e) in fs::read_dir(dir)?.enumerate() {
            if i >= MAX_ENTRIES {
                total = LIMIT;
                break;
            }
            let entry = e?;
            if entry.file_type()?.is_file() {
                total = total.saturating_add(entry.metadata()?.len());
            }
        }
        *b = (Some(std::time::Instant::now()), total);
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn private_publication_leaves_desktop_cache_untouched() {
        let base = tempfile::tempdir().unwrap();
        let shared = base.path().join("thumbnails/large");
        std::fs::create_dir_all(&shared).unwrap();
        let existing = shared.join("example.png");
        std::fs::write(&existing, b"Nautilus cache sentinel").unwrap();
        let source = super::Source {
            uri: "file:///example.png".into(),
            mtime: "1".into(),
            size: "1".into(),
            version: "1".into(),
            dir: super::cache_root(base.path()).join("large"),
            name: "example.png".into(),
        };
        source.store(&image::RgbaImage::new(2, 2)).unwrap();
        assert!(source.dir.join(&source.name).is_file());
        assert_eq!(std::fs::read(existing).unwrap(), b"Nautilus cache sentinel");
        assert!(!source.dir.starts_with(shared));
    }
    #[test]
    fn a_full_cache_makes_room_from_the_least_recently_used() {
        use std::time::{Duration, SystemTime};
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, age: u64| {
            let path = dir.path().join(name);
            std::fs::write(&path, vec![0; 100]).unwrap();
            let when = SystemTime::now() - Duration::from_secs(age);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
            path
        };
        let oldest = file("a.png", 300);
        let older = file("b.png", 200);
        let recent = file("c.png", 100);
        let other = file("notes.txt", 400);
        // Using one makes it the most recent.
        super::Source {
            uri: String::new(),
            mtime: String::new(),
            size: String::new(),
            version: String::new(),
            dir: dir.path().into(),
            name: "a.png".into(),
        }
        .touch();
        assert_eq!(super::evict(dir.path(), 200).unwrap(), 200);
        assert!(oldest.exists() && recent.exists());
        assert!(!older.exists());
        // Only its own thumbnails are removed.
        assert!(other.exists());
    }
    #[test]
    fn entries_from_other_versions_are_not_accepted() {
        let expected: Vec<String> = ["file:///demo.png", "42", "100", "identity:v2"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        for version in [
            None,
            Some("identity"),
            Some("identity:v1"),
            Some("identity:v2"),
        ] {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                for (name, value) in [
                    ("Thumb::URI", expected[0].as_str()),
                    ("Thumb::MTime", "42"),
                    ("Thumb::Size", "100"),
                ] {
                    encoder.add_text_chunk(name.into(), value.into()).unwrap();
                }
                if let Some(version) = version {
                    encoder
                        .add_text_chunk("Jellyfiche::Version".into(), version.into())
                        .unwrap();
                }
                encoder
                    .write_header()
                    .unwrap()
                    .write_image_data(&[255, 0, 0, 255])
                    .unwrap();
            }
            assert_eq!(
                super::matches(&bytes, &expected),
                version == Some("identity:v2")
            );
        }
    }
}

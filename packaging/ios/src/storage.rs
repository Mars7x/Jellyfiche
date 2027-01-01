//! Hold a grant for the duration of each coordinated operation. Never persist a provider path.
use anyhow::{Context, Result, ensure};
use jellyfiche_core::{catalog, names};
use jellyfiche_ios::{Library, Place};
use skaera::ios::files::{self, Access, Folder, Transfer};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;

#[derive(Clone)]
pub struct Source {
    pub location: Place,
    bookmark: Option<Vec<u8>>,
}

impl Source {
    pub fn new(place: &Place, library: &Library) -> Result<Self> {
        let bookmark = if place.root == 0 {
            None
        } else {
            Some(
                library
                    .grants
                    .iter()
                    .find(|g| g.id == place.root)
                    .context("Add the location again")?
                    .bookmark
                    .clone(),
            )
        };
        Ok(Self {
            location: place.clone(),
            bookmark,
        })
    }

    pub fn resolve(self) -> Result<Opened> {
        let (folder, base, renewal) = match self.bookmark {
            None => (None, files::documents()?, None),
            Some(bytes) => {
                let (folder, stale) = Folder::resolve(&bytes)
                    .context("Reconnect the drive or add this folder again")?;
                let base = folder.path()?;
                let renewed = if stale {
                    Some(folder.bookmark()?)
                } else {
                    None
                };
                (Some(Arc::new(folder)), base, renewed)
            }
        };
        let path = self.location.at(&base)?;
        // Do not follow links while descending into a saved favourite or recent item.
        let mut part = base;
        for name in self.location.relative.iter() {
            part.push(name);
            ensure!(
                !part.symlink_metadata()?.is_symlink(),
                "Open the original item instead of its link"
            );
        }
        Ok(Opened {
            path,
            _folder: folder,
            renewal,
        })
    }
}

pub struct Opened {
    pub path: PathBuf,
    _folder: Option<Arc<Folder>>,
    pub renewal: Option<Vec<u8>>,
}

pub struct Listing {
    pub scanned: std::time::Instant,
    pub renewal: Option<Vec<u8>>,
    pub entries: Vec<catalog::Entry>,
}
pub fn list(
    source: Source,
    hidden: bool,
    sort: jellyfiche_core::sorting::Sort,
    reversed: bool,
) -> Result<Listing> {
    let grant = source.resolve()?;
    let entries = files::coordinate(&grant.path, Access::Read, |url| {
        let mut entries =
            catalog::list_cached(url, hidden, || false, |_| true, &Default::default(), false)?;
        jellyfiche_core::sorting::apply(&mut entries, url, sort, reversed, || false)?;
        Ok(entries)
    })?;
    // A swipe preview needs the names, never an open security scope.
    // Provider operations re-resolve the bookmark for each access.
    Ok(Listing {
        scanned: std::time::Instant::now(),
        renewal: grant.renewal,
        entries,
    })
}

/// Keep the provider's original untouched and avoid exposing a partially downloaded file.
pub fn preview(source: Source) -> Result<(TempDir, PathBuf)> {
    let grant = source.resolve()?;
    ensure!(
        grant.path.symlink_metadata()?.is_file(),
        "Choose a regular file to preview"
    );
    let temp = tempfile::tempdir()?;
    let file = temp
        .path()
        .join(grant.path.file_name().context("No file name")?);
    files::transfer(&grant.path, &file, Transfer::Copy)?;
    Ok((temp, file))
}

pub fn import(from: &Path, dir: &Path) -> Result<PathBuf> {
    let name = from.file_name().context("No file name")?;
    let stem = from.file_stem().unwrap_or(name).to_string_lossy();
    let ext = from
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let mut to = dir.join(name);
    for n in 2..=10_000 {
        if !to.try_exists()? {
            break;
        }
        to = dir.join(format!("{stem} {n}{ext}"));
    }
    // NSFileManager refuses to replace a file even if the name was just claimed.
    files::transfer(from, &to, Transfer::Copy)?;
    Ok(to)
}

pub fn create(parent: Source, name: String) -> Result<()> {
    ensure!(names::single_name(name.as_ref()), "Enter a folder name");
    let directory = parent.resolve()?;
    files::coordinate(&directory.path, Access::Write, |dir| {
        Ok(fs::create_dir(dir.join(&name))?)
    })
}

pub fn paste(source: Source, to: Source, moving: bool) -> Result<()> {
    ensure!(
        !to.location.within(&source.location),
        "Choose a different destination"
    );
    let file = source.resolve()?;
    let name = to
        .location
        .relative
        .file_name()
        .context("Missing destination")?
        .to_owned();
    let parent = to.location.parent().context("Choose a destination")?;
    let folder = Source {
        location: parent,
        ..to
    }
    .resolve()?;
    let target = folder.path.join(name);
    ensure!(
        !target.starts_with(&file.path),
        "Choose a different destination"
    );
    files::transfer(
        &file.path,
        &target,
        if moving {
            Transfer::Move
        } else {
            Transfer::Copy
        },
    )
}

pub fn delete(item: Source, inode: u64) -> Result<()> {
    ensure!(
        !item.location.relative.as_os_str().is_empty(),
        "Remove the location from Browse instead"
    );
    let open = item.resolve()?;
    files::coordinate(&open.path, Access::Delete, |file| {
        use std::os::unix::fs::MetadataExt;
        let meta = file.symlink_metadata()?;
        ensure!(
            inode != 0 && meta.ino() == inode,
            "The item changed. Refresh and try again."
        );
        if meta.is_dir() {
            fs::remove_dir(file).context("Only empty folders can be deleted")?
        } else {
            fs::remove_file(file)?
        }
        Ok(())
    })
}

#[cfg(target_abi = "sim")]
pub fn smoke() -> Result<()> {
    let dir = tempfile::tempdir_in(files::documents()?)?;
    let root = Place::default().child(dir.path().file_name().unwrap())?;
    let source = |p: &Place| Source::new(p, &Library::default());
    create(source(&root)?, "Album".into())?;
    fs::write(dir.path().join("a"), "one")?;
    let a = root.child("a".as_ref())?;
    let b = root.child("b".as_ref())?;
    let c = root.child("c".as_ref())?;
    paste(source(&a)?, source(&b)?, false)?;
    ensure!(paste(source(&a)?, source(&b)?, true).is_err());
    paste(source(&b)?, source(&c)?, true)?;
    let (_guard, copy) = preview(source(&c)?)?;
    ensure!(fs::read_to_string(copy)? == "one");
    let listing = list(source(&root)?, false, Default::default(), false)?;
    let inode = listing
        .entries
        .iter()
        .find(|e| e.name == std::ffi::OsStr::new("c"))
        .context("Missing file")?
        .inode;
    ensure!(delete(source(&c)?, 0).is_err());
    delete(source(&c)?, inode)?;
    ensure!(!dir.path().join("c").exists() && dir.path().join("a").exists());
    let original = dir.path().join("a");
    ensure!(import(&original, dir.path())? == dir.path().join("a 2"));
    ensure!(fs::read_to_string(&original)? == "one");
    let link = root.child("Shortcut".as_ref())?;
    std::os::unix::fs::symlink(&original, dir.path().join("Shortcut"))?;
    ensure!(source(&link)?.resolve().is_err());
    ensure!(preview(source(&root)?).is_err());
    dir.close()?;
    fs::write(files::application_support()?.join("smoke.ok"), "ok")?;
    Ok(())
}

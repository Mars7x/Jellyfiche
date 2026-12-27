//! Skaera's desktop settings and presentation for Recent.
use std::{
    io,
    path::{Path, PathBuf},
};

pub use jellyfiche_core::recent::Item;
pub use jellyfiche_core::recent::desktop::{file, histories, record, watch};

const SCHEMA: &str = "org.gnome.desktop.privacy";
/// Whether GNOME keeps a file history, or `None` where there is no such
/// setting (another desktop), so it can't be turned off or on here.
pub fn history_enabled() -> Option<bool> {
    match gsettings(&["get", SCHEMA, "remember-recent-files"])?.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
/// Turns GNOME's file history on or off, as its privacy settings do.
pub fn set_history_enabled(on: bool) -> io::Result<()> {
    gsettings(&[
        "set",
        SCHEMA,
        "remember-recent-files",
        if on { "true" } else { "false" },
    ])
    .map(|_| ())
    .ok_or_else(|| io::Error::other("Could not change the file history setting"))
}
/// How many days GNOME keeps history for, or `None` for ever.
fn max_age_days() -> Option<u32> {
    gsettings(&["get", SCHEMA, "recent-files-max-age"])?
        .trim()
        .parse::<u32>()
        .ok()
}
use crate::platform::gsettings;

/// One history file read, as the UI tests read it.
#[cfg(all(test, feature = "ui-tests"))]
pub fn load(file: &Path, now: i64) -> io::Result<Vec<Item>> {
    jellyfiche_core::recent::desktop::load(file, now, max_age_days())
}

pub fn gather(lists: &[PathBuf], downloads: Option<&Path>, now: i64) -> io::Result<Vec<Item>> {
    if history_enabled() == Some(false) {
        return Ok(Vec::new());
    }
    jellyfiche_core::recent::desktop::gather(lists, downloads, now, max_age_days())
}

/// A file's MIME type, as GNOME judges it, for the history entry.
/// Tests don't run `gio`: a process outside the test whose answer depends
/// on the machine's MIME database; they get the fallback.
pub fn content_type(path: &Path) -> String {
    let guessed = (!cfg!(test))
        .then(|| {
            crate::network::gio("gio")
                .args(["info", "--attributes=standard::content-type", "--"])
                .arg(jellyfiche_core::outside::shown(path).as_ref())
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
        })
        .flatten()
        .and_then(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .find_map(|l| l.trim().strip_prefix("standard::content-type: "))
                .map(str::to_owned)
        });
    guessed.unwrap_or_else(|| "application/octet-stream".into())
}
pub use jellyfiche_core::recent::dates::{Day, list_time, opened};

//! Where the desktop keeps a user's files and each app's own: the XDG base
//! folders, and the user folders `xdg-user-dirs` names.
use std::{
    env,
    ffi::OsString,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

pub use std::env::home_dir;

/// A Flatpak is given folders of its own to keep things in. Jellyfiche uses the
/// user's instead: they hold what it shares with other apps (the recent files,
/// the Trash, the previews, the bookmarks), and its settings from before.
fn base(name: &str, usual: &str) -> Option<PathBuf> {
    let theirs = format!("HOST_{name}");
    let name = if crate::outside::sandboxed() {
        theirs.as_str()
    } else {
        name
    };
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(home_dir()?.join(usual)))
}
pub fn cache_dir() -> Option<PathBuf> {
    base("XDG_CACHE_HOME", ".cache")
}
pub fn config_dir() -> Option<PathBuf> {
    base("XDG_CONFIG_HOME", ".config")
}
pub fn data_dir() -> Option<PathBuf> {
    base("XDG_DATA_HOME", ".local/share")
}
pub fn state_dir() -> Option<PathBuf> {
    base("XDG_STATE_HOME", ".local/state")
}

fn user(name: &str) -> Option<PathBuf> {
    let said = std::fs::read(config_dir()?.join("user-dirs.dirs")).ok()?;
    named(&said, name, &home_dir()?)
}
pub fn desktop_dir() -> Option<PathBuf> {
    user("DESKTOP")
}
pub fn document_dir() -> Option<PathBuf> {
    user("DOCUMENTS")
}
pub fn download_dir() -> Option<PathBuf> {
    user("DOWNLOAD")
}
pub fn picture_dir() -> Option<PathBuf> {
    user("PICTURES")
}
pub fn audio_dir() -> Option<PathBuf> {
    user("MUSIC")
}
pub fn video_dir() -> Option<PathBuf> {
    user("VIDEOS")
}
pub fn public_dir() -> Option<PathBuf> {
    user("PUBLICSHARE")
}
pub fn template_dir() -> Option<PathBuf> {
    user("TEMPLATES")
}

/// The folder `user-dirs.dirs` gives a name, in a line such as
/// `XDG_MUSIC_DIR="$HOME/Music"`. One that is Home itself is turned off.
fn named(said: &[u8], name: &str, home: &Path) -> Option<PathBuf> {
    let key = format!("XDG_{name}_DIR");
    said.split(|&byte| byte == b'\n').find_map(|line| {
        let at = line.iter().position(|&byte| byte == b'=')?;
        if line[..at].trim_ascii() != key.as_bytes() {
            return None;
        }
        let value = line[at + 1..].trim_ascii();
        let value = value.strip_prefix(b"\"")?.strip_suffix(b"\"")?;
        match value.strip_prefix(b"$HOME/") {
            Some(b"") => None,
            Some(within) => Some(home.join(unescaped(within))),
            None => value.starts_with(b"/").then(|| unescaped(value).into()),
        }
    })
}
/// Without the backslashes put before what a shell would read otherwise.
fn unescaped(value: &[u8]) -> OsString {
    let mut bytes = Vec::with_capacity(value.len());
    let mut from = value.iter();
    while let Some(&byte) = from.next() {
        match byte {
            b'\\' => bytes.extend(from.next()),
            _ => bytes.push(byte),
        }
    }
    OsString::from_vec(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_folders_are_where_the_desktop_says() {
        let said = br#"# Written by xdg-user-dirs-update
XDG_DESKTOP_DIR="$HOME/Desktop"
 XDG_MUSIC_DIR = "/media/my \"music\" \$5"
XDG_PICTURES_DIR="Pictures"
XDG_VIDEOS_DIR=$HOME/Videos
XDG_TEMPLATES_DIR="$HOME/"
"#;
        let find = |name| named(said, name, Path::new("/home/ada"));
        assert_eq!(find("DESKTOP"), Some("/home/ada/Desktop".into()));
        assert_eq!(find("MUSIC"), Some("/media/my \"music\" $5".into()));
        // Not from Home or the root, not quoted, turned off, and not there.
        for name in ["PICTURES", "VIDEOS", "TEMPLATES", "DOWNLOAD"] {
            assert_eq!(find(name), None, "{name}");
        }
    }
}

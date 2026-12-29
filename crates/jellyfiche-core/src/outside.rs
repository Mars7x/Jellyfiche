//! What's outside the sandbox when Jellyfiche runs as a Flatpak: the
//! computer's programs, and the folders a Flatpak has its own of.
//!
//! Most of the computer's folders are the same inside: Home, `/media`, `/mnt`.
//! `/`, `/etc`, `/usr` and `/var` aren't, and the computer's own are at
//! [`ROOT`] instead. [`reach`] is where a path is read from, and [`shown`] the
//! path the user and other programs know it by. Installed otherwise, both give
//! the path as it is, and [`command`] runs a program as usual.
use std::{
    borrow::Cow,
    ffi::OsStr,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

/// Where a Flatpak that may use the computer's files finds its root.
const ROOT: &str = "/run/host/root";
const INFO: &str = "/.flatpak-info";

/// Whether Jellyfiche runs as a Flatpak.
pub fn sandboxed() -> bool {
    static INSIDE: OnceLock<bool> = OnceLock::new();
    *INSIDE.get_or_init(|| !cfg!(test) && Path::new(INFO).exists())
}

/// This run's number among the Flatpaks running, which no other has.
pub(crate) fn instance() -> Option<u32> {
    if !sandboxed() {
        return None;
    }
    instance_in(&std::fs::read_to_string(INFO).ok()?)
}
fn instance_in(info: &str) -> Option<u32> {
    info.lines()
        .find_map(|line| line.strip_prefix("instance-id="))?
        .trim()
        .parse()
        .ok()
}

/// A command that runs `program` on the computer itself, ended with this one.
/// Its environment is the session's: `env` is what to set for it.
pub fn command(program: impl AsRef<OsStr>, env: &[(&str, &str)]) -> Command {
    if !sandboxed() {
        let mut command = Command::new(program);
        command.envs(env.iter().copied());
        return command;
    }
    let mut command = Command::new("flatpak-spawn");
    command.args(["--host", "--watch-bus"]);
    for (name, value) in env {
        command.arg(format!("--env={name}={value}"));
    }
    command.arg(program);
    command
}

/// A command that runs `program` on the computer itself in folder `dir`, and
/// leaves it running once Jellyfiche has quit: an app the user opened.
pub fn app(program: impl AsRef<OsStr>, dir: &Path) -> Command {
    if !sandboxed() {
        let mut command = Command::new(program);
        command.current_dir(dir);
        return command;
    }
    let mut command = Command::new("flatpak-spawn");
    let mut at = std::ffi::OsString::from("--directory=");
    at.push(shown(dir).as_os_str());
    command.arg("--host").arg(at).arg(program);
    command
}

/// Where `path`, as the user knows it, is read from.
pub fn reach(path: &Path) -> Cow<'_, Path> {
    if !sandboxed() {
        return Cow::Borrowed(path);
    }
    let flatpaks = crate::dirs::home_dir().map(|home| home.join(".local/share/flatpak"));
    reach_in(path, |path| {
        !flatpaks.as_ref().is_some_and(|own| path.starts_with(own)) && same(path)
    })
}
fn reach_in(path: &Path, same: impl Fn(&Path) -> bool) -> Cow<'_, Path> {
    let known = shown_in(path);
    if !known.is_absolute() || same(&known) {
        return known;
    }
    Cow::Owned(at_root(&known))
}
fn at_root(path: &Path) -> PathBuf {
    // Joined by hand: an absolute path would replace the root.
    let mut there = PathBuf::from(ROOT);
    there.extend(
        path.components()
            .filter(|part| !matches!(part, Component::RootDir)),
    );
    there
}

/// `path` as reached through the computer's root, where a Flatpak has the whole
/// drive in one piece. At its own path a folder may be mounted apart, as
/// `~/.var/app` is, and nothing can be renamed from one mount to another.
pub(crate) fn whole(path: &Path) -> Option<PathBuf> {
    (sandboxed() && path.is_absolute()).then(|| at_root(&shown_in(path)))
}

/// The computer's root, where it's read from.
pub fn root() -> PathBuf {
    reach(Path::new("/")).into_owned()
}

/// `path` as the user and the computer's programs know it.
pub fn shown(path: &Path) -> Cow<'_, Path> {
    if sandboxed() {
        shown_in(path)
    } else {
        Cow::Borrowed(path)
    }
}
fn shown_in(path: &Path) -> Cow<'_, Path> {
    match path.strip_prefix(ROOT) {
        Ok(rest) => Cow::Owned(Path::new("/").join(rest)),
        Err(_) => Cow::Borrowed(path),
    }
}

/// The real place of a file or folder another app opened in Jellyfiche. One the
/// sandbox doesn't have at its own path, such as `/etc`, comes through Flatpak's
/// document portal, which keeps where it's from beside it.
pub fn handed(path: PathBuf) -> PathBuf {
    let user = rustix::process::getuid().as_raw();
    if sandboxed() && path.starts_with(format!("/run/user/{user}/doc")) {
        origin(&path).unwrap_or(path)
    } else {
        path
    }
}
fn origin(path: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    // As long as a path can be.
    let mut from = [0u8; 4096];
    let length =
        rustix::fs::getxattr(path, "user.document-portal.host-path", &mut from[..]).ok()?;
    let mut from = from[..length].to_vec();
    // Some versions end it as C does.
    if from.last() == Some(&0) {
        from.pop();
    }
    let from = PathBuf::from(std::ffi::OsString::from_vec(from));
    from.is_absolute().then_some(from)
}

/// Whether `path` is the same folder or file inside the sandbox as outside.
fn same(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    static TOP: OnceLock<Vec<std::ffi::OsString>> = OnceLock::new();
    let mut parts = path.components().skip(1);
    let Some(Component::Normal(first)) = parts.next() else {
        return false;
    };
    if first == "run" {
        // The drives, what GVfs has mounted, and files other apps hand over.
        let user = format!("/run/user/{}", rustix::process::getuid().as_raw());
        return path.starts_with("/run/media")
            || ["gvfs", "doc"]
                .iter()
                .any(|name| path.starts_with(Path::new(&user).join(name)));
    }
    TOP.get_or_init(|| {
        let id = |path: &Path| path.metadata().ok().map(|at| (at.dev(), at.ino()));
        std::fs::read_dir(ROOT)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let here = id(&Path::new("/").join(entry.file_name()));
                here.is_some() && here == id(&entry.path())
            })
            .map(|entry| entry.file_name())
            .collect()
    })
    .iter()
    .any(|name| name == first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str) -> PathBuf {
        reach_in(Path::new(path), |path| path.starts_with("/home")).into_owned()
    }

    #[test]
    fn a_sandboxs_own_folders_are_read_from_the_computers_root() {
        assert_eq!(at("/"), Path::new("/run/host/root"));
        assert_eq!(at("/etc/hosts"), Path::new("/run/host/root/etc/hosts"));
        assert_eq!(at("/home/me/a"), Path::new("/home/me/a"));
        // Reached already, or gone into from the root, it's the same place.
        assert_eq!(at("/run/host/root/etc"), Path::new("/run/host/root/etc"));
        assert_eq!(at("/run/host/root/home/me"), Path::new("/home/me"));
        assert_eq!(at("/run/host/root"), Path::new("/run/host/root"));
        assert_eq!(at("notes"), Path::new("notes"));
    }

    #[test]
    fn paths_are_shown_as_the_computer_has_them() {
        for (path, as_shown) in [
            ("/run/host/root", "/"),
            ("/run/host/root/etc/hosts", "/etc/hosts"),
            ("/run/host/rooted", "/run/host/rooted"),
            ("/home/me", "/home/me"),
        ] {
            assert_eq!(shown_in(Path::new(path)), Path::new(as_shown));
        }
    }

    #[test]
    fn a_folder_handed_over_is_opened_where_it_really_is() {
        let dir = tempfile::tempdir().unwrap();
        let mark = |value: &[u8]| {
            let flags = rustix::fs::XattrFlags::empty();
            rustix::fs::setxattr(dir.path(), "user.document-portal.host-path", value, flags)
        };
        assert_eq!(origin(dir.path()), None);
        mark(b"/etc").unwrap();
        assert_eq!(origin(dir.path()), Some("/etc".into()));
        mark(b"/usr/share\0").unwrap();
        assert_eq!(origin(dir.path()), Some("/usr/share".into()));
        mark(b"etc").unwrap();
        assert_eq!(origin(dir.path()), None);
    }

    #[test]
    fn a_run_knows_its_number_among_flatpaks() {
        let info = "[Application]\nname=x\n\n[Instance]\ninstance-id=1036394423\nbranch=26.08\n";
        assert_eq!(instance_in(info), Some(1036394423));
        assert_eq!(instance_in("[Instance]\n"), None);
    }

    #[test]
    fn outside_a_flatpak_nothing_changes() {
        assert!(!sandboxed());
        assert_eq!(reach(Path::new("/etc")), Path::new("/etc"));
        assert_eq!(whole(Path::new("/etc")), None);
        assert_eq!(
            shown(Path::new("/run/host/root")),
            Path::new("/run/host/root")
        );
        let command = command("gio", &[("LC_ALL", "C.UTF-8")]);
        assert_eq!(command.get_program(), "gio");
        assert_eq!(command.get_envs().count(), 1);
    }
}

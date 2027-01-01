//! Location input, breadcrumb paths, and bounded back/forward history.
use std::{
    collections::VecDeque,
    path::{Component, Path, PathBuf},
};

const HISTORY_LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Open,
    Back,
    Forward,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    /// Recent is shown over this directory.
    pub recent: bool,
}

/// Resolve local location input without performing filesystem I/O.
/// Parent components are interpreted relative to the displayed path.
pub fn resolve_local(input: &str, current: &Path, home: &Path) -> Option<PathBuf> {
    if input.is_empty() || input.contains('\0') {
        return None;
    }
    let path = if input.starts_with("file://") {
        url::Url::parse(input).ok()?.to_file_path().ok()?
    } else if input == "~" {
        home.to_path_buf()
    } else if let Some(relative) = input.strip_prefix("~/") {
        // A repeated slash after the tilde still refers to Home.
        home.join(relative.trim_start_matches('/'))
    } else {
        current.join(input)
    };
    if path
        .components()
        .any(|part| part.as_os_str().as_encoded_bytes().contains(&0))
    {
        return None;
    }
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if resolved.file_name().is_some() => {
                resolved.pop();
            }
            Component::ParentDir if resolved.has_root() => {}
            component => resolved.push(component),
        }
    }
    Some(resolved)
}

/// A location that can be edited and submitted without losing filename bytes.
pub fn local_input(path: &Path) -> String {
    if let Some(text) = path.to_str() {
        text.to_owned()
    } else {
        url::Url::from_file_path(path)
            .map(|uri| uri.to_string())
            .unwrap_or_default()
    }
}

/// The folders from the innermost named root to the current location, in order.
/// Pass the available named roots (including Home, mounted drives, and Trash).
pub fn breadcrumb_paths<'a>(
    path: &Path,
    roots: impl IntoIterator<Item = &'a Path>,
) -> Vec<PathBuf> {
    let root = roots
        .into_iter()
        .filter(|root| !root.as_os_str().is_empty() && path.starts_with(root))
        .max_by_key(|root| root.components().count());
    let mut crumbs: Vec<_> = path
        .ancestors()
        .take_while(|ancestor| root.is_none_or(|root| ancestor.starts_with(root)))
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect();
    crumbs.reverse();
    crumbs
}

#[derive(Clone, Debug)]
pub struct Visit<T, L = Location> {
    pub location: L,
    pub restore: T,
}

#[derive(Clone, Debug)]
pub struct History<T = (), L = Location> {
    back: VecDeque<Visit<T, L>>,
    forward: Vec<Visit<T, L>>,
}

impl<T, L> Default for History<T, L> {
    fn default() -> Self {
        Self {
            back: VecDeque::new(),
            forward: Vec::new(),
        }
    }
}

impl<T, L> History<T, L> {
    /// Record the view being left after the frontend accepts the destination.
    /// Open branches from the current view and clears the forward history.
    pub fn record(&mut self, previous: Visit<T, L>, navigation: Navigation) {
        match navigation {
            Navigation::Back => self.forward.push(previous),
            Navigation::Open | Navigation::Forward => {
                if self.back.len() == HISTORY_LIMIT {
                    self.back.pop_front();
                }
                self.back.push_back(previous);
                if navigation == Navigation::Open {
                    self.forward.clear();
                }
            }
        }
    }

    pub fn back_len(&self) -> usize {
        self.back.len()
    }

    pub fn forward_len(&self) -> usize {
        self.forward.len()
    }

    /// Back destinations from newest to oldest.
    pub fn back_visits(&self) -> impl Iterator<Item = &Visit<T, L>> {
        self.back.iter().rev()
    }

    pub fn previous(&self) -> Option<&Visit<T, L>> {
        self.back.back()
    }

    pub fn next(&self) -> Option<&Visit<T, L>> {
        self.forward.last()
    }

    pub fn take_back(&mut self) -> Option<Visit<T, L>> {
        self.back.pop_back()
    }

    pub fn take_forward(&mut self) -> Option<Visit<T, L>> {
        self.forward.pop()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&L) -> bool) {
        self.back.retain(|visit| keep(&visit.location));
        self.forward.retain(|visit| keep(&visit.location));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_location_input_resolves_home_relative_paths_and_file_urls() {
        let current = Path::new("/home/me/Projects/Jellyfiche");
        let home = Path::new("/home/me");
        let resolve = |input| resolve_local(input, current, home);
        for (input, target) in [
            ("~", "/home/me"),
            ("~//Pictures", "/home/me/Pictures"),
            (".././Other", "/home/me/Projects/Other"),
            ("/../../mnt/disk", "/mnt/disk"),
            ("file://localhost/tmp/my%20folder", "/tmp/my folder"),
        ] {
            assert_eq!(resolve(input), Some(PathBuf::from(target)));
        }
        for input in ["", "\0", "file:///tmp/test%00", "file://remote/tmp/folder"] {
            assert_eq!(resolve(input), None);
        }
    }

    #[test]
    fn local_location_input_round_trips_non_utf8_filenames() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/folder-\xFF"));
        assert_eq!(
            resolve_local(&local_input(path), Path::new("/"), Path::new("/")),
            Some(path.to_owned())
        );
    }

    #[test]
    fn breadcrumb_starts_at_the_deepest_matching_named_root() {
        let roots = [
            Path::new("/home"),
            Path::new("/home/user"),
            Path::new("/home/user/disks/drive"),
            Path::new("/home/user/.local/share/Trash/files"),
        ];
        for (location, trail) in [
            (
                "/home/user/disks/drive/a/b",
                &[
                    "/home/user/disks/drive",
                    "/home/user/disks/drive/a",
                    "/home/user/disks/drive/a/b",
                ][..],
            ),
            (
                "/home/user/.local/share/Trash/files",
                &["/home/user/.local/share/Trash/files"][..],
            ),
            (
                "/home/user/disks/driveway",
                &[
                    "/home/user",
                    "/home/user/disks",
                    "/home/user/disks/driveway",
                ][..],
            ),
            ("/tmp/a", &["/", "/tmp", "/tmp/a"][..]),
        ] {
            assert_eq!(
                breadcrumb_paths(Path::new(location), roots),
                trail.iter().map(PathBuf::from).collect::<Vec<_>>()
            );
        }
    }

    fn visit(n: usize) -> Visit<usize> {
        Visit {
            location: Location {
                path: n.to_string().into(),
                recent: false,
            },
            restore: n,
        }
    }

    #[test]
    fn reversing_direction_preserves_restore_data_until_a_new_branch() {
        let mut history = History::default();
        history.record(visit(0), Navigation::Open);
        assert_eq!(history.take_back().unwrap().restore, 0);
        history.record(visit(1), Navigation::Back);
        assert_eq!(history.next().unwrap().restore, 1);
        assert_eq!(history.take_forward().unwrap().restore, 1);
        history.record(visit(0), Navigation::Forward);
        assert_eq!(history.previous().unwrap().restore, 0);
        history.take_back();
        history.record(visit(1), Navigation::Back);
        history.record(visit(0), Navigation::Open);
        assert!(history.next().is_none());
    }

    #[test]
    fn bounds_history_and_removes_recent_from_either_direction() {
        let mut history = History::default();
        for n in 0..257 {
            history.record(visit(n), Navigation::Open);
        }
        assert_eq!(history.back_len(), 256);
        let mut recent = visit(999);
        recent.location.recent = true;
        history.record(recent.clone(), Navigation::Forward);
        history.record(recent, Navigation::Back);
        history.retain(|location| !location.recent);
        assert_eq!(history.previous().unwrap().restore, 256);
        assert!(history.next().is_none());
        assert_eq!(history.back.front().unwrap().restore, 2);
    }
}

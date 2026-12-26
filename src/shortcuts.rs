//! Window commands have one scope policy; editors retain their text bindings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    Browser,
    Search,
    Location,
    Modal,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WindowCommand {
    Search,
    Location,
    /// Closes the view: the tab, the second pane, or the window.
    CloseView,
    NewTab,
    NextTab,
    PreviousTab,
    Hidden,
    Back,
    Forward,
    Up,
    Shortcuts,
    Settings,
}
pub fn window_command(
    key: &str,
    control: bool,
    shift: bool,
    alt: bool,
    scope: Scope,
) -> Option<WindowCommand> {
    if scope != Scope::Modal && alt && !control && !shift {
        return match key {
            "left" => Some(WindowCommand::Back),
            "right" => Some(WindowCommand::Forward),
            "up" => Some(WindowCommand::Up),
            _ => None,
        };
    }
    if !control || alt || scope == Scope::Modal {
        return None;
    }
    // Ctrl+? as GNOME apps use it; "?" may arrive as Shift+/.
    if key == "?" || (key == "/" && shift) {
        return Some(WindowCommand::Shortcuts);
    }
    if !shift {
        match key {
            "," => return Some(WindowCommand::Settings),
            "f" => return Some(WindowCommand::Search),
            "l" => return Some(WindowCommand::Location),
            _ => {}
        }
    }
    match (key, shift) {
        ("w", false) => Some(WindowCommand::CloseView),
        ("t", false) => Some(WindowCommand::NewTab),
        ("tab", false) => Some(WindowCommand::NextTab),
        ("tab", true) => Some(WindowCommand::PreviousTab),
        _ if scope == Scope::Location => None,
        ("h", false) => Some(WindowCommand::Hidden),
        _ => None,
    }
}
/// A section of shortcuts: its title, and its rows of an action and its
/// keys.
pub type Page = (&'static str, &'static [(&'static str, &'static str)]);
/// The keyboard shortcuts, as sections of the Keyboard Shortcuts dialog:
/// each its title and rows. A row's keys are alternatives joined by " or ",
/// each keys joined by "+"; a word in lower case ("click", "typing") is what
/// to do, not a key. None is an F key: everything can be done without them.
pub const HELP: &[Page] = &[
    (
        "Browsing",
        &[
            ("Open", "Enter"),
            ("Open in its usual app", "Ctrl+Enter"),
            ("Quick look", "Space"),
            ("Previous in quick look", "Left"),
            ("Next in quick look", "Right"),
            ("Scroll text in quick look", "Page Up or Page Down"),
            ("Find in quick look", "Ctrl+F"),
            ("Back or forward 10 seconds", "Shift+Left or Shift+Right"),
            ("Zoom in quick look", "Ctrl+Plus or Ctrl+Minus"),
            ("Whole picture in quick look", "Ctrl+0"),
            ("Properties", "Alt+Enter"),
            ("Back", "Alt+Left"),
            ("Forward", "Alt+Right"),
            ("Up a folder", "Alt+Up"),
            ("Edit location", "Ctrl+L"),
            ("Filter this folder", "start typing"),
            ("Search", "Ctrl+F"),
            ("Go to the first result", "Enter or Down"),
            ("Show hidden files", "Ctrl+H"),
            ("Bigger tiles", "Ctrl+Plus or Ctrl+scroll up"),
            ("Smaller tiles", "Ctrl+Minus or Ctrl+scroll down"),
            ("Standard tile size", "Ctrl+0"),
        ],
    ),
    (
        "Files",
        &[
            ("Select all", "Ctrl+A"),
            ("Add to selection", "Ctrl+Space or Ctrl+click"),
            ("Extend selection", "Shift+arrows or Shift+click"),
            ("Clear selection", "Escape"),
            ("Copy", "Ctrl+C"),
            ("Cut", "Ctrl+X"),
            ("Paste", "Ctrl+V"),
            ("Rename", "Ctrl+R"),
            ("New folder", "Ctrl+Shift+N"),
            ("Move to Trash", "Delete"),
            ("Undo", "Ctrl+Z"),
            ("Redo", "Ctrl+Shift+Z or Ctrl+Y"),
            ("Item's menu", "Ctrl+M or Menu"),
            ("Folder's menu", "Ctrl+Shift+M"),
        ],
    ),
    (
        "Window",
        &[
            ("Next part of the window", "Tab"),
            ("Previous part of the window", "Shift+Tab"),
            ("First item", "Home"),
            ("Last item", "End"),
            ("A page up", "Page Up"),
            ("A page down", "Page Down"),
            ("Split view", "Ctrl+\\"),
            ("New tab", "Ctrl+T"),
            ("Next tab", "Ctrl+Tab"),
            ("Previous tab", "Ctrl+Shift+Tab"),
            ("Open a folder in a tab", "middle click"),
            ("Close tab, split view or window", "Ctrl+W"),
            ("Close window", "Ctrl+Q"),
            ("Settings", "Ctrl+,"),
            ("Keyboard shortcuts", "Ctrl+?"),
        ],
    ),
];
/// The shortcuts as Skaera's shortcuts dialog takes them.
pub fn sections() -> Vec<skaera::widgets::ShortcutsSection> {
    HELP.iter()
        .map(|(title, rows)| {
            skaera::widgets::ShortcutsSection::new(*title).items(rows.iter().map(
                |(action, keys)| {
                    let mut ways = keys.split(" or ");
                    let first = ways.next().unwrap_or_default();
                    ways.fold(
                        skaera::widgets::ShortcutsItem::new(*action, first),
                        |item, way| item.or(way),
                    )
                },
            ))
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_is_done_without_f_keys() {
        for (_, rows) in HELP {
            for (action, keys) in *rows {
                for key in keys.split(" or ").flat_map(|a| a.split('+')) {
                    let f_key = key.len() > 1
                        && key.starts_with('F')
                        && key[1..].chars().all(|c| c.is_ascii_digit());
                    assert!(!f_key, "{action}: {keys}");
                }
            }
        }
    }
    #[test]
    fn scope_policy_is_symmetric_and_blocks_modals() {
        for scope in [Scope::Browser, Scope::Search, Scope::Location] {
            assert_eq!(
                window_command("f", true, false, false, scope),
                Some(WindowCommand::Search)
            );
            assert_eq!(
                window_command("l", true, false, false, scope),
                Some(WindowCommand::Location)
            );
            assert_eq!(
                window_command("w", true, false, false, scope),
                Some(WindowCommand::CloseView)
            );
        }
        assert_eq!(
            window_command(",", true, false, false, Scope::Browser),
            Some(WindowCommand::Settings)
        );
        for (key, shift) in [("?", false), ("?", true), ("/", true)] {
            assert_eq!(
                window_command(key, true, shift, false, Scope::Browser),
                Some(WindowCommand::Shortcuts)
            );
        }
        assert_eq!(
            window_command("/", true, false, false, Scope::Browser),
            None
        );
        for k in ["f", "l", "w", ","] {
            assert_eq!(window_command(k, true, false, false, Scope::Modal), None);
        }
    }
}

//! One paint-only keyboard indicator for the window (the shared widgets'
//! `Ring`), and keyboard navigation between items. Items in a virtual list
//! share logical focus and never need individual Skaera focus handles.

pub fn navigation_key(key: &str) -> bool {
    matches!(
        key,
        "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "tab"
    )
}

/// The window's focus ring: the shared widgets'.
pub use skaera::widgets::focus::Ring;

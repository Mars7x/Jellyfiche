//! Skaera test-platform tests that drive the real browser window.
//! Run with `cargo test --features ui-tests`.
mod batch_rename;
pub(crate) mod browser;
mod drag;
mod focus;
mod interaction;
mod keyboard;
mod menus;
mod network;
mod operations;
pub(crate) mod quick;
mod recent;
mod scrolling;
mod search;
mod select_mode;
mod settings;
mod sidebar;
mod split;
mod swipe;
mod tabs;
mod tiles;
mod view_modes;
mod window;

/// The text the quick view shows.
fn quick_text(browser: &skaera::Entity<crate::Browser>, cx: &skaera::App) -> Option<String> {
    match browser.read(cx).quick.as_ref()?.read(cx).content() {
        crate::quick::Content::Text(text) => Some(text.text()),
        _ => None,
    }
}

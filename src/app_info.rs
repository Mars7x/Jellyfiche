//! Application identity and release information for the shared About dialog.
use skaera::widgets::about::{AboutDialog, CreditGroup, recent_changes};
/// Credits are grouped by the part of Jellyfiche each project contributes to.
const PROJECT_CREDITS: &[(&str, &str)] = &[
    (
        "Interface and graphics",
        "Skaera, started from Zed’s GPUI, and blade",
    ),
    (
        "Icons and typography",
        "Lucide icons and the Inter typeface",
    ),
    #[cfg(not(target_os = "ios"))]
    ("Linux desktop integration", "zbus, ashpd and rustix"),
    (
        "Pictures and video",
        "image, png, resvg, heic-rs, rav1d, rust_h264 and rusty_vp9",
    ),
    ("Archives", "zip, tar, sevenz-rust2 and unrar-rs"),
    #[cfg(not(target_os = "ios"))]
    ("Preview sandbox", "seccompiler"),
];

pub fn dialog(title: &'static str) -> AboutDialog {
    AboutDialog::new("about")
        .title(title)
        .icon("jellyfiche.svg")
        .name("Jellyfiche")
        .version(env!("CARGO_PKG_VERSION"))
        .tagline(if cfg!(target_os = "ios") {
            "A file browser for iOS"
        } else {
            "A file browser for Linux"
        })
        .developer("Mars7x (Andrew Slaiman)")
        .report_problems_at("https://github.com/Mars7x/Jellyfiche/issues")
        .legal("Jellyfiche is free software under the MIT or Apache 2.0 licence, at your choice.")
        .release_notes(recent_changes(include_str!("../CHANGELOG.md"), 8, 1))
        .credits(
            PROJECT_CREDITS
                .iter()
                .map(|&(role, name)| CreditGroup::new(role, [name])),
        )
}

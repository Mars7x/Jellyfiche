//! Jellyfiche's text fields: Skaera's shared field (`skaera::widgets::TextInput`),
//! drawn by Skaera's entries (`Entry`, `PasswordEntry`, `SearchEntry`).
use skaera::{App, rgb};

pub use skaera::widgets::{TextInput, TextInputStyle};

use crate::design::*;

/// A field holding `text` with its first `selection_end` bytes selected;
/// a password field if `secret`. Enter and Escape go on to Jellyfiche's own keys
/// once the field has reported them.
pub fn new_field(
    text: String,
    selection_end: usize,
    secret: bool,
    cx: &mut skaera::Context<TextInput>,
) -> TextInput {
    let field = TextInput::new(text, "", cx)
        .with_selection(0..selection_end)
        .pass_enter_and_escape();
    if secret { field.secret() } else { field }
}

/// Fields' placeholder in Jellyfiche's colours, for the current scheme: set at
/// start and whenever the scheme changes. The caret and selection are
/// Skaera's, in the accent.
pub fn sync_style(cx: &mut App) {
    cx.set_global(TextInputStyle {
        placeholder: Some(rgb(MUTED()).into()),
        // The accent, Skaera's own.
        caret: None,
        selection: None,
    });
}

//! Solid backing for Quick View controls over media.
use skaera::{Div, div, prelude::*, px, widgets::Style};

pub(super) fn plate(radius: f32) -> Div {
    seen(radius, 1.)
}

/// Fade the backing independently of the controls when swiping to text.
pub(super) fn seen(radius: f32, seen: f32) -> Div {
    let palette = Style::with_current(media_palette);
    div()
        .occlude()
        .rounded(px(radius))
        .bg(palette.surface.opacity(seen))
        .border_1()
        .border_color(palette.edge.opacity(seen))
}

#[test]
fn media_controls_only_fade_with_the_transition() {
    for shown in [0., 0.5, 1.] {
        let mut pane = seen(12., shown);
        let style = pane.style();
        assert!(style.backdrop_blur.is_none());
        assert!(style.backdrop_filter.is_none());
        let surface: skaera::Hsla =
            skaera::rgb(skaera::widgets::style::Colours::DARK.surface).into();
        assert_eq!(style.background, Some(surface.opacity(shown).into()));
    }
}

/// The palette over black, whatever the window's own.
pub(super) fn dark(cx: &skaera::App) -> skaera::widgets::Style {
    media_palette(cx.global::<Style>())
}

fn media_palette(style: &Style) -> Style {
    use skaera::white;

    let mut dark = Style::for_scheme(style.font.clone(), false, style.accent_rgb())
        .with_high_contrast(style.high_contrast)
        .over_art();

    dark.text = white();
    dark
}

#[test]
fn preview_uses_the_window_accent_and_contrast_on_dark_surfaces() {
    for contrast in [false, true] {
        let source = Style::for_scheme("Inter".into(), true, 0xb34261).with_high_contrast(contrast);
        let expected = Style::for_scheme("Inter".into(), false, source.accent_rgb())
            .with_high_contrast(contrast);
        let actual = media_palette(&source);
        assert!(!actual.light);
        assert_eq!(actual.high_contrast, contrast);
        assert_eq!(actual.accent, expected.accent);
        assert_eq!(actual.edge, expected.edge);
        assert_eq!(actual.surface, expected.surface);
    }
}

/// Keep the title centred even when only the close button is present.
pub(super) fn title(w: &skaera::Window, width: f32, name: String, suffix: Option<&str>) -> String {
    use skaera::FontWeight;
    const NAME: f32 = 420.;
    // Less the close button and as much on the other side, and what the
    // button has beside its words: its padding and its arrow.
    let room = width - 2. * (16. + 44. + 12.) - 2. * 28. - 22.;
    let mut style = w.text_style();
    style.font_weight = FontWeight::MEDIUM;
    let size = skaera::widgets::text::BODY.px();
    let mut runs = vec![style.to_run(name.len())];
    w.text_system()
        .line_wrapper(style.font(), size)
        .truncate_line(
            name.clone().into(),
            px(room.clamp(40., NAME)),
            &crate::design::caption_overflow(&name, suffix),
            &mut runs,
        )
        .into()
}

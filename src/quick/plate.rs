//! Solid backing for Quick View controls over media.
use skaera::{
    Div, Hsla, div,
    prelude::*,
    px, rgb,
    widgets::{Style, style::Colours},
};

pub(super) fn plate(radius: f32) -> Div {
    seen(radius, 1.)
}

/// Fade the backing independently of the controls when swiping to text.
pub(super) fn seen(radius: f32, seen: f32) -> Div {
    let surface: Hsla = rgb(Colours::DARK.surface).into();
    let edge = Style::with_current(|s| {
        if s.light {
            Style::for_scheme(s.font.clone(), false, s.accent_rgb())
                .with_high_contrast(s.high_contrast)
                .edge
        } else {
            s.edge
        }
    });
    div()
        .occlude()
        .rounded(px(radius))
        .bg(surface.opacity(seen))
        .border_1()
        .border_color(edge.opacity(seen))
}

#[test]
fn media_controls_only_fade_with_the_transition() {
    for shown in [0., 0.5, 1.] {
        let mut pane = seen(12., shown);
        let style = pane.style();
        assert!(style.backdrop_blur.is_none());
        assert!(style.backdrop_filter.is_none());
        let surface: Hsla = rgb(Colours::DARK.surface).into();
        assert_eq!(style.background, Some(surface.opacity(shown).into()));
    }
}

/// The palette over black, whatever the window's own.
pub(super) fn dark(cx: &skaera::App) -> skaera::widgets::Style {
    use skaera::white;
    let style = cx.global::<Style>();

    let mut dark = Style::for_scheme(style.font.clone(), false, style.accent_rgb())
        .with_high_contrast(style.high_contrast)
        .over_art();

    dark.text = white();
    dark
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

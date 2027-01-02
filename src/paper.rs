use crate::{
    design::{blend, raster_svg_bgra},
    paper_kind::paper_kind,
};
use skaera::{prelude::*, *};
use std::{collections::VecDeque, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Paper {
    colour: u32,
    symbol: Option<&'static str>,
    small: bool,
}
impl Paper {
    fn new(ext: &str, small: bool, link: bool) -> Self {
        let (colour, symbol) = paper_kind(ext);
        let symbol = if link {
            Some("link")
        } else if ext == "FILE" {
            Some("file")
        } else {
            symbol
        };
        Self {
            colour,
            symbol,
            small,
        }
    }
    fn svg(self) -> String {
        let shade = |base, t| blend(base, self.colour, t);
        let edge = shade(0x273346, 0.8);
        let face = shade(0xfafbff, 0.30);
        let fold = shade(0xffffff, 0.79);
        let ink = shade(0x172033, 0.68);
        let glyph=match self.symbol{
 Some("cube")=>r#"<path d="M12 2 21 7V17L12 22 3 17V7ZM3 7 12 12 21 7M12 12V22" stroke="currentColor" fill="none" stroke-width="2" stroke-linejoin="round"/>"#,
 Some(name)=>skaera::widgets::icons::Assets::icon(name).and_then(|bytes|std::str::from_utf8(bytes).ok()).unwrap_or_default(),
 None=>""
 }.replace("currentColor",&format!("#{ink:06x}"));
        let (size, y) = if self.small { (80., 96.) } else { (58., 81.) };
        let scale = size / 24.;
        let sheet = "M52 1H137L177 41V164Q177 180 161 180H52Q36 180 36 164V17Q36 1 52 1Z";
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="144" height="117" viewBox="0 0 216 184">
 <path transform="translate(0 4)" d="{sheet}" fill="#{edge:06x}"/>
 <path d="{sheet}" fill="#{face:06x}"/>
 <path d="M137 1V29Q137 41 149 41H177Z" fill="#{fold:06x}"/>
 <g transform="translate(107 {y}) scale({scale}) translate(-12 -12)">{glyph}</g></svg>"##
        )
    }
}
#[cfg(not(test))]
pub fn drag_svg(ext: &str, link: bool) -> String {
    Paper::new(ext, true, link).svg()
}

#[derive(Default)]
struct Cache(VecDeque<((Paper, u8), Arc<RenderImage>)>);
impl Global for Cache {}

// Keep extension lettering out of the cache so equivalent sheets share a sprite.
fn paint_sheet(paper: Paper, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let scale = if f32::from(bounds.size.width) * window.scale_factor() > 288. {
        4
    } else {
        2
    };
    let key = (paper, scale);
    let cached = cx
        .try_global::<Cache>()
        .and_then(|c| c.0.iter().find(|(k, _)| *k == key).map(|(_, i)| i.clone()));
    let image = if let Some(i) = cached {
        i
    } else {
        let Some(pixels) = raster_svg_bgra(&paper.svg(), f32::from(scale), cx) else {
            return;
        };
        let image = Arc::new(RenderImage::new([image::Frame::new(pixels)]));
        let cache = &mut cx.default_global::<Cache>().0;
        cache.push_back((key, image.clone()));
        if cache.len() > 96
            && let Some((_, old)) = cache.pop_front()
        {
            cx.drop_image(old, None);
        }
        image
    };
    let _ = window.paint_image(bounds, Corners::default(), image, 0, false);
}

pub fn artwork(ext: &str, link: bool, height: f32) -> Div {
    let small = height < 56. || ext == "FILE";
    let paper = Paper::new(ext, small, link);
    let symbol = paper.symbol.is_some();
    let scale = height / 184.;
    let label = ext != "FILE" && !(small && symbol);
    let size = if symbol { 22_f32 } else { 40. }.min(141. / ext.len().max(1) as f32) * scale;
    let y = if symbol && !small { 146. } else { 96. } * scale;
    let ink = blend(0x101927, paper.colour, 0.41);
    div()
        .absolute()
        .inset_0()
        .debug_selector(|| "paper-sheet".into())
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| paint_sheet(paper, bounds, w, cx),
            )
            .absolute()
            .inset_0(),
        )
        .when(label, |sheet| {
            sheet.child(
                div()
                    .absolute()
                    .top(px(y - size * 0.65))
                    .w_full()
                    .h(px(size * 1.3))
                    .text_center()
                    .whitespace_nowrap()
                    .text_size(px(size))
                    .line_height(px(size * 1.3))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ink))
                    .child(ext.to_owned()),
            )
        })
}

#[cfg(all(test, feature = "ui-tests"))]
mod tests {
    use super::{Paper, raster_svg_bgra};
    use skaera::TestAppContext;
    #[skaera::test]
    fn paper_keeps_clear_margins_and_a_fold(cx: &mut TestAppContext) {
        cx.update(|cx| {
            for ext in ["PDF", "FLATPAK", "FILE", "CFG"] {
                let sheet = Paper::new(ext, false, false);
                let image = raster_svg_bgra(&sheet.svg(), 1., cx).unwrap();
                assert_eq!(image.get_pixel(0, 50)[3], 0);
                if sheet.symbol.is_some() {
                    let plain = Paper {
                        symbol: None,
                        ..sheet
                    };
                    let background = raster_svg_bgra(&plain.svg(), 1., cx).unwrap();
                    assert_ne!(image.as_raw(), background.as_raw(), "{ext}");
                }
                assert_eq!(image.get_pixel(48, 50)[3], 255);
                assert_ne!(image.get_pixel(98, 20), image.get_pixel(55, 20));
            }
        });
    }
}

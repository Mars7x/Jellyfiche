//! About Jellyfiche: the shared About dialog (`skaera::widgets::AboutDialog`) with Jellyfiche's
//! icon, name, version and tagline, its changelog and credits. The widget
//! brings the close button, the head that moves the window, the focus ring
//! and the keys; its pages scroll as Jellyfiche's panels do, with their
//! scrollbar. Opened from the menu; at phone width a sheet, as every panel.
use super::*;
pub(crate) use skaera::widgets::about::AboutPage;
use skaera::widgets::motion::Phase;

/// The keyboard's stop for a page: its row's id.
pub(crate) fn page_id(page: AboutPage) -> &'static str {
    match page {
        AboutPage::ReleaseNotes => "about-new",
        AboutPage::Details => "about-details",
        AboutPage::Credits => "about-credits",
    }
}

impl Browser {
    /// What a bug report wants to know: Jellyfiche's version, the desktop, the
    /// system, and how the window is drawn.
    pub(crate) fn system_details(w: &Window, cx: &App) -> Vec<(SharedString, SharedString)> {
        skaera::widgets::about::system_details(
            format!("Jellyfiche {}", env!("CARGO_PKG_VERSION")),
            w,
            cx,
        )
    }

    /// About Jellyfiche, over the dimmed window. The pages move
    /// whole, titles and close buttons and all.
    pub(super) fn about_dialog(
        &mut self,
        title: &'static str,
        phase: Phase,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inset = w.client_inset().map(f32::from).unwrap_or(0.);
        let height = f32::from(w.viewport_size().height) - 2. * inset;
        let tall = if self.phone {
            skaera::widgets::preferences::sheet_height(height)
        } else {
            400_f32.min(height - 24.)
        };
        let (home, page) = (self.about_home_scroll.clone(), self.dialog_scroll.clone());
        let browser = cx.entity().downgrade();
        let copied = browser.clone();
        crate::app_info::dialog(title)
            .system_details(self.about_details.clone())
            .sheet(self.phone)
            .touch(self.touch)
            .phase(phase)
            .focus_ring(&self.ring)
            .animate(self.animations)
            .height(tall)
            .state(self.about.clone())
            .scroll_area(move |shown, area, _, _, _| match shown {
                None => home.attach(area).into_any_element(),
                // Wrapped text and controls keep clear of the scrollbar's
                // whole hit area.
                Some(_) => div()
                    .size_full()
                    .child(page.attach(area.pr(px(
                        skaera::widgets::collections::scrollbar::HIT_WIDTH + SPACE_XS,
                    ))))
                    .children(page.scrollbar(0., "overlay-scrollbar"))
                    .into_any_element(),
            })
            .on_page(move |shown, w, cx| {
                let _ = browser.update(cx, |s, cx| s.dispatch(Cmd::AboutPage(*shown), w, cx));
            })
            .on_copy(move |_, _, cx| {
                let _ = copied.update(cx, |s, cx| s.flash("Copied system details".into(), cx));
            })
            .on_close(self.act(Cmd::Close, cx))
            .into_any_element()
    }
}

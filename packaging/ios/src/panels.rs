//! Use the same sheets and application information as compact Jellyfiche.
//! Only offer preferences the iOS browser can honour.
use super::*;
use crate::settings_page::SettingsPage;
use skaera::{
    AnyElement, Window,
    widgets::{
        PreferencesDialog, PreferencesGroup, SwitchRow, about::AboutState,
        preferences::PreferencesPage,
    },
};

#[derive(Clone, Copy)]
pub enum Panel {
    About,
    Settings,
}
pub struct Panels {
    pub current: Option<Panel>,
    pub shown: usize,
    presence: motion::Presence<Panel>,
    about: Entity<AboutState>,
}
impl Panels {
    pub fn new(cx: &mut App) -> Self {
        Self {
            current: None,
            shown: 0,
            presence: Default::default(),
            about: cx.new(|_| AboutState::new()),
        }
    }
}
impl Browser {
    pub fn show_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if matches!(panel, Panel::About) {
            self.panels.about = cx.new(|_| AboutState::new());
        }
        self.panels.current = Some(panel);
        cx.notify();
    }
    pub fn panel(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let animate = motion::animate(cx);
        self.panels
            .presence
            .sync(self.panels.current.as_ref(), animate);
        let (panel, phase) = self.panels.presence.shown()?;
        let owner = cx.weak_entity();
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = owner.update(cx, |s, cx| {
                s.panels.current = None;
                cx.notify()
            });
        };
        Some(match panel {
            Panel::About => {
                let state = self.panels.about.clone();
                let details: Vec<(skaera::SharedString, skaera::SharedString)> = vec![
                    (
                        "Application".into(),
                        concat!("Jellyfiche ", env!("CARGO_PKG_VERSION")).into(),
                    ),
                    ("Platform".into(), "iOS".into()),
                    (
                        "Display scale".into(),
                        format!("{:.0}%", w.scale_factor() * 100.).into(),
                    ),
                ];
                app_info::dialog("About Jellyfiche")
                    .state(state.clone())
                    .system_details(details)
                    .touch(true)
                    .sheet(true)
                    .phase(phase)
                    .animate(animate)
                    .focus_ring(&self.ring)
                    .on_page(move |page, _, cx| {
                        state.update(cx, |a, cx| {
                            a.show(*page, animate);
                            cx.notify()
                        })
                    })
                    .on_close(close)
                    .into_any_element()
            }
            Panel::Settings => {
                let style = design::dialog_style();
                let layout = PreferencesGroup::new()
                    .heading("Behaviour")
                    .row(
                        SwitchRow::new("list", "List view", self.library.list)
                            .on_toggle(cx.listener(|s, on: &bool, _, cx| {
                                s.library.list = *on;
                                s.scroll = Default::default();
                                s.other_scroll = Default::default();
                                s.save();
                                cx.notify()
                            }))
                            .build(&style),
                    )
                    .row(
                        SwitchRow::new("hidden", "Show hidden files", self.library.hidden)
                            .on_toggle(cx.listener(|s, on: &bool, _, cx| {
                                if !s.busy {
                                    s.library.hidden = *on;
                                    s.adjacent.clear();
                                    s.save();
                                    s.refresh(cx)
                                }
                            }))
                            .build(&style),
                    );
                let privacy = PreferencesGroup::new().heading("History").row(
                    SwitchRow::new("file-history", "File history", !self.library.private)
                        .subtitle("Remember files in Recent")
                        .on_toggle(cx.listener(|s, on: &bool, _, cx| {
                            s.library.private = !*on;
                            s.save();
                            cx.notify()
                        }))
                        .build(&style),
                );
                let shown = self.panels.shown;
                let tab = SettingsPage::ALL[shown];
                let page = PreferencesPage::new(tab.id(), f32::from(w.viewport_size().width))
                    .group(match tab {
                        SettingsPage::General => layout,
                        SettingsPage::Privacy => privacy,
                    })
                    .build(&style);
                let browser = cx.weak_entity();
                PreferencesDialog::new("settings", "Settings")
                    .pages(SettingsPage::ALL.map(SettingsPage::tab))
                    .shown(shown)
                    .on_page(move |at, _, cx| {
                        let _ = browser.update(cx, |s, cx| {
                            s.panels.shown = *at;
                            cx.notify()
                        });
                    })
                    .touch(true)
                    .sheet(true)
                    .phase(phase)
                    .focus_ring(&self.ring)
                    .content(page)
                    .on_close(close)
                    .into_any_element()
            }
        })
    }
}

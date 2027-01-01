/// A page of Settings, in tab order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    General,
    #[cfg(not(target_os = "ios"))]
    Sidebar,
    Privacy,
}
impl SettingsPage {
    #[cfg(target_os = "ios")]
    pub(crate) const ALL: [Self; 2] = [Self::General, Self::Privacy];
    #[cfg(not(target_os = "ios"))]
    pub(crate) const ALL: [Self; 3] = [Self::General, Self::Sidebar, Self::Privacy];
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            #[cfg(not(target_os = "ios"))]
            Self::Sidebar => "Sidebar",
            Self::Privacy => "Privacy",
        }
    }
    pub(crate) fn tab(self) -> skaera::widgets::preferences::PageTab {
        skaera::widgets::preferences::PageTab::new(self.id(), self.title(), self.icon())
    }
    fn icon(self) -> &'static str {
        match self {
            Self::General => "settings",
            #[cfg(not(target_os = "ios"))]
            Self::Sidebar => "panel-left",
            Self::Privacy => "lock",
        }
    }
    /// The tab’s focus id.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::General => "settings-page-general",
            #[cfg(not(target_os = "ios"))]
            Self::Sidebar => "settings-page-sidebar",
            Self::Privacy => "settings-page-privacy",
        }
    }
}

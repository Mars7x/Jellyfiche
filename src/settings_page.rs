/// A page of Settings, in tab order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SettingsPage {
    #[default]
    General,
    Sidebar,
    Privacy,
}
impl SettingsPage {
    pub(crate) const ALL: [Self; 3] = [Self::General, Self::Sidebar, Self::Privacy];
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::General => "General",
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
            Self::Sidebar => "panel-left",
            Self::Privacy => "lock",
        }
    }
    /// The tab’s focus id.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::General => "settings-page-general",
            Self::Sidebar => "settings-page-sidebar",
            Self::Privacy => "settings-page-privacy",
        }
    }
}

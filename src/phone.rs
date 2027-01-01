//! Phone controls shared by the Linux compact layout and iOS.
use skaera::widgets::{Button, ButtonSize, Style, ViewSwitcherBar, ViewSwitcherItem};
use skaera::{App, Div, Stateful, Window, prelude::*};

pub fn back(touch: bool, style: &Style) -> Stateful<Div> {
    Button::new("page-back")
        .mobile_header()
        .size(ButtonSize::Icon)
        .icon("chevron-left")
        .label("Back")
        .shortcut("alt-left")
        .touch(touch)
        .build(style)
        .debug_selector(|| "page-back".into())
}

pub fn tabs(
    show_recent: bool,
    recent: bool,
    touch: bool,
    style: &Style,
    activate: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut bar = ViewSwitcherBar::new("tab-switcher")
        .label("Views")
        .touch(touch);
    if show_recent {
        bar = bar.item(ViewSwitcherItem::new("tab-recent", "Recent").icon("clock"));
    }
    bar.item(ViewSwitcherItem::new("tab-browse", "Browse").icon("folder"))
        .active(usize::from(show_recent && !recent))
        .on_activate(move |index, w, cx| activate(show_recent && *index == 0, w, cx))
        .build_with(style, move |index, tab| {
            let id = if show_recent && index == 0 {
                "tab-recent"
            } else {
                "tab-browse"
            };
            tab.debug_selector(move || id.into())
        })
}

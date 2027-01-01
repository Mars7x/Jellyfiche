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

use skaera::{
    AnyElement, Entity, div,
    widgets::{SearchEntry, TextInput, navigation::page_title},
};
pub fn header(
    bar: Stateful<Div>,
    start: Vec<AnyElement>,
    title: String,
    end: Vec<AnyElement>,
    style: &Style,
) -> Stateful<Div> {
    // Never narrower than what's in them: a long title is what gives way.
    let side = || div().flex_1().h_full().flex().items_center();
    bar.child(side().children(start))
        .child(
            // The page's name; the header around it moves the window.
            div()
                .id("phone-drag")
                .debug_selector(|| "phone-drag".into())
                .flex_shrink()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .child(page_title("page-title", title, style)),
        )
        .child(side().justify_end().children(end))
}

pub fn search(field: Entity<TextInput>, touch: bool, style: &Style, cx: &mut App) -> AnyElement {
    div()
        .debug_selector(|| "page-search".into())
        .flex_none()
        .child(
            div().debug_selector(|| "search-input".into()).child(
                SearchEntry::new("search-entry", field)
                    .touch(touch)
                    .build(style, cx),
            ),
        )
        .into_any_element()
}

use skaera::widgets::{NavigationPage, NavigationView, motion, navigation::SwipeState};

pub fn tab_content(
    turns: u32,
    recent: bool,
    backing: skaera::Hsla,
    layer: Div,
) -> impl IntoElement {
    motion::crossfade("page", turns, backing, layer)
        .along(usize::from(!recent), skaera::Axis::Horizontal)
}

/// Keep the page, including its header, under the finger in either direction.
/// Tab controls live outside this stack.
#[allow(clippy::too_many_arguments)]
pub fn navigation(
    tag: String,
    page: Div,
    swipe: &SwipeState,
    depth: usize,
    back: bool,
    forward: bool,
    under: Option<Div>,
    over: Option<Div>,
    pop: impl Fn(&mut Window, &mut App) + 'static,
    advance: impl Fn(&mut Window, &mut App) + 'static,
) -> NavigationView {
    let page_of = |tag: String, page: Div| NavigationPage::new(tag, "").no_header().content(page);
    NavigationView::new("swiped")
        .page(page_of(tag, page))
        .swipe(swipe)
        .forward_follows(true)
        .pop_on_escape(false)
        .depth(depth)
        .when(back, |view| view.on_pop(pop))
        .when(forward, |view| view.on_forward(advance))
        .when_some(under, |view, page| {
            view.under(page_of("under".into(), page))
        })
        .when_some(over, |view, page| view.over(page_of("over".into(), page)))
}

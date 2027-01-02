//! Selection mode: entered with Select in an item's menu.
use super::browser::*;
use crate::{Browser, Cmd};
use skaera::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::{fs, time::Duration};

fn picked(browser: &Entity<Browser>, w: &mut VisualTestContext) -> Vec<String> {
    w.update(|_, c| {
        let mut names: Vec<_> = browser
            .read(c)
            .here()
            .selected
            .keys()
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    })
}

fn click(w: &mut VisualTestContext, name: &'static str) {
    let selector: &'static str = format!("entry-{name}").leak();
    let at = w.debug_bounds(selector).unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
}

/// Chooses Select in the menu of the item `selector` names.
pub(super) fn select_from_menu(
    browser: &Entity<Browser>,
    w: &mut VisualTestContext,
    selector: &'static str,
) {
    item_menu(browser, w, selector);
    choose(browser, w, "Select");
}

/// Right-clicks the item `selector` names: what its menu offers.
fn item_menu(
    browser: &Entity<Browser>,
    w: &mut VisualTestContext,
    selector: &'static str,
) -> Vec<(String, Cmd)> {
    let at = w.debug_bounds(selector).unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    w.update(|_, c| menu_choices(browser.read(c)))
}

fn launches(browser: &Entity<Browser>, w: &mut VisualTestContext) -> usize {
    w.update(|_, c| browser.read(c).test_launches.as_ref().unwrap().len())
}

#[skaera::test]
fn select_in_an_items_menu_starts_the_mode_where_clicks_pick(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png", "c.png"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    // In the menu, Select: the mode, with the item picked.
    select_from_menu(&browser, w, "entry-a.png");
    assert!(w.update(|_, c| browser.read(c).select));
    assert_eq!(picked(&browser, w), ["a.png"]);
    assert!(w.debug_bounds("selection-header").is_some());
    assert!(w.debug_bounds("selection-bar").is_some());
    assert!(w.debug_bounds("pick-circle").is_some());
    // In the mode it isn't offered.
    assert!(
        item_menu(&browser, w, "entry-a.png")
            .iter()
            .all(|(name, _)| name != "Select")
    );
    w.update(|win, c| browser.update(c, |s, _| s.close(win)));
    w.run_until_parked();

    // A click picks rather than opens, and picks again to let go.
    click(w, "b.png");
    assert_eq!(picked(&browser, w), ["a.png", "b.png"]);
    click(w, "a.png");
    assert_eq!(picked(&browser, w), ["b.png"]);
    assert_eq!(launches(&browser, w), 0);
    // Letting go of the last one ends the mode.
    click(w, "b.png");
    assert!(!w.update(|_, c| browser.read(c).select));
    assert!(picked(&browser, w).is_empty());
    // Out of it, a click opens as before.
    click(w, "c.png");
    assert_eq!(launches(&browser, w), 1);
}

#[skaera::test]
fn select_all_picks_everything_and_escape_ends_the_mode(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png", "c.png"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    select_from_menu(&browser, w, "entry-b.png");
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::SelectAll, win, c)));
    assert_eq!(picked(&browser, w), ["a.png", "b.png", "c.png"]);
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert!(!w.update(|_, c| browser.read(c).select));
    assert!(picked(&browser, w).is_empty());
}

#[skaera::test]
fn holding_an_item_with_the_pointer_selects_nothing(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.png"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    let at = w.debug_bounds("entry-a.png").unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.cx.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    assert!(!w.update(|_, c| browser.read(c).select));
    // Let go, it's a click like any other.
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert_eq!(launches(&browser, w), 1);
}

#[skaera::test]
fn select_in_a_results_menu_starts_the_mode_on_the_results(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("sub")).unwrap();
    for name in ["report-a.txt", "report-b.txt", "sub/report-c.txt"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    w.simulate_keystrokes("ctrl-f r e p");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| w.debug_bounds("search-hit-2").is_some());
    let hit = |w: &mut VisualTestContext, pos: usize| {
        w.debug_bounds(format!("search-hit-{pos}").leak())
            .unwrap()
            .center()
    };
    let chosen =
        |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).chosen_results().len());
    select_from_menu(&browser, w, "search-hit-0");
    assert!(w.update(|_, c| browser.read(c).select));
    assert_eq!(chosen(w), 1);
    assert!(w.debug_bounds("pick-circle").is_some());
    // A click on another result picks it, from any folder, and opens nothing.
    for pos in [1, 2] {
        let at = hit(w, pos);
        w.simulate_mouse_move(at, None, Modifiers::default());
        w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        w.run_until_parked();
    }
    assert_eq!(chosen(w), 3);
    assert_eq!(
        w.update(|_, c| browser.read(c).test_launches.as_ref().unwrap().len()),
        0
    );
    assert_eq!(
        w.update(|_, c| browser.read(c).picked_count()),
        3,
        "the header counts the results"
    );
    // The x ends the mode, letting go of them.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::FinishSelection, win, c)));
    assert_eq!(chosen(w), 0);
    assert!(!w.update(|_, c| browser.read(c).select));
}

#[skaera::test]
fn the_bar_never_covers_the_last_item(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..40 {
        fs::write(root.path().join(format!("f{i:02}.png")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(900.), skaera::px(500.)));
    until(w, |w| w.debug_bounds("entry-f00.png").is_some());
    select_from_menu(&browser, w, "entry-f00.png");
    assert!(w.update(|_, c| browser.read(c).select));
    // Frame by frame: the bar rises, then End, and the scroll lands.
    let start = crate::motion::now();
    for frame in 1..=60 {
        if frame == 30 {
            w.simulate_keystrokes("end");
        }
        crate::motion::freeze_clock(Some(start + Duration::from_millis(16 * frame)));
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    let last = w
        .debug_bounds("entry-f39.png")
        .expect("the last item in view");
    let bar = w.debug_bounds("select-copy").expect("the bar");
    crate::motion::freeze_clock(None);
    assert!(
        last.bottom() <= bar.top(),
        "the last item ends at {:?}, under the bar from {:?}",
        last.bottom(),
        bar.top()
    );
}

#[skaera::test]
fn ticks_keep_their_size_and_circles_fade_out_whole(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    let start = crate::motion::now();
    let at_ms = |w: &mut VisualTestContext, ms: u64| {
        crate::motion::freeze_clock(Some(start + Duration::from_millis(ms)));
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    at_ms(w, 0);
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let a = s
                .entries
                .iter()
                .find(|e| e.name == "a.png")
                .unwrap()
                .clone();
            s.enter_select(crate::view::item::Source::Folder, &a.name, a.inode);
        })
    });
    // Settled, then b ticked: halfway through its pop, its tick is already
    // its final size, fading in rather than growing.
    at_ms(w, 1000);
    let settled = w.debug_bounds("pick-tick").unwrap().size;
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let b = s
                .entries
                .iter()
                .find(|e| e.name == "b.png")
                .unwrap()
                .clone();
            s.toggle_pick(crate::view::item::Source::Folder, &b);
        })
    });
    at_ms(w, 1100);
    let tick = w.debug_bounds("pick-tick").unwrap().size;
    assert_eq!(tick, settled);
    // Leaving: halfway out, the circles are still well over half their
    // size, fading, and a ticked one still shows its tick.
    at_ms(w, 2000);
    let full = w.debug_bounds("pick-circle").unwrap().size.width;
    w.update(|_, c| browser.update(c, |s, _| s.leave_select()));
    at_ms(w, 2000 + (skaera::widgets::motion::ENTER * 500.) as u64);
    let half = w
        .debug_bounds("pick-circle")
        .expect("still fading")
        .size
        .width;
    assert!(half >= full * 0.6 && half < full, "{half:?} of {full:?}");
    assert!(w.debug_bounds("pick-tick").is_some(), "ticked as it fades");
    at_ms(w, 3000);
    assert!(w.debug_bounds("pick-circle").is_none());
    crate::motion::freeze_clock(None);
}

#[skaera::test]
fn at_phone_width_the_mode_takes_the_header_and_the_tab_bar(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.png", "b.png"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(390.), skaera::px(800.)));
    // A folder's page, not the Browse list a phone-width window starts on.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.at_start = false;
            s.animations = false;
            s.dispatch(Cmd::Go(s.here().path.clone()), win, c)
        })
    });
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let a = s
                .entries
                .iter()
                .find(|e| e.name == "a.png")
                .unwrap()
                .clone();
            s.enter_select(crate::view::item::Source::Folder, &a.name, a.inode);
            c.notify();
        })
    });
    w.run_until_parked();
    // The header is the mode's: no way back, no sort, the count instead.
    let header = w
        .debug_bounds("selection-header")
        .expect("the mode's header");
    assert!(w.debug_bounds("page-back").is_none());
    // The search field folded away.
    assert!(
        header.top() < skaera::px(80.),
        "in the window's header: {header:?}"
    );
    let fold = w.debug_bounds("page-search-fold").unwrap();
    assert!(fold.size.height < skaera::px(1.), "{fold:?}");
    // The actions where the tabs were, with no other bar.
    let tabs = w.debug_bounds("tab-bar").unwrap();
    assert!(w.debug_bounds("tab-browse").is_none());
    let copy = w.debug_bounds("select-copy").expect("the actions");
    assert!(tabs.contains(&copy.center()), "{copy:?} in {tabs:?}");
    assert!(w.debug_bounds("selection-bar").is_none());
    let more = w
        .debug_bounds("select-more")
        .expect("the selection menu")
        .center();
    assert!(tabs.contains(&more));
    let before = picked(&browser, w);
    w.simulate_click(more, Modifiers::default());
    w.run_until_parked();
    assert!(w.update(|_, c| browser.read(c).menu_shown().is_some()));
    w.simulate_keystrokes("escape");
    assert!(w.update(|_, c| browser.read(c).menu_shown().is_none()));
    assert_eq!(picked(&browser, w), before);
    // Leaving, the tabs come back.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::FinishSelection, win, c)));
    w.run_until_parked();
    assert!(w.debug_bounds("tab-browse").is_some());
}

#[skaera::test]
fn the_bar_rises_and_fades_without_its_place_moving(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.png"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(skaera::size(skaera::px(900.), skaera::px(600.)));
    until(w, |w| w.debug_bounds("entry-a.png").is_some());
    let mut clock = TestClock::freeze();
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    select_from_menu(&browser, w, "entry-a.png");
    let mut step = |w: &mut VisualTestContext, ms: u64| {
        clock.advance(ms);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
        let moving = w.update(|_, c| browser.read(c).select_bar.sample().1);
        (w.debug_bounds("selection-bar"), moving)
    };
    // Laid out where it ends up from its first frame: only its paint moves,
    // on fractions of a pixel.
    let (first, moving) = step(w, 16);
    assert!(moving, "still coming in");
    for _ in 0..30 {
        assert_eq!(step(w, 16).0, first);
    }
    assert!(!step(w, 16).1, "at rest");
    // It's there as it goes, and then gone.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::FinishSelection, win, c)));
    let (going, moving) = step(w, 16);
    assert!(moving && going == first, "{going:?}");
    assert!(step(w, 300).0.is_none());
}

//! Tabs: folders kept open in a strip under the header.
use super::browser::{TestClock, menu_choices, until};
use crate::{Browser, Cmd, Surface};
use skaera::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    TestAppContext, VisualTestContext, point, prelude::*, px, size,
};
use std::fs;
use std::path::{Path, PathBuf};

/// A folder holding "left" and "right", each with a file of its own and
/// "right" with many, and a window on "left".
fn two_folders(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Browser>, &mut VisualTestContext) {
    let root = tempfile::tempdir().unwrap();
    for side in ["left", "right"] {
        fs::create_dir(root.path().join(side)).unwrap();
        fs::write(root.path().join(side).join(format!("in-{side}.txt")), side).unwrap();
        fs::create_dir(root.path().join(side).join("deeper")).unwrap();
    }
    for n in 0..200 {
        fs::write(root.path().join("right").join(format!("n{n:03}.txt")), "n").unwrap();
    }
    let left = root.path().join("left");
    let home = root.path().to_path_buf();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(left, w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(1200.), px(700.)));
    w.update(|window, c| {
        c.set_animations_enabled(false);
        browser.update(c, |s, _| {
            s.animations = false;
            s.home = home;
        });
        browser.read(c).focus.focus(window);
    });
    until(w, |w| w.debug_bounds("entry-in-left.txt").is_some());
    (root, browser, w)
}

fn run(browser: &Entity<Browser>, w: &mut VisualTestContext, cmd: Cmd) {
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(cmd, w, c)));
    w.run_until_parked();
}

fn path(browser: &Entity<Browser>, w: &mut VisualTestContext) -> PathBuf {
    w.update(|_, c| browser.read(c).here().path.clone())
}

/// The number of tabs, and which is shown.
fn tabs(browser: &Entity<Browser>, w: &mut VisualTestContext) -> (usize, usize) {
    w.update(|_, c| {
        let tabs = &browser.read(c).tabs;
        (tabs.count(), tabs.shown())
    })
}

/// The strip takes some room: with one tab it's there, but closed.
fn has_strip(w: &mut VisualTestContext) -> bool {
    w.debug_bounds("folder-tabs")
        .is_some_and(|strip| strip.size.height > px(0.))
}

/// Where the tab at `index` is.
fn tab_at(browser: &Entity<Browser>, w: &mut VisualTestContext, index: usize) -> Point<Pixels> {
    let id = w.update(|_, c| browser.read(c).tabs.id(index));
    let name: &'static str = Box::leak(format!("tab-{id}").into_boxed_str());
    // It says where it is a frame after it's put there.
    w.update(|window, _| window.refresh());
    w.run_until_parked();
    w.debug_bounds(name).expect("a tab").center()
}

fn drag(w: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    let none = Modifiers::default();
    w.simulate_mouse_down(from, MouseButton::Left, none);
    w.simulate_mouse_move(from + point(px(0.), px(9.)), MouseButton::Left, none);
    w.run_until_parked();
    w.simulate_mouse_move(to, MouseButton::Left, none);
    w.run_until_parked();
    w.simulate_mouse_move(to + point(px(1.), px(0.)), MouseButton::Left, none);
    w.run_until_parked();
    w.simulate_mouse_up(to, MouseButton::Left, none);
    w.run_until_parked();
}

fn middle_click(w: &mut VisualTestContext, name: &'static str) {
    let at = w.debug_bounds(name).expect("something to click").center();
    w.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Middle, Modifiers::default());
    w.run_until_parked();
}

#[skaera::test]
fn a_tab_opens_on_home_and_each_keeps_its_place(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    assert!(!has_strip(w), "one needs none");
    let before = w.debug_bounds("entry-in-left.txt").unwrap();
    w.simulate_keystrokes("ctrl-t");
    until(w, |w| w.debug_bounds("entry-right").is_some());
    assert_eq!(path(&browser, w), root.path());
    assert_eq!(tabs(&browser, w), (2, 1));
    w.update(|window, _| window.refresh());
    w.run_until_parked();
    let strip = w.debug_bounds("folder-tabs").expect("two have one");
    assert!(strip.top() <= before.top());
    w.run_until_parked();
    // Its box has the room under it.
    assert_eq!(w.debug_bounds("entry-right").unwrap().top(), strip.bottom());
    // Down a long folder, with something picked, and back again.
    run(&browser, w, Cmd::Go(root.path().join("right")));
    until(w, |w| w.debug_bounds("entry-n000.txt").is_some());
    w.simulate_keystrokes("end");
    until(w, |w| w.debug_bounds("entry-n199.txt").is_some());
    let left_at = w.debug_bounds("entry-n199.txt").unwrap();
    w.simulate_keystrokes("ctrl-tab");
    until(w, |w| w.debug_bounds("entry-in-left.txt").is_some());
    assert_eq!(tabs(&browser, w), (2, 0));
    w.update(|_, c| assert!(browser.read(c).here().history.previous().is_none()));
    w.simulate_keystrokes("ctrl-shift-tab");
    until(w, |w| w.debug_bounds("entry-n199.txt").is_some());
    assert_eq!(w.debug_bounds("entry-n199.txt").unwrap(), left_at);
    w.update(|_, c| {
        let here = browser.read(c).here();
        assert_eq!(here.focus.as_deref(), Some("n199.txt".as_ref()));
        assert_eq!(here.history.previous().unwrap().location.path, root.path());
    });
    // And its own way back.
    w.simulate_keystrokes("alt-left");
    until(w, |w| w.debug_bounds("entry-right").is_some());
    assert_eq!(path(&browser, w), root.path());
}

#[skaera::test]
fn a_folder_opens_in_a_tab_behind_with_the_middle_button(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    middle_click(w, "entry-deeper");
    assert_eq!(tabs(&browser, w), (2, 0));
    assert_eq!(path(&browser, w), root.path().join("left"));
    // A file has none to open.
    middle_click(w, "entry-in-left.txt");
    assert_eq!(tabs(&browser, w), (2, 0));
    // From a folder's menu too, but not a file's.
    let offered = |w: &mut VisualTestContext, name: &str| {
        w.update(|_, c| {
            let s = browser.read(c);
            let entry = s.entries.iter().find(|e| e.name == *name).cloned();
            s.context_choices(entry.as_ref(), &Vec::new().into())
                .iter()
                .any(|(label, _)| label == "Open in new tab")
        })
    };
    assert!(offered(w, "deeper") && !offered(w, "in-left.txt"));
    let to = tab_at(&browser, w, 1);
    w.simulate_click(to, Modifiers::default());
    w.run_until_parked();
    assert_eq!(path(&browser, w), root.path().join("left/deeper"));
}

#[skaera::test]
fn two_quick_clicks_on_the_last_tab_close_only_it(cx: &mut TestAppContext) {
    let (_root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::NewTab);
    run(&browser, w, Cmd::NewTab);
    assert_eq!(tabs(&browser, w), (3, 2));
    let at = tab_at(&browser, w, 2);
    // With no frame drawn between them.
    w.update(|w, c| {
        for _ in 0..2 {
            for event in [
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Middle,
                    position: at,
                    click_count: 1,
                    ..Default::default()
                }),
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Middle,
                    position: at,
                    click_count: 1,
                    ..Default::default()
                }),
            ] {
                w.dispatch_event(event, c);
            }
        }
    });
    w.run_until_parked();
    assert_eq!(tabs(&browser, w), (2, 1));
}

#[skaera::test]
fn ctrl_w_closes_a_tab_before_the_window(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    run(&browser, w, Cmd::OpenTab(root.path().into()));
    // The one after takes its place.
    w.simulate_keystrokes("ctrl-w");
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    assert_eq!(tabs(&browser, w), (2, 0));
    // The last of them, the one before.
    w.simulate_keystrokes("ctrl-tab ctrl-w");
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    assert_eq!(tabs(&browser, w), (1, 0));
    assert!(!has_strip(w));
    // Files typed for stay in the folder left: the next has no search.
    w.simulate_keystrokes("n 0");
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
    run(&browser, w, Cmd::NewTab);
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}

#[skaera::test]
fn recent_keeps_a_tab_as_a_folder_does(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    run(&browser, w, Cmd::ShowRecent);
    run(&browser, w, Cmd::StepTab(1));
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    w.update(|_, c| assert!(!browser.read(c).here().recent));
    run(&browser, w, Cmd::StepTab(1));
    w.update(|_, c| assert!(browser.read(c).here().recent));
    // Back from it, to its own folder.
    run(&browser, w, Cmd::Back);
    until(w, |w| w.debug_bounds("entry-in-left.txt").is_some());
    assert_eq!(path(&browser, w), root.path().join("left"));
}

#[skaera::test]
fn many_tabs_are_counted_and_listed(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    for _ in 0..13 {
        run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    }
    let list = w.debug_bounds("folder-tabs-list").expect("a count");
    w.simulate_click(list.center(), Modifiers::default());
    w.run_until_parked();
    let choices = w.update(|_, c| menu_choices(browser.read(c)));
    assert_eq!(choices.len(), 14);
    assert_eq!(choices[0].0, "left");
    assert_eq!(choices[13].0, "right");
    let last = w.update(|_, c| browser.read(c).tabs.id(13));
    run(&browser, w, Cmd::ShowTab(last));
    assert_eq!(tabs(&browser, w), (14, 13));
    // It glides into sight.
    until(w, |w| tab_at(&browser, w, 13).x < list.left());
}

#[skaera::test]
fn each_side_of_split_view_has_its_own_tabs(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    run(&browser, w, Cmd::OpenTab(root.path().into()));
    // Dragged to the right of the files, a tab opens split view there.
    let from = tab_at(&browser, w, 1);
    drag(w, from, point(px(1100.), px(500.)));
    until(w, |w| w.debug_bounds("split-pane").is_some());
    let pane = w.update(|_, c| browser.read(c).pane.clone().expect("a second side"));
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    assert_eq!(path(&pane, w), root.path().join("right"));
    assert_eq!((tabs(&browser, w), tabs(&pane, w)), ((2, 0), (1, 0)));
    // A tab opened there is there, and the first side's stay.
    w.update(|window, c| pane.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-t");
    w.run_until_parked();
    assert_eq!((tabs(&browser, w), tabs(&pane, w)), ((2, 0), (2, 1)));
    let (first, second) = (
        w.debug_bounds("folder-tabs").unwrap(),
        w.debug_bounds("pane-tabs").unwrap(),
    );
    assert!(first.right() < second.left());
    assert_eq!(first.top(), second.top());
    // From one strip to the other.
    let (from, to) = (tab_at(&browser, w, 1), tab_at(&pane, w, 0));
    drag(w, from, to + point(px(60.), px(0.)));
    assert_eq!((tabs(&browser, w), tabs(&pane, w)), ((1, 0), (3, 1)));
    assert_eq!(path(&pane, w), root.path());
    // Closed, split view hands them over.
    run(&browser, w, Cmd::SplitView);
    assert_eq!(tabs(&browser, w), (4, 0));
    assert_eq!(path(&browser, w), root.path().join("left"));
}

/// Takes hold of the tab at `index`, for [`pull`] and [`let_go`].
fn take_hold(browser: &Entity<Browser>, w: &mut VisualTestContext, index: usize) {
    let from = tab_at(browser, w, index);
    w.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    pull(w, from + point(px(0.), px(9.)));
}

fn pull(w: &mut VisualTestContext, to: Point<Pixels>) {
    for along in [0., 1.] {
        let to = to + point(px(along), px(0.));
        w.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        w.run_until_parked();
    }
}

fn let_go(w: &mut VisualTestContext, at: Point<Pixels>) {
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
}

/// The page makes a little room as a tab comes off the strip, and the whole
/// half once it's over that, where split view opens.
#[skaera::test]
fn a_tab_off_the_strip_shows_where_split_view_opens(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    let strip = w.debug_bounds("folder-tabs").unwrap();
    let room = |w: &mut VisualTestContext| w.debug_bounds("tab-room").map(|room| room.size.width);
    // Beside the sidebar, the page has its margins.
    let page = w.update(|_, c| browser.read(c).pane_width) + 2. * 12.;
    let half = px((page / 2.).floor());
    let middle = px(1200.) - half;

    // Still held by the strip, it opens nothing, wherever it's let go.
    take_hold(&browser, w, 1);
    let held = point(px(1100.), strip.bottom() + px(30.));
    pull(w, held);
    assert_eq!(room(w), None);
    let_go(w, held);
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));

    // Off it, there's a little room, and over the half all of it.
    take_hold(&browser, w, 1);
    pull(w, point(middle - px(100.), px(400.)));
    assert_eq!(room(w), Some(px(38.)));
    // The files it goes over don't light up.
    let file = w.debug_bounds("entry-in-left.txt").unwrap().center();
    pull(w, file);
    w.update(|_, c| assert_eq!(browser.read(c).hovered, None));
    pull(w, point(px(1100.), px(500.)));
    assert_eq!(room(w), Some(half - px(12.)));
    let page = w.debug_bounds("entry-in-left.txt").unwrap();
    assert!(page.right() < middle, "the files have moved aside");
    // A hair back over the middle doesn't close it; further does.
    pull(w, point(middle - px(10.), px(500.)));
    assert_eq!(room(w), Some(half - px(12.)));
    let back = point(middle - px(60.), px(500.));
    pull(w, back);
    assert_eq!(room(w), Some(px(38.)));
    // Let go there, it goes home.
    let_go(w, back);
    assert_eq!(room(w), None);
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert_eq!(tabs(&browser, w).0, 2);
}

/// Let go over its half, the files stay where they've moved as the other side
/// opens over the room made for it.
#[skaera::test]
fn split_view_opens_over_the_room_made_for_a_tab(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    // Three, so that the strip stays when one goes.
    run(&browser, w, Cmd::OpenTab(root.path().into()));
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    w.update(|window, c| {
        window.activate_window();
        browser.update(c, |s, _| s.animations = true);
    });
    w.run_until_parked();
    let mut clock = TestClock::freeze();
    let mut frame = |w: &mut VisualTestContext, ms| {
        clock.advance(ms);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    take_hold(&browser, w, 1);
    let over = point(px(1100.), px(500.));
    pull(w, over);
    frame(w, 60);
    let part = w.debug_bounds("tab-room").unwrap().size.width;
    frame(w, 2000);
    let room = w.debug_bounds("tab-room").unwrap();
    assert!(part < room.size.width, "it grows");
    let file = w.debug_bounds("entry-in-left.txt").unwrap();
    let_go(w, over);
    for step in 0..40 {
        frame(w, if step < 30 { 16 } else { 300 });
        assert_eq!(w.debug_bounds("entry-in-left.txt").unwrap(), file, "{step}");
        if let Some(room) = w.debug_bounds("tab-room") {
            let slot = w.debug_bounds("split-slot").unwrap();
            assert!(room.right() <= slot.left());
        }
    }
    assert!(w.debug_bounds("tab-room").is_none());
    assert_eq!(w.debug_bounds("split-slot").unwrap().left(), room.left());
}

#[skaera::test]
fn closing_the_first_side_keeps_the_seconds_tabs(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::SplitView);
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    run(&pane, w, Cmd::OpenTab(root.path().join("right")));
    run(&pane, w, Cmd::StepTab(1));
    w.update(|window, c| browser.read(c).focus.focus(window));
    run(&browser, w, Cmd::CloseView);
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert_eq!(tabs(&browser, w), (2, 1));
    assert_eq!(path(&browser, w), root.path().join("right"));
}

#[skaera::test]
fn a_phones_window_has_no_strip_and_keeps_its_tabs(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(390.), px(700.)));
    w.run_until_parked();
    assert!(!has_strip(w));
    run(&browser, w, Cmd::NewTab);
    assert_eq!(tabs(&browser, w), (2, 0), "none to reach there");
    w.cx.simulate_window_resize(handle, size(px(1200.), px(700.)));
    w.run_until_parked();
    assert!(has_strip(w));
}

/// It has files to show from its first frame on, before they're listed.
#[skaera::test]
fn a_new_tab_is_never_blank(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    // What's there right as a tab opens on home: whose files, how many, and
    // how far down.
    let held = |w: &mut VisualTestContext, times: usize| {
        w.update(|w, c| {
            browser.update(c, |s, c| {
                for _ in 0..times {
                    s.dispatch(Cmd::NewTab, w, c);
                }
                assert!(s.entries.is_empty(), "not listed yet");
                let page = s.arriving.as_ref().expect("something is held");
                (page.path.clone(), page.entries.len(), page.depth)
            })
        })
    };
    let left = root.path().join("left");
    assert_eq!(held(w, 1), (left, 2, 0.), "from another folder");
    until(w, |w| w.debug_bounds("entry-right").is_some());
    let home = root.path().to_path_buf();
    assert_eq!(held(w, 1), (home.clone(), 2, 0.), "from the same one");
    until(w, |w| w.debug_bounds("entry-right").is_some());
    assert_eq!(held(w, 3), (home, 2, 0.), "one after another");
    until(w, |w| w.debug_bounds("entry-right").is_some());
    // Scrolled down, a new one on the same folder starts at its top.
    let right = root.path().join("right");
    run(&browser, w, Cmd::Go(right.clone()));
    until(w, |w| w.debug_bounds("entry-n000.txt").is_some());
    w.simulate_keystrokes("end");
    until(w, |w| w.debug_bounds("entry-n199.txt").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.home = right.clone()));
    let (path, count, depth) = held(w, 1);
    assert!(path == right && count > 2 && depth == 0.);
}

/// The folder a tab came back to is the one watched and changed.
#[skaera::test]
fn a_tab_come_back_to_shows_what_changed_meanwhile(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    run(&browser, w, Cmd::StepTab(1));
    let new: &Path = &root.path().join("left/new.txt");
    fs::write(new, "new").unwrap();
    run(&browser, w, Cmd::StepTab(1));
    until(w, |w| w.debug_bounds("entry-new.txt").is_some());
}

#[skaera::test]
fn a_drive_thats_ejected_is_left_in_every_tab(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    let (left, right) = (root.path().join("left"), root.path().join("right"));
    run(&browser, w, Cmd::NewTab);
    run(&browser, w, Cmd::Go(right.join("deeper")));
    run(&browser, w, Cmd::NewTab);
    run(&browser, w, Cmd::Go(right.clone()));
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    w.update(|_, c| browser.update(c, |s, c| s.leave_places(std::slice::from_ref(&right), c)));
    let mut open = Vec::new();
    for _ in 0..3 {
        w.run_until_parked();
        open.push(w.update(|_, c| browser.read(c).here().path.clone()));
        w.simulate_keystrokes("ctrl-tab");
    }
    open.sort();
    let home = root.path().to_path_buf();
    assert_eq!(open, [home.clone(), home, left]);
}

/// Let go outside the window, a tab has a window of its own, as it was left.
#[skaera::test]
fn a_tab_moves_out_to_a_window_of_its_own(cx: &mut TestAppContext) {
    let (root, browser, w) = two_folders(cx);
    run(&browser, w, Cmd::OpenTab(root.path().join("right")));
    run(&browser, w, Cmd::StepTab(1));
    until(w, |w| w.debug_bounds("entry-in-right.txt").is_some());
    run(&browser, w, Cmd::Go(root.path().join("right/deeper")));
    let id = w.update(|_, c| browser.read(c).tabs.id(1));
    let from = w.cx.windows()[0];
    let weak = browser.downgrade();
    let own = w.update(|_, c| {
        let options = crate::window_options(crate::WINDOW_SIZE, c);
        c.open_window(options, |_, c| c.new(|_| skaera::Empty))
            .unwrap()
    });
    let own = skaera::AnyWindowHandle::from(own);
    w.cx.update(|c| {
        own.update(c, |_, own, c| Browser::move_out(&weak, from, id, own, c))
            .unwrap()
    });
    w.run_until_parked();
    // The first window goes on with what's left.
    assert_eq!(tabs(&browser, w), (1, 0));
    assert_eq!(path(&browser, w), root.path().join("left"));
    let moved = w.cx.update(|c| {
        own.update(c, |_, own, _| own.root::<Browser>().flatten().unwrap())
            .unwrap()
    });
    assert_eq!(tabs(&moved, w), (1, 0));
    assert_eq!(path(&moved, w), root.path().join("right/deeper"));
    // With its way back, and nothing of the first window's.
    w.update(|_, c| {
        let (moved, first) = (moved.read(c), browser.read(c));
        let back = moved.here().history.previous().unwrap();
        assert_eq!(back.location.path, root.path().join("right"));
        assert!(moved.pane.is_none() && first.pane.is_none());
    });
}

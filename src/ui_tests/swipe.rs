//! Swiping between folders, back and forward.
use super::browser::{TestClock, until};
use crate::{Browser, Cmd};
use skaera::{
    Entity, Pixels, Point, ScrollDelta, ScrollWheelEvent, Size, TestAppContext, TouchPhase,
    VisualTestContext, point, px, size,
};
use std::fs;

/// A window of `size` on a folder of forty files and the folder `child`,
/// which holds `inside`, gone into from there, scrolled down by `down`.
fn inside_child<'a>(
    cx: &'a mut TestAppContext,
    root: &std::path::Path,
    size: Size<Pixels>,
    down: f32,
) -> (Entity<Browser>, &'a mut VisualTestContext) {
    let child = root.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("inside"), b"").unwrap();
    for i in 0..40 {
        fs::write(root.join(format!("file-{i:02}")), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.into(), w, c));
    // The test window runs no frames for a page let go to settle in: it
    // arrives at once. (Skaera tests how it settles.)
    w.update(|_, c| {
        c.set_animations_enabled(false);
        browser.update(c, |s, _| s.at_start = false)
    });
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size);
    until(w, |w| {
        w.update(|_, c| browser.read(c).entries.len() == 41)
            && w.debug_bounds("entry-child").is_some()
    });
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let handle = s.here().scroll.0.borrow().base_handle.clone();
            handle.set_offset(point(px(0.), px(-down)));
            c.notify()
        })
    });
    w.run_until_parked();
    (browser, w)
}

fn go(w: &mut VisualTestContext, browser: &Entity<Browser>, to: std::path::PathBuf) {
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(to), win, c)));
    until(w, |w| w.debug_bounds("entry-inside").is_some());
    // Past the slide it came in on.
    w.update(|_, c| browser.update(c, |s, _| s.page_slide = None));
    draw(w);
}

fn draw(w: &mut VisualTestContext) {
    w.update(|window, _| window.refresh());
    w.run_until_parked();
}

/// Moves two fingers over `at` by each of `by`, and leaves them there.
fn fingers(w: &mut VisualTestContext, clock: &mut TestClock, at: Point<Pixels>, by: &[(f32, f32)]) {
    for (x, y) in by {
        clock.advance(16);
        w.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(*x), px(*y))),
            touch_phase: TouchPhase::Moved,
            ..Default::default()
        });
        w.run_until_parked();
    }
}

/// Lifts them, having held still a moment, and lets what's moving arrive.
fn lift(w: &mut VisualTestContext, clock: &mut TestClock, at: Point<Pixels>) {
    clock.advance(300);
    w.simulate_event(ScrollWheelEvent {
        position: at,
        delta: ScrollDelta::Pixels(Point::default()),
        touch_phase: TouchPhase::Ended,
        ..Default::default()
    });
    for _ in 0..60 {
        clock.advance(16);
        draw(w);
    }
}

fn path(w: &mut VisualTestContext, browser: &Entity<Browser>) -> std::path::PathBuf {
    w.update(|_, c| browser.read(c).here().path.clone())
}

/// The folder follows the fingers, the one before it under it where it was
/// left, and left again comes back to it; as a grid and as a list.
#[skaera::test]
fn a_swipe_goes_back_to_a_folder_as_it_was_and_forward(cx: &mut TestAppContext) {
    for list in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
        let child = root.path().join("child");
        w.update(|_, c| {
            browser.update(c, |s, c| {
                s.here_mut().list = list;
                c.notify()
            })
        });
        draw(w);
        w.update(|_, c| {
            let handle = browser.read(c).here().scroll.0.borrow().base_handle.clone();
            handle.set_offset(point(px(0.), px(-90.)));
        });
        draw(w);
        let shown = |w: &mut VisualTestContext| w.debug_bounds("entry-file-12");
        let before = shown(w).expect("in view");
        go(w, &browser, child.clone());
        let mut clock = TestClock::freeze();
        let pages = w.debug_bounds("swiped-page").unwrap();
        let at = pages.center();
        let step = f32::from(pages.size.width) / 10.;
        let inside = w.debug_bounds("entry-inside").unwrap();
        let header = w.debug_bounds("location").unwrap();
        // A third of the way: followed, and it comes back.
        fingers(w, &mut clock, at, &[(step, 0.); 3]);
        let moved = w.debug_bounds("entry-inside").unwrap();
        assert!((f32::from(moved.left() - inside.left()) - step * 3.).abs() < 1.5);
        assert!(w.debug_bounds("departing-file-12").is_some());
        // The header goes with its folder.
        let along = w.debug_bounds("location").unwrap();
        assert_eq!(along.left() - header.left(), moved.left() - inside.left());
        lift(w, &mut clock, at);
        assert_eq!(path(w, &browser), child);
        assert_eq!(w.debug_bounds("entry-inside").unwrap(), inside);
        assert!(w.debug_bounds("departing-file-12").is_none());
        // All the way: uncovered just where it was, and where it stays.
        fingers(w, &mut clock, at, &[(step, 0.); 10]);
        let under = w.debug_bounds("departing-file-12").unwrap();
        assert!(
            (f32::from(under.top() - before.top())).abs() < 1.,
            "{under:?} {before:?}"
        );
        // Its picture the size it is there, not at 100%.
        let zoom = w.update(|_, c| {
            let s = browser.read(c);
            if list { s.list_zoom() } else { s.zoom() }
        });
        let (width, height, _) = crate::design::frame_size(list, zoom);
        let frame = w.debug_bounds("departing-frame-file-12").unwrap();
        assert_eq!(frame.size, size(px(width), px(height)));
        lift(w, &mut clock, at);
        assert_eq!(path(w, &browser), root.path());
        until(w, |w| shown(w).is_some());
        assert_eq!(shown(w).unwrap(), before);
        // There's nothing further back.
        fingers(w, &mut clock, at, &[(step, 0.); 8]);
        lift(w, &mut clock, at);
        assert_eq!(path(w, &browser), root.path());
        // And forward: the folder comes in with the fingers, header and all.
        fingers(w, &mut clock, at, &[(-step, 0.); 3]);
        let coming = w.debug_bounds("departing-inside").unwrap();
        assert!((f32::from(coming.left() - inside.left()) - step * 7.).abs() < 1.5);
        let along = w.debug_bounds("location").unwrap();
        assert!((f32::from(along.left() - header.left()) - step * 7.).abs() < 1.5);
        lift(w, &mut clock, at);
        assert_eq!(path(w, &browser), root.path());
        assert!(w.debug_bounds("departing-inside").is_none());
        fingers(w, &mut clock, at, &[(-step, 0.); 7]);
        lift(w, &mut clock, at);
        assert_eq!(path(w, &browser), child);
    }
}

/// An empty folder says so as it comes and goes, where it says it once open.
#[skaera::test]
fn an_empty_folders_message_swipes_with_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
    let child = root.path().join("child");
    fs::remove_file(child.join("inside")).unwrap();
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(child.clone()), win, c)));
    until(w, |w| w.debug_bounds("empty-message").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.page_slide = None));
    draw(w);
    let message = w.debug_bounds("empty-message").unwrap();
    let mut clock = TestClock::freeze();
    let pages = w.debug_bounds("swiped-page").unwrap();
    let (at, step) = (pages.center(), f32::from(pages.size.width) / 10.);
    fingers(w, &mut clock, at, &[(step, 0.); 7]);
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), root.path());
    until(w, |w| w.debug_bounds("entry-child").is_some());
    // Forward to it: there from the first, and it stays put on arriving.
    fingers(w, &mut clock, at, &[(-step, 0.); 3]);
    let coming = w.debug_bounds("departing-message").unwrap();
    assert_eq!(coming.size, message.size);
    assert!((f32::from(coming.left() - message.left()) - step * 7.).abs() < 1.5);
    assert!((f32::from(coming.top() - message.top())).abs() < 1.);
    fingers(w, &mut clock, at, &[(-step, 0.); 4]);
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), child);
    until(w, |w| w.debug_bounds("empty-message").is_some());
    assert_eq!(w.debug_bounds("empty-message").unwrap(), message);
}

/// Scrolling down a folder, however crookedly, isn't a swipe, and one that
/// is doesn't scroll it.
#[skaera::test]
fn a_folder_scrolls_or_swipes_never_both(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
    let child = root.path().join("child");
    go(w, &browser, child);
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(root.path().into()), win, c)));
    until(w, |w| w.debug_bounds("entry-file-00").is_some());
    let mut clock = TestClock::freeze();
    let at = w.debug_bounds("swiped-page").unwrap().center();
    let offset = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let tab = browser.read(c).here();
            tab.scroll.0.borrow().base_handle.offset().y
        })
    };
    fingers(w, &mut clock, at, &[(10., -30.), (60., -20.), (60., -20.)]);
    let scrolled = offset(w);
    assert!(scrolled < px(0.));
    assert_eq!(w.update(|_, c| browser.read(c).swipe.uncovered()), 0.);
    lift(w, &mut clock, at);
    let scrolled = offset(w);
    fingers(w, &mut clock, at, &[(60., 0.), (30., -60.)]);
    assert!(w.update(|_, c| browser.read(c).swipe.uncovered()) > 0.);
    assert_eq!(offset(w), scrolled);
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), root.path());
}

/// With a dialog open, or files being chosen, the folder stays.
#[skaera::test]
fn a_swipe_under_a_dialog_or_in_selection_mode_does_nothing(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
    let child = root.path().join("child");
    go(w, &browser, child.clone());
    let at = w.debug_bounds("swiped-page").unwrap().center();
    let mut clock = TestClock::freeze();
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Shortcuts, win, c)));
    draw(w);
    fingers(w, &mut clock, at, &[(200., 0.); 4]);
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), child);
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.close(win);
            s.select = true;
            c.notify()
        })
    });
    draw(w);
    fingers(w, &mut clock, at, &[(200., 0.); 4]);
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), child);
}

/// At phone width the whole page goes: to the folder before, then to
/// Browse's list, and forward again from each, sliding no second time.
#[skaera::test]
fn at_phone_width_a_swipe_goes_back_as_far_as_browse(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(390.), px(800.)), 0.);
    let child = root.path().join("child");
    let before = w.debug_bounds("entry-file-00").unwrap();
    go(w, &browser, child.clone());
    let mut clock = TestClock::freeze();
    let at = w.debug_bounds("swiped-page").unwrap().center();
    fingers(w, &mut clock, at, &[(39., 0.); 10]);
    let under = w.debug_bounds("departing-file-00").unwrap();
    assert!(
        (f32::from(under.top() - before.top())).abs() < 1.,
        "{under:?} {before:?}"
    );
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), root.path());
    w.update(|_, c| assert!(browser.read(c).page_slide.is_none()));
    until(w, |w| w.debug_bounds("entry-file-00").is_some());
    let list = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).browse_root);
    // Browse's list is under the first folder.
    fingers(w, &mut clock, at, &[(39., 0.); 7]);
    assert!(!list(w));
    lift(w, &mut clock, at);
    assert!(list(w));
    assert!(w.debug_bounds("browse-page").is_some());
    // Nothing's before the list.
    fingers(w, &mut clock, at, &[(39., 0.); 7]);
    lift(w, &mut clock, at);
    assert!(list(w));
    for folder in [root.path().to_path_buf(), child] {
        fingers(w, &mut clock, at, &[(-39., 0.); 7]);
        lift(w, &mut clock, at);
        assert!(!list(w));
        assert_eq!(path(w, &browser), folder);
    }
}

/// In a split view, a swipe goes back in the pane under it alone.
#[skaera::test]
fn a_swipe_goes_back_in_its_own_pane(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1300.), px(600.)), 0.);
    let child = root.path().join("child");
    go(w, &browser, child.clone());
    w.update(|win, c| browser.update(c, |s, c| s.toggle_split(win, c)));
    draw(w);
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    let there = path(w, &pane);
    let mut clock = TestClock::freeze();
    let content = w.update(|_, c| {
        let tab = browser.read(c).here();
        tab.scroll.0.borrow().base_handle.bounds()
    });
    let at = content.center();
    fingers(
        w,
        &mut clock,
        at,
        &[(f32::from(content.size.width) / 10., 0.); 8],
    );
    lift(w, &mut clock, at);
    assert_eq!(path(w, &browser), root.path());
    assert_eq!(path(w, &pane), there);
}

/// Swiping to Recent brings its files in with it, as it last listed them,
/// and they stay as it's read again.
#[skaera::test]
fn a_swipe_to_recent_shows_its_files_as_it_comes(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("notes.txt");
    fs::write(&file, b"x").unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
    let item = crate::recent::Item {
        version: None,
        path: file.clone(),
        inode: std::os::unix::fs::MetadataExt::ino(&file.metadata().unwrap()),
        directory: false,
        link: false,
        when: 1,
        downloaded: false,
        captured: false,
    };
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.recent_file = None;
            s.recent_downloads = None;
            s.recent_sandboxes.clear();
            s.dispatch(Cmd::ShowRecent, w, c);
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.recent_load_generation += 1;
            s.apply_recent(s.recent_load_generation, Ok(vec![item]), c);
        })
    });
    draw(w);
    let there = w.debug_bounds("recent-page").unwrap();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Back, w, c)));
    draw(w);
    assert!(w.debug_bounds("recent-page").is_none());
    let mut clock = TestClock::freeze();
    let pages = w.debug_bounds("swiped-page").unwrap();
    let step = f32::from(pages.size.width) / 10.;
    fingers(w, &mut clock, pages.center(), &[(-step, 0.); 4]);
    let coming = w.debug_bounds("recent-page").expect("comes in as it is");
    assert!((f32::from(coming.left() - there.left()) - step * 6.).abs() < 1.5);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.here().recent);
        assert_eq!(s.recent_items.len(), 1);
        // Its place in the sidebar lights as far as it has come.
        let (to, part) = s.swiping_to().unwrap();
        assert!(to.recent && (part - 0.4).abs() < 0.01, "{part}");
    });
    assert!(w.debug_bounds("recent-swiped").is_some());
    fingers(w, &mut clock, pages.center(), &[(-step, 0.); 4]);
    lift(w, &mut clock, pages.center());
    w.update(|_, c| assert!(browser.read(c).here().recent));
    assert!(w.debug_bounds("recent-swiped").is_none());
    assert_eq!(w.debug_bounds("recent-page").unwrap(), there);
}

/// Both pages of a slide have a Back button. The focus is on the one coming
/// in, only (Skaera checks as it draws that one control has it).
#[skaera::test]
fn the_page_a_slide_leaves_shares_no_focus_with_the_next(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let phone = size(px(390.), px(800.));
    let (browser, w) = inside_child(cx, root.path(), phone, 0.);
    fs::create_dir(root.path().join("child/deeper")).unwrap();
    go(w, &browser, root.path().join("child"));
    // The slide stays where it starts: the test's window runs no frames.
    w.update(|win, c| {
        c.set_animations_enabled(true);
        browser.update(c, |s, c| {
            s.animations = true;
            s.dispatch(Cmd::Go(root.path().join("child/deeper")), win, c);
            assert!(s.page_slide.is_some());
        });
    });
    w.run_until_parked();
    w.update(|win, c| {
        let ring = browser.read(c).ring.clone();
        ring.existing(&"page-back".into()).unwrap().focus(win);
    });
    draw(w);
    let named = w
        .a11y_focused()
        .and_then(|node| node.label().map(str::to_owned));
    assert_eq!(named.as_deref(), Some("Back"));
    w.update(|_, c| assert!(browser.read(c).page_slide.is_some()));
}

/// Nor does one a swipe uncovers: its header has the same controls.
#[skaera::test]
fn the_page_a_swipe_uncovers_shares_no_focus_with_the_one_shown(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(1000.), px(500.)), 0.);
    go(w, &browser, root.path().join("child"));
    let mut clock = TestClock::freeze();
    let pages = w.debug_bounds("swiped-page").unwrap();
    let step = f32::from(pages.size.width) / 10.;
    fingers(w, &mut clock, pages.center(), &[(step, 0.); 3]);
    assert!(w.debug_bounds("departing-child").is_some());
    let focused = |w: &mut VisualTestContext| {
        w.update(|win, c| {
            let ring = browser.read(c).ring.clone();
            ring.existing(&"location".into()).unwrap().is_focused(win)
        })
    };
    w.update(|win, c| {
        let ring = browser.read(c).ring.clone();
        ring.existing(&"location".into()).unwrap().focus(win);
    });
    draw(w);
    assert!(focused(w));
    lift(w, &mut clock, pages.center());
    assert!(focused(w));
}

/// Each of a phone's tabs brings its page in from its own side, once. Browse
/// tapped again goes back to its list, as Back does.
#[skaera::test]
fn a_phones_tabs_turn_the_page_only_as_they_change(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let phone = size(px(390.), px(800.));
    let (browser, w) = inside_child(cx, root.path(), phone, 0.);
    let tap = |w: &mut VisualTestContext, cmd: Cmd| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = true;
                s.dispatch(cmd, win, c);
                (s.tab_turns, s.page_slide.is_some(), s.browse_root)
            })
        })
    };
    let start = w.update(|_, c| browser.read(c).tab_turns);
    assert_eq!(tap(w, Cmd::ShowRecent), (start + 1, true, false));
    assert_eq!(tap(w, Cmd::ShowRecent).0, start + 1);
    assert_eq!(tap(w, Cmd::BrowseTab), (start + 2, true, false));
    assert_eq!(tap(w, Cmd::BrowseTab), (start + 2, true, true));
}

/// A vertical gesture can start before Browse has finished sliding in.
#[skaera::test]
fn browse_scrolls_during_the_tab_turn(cx: &mut TestAppContext) {
    cx.disable_accessibility();
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = inside_child(cx, root.path(), size(px(390.), px(330.)), 0.);
    let mut clock = TestClock::freeze();
    let tap = |w: &mut VisualTestContext, cmd| {
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(cmd, win, c)));
        w.run_until_parked();
    };
    tap(w, Cmd::BrowseRoot);
    tap(w, Cmd::ShowRecent);
    w.update(|_, c| c.set_animations_enabled(true));
    tap(w, Cmd::BrowseTab);
    clock.advance(180);
    draw(w);
    assert!(w.update(|_, c| browser.read(c).page_slide.is_some()));
    let stack = w.debug_bounds("page-stack").unwrap();
    let mut top = w.debug_bounds("trash").unwrap().top();
    for _ in 0..3 {
        fingers(w, &mut clock, stack.center(), &[(0., -12.)]);
        w.update(|win, c| win.run_next_frame(c));
        w.run_until_parked();
        let next = w.debug_bounds("trash").unwrap().top();
        assert!(next < top, "row stayed at {top:?}, now {next:?}");
        top = next;
    }
}

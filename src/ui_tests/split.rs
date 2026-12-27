//! Split view: two folders side by side.
use super::browser::{TestClock, menu_choices, until};
use crate::{Browser, Cmd, Surface};
use skaera::{MouseButton, TestAppContext, VisualTestContext, point, px, size};
use std::fs;

#[skaera::test]
fn split_view_shows_two_folders_and_moves_between_them(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let left = root.path().join("left");
    let right = root.path().join("right");
    fs::create_dir(&left).unwrap();
    fs::create_dir(&right).unwrap();
    fs::write(left.join("from-left.txt"), b"l").unwrap();
    fs::write(right.join("from-right.txt"), b"r").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(left.clone(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(1200.), px(700.)));
    until(w, |w| w.debug_bounds("entry-from-left.txt").is_some());
    // Ctrl+\ opens the second pane on the same folder, in use.
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-\\");
    until(w, |w| w.debug_bounds("split-pane").is_some());
    let pane = w.update(|_, c| browser.read(c).pane.clone().expect("a second pane"));
    w.update(|_, c| {
        assert!(browser.read(c).pane_active);
        assert_eq!(pane.read(c).here().path, left);
    });
    // The sidebar acts on the pane in use.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(right.clone()), w, c)));
    until(w, |w| w.debug_bounds("entry-from-right.txt").is_some());
    w.update(|_, c| {
        assert_eq!(pane.read(c).here().path, right);
        assert_eq!(browser.read(c).here().path, left, "the first pane stays");
    });
    // Each pane has half the room beside the sidebar.
    let split = w.debug_bounds("split-pane").unwrap();
    let mine = w.debug_bounds("entry-from-left.txt").unwrap();
    assert!(mine.right() < split.left());
    // A file dragged from the second pane onto the first moves there.
    let from = w.debug_bounds("entry-from-right.txt").unwrap().center();
    let to = mine.center() + point(px(0.), px(200.));
    w.simulate_mouse_down(from, MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + point(px(-12.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    w.simulate_mouse_move(to, MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        to + point(px(1.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    w.run_until_parked();
    w.simulate_mouse_up(to, MouseButton::Left, Default::default());
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy) && left.join("from-right.txt").exists()
    });
    assert!(!right.join("from-right.txt").exists(), "moved, not copied");
    // Pressed in, the first pane is in use again, and the sidebar acts on it.
    let blank = w.debug_bounds("entry-from-left.txt").unwrap().center() + point(px(0.), px(260.));
    w.simulate_mouse_down(blank, MouseButton::Left, Default::default());
    w.simulate_mouse_up(blank, MouseButton::Left, Default::default());
    w.update(|_, c| assert!(!browser.read(c).pane_active));
    // Keys typed in the second pane stay there.
    w.update(|window, c| pane.read(c).focus.focus(window));
    w.simulate_keystrokes("f");
    w.update(|_, c| {
        assert!(matches!(pane.read(c).surface, Some(Surface::Search)));
        assert!(browser.read(c).surface.is_none());
    });
    w.simulate_keystrokes("escape");
    // Ctrl+\ again closes it at once, even with motion on; and opens it again
    // at once, in the same place.
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let open = w.debug_bounds("split-slot").unwrap();
    let pane_at = w.debug_bounds("split-pane").unwrap();
    let _clock = TestClock::freeze();
    let frame = |w: &mut skaera::VisualTestContext| {
        w.update(|window, _| window.refresh());
        w.run_until_parked();
    };
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-\\");
    frame(w);
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert!(w.debug_bounds("split-pane").is_none());
    w.simulate_keystrokes("ctrl-\\");
    frame(w);
    w.update(|_, c| assert!(browser.read(c).pane.is_some()));
    assert_eq!(w.debug_bounds("split-slot").unwrap(), open);
    assert_eq!(w.debug_bounds("split-pane").unwrap(), pane_at);
}

#[skaera::test]
fn ctrl_w_closes_the_second_pane_and_keeps_the_window(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.run_until_parked();
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-\\");
    let pane = w.update(|_, c| browser.read(c).pane.clone().expect("a second pane"));
    // In the second pane, Ctrl+W closes it; the window stays.
    w.update(|window, c| pane.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-w");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert!(w.debug_bounds("location").is_some());
}
#[skaera::test]
fn there_is_no_split_view_at_phone_width(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(1100.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.run_until_parked();
    let menu_offers_split = |w: &mut skaera::VisualTestContext| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.dispatch(Cmd::Menu, win, c);
                let offered = menu_choices(s)
                    .iter()
                    .any(|(_, cmd)| matches!(cmd, Cmd::SplitView));
                s.close(win);
                offered
            })
        })
    };
    assert!(menu_offers_split(w));
    w.simulate_keystrokes("ctrl-\\");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).pane.is_some()));
    // Narrowed to phone width, the window closes its second pane.
    w.cx.simulate_window_resize(window, size(px(390.), px(700.)));
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert!(w.debug_bounds("tab-bar").is_some());
    // And there's none to open: not by Ctrl+\, nor from the menu.
    w.simulate_keystrokes("ctrl-\\");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    assert!(!menu_offers_split(w));
}
#[skaera::test]
fn closing_the_split_hands_its_file_operations_to_the_window(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(1100.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.run_until_parked();
    w.simulate_keystrokes("ctrl-\\");
    w.run_until_parked();
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    let made = root.path().join("made-in-the-pane.txt");
    // A file operation starts in the second pane, and the split closes at
    // once, without waiting for it.
    w.update(|win, c| {
        pane.update(c, |p, c| {
            let made = made.clone();
            p.operation_with_feedback(
                "Making a file".into(),
                Some("Made".into()),
                move || std::fs::write(made, b"x"),
                c,
            );
            assert!(p.busy);
        });
        browser.update(c, |s, c| s.toggle_split(win, c));
    });
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.pane.is_none(), "the split closes at once");
        // The window took the operation over, its card with it.
        assert_eq!(s.operations.len(), 1);
        assert!(s.busy);
    });
    drop(pane);
    // It carries on, and finishes here: done, reported, and shown.
    w.run_until_parked();
    assert!(made.exists());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.operations.is_empty() && !s.busy);
        assert_eq!(s.operation_message(c).as_deref(), Some("Made"));
    });
    until(w, |w| {
        w.debug_bounds("entry-made-in-the-pane.txt").is_some()
    });
}

/// It opens out from the window's end as the first pane gives up the room, and
/// closed, goes back there: both once came and went at once.
#[skaera::test]
fn the_second_pane_slides_open_and_closed(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.update(|w, _| w.activate_window());
    w.cx.simulate_window_resize(handle, size(px(1000.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let mut clock = TestClock::freeze();
    let slot = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
        w.debug_bounds("split-slot")
    };
    let toggle = |w: &mut VisualTestContext| {
        w.update(|win, c| browser.update(c, |s, c| s.toggle_split(win, c)));
    };
    toggle(w);
    slot(w);
    clock.advance(60);
    let opening = slot(w).unwrap();
    assert!(opening.size.width > px(0.) && opening.size.width < px(390.));
    assert_eq!(opening.right(), px(1000.));
    // Its folder is laid out as wide as it will be.
    assert_eq!(w.debug_bounds("split-pane").unwrap().size.width, px(399.));
    clock.advance(2000);
    assert_eq!(slot(w).unwrap().size.width, px(400.));
    // Closed, the split is over at once, and only drawn as it goes.
    toggle(w);
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    slot(w);
    clock.advance(60);
    let closing = slot(w).unwrap();
    assert!(closing.size.width > px(0.) && closing.size.width < px(390.));
    clock.advance(2000);
    slot(w);
    assert!(slot(w).is_none());
    w.update(|_, c| assert!(browser.read(c).leaving_pane.is_none()));
    // With two tabs on it, which join the first pane's, it still shows its
    // folder as it goes.
    toggle(w);
    clock.advance(2000);
    slot(w);
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    w.update(|win, c| {
        pane.update(c, |s, c| {
            s.dispatch(Cmd::OpenTab(root.path().into()), win, c)
        })
    });
    clock.advance(2000);
    slot(w);
    toggle(w);
    clock.advance(60);
    assert!(slot(w).is_some());
    w.update(|_, c| {
        assert_eq!(pane.read(c).here().path, root.path());
        assert_eq!(browser.read(c).tabs.count(), 3);
    });
}

/// Half a window does without Forward and then Search, whose place the menu
/// takes: never neither, never both.
#[skaera::test]
fn half_a_window_has_search_in_its_header_or_its_menu(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| c.set_animations_enabled(false));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_resize(size(px(1200.), px(700.)));
    w.update(|win, c| browser.update(c, |s, c| s.toggle_split(win, c)));
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    let mut seen = [0, 0, 0];
    for width in (610..1200).step_by(10) {
        w.simulate_resize(size(px(width as f32), px(700.)));
        w.run_until_parked();
        w.update(|_, c| pane.update(c, |_, c| c.notify()));
        w.run_until_parked();
        let split = w.debug_bounds("split-pane").unwrap();
        let there = |w: &mut VisualTestContext, id: &'static str| {
            let at = w.debug_bounds(id);
            at.filter(|at| at.left() >= split.left())
        };
        let (search, forward) = (there(w, "search"), there(w, "forward"));
        assert!(there(w, "sort").is_some(), "{width}: Sort stays");
        let offered = w.update(|_, c| !pane.read(c).toolbar_shortcuts);
        assert_eq!(search.is_none(), offered, "{width}");
        assert!(
            search.is_some() || forward.is_none(),
            "{width}: Forward goes first"
        );
        if let Some(search) = search {
            assert!(search.right() <= split.right(), "{width}");
        }
        seen[usize::from(search.is_some()) + usize::from(forward.is_some())] += 1;
    }
    assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
    // The menu's are for the pane in use.
    w.simulate_resize(size(px(620.), px(700.)));
    for _ in 0..2 {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.toolbar_shortcuts = true;
            s.dispatch(Cmd::Menu, win, c);
            let choices = menu_choices(s);
            assert!(choices.iter().any(|(_, cmd)| matches!(cmd, Cmd::Search)));
            s.dispatch(Cmd::Search, win, c);
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(pane.read(c).surface, Some(Surface::Search)));
        assert!(browser.read(c).surface.is_none());
    });
    w.simulate_input("a.t");
    w.update(|_, c| assert_eq!(pane.read(c).here().query, "a.t"));
}

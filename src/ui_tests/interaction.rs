use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, px, size};
#[skaera::test]
fn quit_shortcut_keeps_active_operations_open(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    window.update(|_, c| browser.update(c, |s, _| s.busy = true));
    window.simulate_keystrokes("ctrl-q");
    window.update(|_, c| {
        assert!(matches!(browser.read(c).surface, Some(Surface::CloseBusy)));
    });
}
/// Ctrl+Q closes from wherever the keyboard is.
#[skaera::test]
fn ctrl_q_closes_from_a_field_a_menu_or_a_dialog(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for (what, from) in [
        ("search", Cmd::Search),
        ("location", Cmd::Location),
        ("a dialog", Cmd::NewFolder),
        ("Settings", Cmd::Settings),
    ] {
        let (browser, window) =
            cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
        let before = window.cx.windows().len();
        window.update(|w, c| browser.update(c, |s, c| s.dispatch(from, w, c)));
        window.run_until_parked();
        window.simulate_keystrokes("a ctrl-q");
        assert_eq!(window.cx.windows().len(), before - 1, "{what}");
    }
}
#[skaera::test]
fn modal_shortcuts_and_virtual_layout(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    super::browser::write_ordered(dir.path(), &["a.txt", "b.txt"], b"text");
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    window.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::NewFolder, w, c)));
    // Ctrl+W waits while a dialog is open.
    window.simulate_keystrokes("ctrl-w");
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::NewFolder)));
    });
    window.simulate_input("a");
    window.simulate_keystrokes("escape");
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(s.here().query.is_empty());
        assert!(s.surface.is_none());
    });
    super::browser::until(window, |w| w.debug_bounds("entry-b.txt").is_some());
    for touch in [false, true] {
        window.update(|_, c| {
            browser.update(c, |s, c| {
                // The resting layout: items don't glide between widths.
                s.animations = false;
                s.touch = touch;
                c.notify()
            })
        });
        for width in [320., 390., 600., 768., 1024., 1440.] {
            let handle = window.cx.windows()[0];
            window
                .cx
                .simulate_window_resize(handle, size(px(width), px(640.)));
            window.run_until_parked();
            // At phone width, the page's back button and the tabs below.
            let phone = width < 600.;
            let back = window
                .debug_bounds(if phone { "page-back" } else { "back" })
                .expect("back control painted");
            // The header's last control: Sort (the main menu is the
            // sidebar's, or the places page's at phone width).
            let actions = window
                .debug_bounds("sort")
                .expect("the header's sort control painted");
            assert!(back.size.height >= px(if touch { 48. } else { 32. }));
            assert!(back.right() <= actions.left() && actions.right() <= px(width));
            let drag = window
                .debug_bounds(if phone { "phone-drag" } else { "main-drag" })
                .unwrap();
            // Room to drag the window by, clear of the controls.
            assert!(drag.size.width >= px(8.));
            assert!(drag.right() <= actions.left() || drag.left() >= actions.right());
            if phone {
                let tabs = window.debug_bounds("tab-bar").expect("tabs at phone width");
                let height = window.update(|win, _| win.viewport_size().height);
                // Floating over the page's foot.
                assert!(tabs.bottom() < height && tabs.bottom() > height - px(40.));
            } else {
                assert!(window.debug_bounds("tab-bar").is_none());
            }
            let first = window.debug_bounds("entry-a.txt").unwrap();
            let second = window.debug_bounds("entry-b.txt").unwrap();

            // Tiles are drawn at the default zoom (design::BASE_ZOOM), or a
            // little smaller on a phone, for two to fit across.
            let tile = crate::design::TILE * crate::design::BASE_ZOOM;
            let tile = tile * crate::design::tile_fit(width, tile);
            assert!((f32::from(first.size.width) - tile).abs() < 0.6);
            let left = if width >= 600. {
                crate::design::SIDEBAR_W
            } else {
                0.
            };
            let cols = crate::design::window_cols(width, tile);
            // The columns share out the room beside the sidebar, each tile
            // on a whole pixel.
            let step =
                (width - left - 2. * crate::design::MARGIN + crate::design::GAP) / cols as f32;
            let scale = window.update(|win, _| win.scale_factor());
            assert_eq!(
                (f32::from(first.left()) * scale).fract(),
                0.,
                "{first:?} at {width}"
            );
            if cols > 1 {
                assert_eq!(first.top(), second.top());
                assert!((f32::from(second.left() - first.left()) - step).abs() < 1.1);
            } else {
                assert_eq!(first.left(), second.left());
                assert!(second.top() > first.top());
            }
            if width >= 600. {
                let home = window.debug_bounds("home").unwrap();
                let trash = window.debug_bounds("trash").unwrap();
                assert_eq!(home.left(), trash.left());
                assert_eq!(home.size, trash.size);
            }
            window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::NewFolder, w, c)));
            window.run_until_parked();
            let cancel = window
                .debug_bounds("dialog-surface-cancel")
                .expect("cancel control painted");
            assert!(cancel.left() >= px(0.) && cancel.right() <= px(width));
            println!(
                "layout width={width} touch={touch} back={back:?} drag={drag:?} first={first:?} second={second:?} cancel={cancel:?}"
            );
            window.simulate_keystrokes("escape");
            window.update(|_, c| {
                assert_eq!(
                    browser.read(c).cols,
                    crate::design::cols(width, width >= 600., tile)
                )
            });
        }
    }
}
#[skaera::test]
fn window_keys_work_at_phone_width(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    super::browser::write_ordered(dir.path(), &["a.txt"], b"text");
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let handle = window.cx.windows()[0];
    window
        .cx
        .simulate_window_resize(handle, size(px(390.), px(800.)));
    window.run_until_parked();
    // On the Browse list a phone-width window starts on, then in a folder.
    for in_folder in [false, true] {
        window.update(|w, c| {
            browser.update(c, |s, c| {
                s.busy = true;
                s.surface = None;
                if in_folder {
                    s.dispatch(Cmd::Go(s.here().path.clone()), w, c);
                }
            })
        });
        window.run_until_parked();
        window.update(|w, c| assert!(browser.read(c).phone_layout(w.viewport_size().width.into())));
        for keys in ["ctrl-q", "ctrl-w"] {
            window.update(|_, c| browser.update(c, |s, _| s.surface = None));
            window.simulate_keystrokes(keys);
            window.update(|_, c| {
                assert!(
                    matches!(browser.read(c).surface, Some(Surface::CloseBusy)),
                    "{keys} in folder: {in_folder}"
                );
            });
        }
    }
}
#[skaera::test]
fn closing_mid_operation_asks_and_can_stop_it_or_wait_for_it(cx: &mut TestAppContext) {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let dir = tempfile::tempdir().unwrap();
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let cancel = Arc::new(AtomicBool::new(false));
    // A copy under way.
    window.update(|_, c| {
        browser.update(c, |s, _| {
            s.operations.push(crate::Job {
                id: 1,
                title: "Copying 3 items".into(),
                progress: Default::default(),
                cancel: cancel.clone(),
                visible: true,
                subject: None,
            });
            s.busy = true;
        })
    });
    let windows = |window: &mut skaera::VisualTestContext| window.cx.windows().len();
    // Closing asks, and the window stays.
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::CloseWindow, w, c)));
    window.run_until_parked();
    window.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::CloseBusy))));
    // Side by side, in one row, each whole.
    let buttons = |window: &mut skaera::VisualTestContext| {
        ["dismiss", "stop-and-close", "close-when-done"]
            .iter()
            .map(|id| window.debug_bounds(id).unwrap_or_else(|| panic!("{id}")))
            .collect::<Vec<_>>()
    };
    let row = buttons(window);
    // Reaching both edges: as far in from the dialog's left as from its
    // right.
    let dialog = window.debug_bounds("dialog-surface").unwrap();
    let (left, right) = (
        row[0].left() - dialog.left(),
        dialog.right() - row[2].right(),
    );
    assert!(
        (left - right).abs() < px(1.),
        "{left:?} on the left, {right:?} on the right"
    );
    for pair in row.windows(2) {
        assert_eq!(pair[0].top(), pair[1].top());
        assert!(pair[0].right() <= pair[1].left());
    }
    // Too narrow a window for that: stacked, still all one width.
    let handle = window.cx.windows()[0];
    window
        .cx
        .simulate_window_resize(handle, size(px(390.), px(800.)));
    window.run_until_parked();
    let stack = buttons(window);
    for pair in stack.windows(2) {
        assert!((pair[0].size.width - pair[1].size.width).abs() < px(1.));
        assert_eq!(pair[0].left(), pair[1].left());
        assert!(pair[0].bottom() <= pair[1].top());
    }
    assert_eq!(windows(window), 1);
    // Stop and close: the copy is told to stop, and the window waits for it.
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::StopAndClose, w, c)));
    window.run_until_parked();
    assert!(cancel.load(Ordering::Acquire));
    assert_eq!(windows(window), 1);
    window.update(|_, c| assert!(browser.read(c).logout_hold.is_some()));
    // Once it has stopped, the window closes.
    window.update(|_, c| {
        browser.update(c, |s, c| {
            s.operations.clear();
            s.busy = false;
            c.notify();
        })
    });
    window.run_until_parked();
    assert_eq!(windows(window), 0);
}
#[skaera::test]
fn close_when_done_waits_for_the_operation(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    window.update(|_, c| browser.update(c, |s, _| s.busy = true));
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::CloseWindow, w, c)));
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::CloseWhenDone, w, c)));
    window.run_until_parked();
    // Still going: the window stays, the dialog gone.
    assert_eq!(window.cx.windows().len(), 1);
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(s.close_when_done && !matches!(s.surface, Some(Surface::CloseBusy)));
        assert!(s.logout_hold.is_some(), "logout waits while it runs");
    });
    window.update(|_, c| {
        browser.update(c, |s, c| {
            s.busy = false;
            c.notify();
        })
    });
    window.run_until_parked();
    assert_eq!(window.cx.windows().len(), 0);
}
#[skaera::test]
fn undo_with_nothing_left_to_undo_says_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    // A rename from an earlier session whose item has since gone.
    let a = dir.path().join("a");
    std::fs::write(&a, b"x").unwrap();
    let ino = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&a).unwrap());
    let (result, steps) = crate::undo::capture(|| {
        crate::operations::rename(dir.path(), "a".as_ref(), ino, "b".as_ref())
    });
    result.unwrap();
    std::fs::remove_file(dir.path().join("b")).unwrap();
    window.update(|_, c| browser.update(c, |s, _| crate::undo::remember(&s.undo_history, steps)));
    window.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Undo, w, c)));
    for _ in 0..10 {
        window
            .cx
            .executor()
            .advance_clock(std::time::Duration::from_millis(100));
        window.run_until_parked();
    }
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(s.operations.is_empty(), "the undo finished");
        assert_eq!(
            s.operation_message(c),
            None,
            "nothing happened, nothing said"
        );
    });
}
#[skaera::test]
fn a_new_window_has_nothing_to_undo(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (browser, window) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(!crate::undo::can_undo(&s.undo_history));
        assert!(!crate::undo::can_redo(&s.undo_history));
    });
    window.simulate_keystrokes("ctrl-z");
    window.run_until_parked();
    window.update(|_, c| {
        let s = browser.read(c);
        assert!(s.operations.is_empty());
        assert_eq!(s.operation_message(c), None);
    });
}

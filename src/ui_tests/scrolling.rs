//! Scrolling and scrollbars.
use super::browser::*;
use crate::{Browser, Cmd};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn rubber_band_scrolls_past_viewport_and_releases_outside(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..120 {
        fs::write(root.path().join(format!("item{i}")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-item0").is_some());
    let item = w.debug_bounds("entry-item0").unwrap();
    let area = w.update(|_, c| {
        browser
            .read(c)
            .here()
            .scroll
            .0
            .borrow()
            .base_handle
            .bounds()
    });
    let start = point(item.center().x, item.bottom() + px(4.));
    let outside = point(start.x, area.bottom() + px(80.));
    let mut clock = TestClock::freeze();
    w.simulate_mouse_down(start, MouseButton::Left, Default::default());
    w.simulate_mouse_move(outside, MouseButton::Left, Default::default());
    clock.advance(30);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.here().scroll.0.borrow().base_handle.offset().y < px(0.));
        assert!(!s.here().selected.is_empty());
    });
    w.simulate_mouse_up(outside, MouseButton::Left, Default::default());
    w.update(|_, c| assert!(browser.read(c).band.is_none()));
}
#[skaera::test]
fn panels_ease_wheel_scrolling_like_the_file_view(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    // Short enough that Settings has to scroll.
    w.cx.simulate_window_resize(handle, skaera::size(px(420.), px(330.)));
    let mut clock = TestClock::freeze();
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Settings, win, c)));
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let area = w.debug_bounds("settings-content").unwrap();
    let offset = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.read(c).dialog_scroll.handle.offset().y)
    };
    w.update(|_, c| assert!(browser.read(c).dialog_scroll.handle.max_offset().height > px(40.)));
    // A mouse wheel step starts moving at once, then eases the rest in.
    w.simulate_event(ScrollWheelEvent {
        position: area.center(),
        delta: ScrollDelta::Lines(point(0., -1.)),
        ..Default::default()
    });
    let first = offset(w);
    assert!(first < px(0.), "the first frame moves");
    clock.advance(16);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let eased = offset(w);
    assert!(
        eased < first,
        "later frames keep moving: {first:?} -> {eased:?}"
    );
    for _ in 0..30 {
        clock.advance(16);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    let settled = offset(w);
    // A notch's travel (a line of the panel's own text, as Skaera's
    // scrolling measures it), eased in rather than jumped.
    let line = w.update(|win, _| win.line_height());
    assert!(
        settled < first && -settled <= line,
        "{settled:?} vs {line:?}"
    );
    clock.advance(100);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(offset(w), settled, "the motion settles");
    // Touchpad deltas are already smooth and apply as they arrive.
    w.simulate_event(ScrollWheelEvent {
        position: area.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(10.))),
        ..Default::default()
    });
    assert_eq!(offset(w), settled + px(10.));
    // The file view behind the dialog does not scroll with it.
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().scroll.0.borrow().base_handle.offset().y, px(0.));
    });
}
#[skaera::test]
fn empty_listing_clears_scroll_geometry_and_wheel_momentum(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px};
    let root = tempfile::tempdir().unwrap();
    for n in 0..120 {
        fs::write(root.path().join(format!("row-{n}")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-row-0").is_some());
    let position = w.debug_bounds("directory-content").unwrap().center();
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-250.))),
        ..Default::default()
    });
    w.update(|_, c| {
        browser.update(c, |s, c| {
            assert!(s.here().scroll.0.borrow().base_handle.offset().y < px(0.));
            s.reconciling = true;
            s.receive(s.epoch, crate::ResultMsg::Done(Ok(Vec::new())), c);
            assert_eq!(s.here().scroll.0.borrow().base_handle.offset().y, px(0.));
            assert_eq!(
                s.here().scroll.0.borrow().base_handle.max_offset().height,
                px(0.)
            );
        })
    });
    w.run_until_parked();
    w.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-250.))),
        ..Default::default()
    });
    w.update(|_, c| {
        assert_eq!(
            browser
                .read(c)
                .here()
                .scroll
                .0
                .borrow()
                .base_handle
                .offset()
                .y,
            px(0.)
        )
    });
}
#[skaera::test]
fn wheel_and_reconciliation_preserve_view(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px};
    let dir = tempfile::tempdir().unwrap();
    for i in 0..120 {
        fs::write(dir.path().join(format!("row-{i}")), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-row-0").is_some());
    let position = w.debug_bounds("entry-row-0").unwrap().center();
    let off = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            browser
                .read(c)
                .here()
                .scroll
                .0
                .borrow()
                .base_handle
                .offset()
                .y
        })
    };
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-24.))),
        ..Default::default()
    });
    assert_eq!(off(w), px(-24.));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.reconcile(false);
            assert_eq!(s.order.len(), 120);
            assert_ne!(s.status, "Loading…");
        })
    });
    let mut clock = TestClock::freeze();
    w.simulate_event(ScrollWheelEvent {
        position,
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });
    let first = off(w);
    assert!(first < px(-24.));
    clock.advance(25);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!(
        off(w) < first,
        "wheel easing continues smoothly after input"
    );
    assert!(w.debug_bounds("page-view-top-shadow").is_some());
}
#[skaera::test]
fn back_recovers_scrolled_folder_and_focus(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..200 {
        fs::create_dir(root.path().join(format!("folder-{i:03}"))).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 200));
    w.simulate_keystrokes("end");
    w.run_until_parked();
    let offset = w.update(|_, c| {
        browser
            .read(c)
            .here()
            .scroll
            .0
            .borrow()
            .base_handle
            .offset()
    });
    assert!(offset.y < skaera::px(0.));
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, c| browser.read(c).status == "This folder is empty")
    });
    w.simulate_keystrokes("alt-left");
    until(w, |w| {
        w.update(|_, c| {
            browser.read(c).entries.len() == 200 && browser.read(c).here().restore_offset.is_none()
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        let tab = browser.read(c).here();
        assert_eq!(
            tab.focus.as_deref(),
            Some(std::ffi::OsStr::new("folder-199"))
        );
        assert_eq!(tab.scroll.0.borrow().base_handle.offset(), offset);
    });
}
#[skaera::test]
fn scrollbars_linger_and_take_the_wheel(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("file-scrollbar").is_some());
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 160));
    // Let the watcher's refresh of the files just written land first: a new
    // listing starts the bar afresh.
    w.cx.executor()
        .advance_clock(std::time::Duration::from_secs(3));
    w.run_until_parked();
    // The file view's bar (Skaera's) widens under the pointer, and stays a
    // while after the pointer leaves it.
    let track = w.debug_bounds("file-scrollbar").unwrap();
    let mut clock = super::browser::TestClock::freeze();
    w.simulate_mouse_move(track.center(), None, Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).file_bar.is_wide()));
    let away = point(track.left() - px(200.), track.center().y);
    w.simulate_mouse_move(away, None, Default::default());
    w.update(|_, c| assert!(!browser.read(c).file_bar.is_wide()));
    // Past the 800 ms it shows for after scrolling, inside its 1.5 s
    // linger.
    let frame = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    clock.advance(1000);
    frame(w);
    w.update(|_, c| assert!(browser.read(c).file_bar.opacity() > 0., "still showing"));
    clock.advance(1000);
    frame(w);
    clock.advance(1000);
    frame(w);
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).file_bar.opacity(),
            0.,
            "gone after its linger"
        )
    });
    drop(clock);
    // Settings' bar, in its gutter beside the list, takes the wheel for it,
    // on a page taller than a short window has room for.
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(800.), px(340.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
            super::settings::show_scrollable_settings_page(s, win, c);
        })
    });
    // The bar measures the list on the frame before it shows.
    until(w, |w| {
        w.update(|win, _| win.refresh());
        w.debug_bounds("overlay-scrollbar").is_some()
    });
    let bar = w.debug_bounds("overlay-scrollbar").unwrap();
    w.simulate_event(ScrollWheelEvent {
        position: bar.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    w.run_until_parked();
    w.update(|_, c| {
        assert!(
            browser.read(c).dialog_scroll.handle.offset().y < px(0.),
            "scrolled"
        )
    });
    // So does the wheel at the dialog's very edge, beside the bar.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.dialog_scroll.handle.set_offset(point(px(0.), px(0.)));
            c.notify();
        })
    });
    w.run_until_parked();
    let dialog = w.debug_bounds("settings").unwrap();
    w.simulate_event(ScrollWheelEvent {
        position: point(dialog.right() - px(2.), dialog.center().y),
        delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
    w.run_until_parked();
    w.update(|_, c| {
        assert!(
            browser.read(c).dialog_scroll.handle.offset().y < px(0.),
            "edge scrolled"
        )
    });
}
#[skaera::test]
fn the_scrollbar_strip_leaves_the_tiles_beside_it_clickable(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    // The resting layout at each width: items don't glide between them.
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    // At any width, the strip that takes the pointer is the thumb and a
    // little either side of it, and never lies over a tile.
    for width in (700..1100).step_by(13) {
        w.cx.simulate_window_resize(handle, skaera::size(px(width as f32), px(700.)));
        w.run_until_parked();
        until(w, |w| w.debug_bounds("file-scrollbar").is_some());
        let strip = w.debug_bounds("file-scrollbar").unwrap();
        assert_eq!(
            strip.size.width,
            px(skaera::widgets::collections::scrollbar::HIT_WIDTH)
        );
        let names: Vec<String> = w.update(|_, c| {
            browser
                .read(c)
                .entries
                .iter()
                .map(|e| e.name.to_string_lossy().into_owned())
                .collect()
        });
        for name in names {
            if let Some(tile) = w.debug_bounds(format!("entry-{name}").leak())
                && tile.top() < strip.bottom()
                && tile.bottom() > strip.top()
            {
                assert!(
                    tile.right() <= strip.left(),
                    "{name} at {tile:?} under the strip {strip:?}, {width} wide"
                );
            }
        }
    }
}
#[skaera::test]
fn list_scrollbar_track_matches_the_rows(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::View, win, c)
        })
    });
    until(w, |w| {
        w.debug_bounds("list-header").is_some() && w.debug_bounds("file-scrollbar").is_some()
    });
    // The track runs from the rows' top to their bottom, inset the same at each
    // end, so the thumb reaches the end when the list does.
    let inset = px(skaera::widgets::collections::scrollbar::TRACK_INSET);
    let track = w.debug_bounds("file-scrollbar").unwrap();
    let rows = w.update(|_, c| {
        browser
            .read(c)
            .here()
            .scroll
            .0
            .borrow()
            .base_handle
            .bounds()
    });
    assert!(
        (track.top() - (rows.top() + inset)).abs() < px(1.),
        "{track:?} {rows:?}"
    );
    assert!(
        (track.bottom() - (rows.bottom() - inset)).abs() < px(1.),
        "{track:?} {rows:?}"
    );
}

/// However far down the keyboard goes, the focused file has room for its
/// ring above the window's foot, and coming back up, below the header.
#[skaera::test]
fn the_focus_ring_has_room_as_the_keyboard_scrolls(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..60 {
        fs::write(root.path().join(format!("f-{i:02}")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-f-00").is_some());
    for list in [false, true] {
        w.update(|_, c| {
            c.set_animations_enabled(false);
            browser.update(c, |s, c| {
                s.animations = false;
                s.here_mut().list = list;
                c.notify();
            })
        });
        w.run_until_parked();
        w.simulate_keystrokes("home");
        let mut keys = vec!["down"; 70];
        keys.push("end");
        keys.extend(["up"; 70]);
        for key in keys {
            w.simulate_keystrokes(key);
            w.run_until_parked();
            let (name, view) = w.update(|_, c| {
                let s = browser.read(c);
                let scroll = s.here().scroll.0.borrow().base_handle.clone();
                let name = s.here().focus.clone().expect("a file is focused");
                (name.into_string().unwrap(), scroll.bounds())
            });
            let selector: &'static str = format!("entry-{name}").leak();
            let file = w.debug_bounds(selector).expect("in view");
            assert!(
                file.bottom() + skaera::px(skaera::widgets::focus::REACH) <= view.bottom(),
                "{name}, list {list}, {key}: {file:?} in {view:?}"
            );
            let first = f32::from(file.top() - view.top());
            assert!(first >= 0., "{name}, list {list}, {key}: {first}");
        }
    }
}

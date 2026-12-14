//! List view, sorting and zoom.
use super::browser::*;
use crate::{Browser, Cmd};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn startup_uses_requested_sort_in_one_scan(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("small.txt"), b"x").unwrap();
    fs::write(root.path().join("large.txt"), b"longer").unwrap();
    let order = crate::preferences::SortOrder {
        key: crate::sorting::Sort::Size,
        reversed: false,
    };
    let initial = crate::jobs::InitialScan::sorted(root.path(), order);
    let epoch = initial.epoch;
    let (browser, w) =
        cx.add_window_view(|w, c| Browser::with_scan(root.path().into(), initial, w, c));
    until(w, |w| w.debug_bounds("entry-large.txt").is_some());
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.epoch, epoch);
        assert_eq!(s.here().sort, order.key);
        assert_eq!(s.entries[s.order[0]].name, "large.txt");
        assert_eq!(s.entries[s.order[1]].name, "small.txt");
    });
}
#[skaera::test]
fn grid_zoom_changes_tile_size_and_persists(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point};
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.settings_path = Some(prefs.path().join("settings"))
        })
    });
    until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let size = |w: &mut VisualTestContext| w.debug_bounds("entry-a.txt").unwrap().size.width;
    let standard = size(w);
    w.simulate_keystrokes("ctrl-=");
    w.run_until_parked();
    assert_eq!(size(w), standard * 1.25);
    assert!(
        fs::read_to_string(prefs.path().join("settings"))
            .unwrap()
            .contains("grid_zoom=125")
    );
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).operation_message(c).as_deref(),
            Some("Zoom 125%")
        )
    });
    // Ctrl+scroll down shrinks, one level per notch.
    let at = w.debug_bounds("directory-content").unwrap().center();
    w.simulate_event(ScrollWheelEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0., -1.)),
        modifiers: skaera::Modifiers::control(),
        ..Default::default()
    });
    w.run_until_parked();
    assert_eq!(size(w), standard);
    w.simulate_event(ScrollWheelEvent {
        position: at,
        delta: ScrollDelta::Lines(point(0., -1.)),
        modifiers: skaera::Modifiers::control(),
        ..Default::default()
    });
    w.run_until_parked();
    assert_eq!(size(w), standard * 0.75);
    w.simulate_keystrokes("ctrl-0");
    w.run_until_parked();
    assert_eq!(size(w), standard);
}
#[skaera::test]
fn list_view_columns_align_and_sort(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    // Name, size and reversed size orders all differ.
    fs::write(root.path().join("a.bin"), vec![0; 3000]).unwrap();
    fs::write(root.path().join("b.txt"), b"x").unwrap();
    fs::write(root.path().join("c.dat"), vec![0; 5000]).unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    w.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(1000.), px(600.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::View, win, c)
        })
    });
    until(w, |w| {
        w.debug_bounds("list-header").is_some() && w.debug_bounds("entry-c.dat").is_some()
    });
    // Header titles line up with the cells beneath them.
    for (title, cell) in [
        ("column-size", "list-size"),
        ("column-date", "list-date"),
        ("column-type", "list-type"),
    ] {
        let (title, cell) = (
            w.debug_bounds(title).unwrap(),
            w.debug_bounds(cell).unwrap(),
        );
        assert!(
            (title.right() - cell.right()).abs() < px(1.),
            "{title:?} {cell:?}"
        );
    }
    let order = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let s = browser.read(c);
            s.order
                .iter()
                .map(|&i| s.entries[i].name.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(order(w), ["folder", "a.bin", "b.txt", "c.dat"]);
    let size = w.debug_bounds("column-size").unwrap().center();
    // A press reaches what was under the pointer at the last hit test.
    w.simulate_mouse_move(size, None, skaera::Modifiers::default());
    w.run_until_parked();
    w.simulate_click(size, skaera::Modifiers::default());
    until(w, |w| order(w) == ["folder", "c.dat", "a.bin", "b.txt"]);
    w.update(|_, c| assert_eq!(browser.read(c).here().sort, crate::sorting::Sort::Size));
    w.simulate_click(size, skaera::Modifiers::default());
    until(w, |w| order(w) == ["folder", "b.txt", "a.bin", "c.dat"]);
    w.update(|_, c| assert!(browser.read(c).here().reversed));
    // Sizes read like GNOME; folders have none.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let find = |name: &str| s.entries.iter().find(|e| e.name == name).cloned().unwrap();
            let (folder, big) = (find("folder"), find("c.dat"));
            assert_eq!(s.row_meta(&folder).0, None);
            assert_eq!(s.row_meta(&big).0, Some(5000));
        })
    });
    // Narrow panes drop the optional columns but keep the type. (The resting
    // layout: the sidebar doesn't slide away meanwhile.)
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.cx.simulate_window_resize(window, skaera::size(px(560.), px(600.)));
    w.run_until_parked();
    assert!(w.debug_bounds("column-date").is_none());
    assert!(w.debug_bounds("column-size").is_some());
    w.cx.simulate_window_resize(window, skaera::size(px(400.), px(600.)));
    w.run_until_parked();
    assert!(w.debug_bounds("column-size").is_none());
    assert!(w.debug_bounds("column-type").is_some());
}
#[skaera::test]
fn sorting_and_hidden_files_animate_in_place(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["alpha.txt", "beta.txt", "gamma.txt", ".secret"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    fs::create_dir(root.path().join("folder")).unwrap();
    fs::write(root.path().join("folder/.inner"), b"x").unwrap();
    let settings = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 4));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.settings_path = Some(settings.path().join("settings"));
        })
    });
    // A new order moves the same items: they glide to their places.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::ReverseSort, win, c)));
    until(w, |w| w.update(|_, c| browser.read(c).reflow.is_some()));
    // Showing hidden files updates in place: the view isn't cleared.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.reflow = None;
            s.dispatch(Cmd::Hidden, win, c);
            assert_eq!(s.entries.len(), 4, "the view stays while it updates");
        })
    });
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 5));
    // Hiding them again folds the hidden item away.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Hidden, win, c)));
    until(w, |w| {
        w.update(|_, c| {
            let s = browser.read(c);
            s.removing.is_some() || s.entries.len() == 4
        })
    });
    w.update(|_, c| assert!(browser.read(c).entries.len() >= 4));
}
#[skaera::test]
fn the_view_follows_the_selection_into_a_new_sort(cx: &mut TestAppContext) {
    use std::ffi::OsString;
    let root = tempfile::tempdir().unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let settings = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 160));
    w.run_until_parked();
    // The first item, selected at the top.
    let first: OsString = "item-000.txt".into();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(settings.path().join("settings"));
            let inode = s.entries.iter().find(|e| e.name == first).unwrap().inode;
            s.here_mut().selected.insert(first.clone(), inode);
            s.here_mut().focus = Some(first.clone());
            c.notify();
        })
    });
    w.run_until_parked();
    // Reversed, it sorts to the end, and the view follows it there.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::ReverseSort, win, c)));
    until(w, |w| {
        w.update(|_, c| {
            let s = browser.read(c);
            !s.reconciling && s.visible_position(&first) == Some(159)
        })
    });
    w.run_until_parked();
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    let tile = w
        .debug_bounds("entry-item-000.txt")
        .expect("the selection is drawn in view");
    let view = w.debug_bounds("directory-content").unwrap();
    assert!(
        tile.top() >= view.top() && tile.bottom() <= view.bottom() + skaera::px(1.),
        "{tile:?} in {view:?}"
    );
}
#[skaera::test]
fn at_phone_width_the_sort_button_stays_still_from_folder_to_folder(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("a/b")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(390.), skaera::px(800.)));
    w.run_until_parked();
    let mut clock = super::browser::TestClock::freeze();
    let go = |w: &mut VisualTestContext, path: std::path::PathBuf| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = true;
                s.dispatch(Cmd::Go(path), win, c)
            })
        });
        w.run_until_parked();
    };
    // From Browse's list into a folder: the sort button comes in with it.
    go(w, root.path().join("a"));
    clock.advance(60);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.page_slide.is_some());
        assert!(s.sort_opacity(0.4) < 1.);
    });
    clock.advance(600);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // From that folder into another: it was there before and stays.
    go(w, root.path().join("a/b"));
    clock.advance(60);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.page_slide.is_some());
        assert_eq!(s.sort_opacity(0.4), 1.);
    });
    drop(clock);
}

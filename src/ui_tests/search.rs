//! Search and its results.
use super::browser::*;
use super::quick_text;
use crate::{Browser, Cmd, Surface};
use jellyfiche_core::selection::ItemIdentity;
use skaera::{TestAppContext, VisualTestContext, px, size};
use std::{fs, time::Duration};
#[skaera::test]
fn typing_searches_only_this_directory_and_ctrl_f_expands_scope(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("nested")).unwrap();
    fs::write(root.path().join("report-local.txt"), []).unwrap();
    fs::write(root.path().join("nested/report-deep.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-report-local.txt").is_some());
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("r e p");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Search)));
        assert!(!s.search_recursive);
        assert_eq!(s.search_hits.len(), 1);
        assert_eq!(
            s.search_hits[0].path,
            std::path::Path::new("report-local.txt")
        );
        assert!(s.search_task.is_none());
    });
    w.simulate_keystrokes("ctrl-f");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 2)
    });
    w.update(|_, c| assert!(browser.read(c).search_recursive));
    w.simulate_keystrokes("ctrl-l");
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Location))));
}
#[skaera::test]
fn mouse_history_navigation_leaves_search_from_the_editor(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, NavigationDirection};
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("child");
    fs::create_dir(&child).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-child").is_some());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(child.clone()), w, c)));
    for (direction, expected) in [
        (NavigationDirection::Back, root.path().to_owned()),
        (NavigationDirection::Forward, child.clone()),
    ] {
        w.simulate_keystrokes("ctrl-f");
        until(w, |w| w.debug_bounds("search-input").is_some());
        let point = w.debug_bounds("search-input").unwrap().center();
        w.simulate_mouse_down(
            point,
            MouseButton::Navigate(direction),
            Modifiers::default(),
        );
        w.simulate_mouse_up(
            point,
            MouseButton::Navigate(direction),
            Modifiers::default(),
        );
        w.update(|_, c| {
            let s = browser.read(c);
            assert_eq!(s.here().path, expected);
            assert!(s.surface.is_none());
            assert!(s.search_task.is_none());
            assert!(s.here().query.is_empty());
        });
    }
}
#[skaera::test]
fn clipboard_background_margin_and_search_button(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    w.update(|_, c| c.write_to_clipboard(skaera::ClipboardItem::new_string(String::new())));
    let bounds = w.debug_bounds("directory-content").unwrap();
    let margin = point(bounds.left() + px(1.), bounds.center().y);
    w.simulate_mouse_down(margin, MouseButton::Right, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(context_of(s), Some((None, 0)));
        assert!(!menu_choices(s).iter().any(|(_, c)| matches!(c, Cmd::Paste)));
    });
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        c.write_to_clipboard(skaera::ClipboardItem::new_string("exact text\r\n".into()))
    });
    w.simulate_mouse_down(margin, MouseButton::Right, Modifiers::default());
    w.update(|_, c| {
        assert!(
            menu_choices(browser.read(c))
                .iter()
                .any(|(_, c)| matches!(c, Cmd::Paste))
        )
    });
    // New folder, New file…, then Paste: the first Down lights the first.
    w.simulate_keystrokes("down down down");
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("Pasted text.txt").is_file())
    });
    assert_eq!(
        fs::read(root.path().join("Pasted text.txt")).unwrap(),
        b"exact text\r\n"
    );
    let image_bytes = include_bytes!("../../tests/fixtures/red.png").to_vec();
    w.update(|_, c| {
        c.write_to_clipboard(skaera::ClipboardItem::new_image(
            &skaera::Image::from_bytes(skaera::ImageFormat::Png, image_bytes.clone()),
        ))
    });
    w.simulate_keystrokes("ctrl-v");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("Pasted image.png").is_file())
    });
    assert_eq!(
        fs::read(root.path().join("Pasted image.png")).unwrap(),
        image_bytes
    );
    let search = w.debug_bounds("search").unwrap().center();
    w.simulate_click(search, Modifiers::default());
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
    w.simulate_click(search, Modifiers::default());
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn arrow_keys_select_like_search_except_in_selection_mode(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-c").is_some());
    let selected = |w: &mut VisualTestContext| {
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
    };
    w.update(|win, c| browser.update(c, |s, _| s.focus.focus(win)));
    w.simulate_keystrokes("right");
    assert_eq!(selected(w), ["a"], "the first arrow goes to the first item");
    w.simulate_keystrokes("right right");
    assert_eq!(selected(w), ["c"], "the selection moves with the focus");
    w.simulate_keystrokes("shift-left");
    assert_eq!(selected(w), ["b", "c"], "Shift still extends");
    w.simulate_keystrokes("home");
    assert_eq!(selected(w), ["a"]);
}
#[skaera::test]
fn typeahead_reaches_rename_without_activating_the_file(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("test.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-test.txt").is_some());
    w.simulate_keystrokes("right ctrl-m");
    w.run_until_parked();
    // The menu has the keys once it's open: typing goes to its Rename.
    w.simulate_keystrokes("r e n");
    w.update(|_, c| {
        assert!(context_of(browser.read(c)).is_some());
    });
    assert_eq!(
        w.a11y_focused()
            .and_then(|node| node.label().map(str::to_owned)),
        Some("Rename".to_owned())
    );
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        assert!(matches!(&browser.read(c).surface,Some(Surface::Rename(e)) if e.name=="test.txt"))
    });
}
#[skaera::test]
fn editing_search_restores_matches_and_keeps_directory_order(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["Report10", "Report2", "Review", "Other"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 4));
    w.simulate_keystrokes("ctrl-f");
    for (input, expected) in [
        ("r e", vec!["Report2", "Report10", "Review"]),
        ("p", vec!["Report2", "Report10"]),
        ("backspace", vec!["Report2", "Report10", "Review"]),
        ("ctrl-a o t h e r", vec!["Other"]),
        (
            "ctrl-a backspace",
            vec!["Other", "Report2", "Report10", "Review"],
        ),
    ] {
        w.simulate_keystrokes(input);
        w.update(|_, c| {
            let s = browser.read(c);
            assert_eq!(
                s.order
                    .iter()
                    .map(|&i| s.entries[i].name.to_str().unwrap())
                    .collect::<Vec<_>>(),
                expected
            );
        });
    }
}
#[skaera::test]
fn search_results_select_by_click_range_and_drag(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..6 {
        fs::write(root.path().join(format!("report-{i}.txt")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f r e p");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| w.debug_bounds("search-hit-5").is_some());
    let chosen = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).search_selected.len());
    let click = |w: &mut VisualTestContext, pos: usize, modifiers: Modifiers| {
        let at = w
            .debug_bounds(format!("search-hit-{pos}").leak())
            .unwrap()
            .center();
        w.simulate_mouse_move(at, None, modifiers);
        w.simulate_mouse_down(at, MouseButton::Left, modifiers);
        w.simulate_mouse_up(at, MouseButton::Left, modifiers);
        w.run_until_parked();
    };
    // Ctrl adds a result and takes it away again.
    click(w, 1, Modifiers::control());
    click(w, 3, Modifiers::control());
    assert_eq!(chosen(w), 2);
    click(w, 3, Modifiers::control());
    assert_eq!(chosen(w), 1);
    // Shift chooses from the last one clicked (3) to this one.
    click(w, 0, Modifiers::shift());
    assert_eq!(chosen(w), 4, "results 0 to 3");
    // A drag from the empty space below chooses what it passes over, drawn
    // from where it was pressed.
    let first = w.debug_bounds("search-hit-0").unwrap();
    let third = w.debug_bounds("search-hit-2").unwrap();
    let down = point(first.left() + px(4.), first.bottom() + px(20.));
    w.simulate_mouse_move(down, None, Modifiers::default());
    w.simulate_mouse_down(down, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(third.center(), MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    let band = w
        .debug_bounds("search-directory-band")
        .expect("the band shows over results");
    assert_eq!(band.bottom_left(), down, "drawn from the press");
    assert_eq!(chosen(w), 3, "results 0 to 2, the drag starting afresh");
    // Past the right side it reaches the pane's edge, not the scrollbar's.
    let content = w.debug_bounds("directory-content").unwrap();
    w.simulate_mouse_move(
        point(content.right() + px(80.), first.center().y),
        MouseButton::Left,
        Modifiers::default(),
    );
    w.run_until_parked();
    let band = w.debug_bounds("search-directory-band").unwrap();
    assert_eq!(band.right(), content.right(), "{band:?} in {content:?}");
    w.simulate_mouse_up(first.center(), MouseButton::Left, Modifiers::default());
}
/// Dragging one of several chosen results carries them all, from their
/// own folders under the one searched; dropped on a folder, they move there.
#[skaera::test]
fn dragging_chosen_results_drags_them_all(cx: &mut TestAppContext) {
    use super::drag::{drag_from, dragged};
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    for folder in ["x", "y", "repository"] {
        fs::create_dir(root.path().join(folder)).unwrap();
    }
    fs::write(root.path().join("x/report-1.txt"), b"1").unwrap();
    fs::write(root.path().join("y/report-2.txt"), b"2").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f r e p");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| w.debug_bounds("search-hit-2").is_some());
    let at = |w: &mut VisualTestContext, name: &str| {
        let pos = w.update(|_, c| {
            browser
                .read(c)
                .search_hits
                .iter()
                .position(|h| h.path.ends_with(name))
                .unwrap()
        });
        w.debug_bounds(format!("search-hit-{pos}").leak())
            .unwrap()
            .center()
    };
    for name in ["report-1.txt", "report-2.txt"] {
        let point = at(w, name);
        w.simulate_mouse_move(point, None, Modifiers::control());
        w.simulate_mouse_down(point, MouseButton::Left, Modifiers::control());
        w.simulate_mouse_up(point, MouseButton::Left, Modifiers::control());
        w.run_until_parked();
    }
    let from = at(w, "report-1.txt");
    drag_from(w, from);
    assert_eq!(
        dragged(w, &browser),
        (
            root.path().to_owned(),
            vec!["x/report-1.txt".into(), "y/report-2.txt".into()]
        )
    );
    // Dropped on the folder among the results, as its drop handler sends it.
    let (paths, target) = w.update(|_, c| {
        let s = browser.read(c);
        let drag = s.drag_files.clone().unwrap();
        let paths: Vec<_> = drag
            .sources
            .iter()
            .map(|(n, _)| drag.parent.join(n))
            .collect();
        let hit = s
            .search_hits
            .iter()
            .find(|h| h.path.ends_with("repository"))
            .unwrap();
        let target = crate::Entry {
            name: hit.path.clone().into_os_string(),
            inode: hit.inode,
            directory: true,
            link: false,
            version: None,
        };
        (paths, target)
    });
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::ImportFiles(paths, Some(target)), win, c)
        })
    });
    let moved = root.path().join("repository");
    until(w, |_| {
        moved.join("report-1.txt").exists() && moved.join("report-2.txt").exists()
    });
    assert!(!root.path().join("x/report-1.txt").exists());
    assert!(!root.path().join("y/report-2.txt").exists());
}
#[skaera::test]
fn search_results_have_a_menu_and_open_their_location(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent};
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("a/b");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("report.txt"), []).unwrap();
    fs::write(folder.join("other.txt"), []).unwrap();
    fs::write(folder.join("rest.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f r e p");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| w.debug_bounds("search-hit-0").is_some());
    let point = w.debug_bounds("search-hit-0").unwrap().center();
    w.simulate_mouse_move(point, None, skaera::Modifiers::default());
    w.run_until_parked();
    w.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: point,
        ..Default::default()
    });
    w.run_until_parked();
    // The search stays open under its menu.
    let hit = w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Search)));
        assert_eq!(s.result_index, Some(0));
        s.search_hits[0].clone()
    });
    // Choosing leaves the search open.
    let path = folder.join("report.txt");
    choose(&browser, w, "Copy");
    w.update(|_, c| {
        assert!(matches!(browser.read(c).surface, Some(Surface::Search)));
        assert!(c.read_from_clipboard().is_some());
    });
    // Open with… asks for an app and leaves the search as it was: it
    // doesn't close it into the folder, as Open item location does.
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    w.simulate_mouse_down(point, MouseButton::Right, Default::default());
    w.simulate_mouse_up(point, MouseButton::Right, Default::default());
    w.run_until_parked();
    choose(&browser, w, "Open with");
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.test_launches.as_deref().unwrap(), &[(path.clone(), true)]);
        assert!(matches!(s.surface, Some(Surface::Search)));
        assert_eq!(s.here().path, root.path());
        assert_eq!(s.search_hits.len(), 1);
    });
    let choices = w.update(|_, c| browser.read(c).search_choices(&hit));
    let names: Vec<_> = choices.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[0], "Open item location");
    assert!(names.contains(&"Move to Trash"));
    assert!(!names.contains(&"Rename"));
    let open_location = choices
        .into_iter()
        .find(|(n, _)| n == "Open item location")
        .unwrap()
        .1;
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(open_location, win, c)));
    until(w, |w| w.debug_bounds("entry-report.txt").is_some());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.surface.is_none());
        assert_eq!(s.here().path, folder);
        assert_eq!(
            s.here().focus.as_deref(),
            Some(std::ffi::OsStr::new("report.txt"))
        );
        assert_eq!(s.here().selected.len(), 1);
        assert!(
            s.here()
                .selected
                .contains_key(std::ffi::OsStr::new("report.txt"))
        );
    });
}
#[skaera::test]
fn search_results_move_left_and_right(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["note-a.txt", "note-b.txt", "note-c.txt"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1000.), skaera::px(600.)));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 3)
    });
    let index = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).result_index);
    // In the field, Left edits the text; Down moves into the results.
    w.simulate_keystrokes("left");
    assert_eq!(index(w), None);
    w.simulate_keystrokes("down");
    assert_eq!(index(w), Some(0));
    w.simulate_keystrokes("right");
    assert_eq!(index(w), Some(1));
    w.simulate_keystrokes("right right");
    assert_eq!(index(w), Some(2), "stops at the last result");
    w.simulate_keystrokes("left");
    assert_eq!(index(w), Some(1));
    w.simulate_keystrokes("home");
    assert_eq!(index(w), Some(0));
    w.simulate_keystrokes("end");
    assert_eq!(index(w), Some(2));
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
}
#[skaera::test]
fn quick_look_from_search_steps_results_and_returns_to_them(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("deep")).unwrap();
    fs::write(root.path().join("note-a.txt"), "alpha").unwrap();
    fs::write(root.path().join("deep/note-b.txt"), "beta").unwrap();
    fs::write(root.path().join("other.txt"), "other").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 2)
    });
    w.simulate_keystrokes("down");
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let hit = s.search_hits[0].clone();
            let path = root.path().join(&hit.path);
            s.search_selected
                .pick_only(Some(ItemIdentity::new(path, hit.inode)));
        })
    });
    w.simulate_keystrokes("space");
    w.run_until_parked();
    let shown = |w: &mut VisualTestContext| {
        w.update(|_, c| match &browser.read(c).surface {
            Some(Surface::QuickLook(e)) => Some(e.name.to_string_lossy().into_owned()),
            _ => None,
        })
    };
    assert_eq!(shown(w).as_deref(), Some("note-a.txt"));
    until(w, |w| w.update(|_, c| quick_text(&browser, c).is_some()));
    // Right steps to the next result, even in another folder.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(shown(w).as_deref(), Some("deep/note-b.txt"));
    until(w, |w| {
        w.update(|_, c| quick_text(&browser, c).as_deref() == Some("beta"))
    });
    // Closing brings the search back on the last result viewed.
    w.simulate_keystrokes("space");
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Search)))
    });
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.search_text, "note");
        assert_eq!(s.search_hits.len(), 2);
        assert_eq!(s.result_index, Some(1));
        // It's the one chosen now, for what's done next.
        let chosen: Vec<_> = s.search_selected.keys().collect();
        assert_eq!(chosen, [&root.path().join("deep/note-b.txt")]);
    });
}
#[skaera::test]
fn recursive_search_opens_nested_match(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("a/b");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("report.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    w.simulate_keystrokes("ctrl-f r e p");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| w.debug_bounds("search-hit-0").is_some());
    let point = w.debug_bounds("search-hit-0").unwrap().center();
    w.simulate_mouse_move(point, None, skaera::Modifiers::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        let key = folder.join("report.txt").into_os_string();
        assert_eq!(s.hovered.as_ref(), Some(&key));
        assert_eq!(s.tile_colour(&key), crate::design::FILE_HOVER());
    });
    assert!(w.debug_bounds("page-view-top-shadow").is_none());
    w.simulate_mouse_move(
        skaera::point(skaera::px(0.), skaera::px(0.)),
        None,
        skaera::Modifiers::default(),
    );
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).hovered.is_none()));
    w.simulate_click(point, skaera::Modifiers::default());
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).test_launches.as_deref().unwrap(),
            &[(folder.join("report.txt"), false)]
        )
    });
}
#[skaera::test]
fn search_reveal_animates_open_and_close_and_settles(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let mut clock = TestClock::freeze();
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    clock.advance(70);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let reveal_height = w.debug_bounds("search-controls").unwrap().size.height;
    assert!(reveal_height > skaera::px(0.) && reveal_height < skaera::px(56.));
    w.update(|_, c| {
        let mut slide = browser.read(c).search_slide;
        let room = slide.sample().0;
        assert!(room > 0. && room < 1.);
    });
    clock.advance(600);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(
        w.debug_bounds("search-controls").unwrap().size.height,
        skaera::px(56.)
    );
    w.simulate_keystrokes("ctrl-f");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.run_until_parked();
    assert!(w.debug_bounds("search-controls").is_some());
    clock.advance(600);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!(w.debug_bounds("search-controls").is_none());
}
#[skaera::test]
fn search_toggle_refocus_and_file_activation(cx: &mut TestAppContext) {
    use skaera::{Focusable, Modifiers};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("needle.txt"), b"text").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-needle.txt").is_some());
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    assert!(w.debug_bounds("end-search").is_none());
    let input = w.debug_bounds("search-input").unwrap();
    let controls = w.debug_bounds("search-controls").unwrap();
    assert_eq!(
        input.left() - controls.left(),
        skaera::px(crate::design::MARGIN)
    );
    assert_eq!(
        controls.right() - input.right(),
        skaera::px(crate::design::MARGIN)
    );
    let p = w.debug_bounds("entry-needle.txt").unwrap().center();
    w.simulate_click(p, Modifiers::default());
    w.update(|_, c| assert_eq!(browser.read(c).test_launches.as_ref().unwrap().len(), 1));
    w.simulate_keystrokes("ctrl-f");
    w.simulate_input("needle");
    until(w, |w| w.debug_bounds("search-hit-0").is_some());
    let p = w.debug_bounds("search-hit-0").unwrap().center();
    w.simulate_click(p, Modifiers::default());
    w.update(|w, c| {
        browser.update(c, |s, _| {
            assert_eq!(s.test_launches.as_ref().unwrap().len(), 2);
            s.focus.focus(w);
        });
    });
    w.simulate_keystrokes("ctrl-f");
    w.update(|w, c| {
        let s = browser.read(c);
        assert_eq!(s.search_text, "needle");
        assert!(
            s.field
                .as_ref()
                .unwrap()
                .read(c)
                .focus_handle(c)
                .is_focused(w)
        );
    });
    w.simulate_keystrokes("ctrl-f");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.simulate_keystrokes("ctrl-f");
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
    w.run_until_parked();
    let magnifier = w.debug_bounds("search").unwrap().center();
    w.simulate_click(magnifier, Default::default());
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.simulate_click(magnifier, Default::default());
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
}
#[skaera::test]
fn a_result_that_isnt_trashed_is_found_again(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(root.path().join("note.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 1)
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.trash_home = Some(home.path().join("Trash"));
            // Another file has taken its name since: it isn't trashed.
            let hit = &mut s.search_hits[0];
            hit.inode += 1;
            let items = vec![(root.path().join(&hit.path), hit.inode)];
            s.dispatch(Cmd::TrashPaths(items.into()), w, c);
            assert!(s.search_hits.is_empty());
        })
    });
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 1)
    });
    assert!(root.path().join("note.txt").exists());
}
#[skaera::test]
fn a_space_before_the_next_word_finds_what_was_found(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("sub")).unwrap();
    for name in ["report-1.txt", "sub/report-2.txt", "other.txt"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.simulate_keystrokes("ctrl-f space");
    // Nothing's looked for yet.
    w.update(|_, c| assert!(!browser.read(c).showing_results()));
    w.simulate_keystrokes("r e p o r t space");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 2)
    });
    // It's kept as it was typed.
    w.update(|_, c| assert_eq!(browser.read(c).search_text, " report "));
}
#[skaera::test]
fn another_name_for_a_trashed_file_stays_among_the_results(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (one, two) = (
        root.path().join("note-a.txt"),
        root.path().join("note-b.txt"),
    );
    fs::write(&one, []).unwrap();
    fs::hard_link(&one, &two).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 2));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 2)
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.trash_home = Some(home.path().join("Trash"));
            let items = vec![(one.clone(), s.search_hits[0].inode)];
            s.dispatch(Cmd::TrashPaths(items.into()), w, c);
            assert_eq!(s.search_hits.len(), 1);
            assert!(two.ends_with(&s.search_hits[0].path));
        })
    });
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert!(!one.exists() && two.exists());
}
#[skaera::test]
fn ctrl_a_chooses_every_search_result_outside_the_field(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("sub")).unwrap();
    for name in ["note-a.txt", "note-b.txt", "sub/note-c.txt"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 3)
    });
    let chosen =
        |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).chosen_results().len());
    // In the field, Ctrl+A selects its text, not the results.
    w.simulate_keystrokes("ctrl-a");
    assert_eq!(chosen(w), 0);
    w.simulate_keystrokes("down ctrl-a");
    assert_eq!(chosen(w), 3);
    // Copy takes them all, and the menu acts on all of them.
    w.simulate_keystrokes("ctrl-c");
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.copy.as_ref().unwrap().items.len(), 3);
        let hit = s.search_hits[0].clone();
        let rows: Vec<_> = s.search_choices(&hit).into_iter().map(|(n, _)| n).collect();
        assert_eq!(rows, ["Copy 3 items", "Cut 3 items", "Move to Trash"]);
    });
    // Delete sends every chosen result to Trash.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.trash_home = Some(home.path().join("Trash"));
        })
    });
    w.simulate_keystrokes("delete");
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert!(!root.path().join("note-a.txt").exists());
    assert!(!root.path().join("sub/note-c.txt").exists());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.search_hits.is_empty() && s.chosen_results().is_empty());
    });
}
#[skaera::test]
fn moving_through_results_drops_the_chosen_set(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["note-a.txt", "note-b.txt"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.simulate_keystrokes("ctrl-f n o t e");
    w.cx.executor().advance_clock(Duration::from_millis(120));
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 2)
    });
    w.simulate_keystrokes("down ctrl-a");
    w.update(|_, c| assert_eq!(browser.read(c).chosen_results().len(), 2));
    w.simulate_keystrokes("right");
    w.update(|_, c| assert!(browser.read(c).chosen_results().is_empty()));
}

/// Whether the item's tile is wholly inside the window.
fn in_view(w: &mut VisualTestContext, selector: &'static str) -> bool {
    let window = w.update(|win, _| win.viewport_size());
    w.debug_bounds(selector)
        .is_some_and(|b| b.top() >= skaera::px(0.) && b.bottom() <= window.height)
}

#[skaera::test]
fn open_item_location_from_search_shows_the_item(cx: &mut TestAppContext) {
    use std::os::unix::fs::MetadataExt;
    let root = tempfile::tempdir().unwrap();
    for i in 0..300 {
        fs::write(root.path().join(format!("f{i:03}.txt")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-f000.txt").is_some());
    assert!(!in_view(w, "entry-f290.txt"));
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("f 2 9 0");
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 1)
    });
    // Its location is this folder: the search goes, and the view goes to it.
    let path = root.path().join("f290.txt");
    let inode = fs::metadata(&path).unwrap().ino();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::OpenLocation(path, inode), w, c)));
    until(w, |w| in_view(w, "entry-f290.txt"));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.surface.is_none());
        assert!(
            s.here()
                .selected
                .contains_key(std::ffi::OsStr::new("f290.txt"))
        );
    });
}
#[skaera::test]
fn escape_empties_the_search_then_closes_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("report.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-report.txt").is_some());
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("r e p");
    w.run_until_parked();
    // A search field in a SearchEntry, named by its placeholder.
    assert!(w.debug_bounds("search-entry-field").is_some());
    let name = format!("Search {}", w.update(|_, c| browser.read(c).page_title()));
    assert!(w.a11y_tree().iter().any(|node| {
        node.role() == skaera::Role::SearchInput && node.label() == Some(name.as_str())
    }));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Search)), "still open");
        assert!(s.field.as_ref().unwrap().read(c).text().is_empty());
        assert!(s.here().query.is_empty());
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}

/// Search is in the header for as long as the window has a sidebar: narrower
/// than that, the page has a field of its own.
#[skaera::test]
fn search_stays_until_the_page_has_its_own(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), "").unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let ends = |w: &mut VisualTestContext, width: f32| {
        w.simulate_resize(size(px(width), px(700.)));
        w.run_until_parked();
        let search = w.debug_bounds("search");
        search.map(|search| (search.left(), search.right()))
    };
    for width in [1000., 850., 800., 700., 640., 600.] {
        let (left, right) = ends(w, width).unwrap_or_else(|| panic!("none at {width}"));
        assert!(right <= px(width), "{width}: {right}");
        let sort = w.debug_bounds("sort").unwrap();
        assert!(sort.right() <= left, "{width}: over Sort");
        let back = w.debug_bounds("back").unwrap();
        assert!(
            sort.left() - back.right() >= px(60.),
            "{width}: no location"
        );
    }
    assert!(ends(w, 590.).is_none());
}

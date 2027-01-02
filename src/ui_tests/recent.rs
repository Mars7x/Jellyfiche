//! Recent: the files opened lately, from the shared history.
use super::browser::until;
use crate::{Browser, Cmd, Surface};
use skaera::{Modifiers, TestAppContext, VisualTestContext};
use std::{fs, path::Path};

/// A history listing `files`, each opened an hour after the one before,
/// so the last is the newest.
fn history(at: &Path, files: &[&Path]) {
    let mut xbel = String::from("<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n");
    for (i, f) in files.iter().enumerate() {
        let uri = url::Url::from_file_path(f).unwrap();
        let t = format!("2026-11-20T{:02}:00:00Z", 8 + i);
        xbel.push_str(&format!(
            "<bookmark href=\"{uri}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n"
        ));
    }
    xbel.push_str("</xbel>\n");
    fs::write(at, xbel).unwrap();
}

fn showing(w: &mut VisualTestContext, browser: &skaera::Entity<Browser>) -> bool {
    w.update(|_, c| browser.read(c).here().recent)
}

#[skaera::test]
fn recent_shows_the_newest_as_cards_and_the_rest_listed(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let names = ["a.txt", "b.png", "c.pdf", "d.ods", "e.mp3"];
    let files: Vec<_> = names.iter().map(|n| elsewhere.path().join(n)).collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    fs::write(root.path().join("local.txt"), b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    until(w, |w| w.debug_bounds("entry-local.txt").is_some());
    // Offered in the sidebar while history is kept, or can't be turned off.
    let place = w.debug_bounds("recent").expect("Recent is a place");
    w.simulate_click(place.center(), Modifiers::default());
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    assert!(showing(w, &browser));
    w.update(|_, c| {
        let s = browser.read(c);
        // Newest first: the last opened leads.
        let order: Vec<_> = s
            .recent_items
            .iter()
            .map(|i| i.path.file_name().unwrap().to_owned())
            .collect();
        assert_eq!(order, ["e.mp3", "d.ods", "c.pdf", "b.png", "a.txt"]);
    });
    // Three cards, then the rest as rows; the folder isn't shown.
    assert!(w.debug_bounds("recent-card-2").is_some());
    assert!(w.debug_bounds("recent-card-3").is_none());
    assert!(w.debug_bounds("recent-row-3").is_some());
    assert!(w.debug_bounds("recent-row-4").is_some());
    assert!(w.debug_bounds("entry-local.txt").is_none());
    // Nothing to sort, search or go up from.
    for control in ["sort", "up"] {
        assert!(w.debug_bounds(control).is_none(), "{control}");
    }
    // The list's rows are compact, the folder under the name, and with
    // room between them, so chosen ones next to each other stay apart.
    let row = w.debug_bounds("recent-row-3").unwrap();
    let next = w.debug_bounds("recent-row-4").unwrap();
    // 56 px at the default zoom (design::BASE_ZOOM).
    assert_eq!(
        row.size.height,
        skaera::px((56. * crate::design::BASE_ZOOM).round())
    );
    assert!(
        next.top() - row.bottom() >= skaera::px(4.),
        "{row:?} {next:?}"
    );
    let name = w.debug_bounds("recent-name-3").unwrap();
    let place = w.debug_bounds("recent-where-row-3").unwrap();
    assert!(
        place.top() >= name.bottom() - skaera::px(1.),
        "the folder under the name"
    );
    // Under a heading for their day.
    let headed = ["Today", "Yesterday", "Past week", "Earlier"]
        .iter()
        .filter_map(|d| w.debug_bounds(format!("recent-day-{d}").leak()))
        .collect::<Vec<_>>();
    assert!(!headed.is_empty() && headed.iter().all(|h| h.bottom() <= row.top()));
    // Hovered, an item is the one under the pointer, as a tile is (Skaera's
    // list lights its fill).
    w.simulate_mouse_move(row.center(), None, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        let hovered = s.hovered.clone().map(std::path::PathBuf::from);
        assert_eq!(hovered.as_deref(), Some(files[1].as_path()));
    });
    // Recent holds the keyboard: window keys work there, as Ctrl+\ does.
    w.update(|window, c| assert!(browser.read(c).focus.is_focused(window)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_keystrokes("ctrl-\\");
    w.update(|_, c| assert!(browser.read(c).pane.is_some()));
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("ctrl-\\");
    w.update(|_, c| assert!(browser.read(c).pane.is_none()));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    // Pressed, a card's picture sinks as a tile's does; opened, the file
    // goes back into the shared history as a new visit.
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    let before = crate::recent::load(&xbel, 0).unwrap()[0].when;
    let card = w.debug_bounds("recent-card-0").unwrap().center();
    w.simulate_mouse_down(card, skaera::MouseButton::Left, Default::default());
    w.update(|_, c| {
        let press = browser.read(c).file_press.as_ref().map(|p| p.path.clone());
        assert_eq!(press, Some(files[4].clone()));
    });
    w.simulate_mouse_up(card, skaera::MouseButton::Left, Default::default());
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .test_launches
                .as_ref()
                .is_some_and(|l| l.iter().any(|(p, _)| p == &files[4]))
        })
    });
    until(w, |_| {
        crate::recent::load(&xbel, 0)
            .unwrap()
            .iter()
            .any(|i| i.path == files[4] && i.when > before)
    });
    // Typing doesn't search the folder underneath, nor Delete touch its items.
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("l o delete");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    assert!(root.path().join("local.txt").exists());
    // Back returns to the folder, Forward to Recent.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Back, w, c)));
    until(w, |w| w.debug_bounds("entry-local.txt").is_some());
    assert!(!showing(w, &browser));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Forward, w, c)));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    // Opening an item's location leaves Recent for its folder, selected.
    let path = files[4].clone();
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let inode = s.recent_items[0].inode;
            s.dispatch(Cmd::OpenLocation(path.clone(), inode), w, c)
        })
    });
    until(w, |w| w.debug_bounds("entry-e.mp3").is_some());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.here().recent);
        assert_eq!(s.here().path, elsewhere.path());
        assert!(
            s.here()
                .selected
                .contains_key(std::ffi::OsStr::new("e.mp3"))
        );
    });
}

#[skaera::test]
fn recent_follows_gnome_file_history(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.run_until_parked();
    // Nothing opened yet: an empty page that says so.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-empty").is_some());
    // With GNOME's file history off, Recent leaves the sidebar, and the tab
    // showing it returns to its folder, with no way back to it.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.file_history = Some(false);
            s.leave_recent(c);
        })
    });
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("recent").is_none());
    assert!(!showing(w, &browser));
    w.update(|_, c| {
        assert!(
            browser
                .read(c)
                .here()
                .history
                .back_visits()
                .all(|v| !v.location.recent)
        )
    });
    // Settings offers the switch where GNOME has the setting, on its
    // Privacy page.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Settings, w, c)));
    // Opening Settings reads the setting again; tests have none to read.
    w.run_until_parked();
    w.update(|_, c| browser.update(c, |s, _| s.file_history = Some(false)));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::SettingsPage(crate::view::SettingsPage::Privacy), w, c)
        })
    });
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Settings)));
        assert_eq!(s.file_history, Some(false));
    });
    assert!(w.debug_bounds("file-history").is_some());
    // Turned back on, Recent returns.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Close, w, c)));
    w.run_until_parked();
    w.update(|_, c| browser.update(c, |s, _| s.file_history = Some(true)));
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("recent").is_some());
}

#[skaera::test]
fn recent_answers_the_keyboard_like_the_file_view(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    fs::write(root.path().join("local.txt"), b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(1200.), skaera::px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_file = Some(xbel.clone());
            s.test_launches = Some(vec![]);
        })
    });
    until(w, |w| w.debug_bounds("entry-local.txt").is_some());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-4").is_some());
    // The arrows move through Recent's own items, newest first; down from
    // the cards goes to the list.
    w.simulate_keystrokes("down");
    w.update(|_, c| assert_eq!(browser.read(c).recent_focus, Some(0)));
    w.simulate_keystrokes("right right down");
    w.update(|_, c| assert_eq!(browser.read(c).recent_focus, Some(3)));
    w.simulate_keystrokes("end");
    w.update(|_, c| assert_eq!(browser.read(c).recent_focus, Some(4)));
    // Enter opens it: a, opened first, is listed last.
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .test_launches
                .as_ref()
                .is_some_and(|l| l.iter().any(|(p, _)| p == &files[0]))
        })
    });
    // Keys for the folder's items touch nothing underneath.
    w.simulate_keystrokes("ctrl-a delete ctrl-r");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.here().selected.is_empty());
        assert!(s.surface.is_none());
    });
    assert!(root.path().join("local.txt").exists());
    // Window and view keys work as anywhere: Ctrl+\ splits the window.
    w.simulate_keystrokes("ctrl-\\");
    w.update(|_, c| assert!(browser.read(c).pane.is_some()));
}

#[skaera::test]
fn recent_fits_a_narrow_window(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    w.cx.simulate_window_resize(handle, size(px(1200.), px(700.)));
    until(w, |w| w.debug_bounds("recent-card-2").is_some());
    // Narrow, only the cards that fit at full size show; the rest join the
    // list, whose names keep their room.
    // (Wider than phone width, where Recent is a grid of cards.)
    // At the default zoom (design::BASE_ZOOM) three cards fit at 640 px,
    // so narrower still, at the sidebar's narrowest window.
    w.cx.simulate_window_resize(handle, size(px(600.), px(700.)));
    until(w, |w| w.debug_bounds("recent-card-2").is_none());
    let card = w.debug_bounds("recent-card-0").unwrap();
    let frame = crate::design::frame_size(false, crate::design::BASE_ZOOM).0;
    assert!(card.size.width >= px(frame + 24.), "a full-size card");
    let row = w
        .debug_bounds("recent-row-2")
        .expect("the third joins the list");
    assert!(row.right() <= px(600.));
    w.update(|_, c| assert!(browser.read(c).recent_cards() < 3));
}

#[skaera::test]
fn recent_scrolls_smoothly_with_its_scrollbar(cx: &mut TestAppContext) {
    use super::browser::TestClock;
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px, size};
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..30)
        .map(|i| elsewhere.path().join(format!("{i:02}.txt")))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    let mut text = String::from("<xbel>\n");
    for (i, f) in files.iter().enumerate() {
        let t = format!("2026-11-{:02}T10:00:00Z", 1 + i % 28);
        text.push_str(&format!(
            "<bookmark href=\"{}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n",
            url::Url::from_file_path(f).unwrap()
        ));
    }
    text.push_str("</xbel>\n");
    fs::write(&xbel, text).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(900.), px(500.)));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-5").is_some());
    let mut clock = TestClock::freeze();
    let frame = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    frame(w);
    let page = w.debug_bounds("recent-page").unwrap();
    let offset = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.read(c).recent_scroll.handle.offset().y)
    };
    // A wheel step starts at once and eases the rest in, as elsewhere.
    w.simulate_event(ScrollWheelEvent {
        position: page.center(),
        delta: ScrollDelta::Lines(point(0., -2.)),
        ..Default::default()
    });
    let first = offset(w);
    assert!(first < px(0.), "the first frame moves");
    clock.advance(16);
    frame(w);
    let eased = offset(w);
    assert!(
        eased < first,
        "later frames keep moving: {first:?} -> {eased:?}"
    );
    // Scrolling shows the overlay scrollbar.
    assert!(w.debug_bounds("recent-scrollbar").is_some());
    // The keyboard's moves scroll eased too, as in the file view: End
    // starts towards the last item at once and keeps going.
    for _ in 0..40 {
        clock.advance(16);
        frame(w);
    }
    w.update(|window, c| browser.read(c).focus.focus(window));
    w.simulate_keystrokes("down end");
    let started = offset(w);
    clock.advance(16);
    frame(w);
    let moving = offset(w);
    assert!(moving < started, "eased: {started:?} -> {moving:?}");
    for _ in 0..40 {
        clock.advance(16);
        frame(w);
    }
    let settled = offset(w);
    assert!(settled < moving);
    let last = w.debug_bounds("recent-row-29").unwrap();
    let page = w.debug_bounds("recent-page").unwrap();
    assert!(
        last.bottom() <= page.bottom() + px(1.),
        "the last item in view"
    );
}

#[skaera::test]
fn recent_items_drag_like_tiles(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px, size};
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dest.clone(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(1200.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-4").is_some());
    // a.jpg, opened first, is listed last, and drags as a tile would. The
    // list's pictures are small; a drag grows one to the drag's size, as
    // from a list view row.
    w.update(|_, c| {
        let s = browser.read(c);
        let bounds = s.frame_bounds.borrow();
        let picture = bounds.get(files[0].as_os_str()).expect("drawn");
        // 52 px at the default zoom (design::BASE_ZOOM).
        assert_eq!(
            picture.size.width,
            px((52. * crate::design::BASE_ZOOM).round())
        );
    });
    let from = w.debug_bounds("recent-row-4").unwrap().center();
    let to = from + point(px(40.), px(0.));
    w.simulate_mouse_down(from, MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + point(px(12.), px(0.)),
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
    w.update(|_, c| {
        let drag = browser.read(c).drag_files.clone().expect("a drag");
        assert_eq!(drag.parent, elsewhere.path());
        assert_eq!(drag.sources.len(), 1);
    });
    // Over Recent's own items there is nowhere to drop: it's declined, and
    // given up, it glides back to its place as anywhere else.
    let over = w.debug_bounds("recent-row-3").unwrap().center();
    w.simulate_mouse_move(over, MouseButton::Left, Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(!browser.read(c).own_drop_accepted()));
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.drag_files.is_none());
        let back = s.returning_drag.as_ref().expect("it glides back");
        assert_eq!(back.name, files[0].as_os_str());
    });
    assert!(files[0].exists(), "nothing moved");
    assert!(!dest.join("a.jpg").exists());
}

#[skaera::test]
fn recent_keeps_up_with_its_sources(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let first = elsewhere.path().join("first.txt");
    let later = elsewhere.path().join("later.txt");
    fs::write(&first, b"x").unwrap();
    fs::write(&later, b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(&xbel, &[first.as_path()]);
    let downloads = root.path().join("Downloads");
    fs::create_dir(&downloads).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_file = Some(xbel.clone());
            s.recent_downloads = Some(downloads.clone());
        })
    });
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items.len() == 1)
    });
    // The watch waits a moment for a burst of changes to settle: the test
    // clock moves it along.
    let has = |w: &mut VisualTestContext, path: &Path| {
        w.cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        w.run_until_parked();
        w.update(|_, c| browser.read(c).recent_items.iter().any(|i| i.path == path))
    };
    // Another app opens a file: it appears, without opening Recent again.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    crate::recent::record(&xbel, &later, "text/plain", now).unwrap();
    until(w, |w| has(w, &later));
    // A download arrives: it appears too.
    let download = downloads.join("report.pdf");
    fs::write(&download, b"x").unwrap();
    until(w, |w| has(w, &download));
}

#[skaera::test]
fn long_names_are_cut_to_their_room(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let long = "A very long name that goes on and on past the room the row leaves it.txt";
    let files: Vec<_> = [long, long, long, long, "short.txt"]
        .iter()
        .enumerate()
        .map(|(i, n)| elsewhere.path().join(format!("{i}{n}")))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(900.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-4").is_some());
    // Cards and rows give a long name a set room, within its card or row,
    // where it is cut, as the file view cuts it.
    for i in 0..3 {
        let card = w.debug_bounds(format!("recent-card-{i}").leak()).unwrap();
        let name = w.debug_bounds(format!("recent-name-{i}").leak()).unwrap();
        assert!(
            name.size.height > px(0.) && name.right() <= card.right(),
            "{i}"
        );
    }
    let row = w.debug_bounds("recent-row-3").unwrap();
    let name = w.debug_bounds("recent-name-3").unwrap();
    let room = w.update(|_, c| browser.read(c).recent_row_text_width());
    assert_eq!(name.size.width, px(room.floor()));
    assert!(name.right() < row.right() - px(96.), "clear of the date");
}

#[skaera::test]
fn places_can_be_hidden_from_recent(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let private = root.path().join("private");
    let open = root.path().join("open");
    fs::create_dir(&private).unwrap();
    fs::create_dir(&open).unwrap();
    let secret = private.join("secret.txt");
    let plain = open.join("plain.txt");
    fs::write(&secret, b"x").unwrap();
    fs::write(&plain, b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(&xbel, &[secret.as_path(), plain.as_path()]);
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_file = Some(xbel.clone());
            s.settings_path = Some(root.path().join("settings"));
        })
    });
    until(w, |w| w.debug_bounds("entry-private").is_some());
    let hide = Cmd::HideFromRecent(private.clone(), true);
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(hide, w, c)));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| {
        w.update(|_, c| {
            let s = browser.read(c);
            !s.recent_loading && s.recent_items.len() == 1
        })
    });
    w.update(|_, c| assert_eq!(browser.read(c).recent_items[0].path, plain));
    // Opened there, a file isn't recorded either.
    let before = fs::read_to_string(&xbel).unwrap();
    w.update(|_, c| browser.update(c, |s, c| s.note_opened(private.join("secret.txt"), c)));
    w.run_until_parked();
    assert_eq!(fs::read_to_string(&xbel).unwrap(), before);
    // Settings' Privacy page lists it, with a way to take it off; it is
    // kept.
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Settings, w, c);
            s.dispatch(Cmd::SettingsPage(crate::view::SettingsPage::Privacy), w, c);
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("recent-hidden-0").is_some());
    let saved = crate::preferences::load(&root.path().join("settings")).unwrap();
    assert!(saved.hidden_from_recent(&secret));
    // Its Remove button shows it again.
    let show = w.debug_bounds("recent-hidden-0").unwrap().center();
    w.simulate_click(show, Default::default());
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items.len() == 2)
    });
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("recent-hidden-0").is_none());
}

#[skaera::test]
fn open_item_location_from_recent_shows_the_item(cx: &mut TestAppContext) {
    use std::os::unix::fs::MetadataExt;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    for i in 0..300 {
        fs::write(elsewhere.path().join(format!("f{i:03}.txt")), []).unwrap();
    }
    let path = elsewhere.path().join("f290.txt");
    let xbel = root.path().join("recently-used.xbel");
    history(&xbel, &[&path]);
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    // Its folder opens with the view on the item, not at the top.
    let inode = fs::metadata(&path).unwrap().ino();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::OpenLocation(path, inode), w, c)));
    until(w, |w| w.debug_bounds("entry-f290.txt").is_some());
    let window = w.update(|win, _| win.viewport_size());
    let tile = w.debug_bounds("entry-f290.txt").unwrap();
    assert!(tile.top() >= skaera::px(0.) && tile.bottom() <= window.height);
    assert!(w.debug_bounds("entry-f000.txt").is_none());
}

#[skaera::test]
fn scrolled_recent_shows_the_header_edge(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..40)
        .map(|i| {
            let f = root.path().join(format!("f{i:02}.txt"));
            fs::write(&f, b"x").unwrap();
            f
        })
        .collect();
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_file = Some(xbel.clone());
            s.animations = false;
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| {
        w.debug_bounds("recent-row-30").is_some() || w.debug_bounds("recent-card-0").is_some()
    });
    // At the top, no edge; scrolled, the same edge as a folder's.
    assert!(w.debug_bounds("page-view-top-shadow").is_none());
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_scroll
                .handle
                .set_offset(skaera::point(skaera::px(0.), skaera::px(-200.)))
        })
    });
    w.update(|window, _| window.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("page-view-top-shadow").is_some());
    // Scrolled a fraction of a pixel, as easing leaves it, every picture
    // still sits on whole pixels, so the marks on it don't step against it.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_scroll
                .handle
                .set_offset(skaera::point(skaera::px(0.), skaera::px(-200.3)))
        })
    });
    w.update(|window, _| window.refresh());
    w.run_until_parked();
    let scale = w.update(|win, _| win.scale_factor());
    w.update(|_, c| {
        let s = browser.read(c);
        let frames = s.frame_bounds.borrow();
        assert!(!frames.is_empty());
        for rect in frames.values() {
            assert_eq!((f32::from(rect.top()) * scale).fract(), 0., "{rect:?}");
            assert_eq!((f32::from(rect.left()) * scale).fract(), 0., "{rect:?}");
        }
    });
}
#[skaera::test]
fn quick_look_from_recent_hides_the_ring_under_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    w.simulate_keystrokes("down");
    w.run_until_parked();
    let ring = w.update(|_, c| browser.read(c).ring.clone());
    assert!(ring.trajectory().is_some(), "the card has its ring");
    // Quick look covers the card: its ring isn't drawn over the dialog.
    w.simulate_keystrokes("space");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(
            browser.read(c).surface,
            Some(Surface::QuickLook(_))
        ))
    });
    assert!(
        ring.trajectory().is_none(),
        "no ring shows through Quick look"
    );
}
/// What's looked at is the most recent, but the files stay where they are until
/// quick look closes: it goes from one to the next.
#[skaera::test]
fn what_quick_look_shows_is_recent_once_it_closes(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files = ["a.txt", "b.txt", "c.txt", "d.txt"].map(|n| elsewhere.path().join(n));
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(&xbel, &files.each_ref().map(|f| f.as_path()));
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    let names = |items: &[crate::recent::Item]| -> String {
        let name = |i: &crate::recent::Item| i.path.file_stem().unwrap().to_owned();
        items
            .iter()
            .map(|i| name(i).into_string().unwrap())
            .collect()
    };
    let shown = |w: &mut VisualTestContext| w.update(|_, c| names(&browser.read(c).recent_items));
    // Noted by the second, so only which are is certain.
    let when = |name: &str| {
        let kept = crate::recent::load(&xbel, 0).unwrap();
        kept.iter()
            .find(|i| names(std::slice::from_ref(i)) == name)
            .unwrap()
            .when
    };
    let before = ["a", "b", "c", "d"].map(when);
    assert_eq!(shown(w), "dcba");

    w.update(|w, c| {
        browser.update(c, |s, c| {
            let entry = Browser::recent_entry(&s.recent_items[2]);
            s.dispatch(Cmd::QuickLook(entry), w, c);
        })
    });
    until(w, |_| when("b") > before[1]);
    w.update(|_, c| browser.update(c, |s, c| s.load_recent(c)));
    w.run_until_parked();
    assert_eq!(shown(w), "dcba");
    // The one after it is still the one after it. Only gone past, it isn't noted.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    w.update(|_, c| match &browser.read(c).surface {
        Some(Surface::QuickLook(entry)) => assert_eq!(entry.name, files[0].as_os_str()),
        _ => panic!("quick look has closed"),
    });
    w.simulate_keystrokes("left");
    w.run_until_parked();
    w.executor().advance_clock(crate::LOOKED * 2);
    w.run_until_parked();
    assert_eq!(when("a"), before[0]);
    // Looked at for a while, it is.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    w.executor().advance_clock(crate::LOOKED * 2);
    until(w, |_| when("a") > before[0]);
    assert_eq!(shown(w), "dcba");

    w.simulate_keystrokes("escape");
    until(w, |w| {
        let now = shown(w);
        now == "abdc" || now == "badc"
    });
    assert_eq!([when("c"), when("d")], [before[2], before[3]]);
}
#[skaera::test]
fn recent_at_phone_width_is_a_grid_of_cards(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(390.), skaera::px(800.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            s.recent_file = Some(xbel.clone());
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-4").is_some());
    // Every item is a card, none a list row, in rows of the same width.
    assert!(w.debug_bounds("recent-grid").is_some());
    assert!(w.debug_bounds("recent-row-4").is_none());
    let cols = w.update(|_, c| browser.read(c).recent_cards());
    assert!(cols >= 2, "{cols}");
    let first = w.debug_bounds("recent-card-0").unwrap();
    let id: &'static str = Box::leak(format!("recent-card-{cols}").into_boxed_str());
    let below = w.debug_bounds(id).unwrap();
    assert_eq!(below.left(), first.left());
    assert_eq!(below.size.width, first.size.width);
    assert!(below.top() >= first.bottom());
    // A card is its picture and name: no folder or date.
    assert!(w.debug_bounds("recent-name-0").is_some());
    assert!(w.debug_bounds("recent-where-0").is_none());
    // Down moves a row.
    w.simulate_keystrokes("down");
    w.simulate_keystrokes("down");
    w.update(|_, c| assert_eq!(browser.read(c).recent_focus, Some(cols)));
}
#[skaera::test]
fn an_archive_opened_from_recent_puts_its_folder_in_recent(cx: &mut TestAppContext) {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let archive = elsewhere.path().join("bundle.zip");
    {
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        zip.start_file("inside.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"hello").unwrap();
        zip.finish().unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(&xbel, &[archive.as_path()]);
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            s.recent_file = Some(xbel.clone());
            s.file_history = Some(true);
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-0").is_some());
    w.simulate_keystrokes("down enter");
    let folder = elsewhere.path().join("bundle");
    until(w, |_| folder.join("inside.txt").exists());
    // The folder it became is recorded, so Recent lists it.
    until(w, |_| {
        crate::recent::load(&xbel, 0)
            .unwrap()
            .iter()
            .any(|i| i.path == folder && i.directory)
    });
}
/// Ctrl+click and Shift+click choose several of Recent's items, which a
/// drag then carries together, from their own folders; Escape lets them go
/// and Ctrl+A takes them all.
#[skaera::test]
fn recent_items_are_chosen_and_dragged_together(cx: &mut TestAppContext) {
    use super::drag::{drag_from, dragged};
    use skaera::{Modifiers, MouseButton, px};
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let (docs, pics) = (home.path().join("Documents"), home.path().join("Pictures"));
    fs::create_dir(&docs).unwrap();
    fs::create_dir(&pics).unwrap();
    let files = [
        docs.join("a.txt"),
        pics.join("b.txt"),
        docs.join("c.txt"),
        pics.join("d.txt"),
        docs.join("e.txt"),
        pics.join("f.txt"),
    ];
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    // Newest last: f, e and d are cards; c, b and a rows 3 to 5.
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(1200.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-5").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    let click = |w: &mut VisualTestContext, id: &'static str, m: Modifiers| {
        let at = w.debug_bounds(id).unwrap().center();
        w.simulate_mouse_move(at, None, m);
        w.simulate_mouse_down(at, MouseButton::Left, m);
        w.simulate_mouse_up(at, MouseButton::Left, m);
        w.run_until_parked();
    };
    let chosen = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).recent_selected.len());
    // Ctrl adds an item and takes it away again; nothing opens.
    click(w, "recent-card-0", Modifiers::control());
    click(w, "recent-row-3", Modifiers::control());
    assert_eq!(chosen(w), 2);
    click(w, "recent-row-3", Modifiers::control());
    assert_eq!(chosen(w), 1);
    // Shift chooses from the last one clicked (row 3) to here.
    click(w, "recent-card-0", Modifiers::shift());
    assert_eq!(chosen(w), 4, "items 0 to 3");
    w.update(|_, c| assert_eq!(browser.read(c).test_launches.as_ref().unwrap().len(), 0));
    // A drag from one of them carries them all, under the folder they share.
    let from = w.debug_bounds("recent-row-3").unwrap().center();
    drag_from(w, from);
    assert_eq!(
        dragged(w, &browser),
        (
            home.path().to_owned(),
            vec![
                "Documents/c.txt".into(),
                "Documents/e.txt".into(),
                "Pictures/d.txt".into(),
                "Pictures/f.txt".into(),
            ]
        )
    );
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    let row = w.debug_bounds("recent-row-3").unwrap().center();
    w.simulate_mouse_up(row, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    // A drag from an item not chosen carries it alone, and chooses it.
    let from = w.debug_bounds("recent-row-5").unwrap().center();
    drag_from(w, from);
    assert_eq!(dragged(w, &browser), (docs.clone(), vec!["a.txt".into()]));
    assert_eq!(chosen(w), 1);
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    let row = w.debug_bounds("recent-row-5").unwrap().center();
    w.simulate_mouse_up(row, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    // A press on the page between items lets the choice go.
    click(w, "recent-row-3", Modifiers::control());
    assert!(chosen(w) > 0);
    let list = w.debug_bounds("recent-row-5").unwrap();
    let empty = skaera::point(list.center().x, list.bottom() + px(60.));
    w.simulate_mouse_move(empty, None, Modifiers::default());
    w.simulate_mouse_down(empty, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(empty, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert_eq!(chosen(w), 0, "let go by a press between items");
    // Escape lets the choice go; Ctrl+A chooses everything.
    w.update(|w, c| browser.update(c, |s, _| s.focus.focus(w)));
    w.simulate_keystrokes("escape");
    assert_eq!(chosen(w), 0);
    w.simulate_keystrokes("ctrl-a");
    assert_eq!(chosen(w), 6);
}

/// A long Recent builds only the rows in view, as the file view does, and
/// asks for only their thumbnails; the keyboard still reaches the last row,
/// which comes into view, and so does scrolling there.
#[skaera::test]
fn a_long_recent_builds_only_the_rows_in_view(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..60)
        .map(|i| elsewhere.path().join(format!("picture {i:02}.png")))
        .collect();
    for f in &files {
        image::RgbImage::new(4, 4).save(f).unwrap();
    }
    // A minute apart (`history` counts hours, which run out at 24).
    let xbel = root.path().join("recently-used.xbel");
    let mut text = String::from("<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n");
    for (i, f) in files.iter().enumerate() {
        let uri = url::Url::from_file_path(f).unwrap();
        let t = format!("2026-11-20T08:{i:02}:00Z");
        text.push_str(&format!(
            "<bookmark href=\"{uri}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n"
        ));
    }
    text.push_str("</xbel>\n");
    fs::write(&xbel, text).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(1200.), px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            s.recent_file = Some(xbel.clone());
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items.len() == 60)
            && w.debug_bounds("recent-row-3").is_some()
    });
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let built = |w: &mut VisualTestContext| {
        (0..60)
            .filter(|i| {
                let selector: &'static str = Box::leak(format!("recent-row-{i}").into_boxed_str());
                w.debug_bounds(selector).is_some()
            })
            .count()
    };
    let first = built(w);
    assert!(first > 0 && first < 20, "{first} rows built of 57");
    assert!(w.debug_bounds("recent-row-59").is_none());
    // Only what's built asks for its thumbnail.
    let asked = w.update(|_, c| {
        let s = browser.read(c);
        files
            .iter()
            .filter(|f| s.previews.contains_key(f.as_os_str()))
            .count()
    });
    assert!(asked < 20, "{asked} thumbnails asked for, of 60");
    // End moves the keyboard to the last item, out of view: it scrolls there.
    // (The first key picks the first item.)
    w.update(|w, c| browser.update(c, |s, _| s.focus.focus(w)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_keystrokes("end end");
    w.run_until_parked();
    // The scroll there eases in (Skaera's reveal), so wait for it to land
    // rather than for the row to be built, which it is partway there.
    until(w, |w| {
        w.debug_bounds("recent-row-59")
            .zip(w.debug_bounds("recent-page"))
            .is_some_and(|(last, page)| last.bottom() <= page.bottom() + px(1.))
    });
    assert!(w.debug_bounds("recent-row-3").is_none());
    // The rows are smaller at the default zoom, so more fit, but still only
    // a fraction of the 57 listed.
    let last = built(w);
    assert!(last < 27, "{last} rows built of 57");
}

/// A folder in Recent shows its miniatures as it does in the file view:
/// the pictures in it are asked for too.
#[skaera::test]
fn a_folder_in_recent_shows_its_pictures(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let folder = elsewhere.path().join("holiday");
    fs::create_dir(&folder).unwrap();
    image::RgbImage::new(8, 8)
        .save(folder.join("beach.png"))
        .unwrap();
    // Recent lists a folder Jellyfiche recorded, as an archive it extracted.
    let xbel = root.path().join("recently-used.xbel");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    crate::recent::record(&xbel, &folder, "inode/directory", now).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            s.recent_file = Some(xbel.clone());
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    let picture = folder.join("beach.png").into_os_string();
    until(w, |w| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.update(|_, c| {
            browser
                .read(c)
                .previews
                .get(&picture)
                .is_some_and(|p| !matches!(p, crate::Preview::Pending(_)))
        })
    });
}

/// A file moving up from the list into the cards, and the card it pushes
/// down into the list, change shape: each fades in where it now is rather
/// than sliding from where it was, which drew a card where the row had been
/// and a row hanging off the page from where the card had been. The cards
/// that only shift along still slide.
#[skaera::test]
fn items_changing_between_card_and_row_fade_in_place(cx: &mut TestAppContext) {
    use super::browser::TestClock;
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    let order = |ix: [usize; 5]| ix.map(|i| files[i].as_path());
    // Newest last: e, d and c are cards; b and a are listed.
    history(&xbel, &order([0, 1, 2, 3, 4]));
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(1200.), px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.recent_file = Some(xbel.clone());
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-4").is_some());
    let first_card = w.debug_bounds("recent-card-0").unwrap();
    let second_card = w.debug_bounds("recent-card-1").unwrap();
    let first_row = w.debug_bounds("recent-row-3").unwrap();
    // a is opened again: it moves up from the list to the front, and c is
    // pushed from the cards into the list.
    let mut clock = TestClock::freeze();
    history(&xbel, &order([1, 2, 3, 4, 0]));
    w.update(|_, c| browser.update(c, |s, c| s.load_recent(c)));
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items[0].path == files[0])
    });
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // Partway through: the two that changed shape are already in place.
    assert_eq!(w.debug_bounds("recent-card-0").unwrap(), first_card);
    assert_eq!(w.debug_bounds("recent-row-3").unwrap(), first_row);
    // e, a card still, slides along from the first card's place.
    let sliding = w.debug_bounds("recent-card-1").unwrap();
    assert!(
        sliding.left() > first_card.left() && sliding.left() < second_card.left(),
        "{sliding:?} between {first_card:?} and {second_card:?}"
    );
    drop(clock);
}

#[skaera::test]
fn recent_items_glide_to_their_new_places_and_extractions_show_their_archive(
    cx: &mut TestAppContext,
) {
    use super::browser::{TestClock, arriving, fake_job};
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &[files[0].as_path(), files[1].as_path(), files[2].as_path()],
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(1200.), px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.recent_file = Some(xbel.clone());
        })
    });
    w.run_until_parked();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-2").is_some());
    let first = w.debug_bounds("recent-card-0").unwrap();
    let second = w.debug_bounds("recent-card-1").unwrap();
    // A file opened since arrives in front: the others glide along to make
    // room, from where they were.
    let mut clock = TestClock::freeze();
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    w.update(|_, c| browser.update(c, |s, c| s.load_recent(c)));
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items.len() == 4)
    });
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // c, newest before, is now second: on its way from the first place.
    let moving = w.debug_bounds("recent-card-1").unwrap();
    assert!(
        moving.left() > first.left() && moving.left() < second.left(),
        "{moving:?} between {first:?} and {second:?}"
    );
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(
        w.debug_bounds("recent-card-1").unwrap().left(),
        second.left()
    );
    // An archive being extracted shows at the front, its handle draining.
    let mut unzipping = arriving(elsewhere.path(), "bundle", 500_000);
    unzipping.directory = true;
    unzipping.zip = Some(crate::progress::Zip::Opening("ZIP".into()));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.operations = vec![fake_job(1, "Extracting bundle.zip", vec![unzipping])];
            c.notify()
        })
    });
    w.run_until_parked();
    let card = w
        .debug_bounds("recent-incoming-bundle")
        .expect("the extraction shows");
    assert_eq!(card.left(), first.left());
    let zip = w.debug_bounds("recent-zipping").unwrap();
    assert!(card.contains(&zip.center()));
    drop(clock);
}

#[skaera::test]
fn holding_a_recent_item_starts_selection_mode_as_in_a_folder(cx: &mut TestAppContext) {
    use skaera::MouseButton;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    fs::write(root.path().join("local.txt"), b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(1200.), skaera::px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.recent_file = Some(xbel.clone());
            s.test_launches = Some(vec![]);
        })
    });
    until(w, |w| w.debug_bounds("entry-local.txt").is_some());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-row-4").is_some());
    let picked = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).recent_selected.len());
    let click = |w: &mut VisualTestContext, selector: &'static str| {
        let at = w.debug_bounds(selector).unwrap().center();
        w.simulate_mouse_move(at, None, Modifiers::default());
        w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        w.run_until_parked();
    };

    // Select in a card's menu starts the mode with it picked.
    super::select_mode::select_from_menu(&browser, w, "recent-card-0");
    assert!(w.update(|_, c| browser.read(c).select));
    assert_eq!(picked(w), 1);
    assert!(w.debug_bounds("pick-circle").is_some());
    assert!(w.debug_bounds("selection-bar").is_some());
    // A click on a row picks it rather than opening it.
    click(w, "recent-row-4");
    assert_eq!(picked(w), 2);
    assert_eq!(
        w.update(|_, c| browser.read(c).test_launches.as_ref().unwrap().len()),
        0
    );
    // Select all, then Copy from the bar, which ends the mode.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::SelectAll, win, c)));
    assert_eq!(picked(w), 5);
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Copy(None), win, c)));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.select);
        assert_eq!(s.copy.as_ref().map(|f| f.items.len()), Some(5));
    });
    // Out of the mode, a click opens again.
    click(w, "recent-row-4");
    assert_eq!(
        w.update(|_, c| browser.read(c).test_launches.as_ref().unwrap().len()),
        1
    );
}

#[skaera::test]
fn a_click_between_two_cards_lets_the_chosen_ones_go(cx: &mut TestAppContext) {
    use skaera::MouseButton;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["a.txt", "b.txt", "c.txt", "d.txt"]
        .iter()
        .map(|n| elsewhere.path().join(n))
        .collect();
    for f in &files {
        fs::write(f, b"x").unwrap();
    }
    fs::write(root.path().join("local.txt"), b"x").unwrap();
    let xbel = root.path().join("recently-used.xbel");
    history(
        &xbel,
        &files.iter().map(|f| f.as_path()).collect::<Vec<_>>(),
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(1200.), skaera::px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.recent_file = Some(xbel.clone())));
    until(w, |w| w.debug_bounds("entry-local.txt").is_some());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowRecent, w, c)));
    until(w, |w| w.debug_bounds("recent-card-1").is_some());
    let picked = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).recent_selected.len());
    let press =
        |w: &mut VisualTestContext, at: skaera::Point<skaera::Pixels>, modifiers: Modifiers| {
            w.simulate_mouse_move(at, None, modifiers);
            w.simulate_mouse_down(at, MouseButton::Left, modifiers);
            w.simulate_mouse_up(at, MouseButton::Left, modifiers);
            w.run_until_parked();
        };
    let first = w.debug_bounds("recent-card-0").unwrap();
    let second = w.debug_bounds("recent-card-1").unwrap();
    // Each card hugs its picture: there's room between them, the page's.
    assert!(
        second.left() - first.right() > skaera::px(40.),
        "{first:?} {second:?}"
    );
    press(w, first.center(), Modifiers::control());
    assert_eq!(picked(w), 1);
    let between = skaera::point((first.right() + second.left()) / 2., first.center().y);
    press(w, between, Modifiers::default());
    assert_eq!(picked(w), 0);
}

#[skaera::test]
fn recent_refresh_ignores_stale_results_and_reconciles_item_identity(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let item = |name: &str, inode| crate::recent::Item {
        version: None,
        path: root.path().join(name),
        inode,
        directory: false,
        link: false,
        when: 0,
        downloaded: false,
        captured: false,
    };
    let focused = item("focused.txt", 1);
    let removed = item("removed.txt", 2);
    let added = item("new.txt", 3);
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.here_mut().recent = true;
            s.recent_loading = true;
            s.recent_load_generation = 2;
            s.recent_items = vec![focused.clone(), removed.clone()];
            s.recent_focus = Some(0);
            s.recent_selected
                .insert(focused.path.clone(), focused.inode);
            s.recent_selected
                .insert(removed.path.clone(), removed.inode);

            s.apply_recent(1, Ok(vec![]), c);
            assert!(s.recent_loading);
            assert_eq!(s.recent_items.len(), 2);

            s.apply_recent(2, Ok(vec![added.clone(), focused.clone()]), c);
            assert!(!s.recent_loading);
            assert_eq!(s.recent_focus, Some(1));
            assert_eq!(
                s.picked_paths(),
                vec![(focused.path.clone(), focused.inode)]
            );
            assert_eq!(s.picked_count(), 1);

            let mut replacement = focused.clone();
            replacement.inode += 10;
            s.recent_load_generation = 3;
            s.apply_recent(3, Ok(vec![replacement]), c);
            assert!(s.recent_focus.is_none());
            assert_eq!(s.picked_count(), 0);

            s.stop_recent_updates();
            s.here_mut().recent = false;
            s.apply_recent(3, Ok(vec![added]), c);
            assert_eq!(s.recent_items[0].path, focused.path);
        });
    });
}

#[skaera::test]
fn history_restores_recent_over_its_original_folder_in_both_directions(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("a");
    let b = root.path().join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(a.clone(), w, c));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.recent_file = None;
            s.recent_downloads = None;
            s.recent_sandboxes.clear();
            s.dispatch(Cmd::ShowRecent, w, c);
            s.dispatch(Cmd::Go(b.clone()), w, c);
            s.dispatch(Cmd::Back, w, c);
            assert!(s.here().recent);
            assert_eq!(s.here().path, a);
            s.dispatch(Cmd::Back, w, c);
            assert!(!s.here().recent);
            assert_eq!(s.here().path, a);
            s.dispatch(Cmd::Forward, w, c);
            assert!(s.here().recent);
            assert_eq!(s.here().path, a);
            s.dispatch(Cmd::Forward, w, c);
            assert!(!s.here().recent);
            assert_eq!(s.here().path, b);
        });
    });
}

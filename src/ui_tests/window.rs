//! Tabs, the header and the window.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn location_transition_reverses_and_departing_editor_is_passive(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    w.run_until_parked();
    let bounds = w.debug_bounds("location").unwrap();
    // Step a frozen motion clock so reversal is measured exactly, not against
    // however long the scheduler took between samples.
    let mut clock = TestClock::freeze();
    w.simulate_keystrokes("ctrl-l");
    w.run_until_parked();
    clock.advance(70);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let before = w.update(|_, c| browser.read(c).location_reveal.sample().0);
    assert!(before > 0. && before < 1.);
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    let after = w.update(|_, c| browser.read(c).location_reveal.sample().0);
    assert!((after - before).abs() < 1e-6);
    assert!(w.debug_bounds("inline-location").is_none());
    assert!(w.debug_bounds("departing-location").is_some());
    assert_eq!(w.debug_bounds("location").unwrap(), bounds);
    // The outgoing visual must not intercept a fresh double click on the
    // title, which opens it to type in.
    double_click(w, bounds.center());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Location)));
        assert!(s.field.is_some());
        assert!((s.location_reveal.sample().0 - after).abs() < 1e-6);
    });
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).location_field.is_none()));
    assert!(w.debug_bounds("departing-location").is_none());
}
#[skaera::test]
fn long_location_keeps_header_actions_reachable(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let folder = root
        .path()
        .join("Jellyfiche-caption-slide-source-with-a-long-unbroken-directory-name");
    fs::create_dir(&folder).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(folder.clone(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    w.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    for touch in [false, true] {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                // The resting layout: the sidebar doesn't slide between widths.
                s.animations = false;
                s.touch = touch;
                c.notify()
            })
        });
        for width in [320., 390., 600., 768., 1024., 1440.] {
            let handle = w.cx.windows()[0];
            w.cx.simulate_window_resize(handle, skaera::size(skaera::px(width), skaera::px(640.)));
            w.run_until_parked();
            // The header's last control: Sort (the main menu is the
            // sidebar's, or the places page's at phone width).
            let menu = w.debug_bounds("sort").unwrap();
            assert!(menu.right() <= skaera::px(width));
            if width < 600. {
                // At phone width the folder's name is the page's title,
                // centred in the header between Back and the menu, cut to
                // fit.
                let back = w.debug_bounds("page-back").unwrap();
                let title = w.debug_bounds("page-title").unwrap();
                assert!(back.right() <= menu.left());
                assert!(title.left() >= back.right() && title.right() <= menu.left());
                assert!(title.top() < menu.bottom() && title.bottom() > menu.top());
                continue;
            }
            // The main menu (☰) is at the end of the sidebar's header, as
            // Cubby's is.
            let main_menu = w.debug_bounds("actions").expect("the main menu");
            let sidebar_header = w.debug_bounds("places-title").unwrap();
            assert!(
                main_menu.left() >= sidebar_header.left()
                    && main_menu.right() <= sidebar_header.right()
                    && main_menu.top() >= sidebar_header.top(),
                "{main_menu:?} in {sidebar_header:?}"
            );
            let location = w.debug_bounds("location").unwrap();
            let back = w.debug_bounds("back").unwrap();
            assert!(location.size.width >= skaera::px(32.));
            assert!(back.right() <= location.left());
            assert!(location.right() <= menu.left());
        }
    }
    let location = w.debug_bounds("location").unwrap();
    double_click(w, location.center());
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).field.as_ref().unwrap().read(c).text(),
            folder.to_str().unwrap()
        )
    });
}
#[skaera::test]
fn list_view_zooms_and_keeps_the_header_edge_below_titles(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    for i in 0..80 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::View, win, c)
        })
    });
    until(w, |w| w.debug_bounds("entry-item-000.txt").is_some());
    let height =
        |w: &mut VisualTestContext| w.debug_bounds("entry-item-000.txt").unwrap().size.height;
    // A 56 px row, drawn at the default zoom (design::BASE_ZOOM); a zoom
    // step up makes it 70 at that scale.
    let row = |height: f32| px(height * crate::design::BASE_ZOOM);
    assert_eq!(height(w), row(56.));
    w.simulate_keystrokes("ctrl-=");
    w.run_until_parked();
    assert_eq!(height(w), row(70.));
    w.simulate_keystrokes("ctrl-0");
    w.run_until_parked();
    assert_eq!(height(w), row(56.));
    // Scrolled, the header's edge falls under the column titles, not over them.
    w.update(|_, c| {
        let s = browser.read(c);
        let h = s.here().scroll.0.borrow().base_handle.clone();
        h.set_offset(skaera::point(px(0.), px(-200.)));
    });
    w.update(|win, _| win.refresh());
    until(w, |w| w.debug_bounds("page-view-top-shadow").is_some());
    let titles = w.debug_bounds("list-header").unwrap();
    let edge = w.debug_bounds("page-view-top-shadow").unwrap();
    assert!(
        (edge.top() - titles.bottom()).abs() < px(1.),
        "{edge:?} {titles:?}"
    );
}
#[skaera::test]
fn clicking_a_folder_in_the_location_goes_there(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let here = root.path().join("alpha/beta/gamma");
    fs::create_dir_all(&here).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(here.clone(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.run_until_parked();
    let path = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).here().path.clone());
    let editing = |w: &mut VisualTestContext| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Location)))
    };
    // The folders on the way are buttons, ending with the folder shown.
    let crumbs = w.update(|_, c| {
        browser
            .read(c)
            .crumbs()
            .into_iter()
            .map(|c| (c.label, c.path))
            .collect::<Vec<_>>()
    });
    let n = crumbs.len();
    assert_eq!(crumbs[n - 1], ("gamma".into(), here.clone()));
    assert_eq!(crumbs[n - 3], ("alpha".into(), root.path().join("alpha")));
    assert!(w.debug_bounds("crumb-current").is_some());
    // One click on a folder on the way goes there at once.
    let alpha: &'static str = Box::leak(format!("crumb-{}", n - 3).into_boxed_str());
    let at = w.debug_bounds(alpha).unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    assert_eq!(path(w), root.path().join("alpha"));
    assert!(!editing(w));
    // A click on the folder shown opens the location to type in.
    let current = w.debug_bounds("crumb-current").unwrap().center();
    w.simulate_click(current, Default::default());
    w.run_until_parked();
    assert_eq!(path(w), root.path().join("alpha"));
    assert!(editing(w));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert!(!editing(w));
    // So does a click past the end of the path.
    let location = w.debug_bounds("location").unwrap();
    w.simulate_click(
        skaera::point(location.right() - skaera::px(4.), location.center().y),
        Default::default(),
    );
    w.run_until_parked();
    assert!(editing(w));
}

#[skaera::test]
fn the_location_starts_from_home_as_a_house(cx: &mut TestAppContext) {
    let home = jellyfiche_core::dirs::home_dir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(home.clone(), w, c));
    w.run_until_parked();
    w.update(|_, c| {
        let crumbs = browser.read(c).crumbs();
        assert_eq!(crumbs.len(), 1);
        assert_eq!(crumbs[0].label, "Home");
        assert_eq!(crumbs[0].icon, Some("house"));
        assert_eq!(crumbs[0].path, home);
    });
}

#[skaera::test]
fn the_location_sits_left_and_keeps_its_end_when_cut(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(1100.), px(600.)));
    w.run_until_parked();
    // A short path starts at the bar's left.
    let location = w.debug_bounds("location").unwrap();
    let first = w.debug_bounds("crumb-0").unwrap();
    assert!(
        first.left() - location.left() < px(12.),
        "{first:?} in {location:?}"
    );
    // One too long for the bar is cut at its start, the folder shown in view.
    let deep = (0..30).fold(root.path().to_path_buf(), |p, i| {
        p.join(format!("folder-{i:02}"))
    });
    fs::create_dir_all(&deep).unwrap();
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(deep.clone()), w, c)));
    until(w, |w| w.update(|_, c| browser.read(c).here().path == deep));
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    let location = w.debug_bounds("location").unwrap();
    let current = w.debug_bounds("crumb-current").unwrap();
    assert!(
        current.right() <= location.right(),
        "{current:?} in {location:?}"
    );
    assert!(current.left() > location.left());
    assert!(w.debug_bounds("crumb-0").unwrap().left() < location.left());
}

/// A double click on the header's empty part, as a person makes it.
fn double_click_header(w: &mut VisualTestContext) {
    let at = w.debug_bounds("main-drag").unwrap().center();
    double_click(w, at);
}

#[skaera::test]
fn double_clicking_the_header_does_nothing_when_gnome_says_none(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    w.update(|_, c| c.set_global(skaera::widgets::window::TitlebarAction::Nothing));
    double_click_header(w);
}

// The test window can't maximize, and says so: reaching it is the point.
#[skaera::test]
#[should_panic(expected = "not implemented")]
fn double_clicking_the_header_maximizes_as_gnome_does(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    w.update(|_, c| c.set_global(skaera::widgets::window::TitlebarAction::ToggleMaximize));
    double_click_header(w);
}

#[skaera::test]
fn at_phone_width_pages_stack_under_two_tabs(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("child");
    fs::create_dir(&child).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    w.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(390.), skaera::px(800.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.run_until_parked();
    let tap = |w: &mut VisualTestContext, id: &'static str| {
        let at = w
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("{id}"))
            .center();
        w.simulate_click(at, Default::default());
        w.run_until_parked();
    };
    let state = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let s = browser.read(c);
            (s.page_title(), s.page_back().map(|(name, _)| name))
        })
    };
    // A folder fills the window, its name the title; back leads to Browse.
    assert!(w.debug_bounds("tab-bar").is_some());
    assert!(w.debug_bounds("location").is_none());
    let name = root
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(state(w), (name.clone(), Some("Browse".into())));
    // Into a folder: back names the one before.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(child.clone()), win, c)));
    w.run_until_parked();
    assert_eq!(state(w), ("child".into(), Some(name.clone())));
    // A Trash is called that, not what its folder is.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.trash_home = Some("/nowhere/Trash".into());
            assert_eq!(s.folder_title("/nowhere/Trash/files".as_ref()), "Trash");
            assert_eq!(s.folder_title("/nowhere/Trash/files/old".as_ref()), "old");
        })
    });
    tap(w, "page-back");
    assert_eq!(state(w), (name.clone(), Some("Browse".into())));
    // Back to Browse: its list of places, with no back of its own.
    tap(w, "page-back");
    assert_eq!(state(w), ("Browse".into(), None));
    assert!(w.debug_bounds("browse-page").is_some());
    assert!(w.debug_bounds("page-search").is_none());
    // A place opened from it: back leads to Browse again.
    // Its rows are the sidebar's own, inside the page.
    let page = w.debug_bounds("browse-page").unwrap();
    let home_row = w.debug_bounds("home").unwrap();
    assert!(
        page.contains(&home_row.center()),
        "{home_row:?} in {page:?}"
    );
    tap(w, "home");
    let home = w.update(|_, c| browser.read(c).home.clone());
    w.update(|_, c| assert_eq!(browser.read(c).here().path, home));
    assert_eq!(state(w), ("Home".into(), Some("Browse".into())));
    assert!(w.debug_bounds("page-search").is_some());
    // The Recent tab, then Browse: back to the folder, not the list.
    tap(w, "tab-recent");
    assert_eq!(state(w), ("Recent".into(), None));
    tap(w, "tab-browse");
    w.update(|_, c| assert!(!browser.read(c).here().recent && !browser.read(c).browse_root));
    // Back from it leads to Browse's list, not to Recent, by the button or
    // by Alt+Left.
    assert_eq!(state(w), ("Home".into(), Some("Browse".into())));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Back, win, c)));
    w.run_until_parked();
    assert_eq!(state(w), ("Browse".into(), None));
    tap(w, "home");
    tap(w, "tab-recent");
    tap(w, "tab-browse");
    // Browse again, on its own tab: the list.
    tap(w, "tab-browse");
    assert_eq!(state(w).0, "Browse");
    // The Trash takes a moment to open: the list stays until it has, and is
    // where back leads.
    let trash = tempfile::tempdir().unwrap();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.trash_home = Some(trash.path().join("Trash"));
            s.dispatch(Cmd::ShowTrash, win, c);
            assert!(s.browse_root && !s.viewing_trash());
        })
    });
    until(w, |w| w.update(|_, c| browser.read(c).viewing_trash()));
    assert_eq!(state(w), ("Trash".into(), Some("Browse".into())));
    tap(w, "page-back");
    assert_eq!(state(w), ("Browse".into(), None));
    // Wide again, the sidebar and the path are back, the tabs gone.
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(1100.), skaera::px(800.)));
    w.run_until_parked();
    assert!(w.debug_bounds("tab-bar").is_none());
    assert!(w.debug_bounds("location").is_some());
}
/// A folder opened from Recent slides over it, as over any page.
#[skaera::test]
fn at_phone_width_a_folder_slides_over_recent(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("child")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(390.), skaera::px(800.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::ShowRecent, win, c)
        })
    });
    w.run_until_parked();
    let mut clock = super::browser::TestClock::freeze();
    let child = root.path().join("child");
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.dispatch(Cmd::Go(child), win, c)
        })
    });
    clock.advance(120);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let coming = w.debug_bounds("swiped-coming").unwrap();
    assert!(coming.left() > skaera::px(0.), "{coming:?}");
    let recent = w.debug_bounds("recent-page").unwrap();
    assert!(recent.left() < skaera::px(30.), "{recent:?}");
    // It's there still, not Recent, under it.
    w.update(|_, c| assert!(!browser.read(c).here().recent));
}
#[skaera::test]
fn at_phone_width_pages_slide_in_and_the_tabs_edge_shows_over_content(cx: &mut TestAppContext) {
    use super::browser::TestClock;
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("child");
    fs::create_dir(&child).unwrap();
    for i in 0..40 {
        fs::write(root.path().join(format!("file-{i:02}")), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    w.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(800.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    until(w, |w| {
        w.debug_bounds("entry-file-39").is_some() || w.debug_bounds("entry-file-00").is_some()
    });
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // The folder runs on under the tabs: the header's edge lies along them.
    assert!(w.debug_bounds("phone-view-bottom-shadow").is_some());
    let title = w.debug_bounds("page-title").unwrap();
    let tile = w.debug_bounds("entry-file-00").unwrap();
    let mut clock = TestClock::freeze();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.dispatch(Cmd::Go(child.clone()), win, c)
        })
    });
    w.run_until_parked();
    // At first the folder left is just where it was, drawn as it was.
    assert_eq!(w.debug_bounds("departing-file-00").unwrap(), tile);
    // The new page slides over it from the right, as it stays; all
    // within the window.
    clock.advance(120);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let coming = w.debug_bounds("swiped-coming").unwrap();
    let leaving = w.debug_bounds("swiped-leaving").unwrap();
    assert!(
        coming.left() > px(0.) && coming.left() < px(390.),
        "{coming:?}"
    );
    assert_eq!(leaving.left(), px(0.));
    // It comes as a whole: its title and search field are as far along.
    let along = coming.left();
    assert_eq!((coming.top(), leaving.top()), (px(0.), px(0.)));
    let name = w.debug_bounds("page-title").unwrap();
    assert!(
        (name.center().x - along - px(195.)).abs() < px(1.),
        "{name:?}"
    );
    let search = w.debug_bounds("page-search").unwrap();
    assert!(
        search.left() > along && search.left() < along + px(60.),
        "{search:?}"
    );
    let stack = w.debug_bounds("swiped-page").unwrap();
    assert_eq!((stack.left(), stack.right()), (px(0.), px(390.)));
    clock.advance(600);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(w.debug_bounds("page-title").unwrap().top(), title.top());
    assert!(w.debug_bounds("swiped-coming").is_none());
    w.update(|_, c| assert!(browser.read(c).page_slide.is_none()));
    // Going back, the folder slides off to the right, uncovering the one
    // before it.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Back, win, c)));
    clock.advance(120);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let leaving = w.debug_bounds("swiped-leaving").unwrap();
    let coming = w.debug_bounds("swiped-coming").unwrap();
    assert!(leaving.left() > px(0.), "{leaving:?}");
    assert_eq!(coming.left(), px(0.));
    // The folder is read again on the way back: its edge shows once its
    // files are there.
    clock.advance(600);
    until(w, |w| w.debug_bounds("entry-file-00").is_some());
    // Scrolled to its end, the edge along the tabs fades out, as the
    // header's does, rather than going at once.
    for _ in 0..2 {
        clock.advance(600);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    let edge =
        |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).tab_edge.borrow().sample().0);
    assert!(edge(w) > 0.99, "{}", edge(w));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let handle = s.here().scroll.0.borrow().base_handle.clone();
            let end = handle.max_offset().height;
            handle.set_offset(skaera::point(px(0.), -end));
            c.notify()
        })
    });
    w.run_until_parked();
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let fading = edge(w);
    assert!(fading > 0.05 && fading < 0.95, "{fading}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!(edge(w) < 0.01, "{}", edge(w));
    drop(clock);
}
#[skaera::test]
fn browse_at_phone_width_keeps_its_scrollbar_inside_and_its_tabs_edge_fades(
    cx: &mut TestAppContext,
) {
    use super::browser::TestClock;
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    // Short enough that the places run on under the tabs.
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(360.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::BrowseRoot, win, c)
        })
    });
    w.run_until_parked();
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let bar = w
        .debug_bounds("browse-scrollbar")
        .expect("the list scrolls");
    assert!(bar.right() <= px(390.), "{bar:?}");
    let edge =
        |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).tab_edge.borrow().sample().0);
    assert!(edge(w) > 0.99, "{}", edge(w));
    let mut clock = TestClock::freeze();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            let handle = s.browse_scroll.handle.clone();
            let end = handle.max_offset().height;
            handle.set_offset(skaera::point(px(0.), -end));
            c.notify()
        })
    });
    w.run_until_parked();
    // It's under way at once: a few frames in, it has visibly begun.
    clock.advance(30);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let begun = 1. - edge(w);
    assert!(begun > 0.15, "{begun}");
    clock.advance(30);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let fading = edge(w);
    assert!(fading > 0.05 && fading < 0.95, "{fading}");
    // Still well under way a tenth of a second in: it fades, rather than
    // popping out in a frame or two.
    clock.advance(50);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let midway = edge(w);
    assert!(midway > 0.2 && midway < 0.8, "{midway}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!(edge(w) < 0.01);
    drop(clock);
}
#[skaera::test]
fn a_press_on_a_scrollbar_track_glides_to_where_it_was_made(cx: &mut TestAppContext) {
    use super::browser::TestClock;
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..400 {
        fs::write(root.path().join(format!("file-{i:03}")), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(900.), px(600.)));
    until(w, |w| w.debug_bounds("entry-file-000").is_some());
    let scroll = w.update(|_, c| browser.read(c).here().scroll.0.borrow().base_handle.clone());
    let offset = |_: &mut VisualTestContext| f32::from(scroll.offset().y);
    // The bar is there once the view has scrolled; scroll a little.
    scroll.set_offset(point(px(0.), px(-10.)));
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let bar = w.debug_bounds("file-scrollbar").expect("the bar shows");
    let viewport = f32::from(scroll.bounds().size.height);
    let range = f32::from(scroll.max_offset().height);
    // Pressed three quarters down the track, well below the thumb.
    let at = point(bar.center().x, bar.top() + bar.size.height * 0.75);
    let y = f32::from(at.y - bar.top());
    let target = skaera::widgets::collections::scrollbar::Geometry::new(viewport, range, -10.)
        .unwrap()
        .offset_at(y);
    let mut clock = TestClock::freeze();
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    // On its way there, not a page's jump: quick, not instant.
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let midway = offset(w);
    assert!(midway < -10. && midway > target, "{midway} toward {target}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!(
        (offset(w) - target).abs() < 0.5,
        "{} at {target}",
        offset(w)
    );
    // Far down the list: much more than the page a press used to move.
    assert!(-target > viewport * 2., "{target}");
    drop(clock);
}
#[skaera::test]
fn a_press_on_a_panel_scrollbar_track_goes_where_it_was_made(cx: &mut TestAppContext) {
    use super::browser::TestClock;
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(360.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::BrowseRoot, win, c)
        })
    });
    w.run_until_parked();
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let scroll = w.update(|_, c| browser.read(c).browse_scroll.handle.clone());
    let bar = w
        .debug_bounds("browse-scrollbar")
        .expect("the list scrolls");
    let range = f32::from(scroll.max_offset().height);
    let viewport = f32::from(scroll.bounds().size.height);
    // Pressed at the track's foot: the thumb goes to the end.
    let at = point(bar.center().x, bar.bottom() - px(2.));
    let y = f32::from(at.y - bar.top()) - skaera::widgets::collections::scrollbar::TRACK_INSET;
    let target = skaera::widgets::collections::scrollbar::Geometry::new(viewport, range, 0.)
        .unwrap()
        .offset_at(y);
    let mut clock = TestClock::freeze();
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let midway = f32::from(scroll.offset().y);
    assert!(midway < 0. && midway > target, "{midway} toward {target}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert!((f32::from(scroll.offset().y) - target).abs() < 0.5);
    drop(clock);
}
#[skaera::test]
fn header_edges_stay_clear_of_the_window_outline(cx: &mut TestAppContext) {
    use skaera::{point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..200 {
        fs::write(root.path().join(format!("file-{i:03}")), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(1100.), px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    until(w, |w| w.debug_bounds("entry-file-000").is_some());
    let scroll = w.update(|_, c| browser.read(c).here().scroll.0.borrow().base_handle.clone());
    scroll.set_offset(point(px(0.), px(-200.)));
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // The outline is a see-through line over everything: an edge running
    // under it darkened it. The edge stops a point short of the window's
    // side.
    let window = w.update(|win, _| win.viewport_size());
    let edge = w
        .debug_bounds("page-view-top-shadow")
        .expect("the edge shows");
    assert_eq!(edge.right(), window.width - px(crate::design::EDGE_CLEAR));
}
#[skaera::test]
fn at_phone_width_search_is_typed_in_the_pages_own_field(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    for name in ["apple.txt", "banana.txt"] {
        fs::write(root.path().join(name), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    // A folder's page, not the Browse list a window starts on at phone width.
    w.update(|_, c| browser.update(c, |s, _| s.at_start = false));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(800.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    until(w, |w| w.debug_bounds("entry-apple.txt").is_some());
    let field = w.debug_bounds("page-search").unwrap();
    w.simulate_click(field.center(), Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Search))));
    // Typed in place: no second bar opens below, and the field keeps its
    // place across, Cancel beside it; the title has folded away above.
    assert!(w.debug_bounds("search-controls").is_none());
    let typing = w.debug_bounds("page-search").unwrap();
    let input = w.debug_bounds("search-input").unwrap();
    assert!(typing.contains(&input.center()));
    assert_eq!(typing.left(), field.left());
    let cancel = w.debug_bounds("search-cancel").expect("Cancel shows");
    assert!(cancel.left() >= typing.right());
    // The title is the header's: the field stays where it was.
    assert_eq!(typing.top(), field.top(), "{typing:?} moved from {field:?}");
    w.simulate_input("ban");
    until(w, |w| {
        w.update(|_, c| browser.read(c).search_hits.len() == 1)
    });
    // Cancel ends it: the field as it was, the title back.
    let at = w.debug_bounds("search-cancel").unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    assert_eq!(w.debug_bounds("page-search").unwrap(), field);
}
#[skaera::test]
fn only_a_narrow_band_outside_the_window_resizes_it(cx: &mut TestAppContext) {
    use skaera::widgets::window::{RESIZE_INSET, RESIZE_REACH};
    use skaera::{InteractiveElement, IntoElement, Render, Styled, div, px};
    struct Framed;
    impl Render for Framed {
        fn render(
            &mut self,
            _: &mut skaera::Window,
            _: &mut skaera::Context<Self>,
        ) -> impl IntoElement {
            skaera::widgets::window::frame(
                div().size_full().debug_selector(|| "framed".into()),
                true,
                &test_style(),
            )
        }
    }
    let (_view, w) = cx.add_window_view(|_, _| Framed);
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(800.), px(600.)));
    w.run_until_parked();
    let window = w.debug_bounds("framed").unwrap();
    // The shadow keeps its room.
    assert_eq!(window.left(), px(RESIZE_INSET));
    // Each side's band lies just outside the window, `RESIZE_REACH` wide;
    // the shadow beyond it takes no presses.
    let top = w.debug_bounds("resize-Top").unwrap();
    assert_eq!(
        (top.top(), top.bottom()),
        (window.top() - px(RESIZE_REACH), window.top())
    );
    let left = w.debug_bounds("resize-Left").unwrap();
    assert_eq!(
        (left.left(), left.right()),
        (window.left() - px(RESIZE_REACH), window.left())
    );
    let right = w.debug_bounds("resize-Right").unwrap();
    assert_eq!(right.left(), window.right());
    assert_eq!(right.right(), window.right() + px(RESIZE_REACH));
    // A corner reaches as far out and as far in.
    let corner = w.debug_bounds("resize-TopLeft").unwrap();
    assert_eq!(
        corner.origin,
        skaera::point(
            window.left() - px(RESIZE_REACH),
            window.top() - px(RESIZE_REACH)
        )
    );
    assert_eq!(corner.size.width, px(2. * RESIZE_REACH));
    const { assert!(RESIZE_REACH < RESIZE_INSET) };
}
#[skaera::test]
fn browse_opens_first_at_phone_width_its_places_in_sections(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(800.)));
    // As if first laid out at this width: it starts on Browse's list.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.at_start = true;
            s.browse_root = false;
            c.notify()
        })
    });
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).browse_root));
    // The sidebar's rows in its sections, full screen: Home, then Storage's
    // Trash and Filesystem.
    let home = w.debug_bounds("home").unwrap();
    let trash = w.debug_bounds("trash").unwrap();
    let filesystem = w.debug_bounds("root").unwrap();
    assert!(trash.top() > home.bottom());
    assert!(filesystem.top() > trash.bottom());
    assert!(home.size.width > px(300.), "{home:?}");
    // The filesystem's free space is measured for its row, off the main
    // thread.
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .browse_free
                .contains_key(std::path::Path::new("/"))
        })
    });
    // Widened, then narrowed again, it stays where it is.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(root.path().into()), win, c)));
    w.cx.simulate_window_resize(handle, skaera::size(px(1000.), px(800.)));
    w.run_until_parked();
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(800.)));
    w.run_until_parked();
    w.update(|_, c| assert!(!browser.read(c).browse_root));
}
#[skaera::test]
fn the_browse_tab_returns_to_the_list_and_back_is_an_icon(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("child")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(px(390.), px(800.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::BrowseRoot, win, c)
        })
    });
    w.run_until_parked();
    let tap = |w: &mut VisualTestContext, id: &'static str| {
        let at = w
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("{id}"))
            .center();
        w.simulate_click(at, Default::default());
        w.run_until_parked();
    };
    // On Browse's list, Recent, then Browse: back on the list, not in the
    // folder underneath it.
    tap(w, "tab-recent");
    w.update(|_, c| assert!(browser.read(c).here().recent));
    tap(w, "tab-browse");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.here().recent && s.browse_root, "back on the list");
    });
    // From a folder, Recent then Browse goes back to the folder.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Go(root.path().join("child")), win, c)
        })
    });
    w.run_until_parked();
    tap(w, "tab-recent");
    tap(w, "tab-browse");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.browse_root && s.here().path.ends_with("child"));
    });
    // Back: an icon alone, as every page's header has it.
    let button = w.debug_bounds("page-back").unwrap();
    assert_eq!(button.size.width, button.size.height);
    let nodes = w.a11y_nodes();
    assert!(
        nodes
            .iter()
            .any(|(role, label, ..)| *role == skaera::Role::Button
                && label.as_deref() == Some("Back"))
    );
}

/// Every control a screen reader can reach has a name, says what it is,
/// and says its state: which place and page are shown, which switches are
/// on, which choice is chosen.
#[skaera::test]
fn screen_readers_get_named_controls_and_their_states(cx: &mut TestAppContext) {
    use skaera::{Role, Toggled};
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("alpha"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| crate::Browser::new(root.path().into(), w, c));
    super::browser::until(w, |w| w.debug_bounds("entry-alpha").is_some());
    // A node as the test reads it: role, name, toggled, selected.
    type Node = (Role, Option<String>, Option<Toggled>, Option<bool>);
    let unnamed = |nodes: &[Node]| {
        nodes
            .iter()
            .filter(|(role, label, ..)| {
                matches!(
                    role,
                    Role::Button | Role::Tab | Role::Switch | Role::RadioButton | Role::Heading
                ) && label.as_deref().is_none_or(str::is_empty)
            })
            .map(|n| n.0)
            .collect::<Vec<_>>()
    };
    let find = |nodes: &[Node], role: Role, name: &str| {
        nodes
            .iter()
            .find(|(r, label, ..)| *r == role && label.as_deref() == Some(name))
            .cloned()
            .unwrap_or_else(|| panic!("no {role:?} named {name}"))
    };
    let nodes = w.a11y_nodes();
    assert_eq!(unnamed(&nodes), []);
    find(&nodes, Role::Navigation, "Places");
    find(&nodes, Role::Heading, "Storage");
    find(&nodes, Role::Button, "Back");
    assert_eq!(find(&nodes, Role::Button, "Search").2, Some(Toggled::False));
    // Each place a list item, saying whether it's the one shown.
    assert_eq!(find(&nodes, Role::ListItem, "Home").3, Some(false));

    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::Settings, win, c);
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sorting),
                win,
                c,
            );
        })
    });
    let nodes = w.a11y_nodes();
    assert_eq!(unnamed(&nodes), []);
    find(&nodes, Role::TabList, "Settings");
    assert_eq!(find(&nodes, Role::Tab, "Sorting").3, Some(true));
    assert_eq!(find(&nodes, Role::Tab, "Display").3, Some(false));
    // A combo box named by its title, its value what's chosen.
    find(&nodes, Role::ComboBox, "Default sort order");

    let page = |w: &mut VisualTestContext, page| {
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::SettingsPage(page), win, c)));
        w.a11y_nodes()
    };
    let nodes = page(w, crate::view::SettingsPage::Behavior);
    assert_eq!(unnamed(&nodes), []);
    assert!(nodes.iter().any(|n| n.0 == Role::RadioGroup));
    assert_eq!(
        find(&nodes, Role::RadioButton, "Single click").2,
        Some(Toggled::True)
    );
    assert_eq!(
        find(&nodes, Role::RadioButton, "Double click").2,
        Some(Toggled::False)
    );
    let nodes = page(w, crate::view::SettingsPage::Display);
    assert_eq!(unnamed(&nodes), []);
    assert!(
        nodes.iter().any(|n| n.0 == Role::Switch && n.2.is_some()),
        "switches say whether they're on"
    );
}

#[skaera::test]
fn a_phone_sheets_shadow_is_clipped_at_the_window_edge(cx: &mut TestAppContext) {
    use skaera::{
        Bounds, Context, IntoElement, ParentElement, Pixels, Render, Styled, Window, canvas, div,
        px,
    };
    use std::{cell::Cell, rc::Rc};
    struct FramedSheet(Rc<Cell<Bounds<Pixels>>>);
    impl Render for FramedSheet {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mask = self.0.clone();
            let sheet = div()
                .absolute()
                .bottom_0()
                .w_full()
                .h(px(240.))
                .shadow(vec![skaera::widgets::dialog::sheet_shadow(&test_style())])
                .child(canvas(
                    |_, _, _| {},
                    move |_, _, win, _| mask.set(win.content_mask().bounds),
                ));
            let style = test_style();
            skaera::widgets::window::frame(
                skaera::widgets::window::surface(
                    div().relative().size_full().child(sheet),
                    true,
                    &style,
                ),
                true,
                &style,
            )
        }
    }
    let mask = Rc::new(Cell::new(Bounds::default()));
    let (_, w) = cx.add_window_view(|_, _| FramedSheet(mask.clone()));
    let size = skaera::size(px(360.), px(640.));
    w.cx.simulate_window_resize(w.cx.windows()[0], size);
    w.run_until_parked();
    let inset = px(skaera::widgets::window::RESIZE_INSET);
    assert_eq!(
        mask.get(),
        Bounds::new(
            skaera::point(inset, inset),
            skaera::size(size.width - inset * 2., size.height - inset * 2.)
        )
    );
}

/// The widgets' palette, for a test that draws the frame by itself.
fn test_style() -> skaera::widgets::Style {
    skaera::widgets::Style::for_scheme(
        "Inter".into(),
        false,
        skaera::widgets::style::DEFAULT_ACCENT,
    )
}

/// At phone width the page's title sits on the header's middle, as
/// Skaera's header bar has it, whatever is at either end: Browse's list
/// has only its main menu at the end.
#[skaera::test]
fn a_phones_page_title_sits_on_the_headers_middle(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(360.), skaera::px(700.)));
    w.run_until_parked();
    let header = w.debug_bounds("navigation-live").unwrap();
    let title = w.debug_bounds("page-title").unwrap();
    let off = (title.center().x - header.center().x).abs();
    assert!(off < skaera::px(1.), "{title:?} in {header:?}");
}

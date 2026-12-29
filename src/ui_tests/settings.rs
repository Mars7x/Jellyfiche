//! Settings.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn directory_sort_and_settings_default_are_independent(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let child = root.path().join("child");
    fs::create_dir(&child).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::Sort(crate::sorting::Sort::Size), w, c);
            s.dispatch(Cmd::ReverseSort, w, c);
            s.go(child.clone(), crate::Navigation::Open, c);
            assert_eq!(s.here().sort, crate::sorting::Sort::Name);
            assert!(!s.here().reversed);
            s.dispatch(Cmd::Settings, w, c);
        })
    });
    // Tab goes down the side list first: Display, Behavior, then Sorting,
    // which Enter shows; Tab then reaches its default order button, past
    // the rest of the list. It offers Automatic and each order.
    let focused = |w: &mut VisualTestContext, id: &'static str| {
        w.update(|win, c| browser.read(c).ring.handle(id.into(), c).is_focused(win))
    };
    let mut tabs = 0;
    while !focused(w, "settings-page-sorting") && tabs < 6 {
        w.simulate_keystrokes("tab");
        tabs += 1;
    }
    assert!(focused(w, "settings-page-sorting"), "{tabs}");
    // Skaera's dialog acts on Enter as it's let go.
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).settings_page(),
            crate::view::SettingsPage::Sorting
        )
    });
    let mut tabs = 0;
    while !focused(w, "default-order") && tabs < 6 {
        w.simulate_keystrokes("tab");
        tabs += 1;
    }
    assert!(focused(w, "default-order"), "{tabs}");
    let date = w.update(|_, c| {
        let s = browser.read(c);
        let choices = s.default_sort_choices();
        assert_eq!(choices.len(), 9);
        assert_eq!(choices[0].0, "Automatic");
        choices
            .into_iter()
            .find(|(name, _)| name == "Date modified, newest first")
            .unwrap()
            .1
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(date, w, c);
            assert_eq!(s.default_sort_label(), "Date modified, newest first");
            assert_eq!(s.here().sort, crate::sorting::Sort::Date);
            assert!(!s.show_extensions);
            // The folder sorted by size keeps its own order.
            assert_eq!(s.preferences.folder_orders(), 1);
        })
    });
    // Settings offers to reset it.
    w.update(|w, _| w.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("reset-folder-orders").is_some());
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.close(w);
            s.go(root.path().to_owned(), crate::Navigation::Back, c);
            assert_eq!(s.here().sort, crate::sorting::Sort::Size);
            assert!(s.here().reversed);
            s.dispatch(Cmd::ClearFolderOrders, w, c);
            assert_eq!(s.here().sort, crate::sorting::Sort::Date);
            assert!(!s.here().reversed);
            assert_eq!(s.preferences.folder_orders(), 0);
            s.dispatch(Cmd::SetDefaultSort(None), w, c);
            assert_eq!(s.here().sort, crate::sorting::Sort::Name);
            assert_eq!(s.default_sort_label(), "Automatic");
        })
    });
}
#[skaera::test]
fn settings_toggle_keeps_original_rename_target(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let path = prefs.path().join("settings");
    fs::write(root.path().join("clip.mp4"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-clip.mp4").is_some());
    w.simulate_keystrokes("right");
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(path.clone());
            s.dispatch(Cmd::Settings, w, c);
        })
    });
    // File extensions, on the Display page shown first.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.ring.handle("show-extensions".into(), c).focus(win)
        })
    });
    w.simulate_keystrokes("space");
    w.update(|_, c| {
        assert!(browser.read(c).show_extensions);
        assert!(matches!(browser.read(c).surface, Some(Surface::Settings)));
    });
    assert!(crate::preferences::load(&path).unwrap().show_extensions);
    w.simulate_keystrokes("space");
    w.simulate_keystrokes("escape ctrl-r");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.show_extensions);
        assert_eq!(s.field.as_ref().unwrap().read(c).text(), "clip.mp4");
    });
}
#[skaera::test]
fn settings_header_moves_the_window(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    let header = w
        .debug_bounds("settings-header-drag")
        .expect("header drag area");
    record_window(w);
    let at = point(header.left() + px(60.), header.center().y);
    w.simulate_mouse_down(at, MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        at + point(px(8.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    w.simulate_mouse_up(at, MouseButton::Left, Default::default());
    w.run_until_parked();
    assert_eq!(window_moves(w), 1, "a window move began");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(
            matches!(s.surface, Some(Surface::Settings)),
            "Settings stays open"
        );
    });
    // The close button over the header still closes Settings.
    let close = w.debug_bounds("settings-close").unwrap();
    w.simulate_mouse_move(close.center(), None, Default::default());
    w.simulate_click(close.center(), Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn settings_rows_align_and_menu_separators_reserve_space(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    for touch in [false, true] {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                s.touch = touch;
                c.notify();
            })
        });
        for width in [320., 390., 600., 768., 1024., 1440.] {
            let handle = w.cx.windows()[0];
            w.cx.simulate_window_resize(handle, skaera::size(skaera::px(width), skaera::px(640.)));
            w.run_until_parked();
            // The side list sits left of the page (at phone width, a sheet's
            // tabs lie below it); a page's rows share its
            // width, stay inside the window and keep their controls on
            // screen, on each page.
            let page = |w: &mut VisualTestContext, p: crate::view::SettingsPage| {
                w.update(|win, c| {
                    browser.update(c, |s, c| s.dispatch(Cmd::SettingsPage(p), win, c))
                });
                w.run_until_parked();
            };
            page(w, crate::view::SettingsPage::Display);
            let nav = w.debug_bounds("settings-nav").unwrap();
            let a = w.debug_bounds("show-extensions").unwrap();
            let b = w.debug_bounds("show-hidden").unwrap();
            if width < crate::design::SIDEBAR_WINDOW {
                assert!(nav.top() >= a.bottom(), "{width} {nav:?} {a:?}");
            } else {
                assert!(nav.right() <= a.left(), "{width} {nav:?} {a:?}");
            }
            assert_eq!(a.left(), b.left());
            assert_eq!(a.right(), b.right());
            assert!(a.left() >= skaera::px(12.) && a.right() <= skaera::px(width - 12.));
            assert!(a.top() < b.top());
            assert!(a.size.height >= skaera::px(48.));
            page(w, crate::view::SettingsPage::Behavior);
            let single = w.debug_bounds("open-single").unwrap();
            let double = w.debug_bounds("open-double").unwrap();
            let row = w.debug_bounds("open-items-with").unwrap_or(a);
            assert!(
                single.right() <= double.left() && double.right() <= skaera::px(width - 12.),
                "{width} {single:?} {double:?} {row:?}"
            );
            // At phone width they're under their words, sharing the row.
            let row = w.debug_bounds("open-items-row").unwrap();
            if width < 400. {
                assert!(
                    single.top() > row.center().y - skaera::px(8.),
                    "{single:?} {row:?}"
                );
                assert!(double.right() > row.right() - skaera::px(8.));
                assert!(row.size.height < skaera::px(100.), "{row:?}");
            }
            page(w, crate::view::SettingsPage::Sorting);
            let order = w.debug_bounds("default-order").unwrap();
            assert_eq!(order.left(), a.left());
            assert!(order.right() <= skaera::px(width - 12.));
        }
    }
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.close(win);
            c.notify();
        })
    });
    w.run_until_parked();
    w.simulate_mouse_down(
        skaera::point(skaera::px(400.), skaera::px(180.)),
        skaera::MouseButton::Right,
        Default::default(),
    );
    w.run_until_parked();
    let separators = w.update(|_, c| {
        menu_rows(browser.read(c))
            .iter()
            .enumerate()
            .filter_map(|(i, (label, _))| label.separator.then_some(i))
            .collect::<Vec<_>>()
    });
    assert!(!separators.is_empty());
    let selectors = [
        "menu-choice-0",
        "menu-choice-1",
        "menu-choice-2",
        "menu-choice-3",
        "menu-choice-4",
        "menu-choice-5",
        "menu-choice-6",
        "menu-choice-7",
    ];
    for i in separators {
        let before = w.debug_bounds(selectors[i - 1]).unwrap();
        let after = w.debug_bounds(selectors[i]).unwrap();
        assert_eq!(
            after.top() - before.bottom(),
            // Skaera's menu separator: a hairline with room either side.
            skaera::px(11.)
        );
    }
}
#[skaera::test]
fn settings_switches_keep_settings_open_and_save(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    for id in ["show-thumbnails", "show-hidden"] {
        let at = w.debug_bounds(id).unwrap().center();
        w.simulate_click(at, Default::default());
        w.run_until_parked();
        w.update(|_, c| {
            assert!(
                matches!(browser.read(c).surface, Some(Surface::Settings)),
                "{id}"
            );
        });
    }
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.preferences.hide_thumbnails && s.preferences.show_hidden);
    });
    let saved = fs::read_to_string(prefs.path().join("settings")).unwrap();
    assert!(saved.contains("show_thumbnails=false") && saved.contains("show_hidden=true"));
}
#[skaera::test]
fn settings_hide_standard_sidebar_folders(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let downloads = root.path().join("Downloads");
    fs::create_dir(&downloads).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs.path().join("settings"));
            s.found_places = vec![crate::places::Place {
                name: "Downloads".into(),
                bookmark: false,
                icon: "download",
                path: downloads.clone(),
                standard: Some(2),
            }];
            s.filter_places();
            s.dispatch(Cmd::Settings, win, c);
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sidebar),
                win,
                c,
            );
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("place-downloads").is_some());
    w.update(|_, c| assert_eq!(browser.read(c).places.len(), 1));
    let at = w.debug_bounds("place-downloads").unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.places.is_empty(), "Downloads is hidden from the sidebar");
        assert!(matches!(s.surface, Some(Surface::Settings)));
        // Dragged to the sidebar, it would come back.
        assert!(s.may_pin(&downloads));
    });
    assert!(
        fs::read_to_string(prefs.path().join("settings"))
            .unwrap()
            .contains("\nhidden_places=desktop,downloads,public,templates\n")
    );
    let bookmarks = prefs.path().join("bookmarks");
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.bookmarks = Some(bookmarks.clone());
            s.dispatch(Cmd::Pin(vec![downloads.clone()]), win, c)
        })
    });
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.places.len(), 1);
        // Shown, as its switch in Settings has it: not a bookmark too.
        assert!(!s.preferences.place_hidden(2) && !s.may_pin(&downloads));
    });
    assert!(!bookmarks.exists());
}
/// Settings, Sidebar lists the folders pinned, and takes them off again.
#[skaera::test]
fn settings_lists_pinned_folders(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let work = root.path().join("Work");
    fs::create_dir(&work).unwrap();
    let bookmarks = root.path().join("bookmarks");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(root.path().join("settings"));
            s.bookmarks = Some(bookmarks.clone());
            s.found_places.clear();
            s.dispatch(Cmd::Settings, win, c);
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sidebar),
                win,
                c,
            );
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("pinned-empty").is_some());
    assert!(w.debug_bounds("pinned-add-first").is_some());
    // As choosing one adds it. This computer's own bookmarks are read too:
    // only the one pinned here counts.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Pin(vec![work.clone()]), win, c);
            assert!(matches!(s.surface, Some(Surface::Settings)));
        })
    });
    until(w, |w| w.update(|_, c| browser.read(c).is_pinned(&work)));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.found_places.retain(|p| p.path == work);
            c.notify()
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("pinned-0-row").is_some());
    assert!(w.debug_bounds("pinned-add").is_some());
    assert!(w.debug_bounds("pinned-empty").is_none());
    // The toast saying so is over Settings: closing it leaves them open.
    let close = w.debug_bounds("toast-dismiss").unwrap().center();
    w.simulate_click(close, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.toasts.read(c).current().is_none());
        assert!(matches!(s.surface, Some(Surface::Settings)));
    });
    let remove = w.debug_bounds("pinned-0").unwrap().center();
    w.simulate_click(remove, Default::default());
    until(w, |w| w.update(|_, c| !browser.read(c).is_pinned(&work)));
    assert_eq!(fs::read_to_string(&bookmarks).unwrap(), "");
    assert!(work.is_dir());
}
#[skaera::test]
fn settings_choose_how_items_open_and_list_every_standard_folder(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            // Every standard folder, as found on a system that has them all.
            s.found_places = crate::places::STANDARD
                .iter()
                .enumerate()
                .map(|(i, (name, icon))| crate::places::Place {
                    name: (*name).into(),
                    bookmark: false,
                    icon,
                    path: root.path().join(name),
                    standard: Some(i),
                })
                .collect();
            s.filter_places();
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    let click = |w: &mut VisualTestContext, id: &'static str| {
        let at = w.debug_bounds(id).unwrap().center();
        w.simulate_mouse_move(at, None, Default::default());
        w.simulate_click(at, Default::default());
        w.run_until_parked();
    };
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Behavior),
                win,
                c,
            )
        })
    });
    w.run_until_parked();
    click(w, "open-double");
    w.update(|_, c| assert!(browser.read(c).preferences.double_click));
    click(w, "open-single");
    w.update(|_, c| assert!(!browser.read(c).preferences.double_click));
    // Desktop, Public and Templates start out of the sidebar; the rest show,
    // and each has its switch on the Sidebar page.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sidebar),
                win,
                c,
            )
        })
    });
    w.run_until_parked();
    for id in [
        "place-desktop",
        "place-documents",
        "place-downloads",
        "place-pictures",
        "place-music",
        "place-videos",
        "place-public",
        "place-templates",
        "place-projects",
    ] {
        assert!(w.debug_bounds(id).is_some(), "{id}");
    }
    w.update(|_, c| {
        let names: Vec<_> = browser
            .read(c)
            .places
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(
            names,
            [
                "Documents",
                "Downloads",
                "Pictures",
                "Music",
                "Videos",
                "Projects"
            ]
        );
    });
    // No folder has its own order, so the Sorting page has nothing to reset.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sorting),
                win,
                c,
            )
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("default-order").is_some());
    assert!(w.debug_bounds("reset-folder-orders").is_none());
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Settings))));
}
/// Displays enough settings rows to exercise scrollbars at short window heights.
pub(super) fn show_scrollable_settings_page(
    browser: &mut Browser,
    win: &mut skaera::Window,
    cx: &mut skaera::Context<Browser>,
) {
    for index in 0..8 {
        browser
            .preferences
            .set_hidden_from_recent(format!("/example/Folder {index}").into(), true);
    }
    browser.dispatch(
        Cmd::SettingsPage(crate::view::SettingsPage::Privacy),
        win,
        cx,
    );
}

#[skaera::test]
fn settings_scroll_with_a_scrollbar(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    // Privacy, in a window too short for all of its hidden locations.
    w.cx.simulate_window_resize(window, skaera::size(px(700.), px(360.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Settings, win, c);
            show_scrollable_settings_page(s, win, c);
        })
    });
    // It appears once the area has been laid out and found to overflow.
    until(w, |w| w.debug_bounds("overlay-scrollbar").is_some());
    let bar = w.debug_bounds("overlay-scrollbar").unwrap();
    let content = w.debug_bounds("settings-content").unwrap();
    let row = w.debug_bounds("recent-hidden-0").unwrap();
    // It runs beside the page, below its header, clear of the rows' controls.
    assert!(bar.left() >= row.right(), "{bar:?} {row:?}");
    assert!(bar.top() >= content.top() && bar.bottom() <= content.bottom());
}
#[skaera::test]
fn settings_shows_one_page_at_a_time_from_its_side_list(cx: &mut TestAppContext) {
    use crate::view::SettingsPage;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1100.), skaera::px(700.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            s.found_places.clear();
            s.file_history = None;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).settings_pages(),
            [
                SettingsPage::Display,
                SettingsPage::Behavior,
                SettingsPage::Sorting,
                SettingsPage::Sidebar,
                SettingsPage::Privacy
            ]
        )
    });
    // It opens on Display, wide enough for the side list's names.
    assert!(w.debug_bounds("show-thumbnails").is_some());
    assert!(w.debug_bounds("default-order").is_none());
    // Its side list is a panel as wide as the window's sidebar, in its colour.
    assert_eq!(
        w.debug_bounds("settings-side").unwrap().size.width,
        skaera::px(crate::design::SIDEBAR_W)
    );
    // A click on Sorting in the side list shows it, alone.
    let at = w.debug_bounds("settings-page-sorting").unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    assert!(w.debug_bounds("default-order").is_some());
    assert!(w.debug_bounds("show-thumbnails").is_none());
    // Closed and opened again, it comes back on the page it was on.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Close, win, c);
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("default-order").is_some());
    // Privacy lists a folder kept out of Recent, and adds more.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::HideFromRecent(root.path().to_path_buf(), true), win, c);
            c.notify();
        })
    });
    w.run_until_parked();
    let at = w.debug_bounds("settings-page-privacy").unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    let folder = w.debug_bounds("recent-hidden-0-row").unwrap();
    let add = w.debug_bounds("recent-hidden-add").unwrap();
    assert!(add.bottom() <= folder.top(), "beside the heading");
    assert!(w.debug_bounds("recent-hidden-empty").is_none());
    // Off the list, the last leaves a word on what it's for, and the button.
    let remove = w.debug_bounds("recent-hidden-0").unwrap().center();
    w.simulate_click(remove, Default::default());
    w.run_until_parked();
    assert!(w.debug_bounds("recent-hidden-0-row").is_none());
    let empty = w.debug_bounds("recent-hidden-empty").unwrap();
    let add = w.debug_bounds("recent-hidden-add-first").unwrap();
    assert!(empty.contains(&add.center()));
    // At phone width, the pages are tabs floating over the sheet's bottom.
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(480.), skaera::px(700.)));
    w.run_until_parked();
    let tabs = w.debug_bounds("settings-nav").unwrap();
    let sheet = w.debug_bounds("settings").unwrap();
    assert!(tabs.left() > sheet.left() && tabs.right() < sheet.right());
    assert!(tabs.bottom() < sheet.bottom());
}
#[skaera::test]
fn a_settings_row_stays_plain_under_the_pointer_and_its_button_lights_up(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Sorting),
                win,
                c,
            );
        })
    });
    w.run_until_parked();
    // Rows carry no highlight of their own.
    assert!(w.debug_bounds("settings-row-highlight").is_none());
    let row = w.debug_bounds("default-order").unwrap();
    let button = w.debug_bounds("default-order-button").unwrap();
    assert!(button.size.width < row.size.width);
    // Onto the row beside its button: nothing lights up.
    w.simulate_mouse_move(
        row.origin + skaera::point(skaera::px(20.), skaera::px(10.)),
        None,
        Default::default(),
    );
    w.run_until_parked();
    w.simulate_mouse_move(
        row.origin + skaera::point(skaera::px(40.), skaera::px(10.)),
        None,
        Default::default(),
    );
    w.run_until_parked();
    // The button is the row's control: a press on it opens the menu. (It
    // lights under the pointer with the shared widgets' fill; Jellyfiche's own
    // highlight, which this once counted the paints of, is no longer
    // drawn in this window.)
    w.simulate_mouse_move(button.center(), None, Default::default());
    w.simulate_click(button.center(), Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).sort_menu));
}
#[skaera::test]
fn settings_at_phone_width_rises_as_a_sheet_with_its_pages_along_the_bottom(
    cx: &mut TestAppContext,
) {
    use crate::view::SHEET_GAP;
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(330.), px(700.)));
    w.run_until_parked();
    let mut clock = TestClock::freeze();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    // It rises from the window's bottom edge.
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let rising = w.debug_bounds("settings").unwrap();
    assert!(rising.top() > px(SHEET_GAP + 20.), "{rising:?}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    // Up, it spans the window, below a strip of the window above it.
    let sheet = w.debug_bounds("settings").unwrap();
    // Three fifths of the window tall, not nearly all of it.
    let tall = crate::view::settings_sheet_height(700.);
    assert_eq!(sheet.top(), px(700. - tall), "{sheet:?}");
    assert!(tall < 700. - SHEET_GAP - 100.);
    assert_eq!((sheet.left(), sheet.right()), (px(0.), px(330.)));
    assert_eq!(sheet.bottom(), px(700.));
    // Its pages are tabs floating over the foot of the page shown.
    let tabs = w.debug_bounds("settings-nav").unwrap();
    let page = w.debug_bounds("settings-content").unwrap();
    assert_eq!(page.bottom(), sheet.bottom());
    assert!(tabs.top() > page.top() && tabs.bottom() < sheet.bottom());
    let display = w.debug_bounds("settings-page-display").unwrap();
    assert!(tabs.contains(&display.center()));
    // Display offers only the remaining switches.
    assert!(w.debug_bounds("show-hidden").is_some());
    for id in [
        "accent-folders",
        "folders-grey",
        "folders-manila",
        "folders-blue",
    ] {
        assert!(w.debug_bounds(id).is_none(), "{id}");
    }
    // No outline: its lighter shade and the dimmed page set it apart, with
    // a handle centred on top, as a phone's sheets are.
    assert!(w.debug_bounds("settings-outline").is_none());
    let handle = w.debug_bounds("sheet-handle").unwrap();
    assert!((handle.center().x - sheet.center().x).abs() < px(1.));
    assert!(handle.top() >= sheet.top() && handle.bottom() < sheet.top() + px(16.));
    // A tap on the window above it closes it.
    w.simulate_click(
        skaera::point(px(160.), px(SHEET_GAP / 2.)),
        Default::default(),
    );
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    drop(clock);
}
#[skaera::test]
fn settings_side_list_runs_to_the_dialogs_edge(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1100.), skaera::px(700.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    // The side list runs to the dialog's edge, just inside its one-point
    // outline (Skaera's dialog), so its corner follows the dialog's.
    let dialog = w.debug_bounds("settings").unwrap();
    let side = w.debug_bounds("settings-side").unwrap();
    let edge = skaera::px(1.);
    assert_eq!(
        (side.left(), side.top()),
        (dialog.left() + edge, dialog.top() + edge)
    );
    assert_eq!(side.bottom(), dialog.bottom() - edge);
}
#[skaera::test]
fn dialogs_lie_on_whole_pixels_at_any_window_size(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    // Centred, an odd leftover would put the outline half a pixel off,
    // soft along its top and bottom.
    for (width, height) in [
        (1100., 700.),
        (1100.25, 700.25),
        (1101.75, 701.75),
        (900.5, 641.25),
    ] {
        w.cx.simulate_window_resize(window, skaera::size(skaera::px(width), skaera::px(height)));
        w.run_until_parked();
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
        let dialog = w.debug_bounds("settings").unwrap();
        let scale = w.update(|win, _| win.scale_factor());
        for v in [dialog.left(), dialog.top(), dialog.right(), dialog.bottom()] {
            let v = f32::from(v) * scale;
            assert!((v - v.round()).abs() < 0.01, "{width}×{height}: {dialog:?}");
        }
    }
}
#[skaera::test]
fn a_switch_lights_up_while_the_pointer_is_on_its_row(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    w.run_until_parked();
    let tinted = skaera::widgets::switch::tinted_paints;
    let row = w.debug_bounds("show-thumbnails").unwrap();
    let page = w.debug_bounds("settings-page-title").unwrap();
    // Off the rows: no switch is tinted.
    w.simulate_mouse_move(page.center(), None, Default::default());
    w.run_until_parked();
    let before = tinted();
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(tinted(), before);
    // On the row's title, away from the switch: its switch is tinted, in
    // the same frame the pointer arrives.
    w.simulate_mouse_move(
        row.origin + skaera::point(skaera::px(30.), skaera::px(12.)),
        None,
        Default::default(),
    );
    w.run_until_parked();
    assert!(tinted() > before);
    // The row itself still has no highlight.
    assert!(w.debug_bounds("settings-row-highlight").is_none());
}

/// A folder added to those kept out of Recent grows into the list, and one
/// taken off shrinks out of it, the rows below moving with them.
#[skaera::test]
fn folders_kept_out_of_recent_ease_in_and_out(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let mut clock = TestClock::freeze();
    let run = |w: &mut VisualTestContext, cmd: Cmd| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.dispatch(cmd, win, c);
                c.notify();
            })
        });
        w.run_until_parked();
    };
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.settings_path = Some(prefs.path().join("settings"));
            for name in ["/a", "/c"] {
                s.preferences.set_hidden_from_recent(name.into(), true);
            }
            let path = s.settings_path.as_ref().unwrap();
            crate::preferences::save(path, &s.preferences).unwrap();
        })
    });
    run(w, Cmd::Settings);
    run(w, Cmd::SettingsPage(crate::view::SettingsPage::Privacy));
    let mut tick = |w: &mut VisualTestContext, ms| {
        clock.advance(ms);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    tick(w, 600);
    // Both are there as the page opens: nothing moves.
    let card = |w: &mut VisualTestContext| w.debug_bounds("group-Kept out of Recent").unwrap();
    let two = card(w).size.height;
    for (hide, last) in [(true, 1.5), (false, 1.)] {
        let before = card(w).size.height;
        run(w, Cmd::HideFromRecent("/b".into(), hide));
        tick(w, 120);
        let part = card(w).size.height;
        tick(w, 600);
        let after = card(w).size.height;
        assert!((f32::from(after) - f32::from(two) * last).abs() < 1.);
        assert!(part > before.min(after) && part < before.max(after));
    }
}

//! What the keys act on, and where the focus goes.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size};
use std::{fs, time::Duration};

/// A window on a folder of the files `names`, without animations.
fn open<'a>(
    cx: &'a mut TestAppContext,
    names: &[&str],
) -> (
    tempfile::TempDir,
    Entity<Browser>,
    &'a mut VisualTestContext,
) {
    let root = tempfile::tempdir().unwrap();
    for name in names {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(1000.), px(700.)));
    let count = names.len();
    until(w, |w| {
        w.update(|_, c| browser.read(c).entries.len() == count)
    });
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            // Never the real Trash.
            s.trash_home = Some(root.path().join(".trash"));
            s.focus.focus(win);
            c.notify();
        })
    });
    w.run_until_parked();
    (root, browser, w)
}

fn focused_label(w: &mut VisualTestContext) -> Option<String> {
    w.run_until_parked();
    w.a11y_focused()
        .and_then(|node| node.label().map(str::to_owned))
}

fn on_files(w: &mut VisualTestContext, browser: &Entity<Browser>) -> bool {
    w.update(|win, c| browser.read(c).focus.is_focused(win))
}

fn keyboard_item(w: &mut VisualTestContext, browser: &Entity<Browser>) -> Option<String> {
    w.update(|_, c| {
        let focus = browser.read(c).here().focus.clone();
        focus.map(|name| name.to_string_lossy().into_owned())
    })
}

fn picks(w: &mut VisualTestContext, browser: &Entity<Browser>) -> usize {
    w.update(|_, c| browser.read(c).here().selected.len())
}

fn menu(w: &mut VisualTestContext, browser: &Entity<Browser>) -> Option<(Option<String>, usize)> {
    w.run_until_parked();
    w.update(|_, c| context_of(browser.read(c)))
}

fn right_click(w: &mut VisualTestContext, selector: &'static str) {
    let at = w.debug_bounds(selector).unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
}

/// Tab until the control called `label` has the focus.
fn tab_to(w: &mut VisualTestContext, label: &str) {
    let mut seen = Vec::new();
    for _ in 0..12 {
        w.simulate_keystrokes("tab");
        let on = focused_label(w);
        if on.as_deref() == Some(label) {
            return;
        }
        seen.push(on);
    }
    panic!("Tab never reached {label}: {seen:?}");
}

#[skaera::test]
fn keys_act_on_no_item_until_one_shows_it(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["a.txt", "b.txt"]);
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    // Nothing shows as chosen: Delete, Enter and Rename do nothing.
    w.simulate_keystrokes("delete enter ctrl-r");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.surface.is_none() && !s.busy);
        assert!(s.test_launches.as_ref().unwrap().is_empty());
    });
    assert!(root.path().join("a.txt").exists());
    // The menu is the folder's own.
    w.simulate_keystrokes("ctrl-m");
    assert_eq!(menu(w, &browser), Some((None, 0)));
    w.simulate_keystrokes("escape");
    // The first arrow goes to the first item.
    w.simulate_keystrokes("right");
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some("a.txt"));
    w.simulate_keystrokes("ctrl-m");
    assert_eq!(menu(w, &browser), Some((Some("a.txt".into()), 1)));
    w.simulate_keystrokes("escape ctrl-shift-m");
    assert_eq!(menu(w, &browser), Some((None, 0)));
}

#[skaera::test]
fn delete_first_shows_the_ring_that_had_faded(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt", "b.txt"]);
    let mut clock = TestClock::freeze();
    w.simulate_keystrokes("right escape");
    assert_eq!(picks(w, &browser), 0);
    clock.advance(4000);
    w.cx.executor().advance_clock(Duration::from_millis(4000));
    w.run_until_parked();
    assert!(w.update(|_, c| browser.read(c).ring.trajectory().is_none()));
    w.simulate_keystrokes("delete");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.busy && s.operations.is_empty());
        assert!(s.ring.trajectory().is_some());
    });
}

#[skaera::test]
fn arrows_leave_the_files_at_their_edges(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..30).map(|i| format!("f{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_root, browser, w) = open(cx, &names);
    // Right goes on to the next row.
    let cols = w.update(|_, c| browser.read(c).cols);
    w.simulate_keystrokes("home");
    for _ in 0..cols {
        w.simulate_keystrokes("right");
    }
    let second_row = names[cols];
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some(second_row));
    // Left from the first column goes to the sidebar, and Right comes back.
    w.simulate_keystrokes("left");
    assert!(!on_files(w, &browser));
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().focus.as_deref().unwrap(), second_row);
    });
    w.simulate_keystrokes("right");
    assert!(on_files(w, &browser));
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some(second_row));
    // Up from the first row goes to the header.
    w.simulate_keystrokes("up");
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some("f00"));
    assert!(on_files(w, &browser));
    w.simulate_keystrokes("up");
    assert!(!on_files(w, &browser));
    // In the list, every row is in the first column.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::View, win, c)));
    w.update(|win, c| browser.read(c).focus.focus(win));
    w.run_until_parked();
    w.simulate_keystrokes("home right");
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some("f01"));
    w.simulate_keystrokes("left");
    assert!(!on_files(w, &browser));
}

#[skaera::test]
fn a_places_menu_opens_from_the_keyboard(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt"]);
    w.simulate_keystrokes("right");
    tab_to(w, "Home");
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.drives = vec![crate::drives::Volume {
                id: "fixture".into(),
                name: "Pocket SSD".into(),
                mount: Some("/fixture".into()),
                state: "",
                drive: "fixture-drive".into(),
                locked: false,
                icon: "hard-drive",
                internal: false,
                system: None,
            }];
            c.notify();
        })
    });
    w.simulate_keystrokes("end");
    assert_eq!(focused_label(w).as_deref(), Some("Pocket SSD"));
    w.simulate_keystrokes("ctrl-m");
    w.run_until_parked();
    let row = w.debug_bounds("menu").expect("the place's menu").origin;
    assert!(row.y > px(100.), "beside its row: {row:?}");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(context_of(s).is_none(), "not the file's");
        assert!(
            menu_choices(s)
                .iter()
                .any(|(_, cmd)| matches!(cmd, Cmd::Eject(_)))
        );
    });
    w.simulate_keystrokes("escape");
    // The focus goes back to the place.
    assert_eq!(focused_label(w).as_deref(), Some("Pocket SSD"));
    // A file's keys do nothing here.
    w.simulate_keystrokes("ctrl-r");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.simulate_keystrokes("right");
    assert!(on_files(w, &browser));
}

#[skaera::test]
fn enter_on_a_folder_in_the_path_opens_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let inner = root.path().join("outer/inner");
    fs::create_dir_all(&inner).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(inner.clone(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(1100.), px(700.)));
    w.update(|win, c| browser.read(c).focus.focus(win));
    w.run_until_parked();
    // Back has nowhere to go: the header starts at the path.
    w.simulate_keystrokes("tab tab tab");
    assert_eq!(focused_label(w).as_deref(), Some("Location"));
    w.simulate_keystrokes("left");
    let mut found = false;
    for _ in 0..12 {
        if focused_label(w).as_deref() == Some("outer") {
            found = true;
            break;
        }
        w.simulate_keystrokes("right");
    }
    assert!(found, "the arrows reach the folder on the way");
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, root.path().join("outer"));
        assert!(s.surface.is_none());
    });
}

#[skaera::test]
fn back_and_forward_keep_the_focus_and_fade_without_history(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let inner = root.path().join("one/two");
    fs::create_dir_all(&inner).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let disabled = |w: &mut VisualTestContext, label: &str| {
        w.run_until_parked();
        w.a11y_tree()
            .iter()
            .find(|node| node.label() == Some(label))
            .unwrap()
            .is_disabled()
    };
    assert!(disabled(w, "Back") && disabled(w, "Forward"));
    for path in [root.path().join("one"), inner] {
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(path), win, c)));
        w.run_until_parked();
    }
    assert!(!disabled(w, "Back"));
    tab_to(w, "Back");
    w.simulate_keystrokes("enter");
    assert_eq!(focused_label(w).as_deref(), Some("Back"));
    // Pressed again, that was the last: the focus goes to the files.
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(on_files(w, &browser));
    w.update(|_, c| assert_eq!(browser.read(c).here().path, root.path()));
    assert!(disabled(w, "Back") && !disabled(w, "Forward"));
}

#[skaera::test]
fn a_menu_gives_the_focus_back_to_its_button_and_fades(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt"]);
    let mut clock = TestClock::freeze();
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    tab_to(w, "Menu");
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(w.debug_bounds("actions-menu").is_some());
    clock.advance(400);
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.menu_shown().is_none());
        assert!(s.menu.is_some(), "still drawn, fading out");
    });
    assert_eq!(focused_label(w).as_deref(), Some("Menu"));
    // Settings too, with the comma key.
    w.simulate_keystrokes("ctrl-,");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Settings))));
    clock.advance(400);
    w.simulate_keystrokes("escape");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    assert_eq!(focused_label(w).as_deref(), Some("Menu"));
}

#[skaera::test]
fn a_key_let_go_on_a_button_it_wasnt_pressed_on_does_nothing(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt"]);
    // Enter goes down on the files and comes up with the menu's button
    // focused, as when a dialog opens under a held key.
    let enter = skaera::Keystroke::parse("enter").unwrap();
    w.simulate_event(skaera::KeyDownEvent {
        keystroke: enter.clone(),
        is_held: false,
        keycode: None,
    });
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.open(Surface::CloseBusy, win, c);
        })
    });
    w.run_until_parked();
    w.simulate_event(skaera::KeyUpEvent {
        keystroke: enter,
        keycode: None,
    });
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::CloseBusy))));
}

#[skaera::test]
fn a_menu_in_selection_mode_is_for_all_the_picks_or_one_other(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a", "b", "c"]);
    super::select_mode::select_from_menu(&browser, w, "entry-a");
    // Space and Enter tick, and tick off.
    w.simulate_keystrokes("right space");
    assert_eq!(picks(w, &browser), 2);
    w.simulate_keystrokes("enter");
    assert_eq!(picks(w, &browser), 1);
    w.simulate_keystrokes("enter");
    assert_eq!(picks(w, &browser), 2);
    // One that isn't ticked: its menu is its own, and Copy keeps the picks.
    right_click(w, "entry-c");
    assert_eq!(menu(w, &browser), Some((Some("c".into()), 1)));
    choose(&browser, w, "Copy");
    assert_eq!(picks(w, &browser), 2);
    assert!(w.update(|_, c| browser.read(c).select));
    let copied = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let text = c.read_from_clipboard().and_then(|item| item.text());
            text.unwrap_or_default().lines().count()
        })
    };
    let one = copied(w);
    // A ticked one's is for them all.
    right_click(w, "entry-b");
    assert_eq!(menu(w, &browser), Some((Some("b".into()), 2)));
    choose(&browser, w, "Copy");
    assert!(copied(w) > one);
    assert!(!w.update(|_, c| browser.read(c).select));
    assert!(on_files(w, &browser));
}

#[skaera::test]
fn escape_leaves_selection_mode_from_its_bar(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a", "b"]);
    super::select_mode::select_from_menu(&browser, w, "entry-a");
    let count = w
        .a11y_tree()
        .iter()
        .any(|node| node.role() == skaera::Role::Status && node.label() == Some("1 selected"));
    assert!(count, "the count is announced");
    tab_to(w, "Copy");
    w.simulate_keystrokes("escape");
    assert!(!w.update(|_, c| browser.read(c).select));
    assert!(on_files(w, &browser));
    assert_eq!(picks(w, &browser), 0);
    // Its buttons leave the focus on the files too.
    super::select_mode::select_from_menu(&browser, w, "entry-a");
    tab_to(w, "Copy");
    w.simulate_keystrokes("right");
    assert_eq!(focused_label(w).as_deref(), Some("Cut"));
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(!w.update(|_, c| browser.read(c).select));
    assert!(on_files(w, &browser));
    // More opens the picks' menu.
    super::select_mode::select_from_menu(&browser, w, "entry-b");
    tab_to(w, "Copy");
    w.simulate_keystrokes("right right right");
    assert_eq!(focused_label(w).as_deref(), Some("More"));
    w.simulate_keystrokes("enter");
    assert_eq!(menu(w, &browser), Some((Some("b".into()), 1)));
}

#[skaera::test]
fn tab_reaches_a_toasts_buttons_and_recent_shows_them(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["a.txt"]);
    w.simulate_keystrokes("right delete");
    until(w, |w| w.debug_bounds("notice-undo").is_some());
    tab_to(w, "Undo");
    w.simulate_keystrokes("enter");
    until(w, |_| root.path().join("a.txt").exists());
    let xbel = root.path().join("recently-used.xbel");
    fs::write(&xbel, "<xbel version=\"1.0\"></xbel>").unwrap();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.recent_file = Some(xbel);
            s.dispatch(Cmd::ShowRecent, win, c);
            s.flash("Path copied".into(), c);
        })
    });
    w.run_until_parked();
    let said = w.a11y_tree().iter().any(|node| {
        node.label()
            .is_some_and(|label| label.contains("Path copied"))
    });
    assert!(said, "the message shows in Recent");
}

#[skaera::test]
fn the_pane_with_the_keyboard_is_the_one_in_use(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["a.txt"]);
    w.simulate_keystrokes("ctrl-\\");
    w.run_until_parked();
    assert!(w.update(|_, c| browser.read(c).pane_active));
    w.update(|win, c| browser.read(c).focus.focus(win));
    w.simulate_keystrokes("right");
    assert!(!w.update(|_, c| browser.read(c).pane_active));
    let pane = w.update(|_, c| browser.read(c).pane.clone().unwrap());
    w.update(|win, c| pane.read(c).focus.focus(win));
    w.simulate_keystrokes("right");
    assert!(w.update(|_, c| browser.read(c).pane_active));
    // From the sidebar, the keys are that pane's.
    tab_to(w, "Home");
    w.simulate_keystrokes("ctrl-l");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(browser.read(c).surface.is_none());
        assert!(matches!(pane.read(c).surface, Some(Surface::Location)));
        assert_eq!(pane.read(c).here().path, root.path());
    });
}

#[skaera::test]
fn the_location_closes_when_the_keyboard_leaves_it(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt"]);
    for key in ["down", "tab"] {
        w.simulate_keystrokes("ctrl-l");
        w.run_until_parked();
        w.simulate_keystrokes(key);
        w.run_until_parked();
        assert!(w.update(|_, c| browser.read(c).surface.is_none()), "{key}");
        assert!(on_files(w, &browser), "{key}");
    }
}

#[skaera::test]
fn whats_wrong_waits_for_the_open_dialog(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt"]);
    w.simulate_keystrokes("ctrl-shift-n");
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.trouble = Some("The drive is busy".into());
            c.notify();
        })
    });
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::NewFolder))));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(&browser.read(c).surface, Some(Surface::Notice(m)) if m.contains("busy")))
    });
}

#[skaera::test]
fn quick_look_scrolls_a_long_text_by_pages(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["long.txt"]);
    w.simulate_keystrokes("home space");
    w.run_until_parked();
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.set_text("line\n".repeat(400));
            c.notify();
        })
    });
    w.run_until_parked();
    let depth = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            quick.read(c).scroll().handle.offset().y
        })
    };
    w.simulate_keystrokes("pagedown");
    assert!(depth(w) < px(0.));
    w.simulate_keystrokes("pageup");
    // It glides there, and may be a hair short.
    assert!(depth(w).abs() < px(0.1));
}

#[skaera::test]
fn showing_the_last_hidden_place_keeps_the_focus_in_settings(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &[]);
    let prefs = root.path().join("settings");
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs);
            s.file_history = Some(true);
            s.preferences
                .set_hidden_from_recent("/tmp/somewhere".into(), true);
            s.dispatch(Cmd::Settings, win, c);
            s.dispatch(
                Cmd::SettingsPage(crate::view::SettingsPage::Privacy),
                win,
                c,
            );
        })
    });
    w.run_until_parked();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.enter_keyboard();
            s.ring.handle("recent-hidden-0".into(), c).focus(win)
        })
    });
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(w.update(|_, c| browser.read(c).preferences.recent_hidden().next().is_none()));
    w.update(|win, c| {
        assert!(matches!(browser.read(c).surface, Some(Surface::Settings)));
        assert!(win.focused(c).is_some());
    });
    // The keyboard still works there.
    w.simulate_keystrokes("escape");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}

/// The result the keyboard is on, and how many are chosen.
fn result(w: &mut VisualTestContext, browser: &Entity<Browser>) -> (Option<usize>, usize) {
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        (s.result_index, s.chosen_results().len())
    })
}

fn search_text(w: &mut VisualTestContext, browser: &Entity<Browser>) -> Option<String> {
    w.update(|_, c| {
        let s = browser.read(c);
        matches!(s.surface, Some(Surface::Search)).then(|| s.search_text.clone())
    })
}

#[skaera::test]
fn the_keyboard_moves_through_results_as_through_files(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["x1", "x2", "x3", "x4"]);
    w.simulate_keystrokes("x");
    assert_eq!(result(w, &browser), (None, 0));
    // What the search found is announced.
    assert!(w.a11y_tree().iter().any(|node| {
        node.role() == skaera::Role::Status
            && node
                .label()
                .is_some_and(|label| label.starts_with("4 matches"))
    }));
    // Enter goes to the first result, and Shift and Ctrl choose as in a folder.
    w.simulate_keystrokes("enter");
    assert_eq!(result(w, &browser), (Some(0), 0));
    assert!(on_files(w, &browser));
    w.simulate_keystrokes("shift-right shift-right");
    assert_eq!(result(w, &browser), (Some(2), 3));
    w.simulate_keystrokes("ctrl-space");
    assert_eq!(result(w, &browser), (Some(2), 2));
    // Escape lets go of the choice, then goes back to the field, then
    // empties it, then closes the search.
    w.simulate_keystrokes("escape");
    assert_eq!(result(w, &browser), (Some(2), 0));
    assert!(on_files(w, &browser));
    w.simulate_keystrokes("escape");
    assert!(!on_files(w, &browser));
    assert_eq!(search_text(w, &browser).as_deref(), Some("x"));
    w.simulate_keystrokes("escape");
    assert_eq!(search_text(w, &browser).as_deref(), Some(""));
    w.simulate_keystrokes("escape");
    assert_eq!(search_text(w, &browser), None);
    assert!(on_files(w, &browser));
}

#[skaera::test]
fn typing_and_up_lead_back_to_the_search_field(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["ab1", "ab2", "ac1"]);
    w.simulate_keystrokes("a down");
    assert_eq!(result(w, &browser).0, Some(0));
    w.simulate_keystrokes("up");
    assert!(!on_files(w, &browser));
    w.simulate_keystrokes("down b");
    w.run_until_parked();
    assert_eq!(search_text(w, &browser).as_deref(), Some("ab"));
    assert!(!on_files(w, &browser));
    w.simulate_keystrokes("down backspace");
    w.run_until_parked();
    assert_eq!(search_text(w, &browser).as_deref(), Some("a"));
}

#[skaera::test]
fn a_results_menu_and_dialogs_leave_the_search_as_it_was(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["x1", "x2", "x3"]);
    w.simulate_keystrokes("x down right");
    assert_eq!(result(w, &browser).0, Some(1));
    w.simulate_keystrokes("ctrl-m");
    w.run_until_parked();
    w.update(|_, c| {
        let rows = menu_choices(browser.read(c));
        assert!(rows.iter().any(|(name, _)| name == "Open item location"));
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert_eq!(search_text(w, &browser).as_deref(), Some("x"));
    assert_eq!(result(w, &browser).0, Some(1));
    assert!(on_files(w, &browser));
    // Properties, and Settings from the keys, give the search back.
    for (key, name) in [("alt-enter", "properties"), ("ctrl-,", "settings")] {
        w.simulate_keystrokes(key);
        w.run_until_parked();
        assert_eq!(search_text(w, &browser), None, "{name} is open");
        w.simulate_keystrokes("escape");
        w.run_until_parked();
        assert_eq!(search_text(w, &browser).as_deref(), Some("x"), "{name}");
        assert_eq!(result(w, &browser).0, Some(1), "{name}");
        assert!(on_files(w, &browser), "{name}");
    }
    // Renamed, the result shows its new name.
    w.simulate_keystrokes("ctrl-r");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Rename(_)))));
    w.simulate_keystrokes("ctrl-a x 9 enter");
    until(w, |_| root.path().join("x9").exists());
    until(w, |w| {
        w.update(|_, c| {
            let hits = &browser.read(c).search_hits;
            hits.iter().any(|hit| hit.path.as_os_str() == "x9")
        })
    });
}

#[skaera::test]
fn recent_keys_are_its_items_only_while_they_have_the_focus(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]);
    let xbel = root.path().join("recently-used.xbel");
    let mut list = String::from("<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n");
    for (i, name) in ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]
        .iter()
        .enumerate()
    {
        let uri = url::Url::from_file_path(root.path().join(name)).unwrap();
        let t = format!("2026-11-20T{:02}:00:00Z", 8 + i);
        list.push_str(&format!(
            "<bookmark href=\"{uri}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n"
        ));
    }
    list.push_str("</xbel>\n");
    fs::write(&xbel, list).unwrap();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.recent_file = Some(xbel);
            s.dispatch(Cmd::ShowRecent, win, c);
        })
    });
    until(w, |w| w.debug_bounds("recent-card-2").is_some());
    let at = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|_, c| {
            let s = browser.read(c);
            (s.recent_focus, s.recent_selected.len())
        })
    };
    w.update(|win, c| browser.read(c).focus.focus(win));
    w.simulate_keystrokes("right");
    assert_eq!(at(w), (Some(0), 0));
    // The item is said as the keyboard comes to it.
    let nodes = w.a11y_tree_with_ids();
    let on = nodes.iter().find_map(|(_, node)| node.active_descendant());
    let said = nodes.iter().find(|(id, _)| Some(*id) == on);
    let said = said.and_then(|(_, node)| node.label()).unwrap_or_default();
    assert!(said.contains("e.txt"), "{said:?}");
    w.simulate_keystrokes("right");
    assert_eq!(at(w), (Some(1), 0));
    // Down to the list and back up comes to the same card.
    w.simulate_keystrokes("down");
    assert_eq!(at(w), (Some(3), 0));
    w.simulate_keystrokes("up");
    assert_eq!(at(w), (Some(1), 0));
    // Ctrl+C takes the item the keyboard is on.
    w.simulate_keystrokes("ctrl-c");
    let text = w.update(|_, c| c.read_from_clipboard().and_then(|item| item.text()));
    assert!(text.is_some_and(|text| text.contains("d.txt")));
    // Choosing without the mouse.
    w.simulate_keystrokes("ctrl-space");
    assert_eq!(at(w), (Some(1), 1));
    w.simulate_keystrokes("shift-right shift-right");
    assert_eq!(at(w), (Some(3), 3));
    w.simulate_keystrokes("escape");
    assert_eq!(at(w), (Some(3), 0));
    // Up from the cards goes to the header, whose arrows are its own.
    w.simulate_keystrokes("home up");
    assert!(!on_files(w, &browser));
    w.simulate_keystrokes("right left");
    assert_eq!(at(w).0, Some(0));
    w.update(|win, c| browser.read(c).focus.focus(win));
    w.simulate_keystrokes("left");
    assert!(!on_files(w, &browser), "the sidebar");
    w.simulate_keystrokes("right");
    assert!(on_files(w, &browser));
}

#[skaera::test]
fn a_finger_held_on_an_item_opens_its_menu_beside_it(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt", "b.txt"]);
    let item = w.debug_bounds("entry-a.txt").unwrap();
    // As Skaera reads a touchscreen: a finger down, then held.
    w.simulate_event(skaera::ScrollWheelEvent {
        position: item.center(),
        touch_phase: skaera::TouchPhase::Started,
        ..Default::default()
    });
    right_click(w, "entry-a.txt");
    assert_eq!(menu(w, &browser), Some((Some("a.txt".into()), 1)));
    let open = w.debug_bounds("menu").unwrap();
    assert!(open.top() >= item.bottom() || open.bottom() <= item.top());
    w.simulate_keystrokes("escape");
    // The mouse's opens at the pointer.
    w.simulate_event(skaera::MouseExitEvent::default());
    right_click(w, "entry-a.txt");
    // On a whole pixel, so within one of it.
    let off = w.debug_bounds("menu").unwrap().origin - item.center();
    assert!(off.x.abs() < px(1.) && off.y.abs() < px(1.), "{off:?}");
}
/// Held, a file can be dragged: its menu goes as the finger moves off with it.
#[skaera::test]
fn a_finger_drags_what_it_holds(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["a.txt", "b.txt"]);
    w.update(|_, c| browser.update(c, |s, _| s.touch = true));
    until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let at = w.debug_bounds("entry-a.txt").unwrap().center();
    let hold = |phase| skaera::TouchHoldEvent {
        position: at,
        phase,
    };
    w.simulate_event(skaera::ScrollWheelEvent {
        position: at,
        touch_phase: skaera::TouchPhase::Started,
        ..Default::default()
    });
    w.simulate_event(hold(skaera::TouchHold::Held));
    right_click(w, "entry-a.txt");
    assert!(menu(w, &browser).is_some());
    w.simulate_event(hold(skaera::TouchHold::Pulled));
    assert!(menu(w, &browser).is_none());
    w.simulate_mouse_down(at, skaera::MouseButton::Left, Default::default());
    let on = at + skaera::point(px(12.), px(12.));
    w.simulate_mouse_move(on, skaera::MouseButton::Left, Default::default());
    w.update(|_, c| assert!(c.has_active_drag()));
}

/// Left from the files goes to the place level with the item the keyboard is
/// on, and Right to the item level with the place: not to the same one each
/// time, nor to where the keyboard was before.
#[skaera::test]
fn the_sidebar_is_entered_level_with_the_item(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..60).map(|i| format!("f{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_root, browser, w) = open(cx, &names);
    let cols = w.update(|_, c| browser.read(c).cols);
    let middle = |w: &mut VisualTestContext| {
        let scale = w.update(|win, _| win.scale_factor());
        let at = w.a11y_focused().unwrap().bounds().unwrap();
        px((at.y0 + at.y1) as f32 / 2. / scale)
    };
    let item = |w: &mut VisualTestContext, name: &str| {
        let name: &'static str = format!("entry-{name}").leak();
        w.debug_bounds(name).unwrap().center().y
    };
    w.simulate_keystrokes("home");
    let mut places = Vec::new();
    for row in 0..3 {
        let name = names[row * cols];
        assert_eq!(keyboard_item(w, &browser).as_deref(), Some(name));
        let level = item(w, name);
        w.simulate_keystrokes("left");
        assert!(!on_files(w, &browser));
        let place = middle(w);
        assert!(
            (place - level).abs() < px(40.),
            "row {row}: {place:?}, not {level:?}"
        );
        places.push(focused_label(w));
        // And back to the same item.
        w.simulate_keystrokes("right");
        w.run_until_parked();
        assert_eq!(keyboard_item(w, &browser).as_deref(), Some(name));
        w.simulate_keystrokes("down");
    }
    places.dedup();
    assert_eq!(places.len(), 3, "{places:?}");
    // Up the sidebar and across, it's the item level with that place.
    w.simulate_keystrokes("left");
    for _ in 0..12 {
        w.simulate_keystrokes("up");
    }
    // The header's buttons are over the sidebar's: down to its first place.
    tab_to(w, "Home");
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(keyboard_item(w, &browser).as_deref(), Some("f00"));
}

/// At phone width the arrows go down to the tabs, along them and back up
/// without opening one or losing the place; Enter opens one, and each keeps
/// its place.
#[skaera::test]
fn the_tabs_at_phone_width_keep_the_page_as_it_is(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..40).map(|i| format!("f{i:02}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (root, browser, w) = open(cx, &names);
    let xbel = root.path().join("recent.xbel");
    let mut list = String::from("<xbel>\n");
    for (i, name) in names.iter().enumerate() {
        let uri = url::Url::from_file_path(root.path().join(name)).unwrap();
        let t = format!("2026-11-20T08:{:02}:00Z", i);
        list.push_str(&format!(
            "<bookmark href=\"{uri}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n"
        ));
    }
    list.push_str("</xbel>\n");
    fs::write(&xbel, list).unwrap();
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(390.), px(700.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.recent_file = Some(xbel);
            // Over a folder, not Browse's list.
            s.browse_root = false;
            s.dispatch(Cmd::ShowRecent, win, c);
        })
    });
    until(w, |w| {
        w.update(|_, c| browser.read(c).recent_items.len() == 40)
    });
    let at = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|_, c| {
            let s = browser.read(c);
            (
                s.recent_focus,
                s.recent_scroll.handle.offset().y,
                s.here().recent,
            )
        })
    };
    // A page at rest, once its scroll has eased to its end.
    let rest = |w: &mut VisualTestContext| {
        let mut was = None;
        until(w, |w| {
            std::thread::sleep(std::time::Duration::from_millis(40));
            let now = w.update(|_, c| {
                let s = browser.read(c);
                let folder = s.here().scroll.0.borrow().base_handle.offset().y;
                (s.recent_scroll.handle.offset().y, folder)
            });
            was.replace(now) == Some(now)
        });
    };
    w.simulate_keystrokes("end");
    rest(w);
    let (last, bottom, _) = at(w);
    assert!(
        last == Some(39) && bottom < px(-500.),
        "{last:?} {bottom:?}"
    );
    // Nothing is beside the items here.
    w.simulate_keystrokes("home left");
    assert!(on_files(w, &browser));
    rest(w);
    assert_eq!(at(w).1, px(0.));
    w.simulate_keystrokes("end");
    rest(w);
    // Leaving, the page goes on to its very end, the margin under the last.
    w.simulate_keystrokes("down");
    rest(w);
    let (last, bottom, _) = at(w);
    assert!(
        last == Some(39) && bottom < px(-500.),
        "{last:?} {bottom:?}"
    );
    assert!(!on_files(w, &browser));
    let first = focused_label(w).unwrap();
    assert!(["Recent", "Browse"].contains(&first.as_str()), "{first}");
    w.simulate_keystrokes("right");
    assert_eq!(focused_label(w).as_deref(), Some("Browse"));
    w.simulate_keystrokes("left");
    assert_eq!(focused_label(w).as_deref(), Some("Recent"));
    let (_, offset, recent) = at(w);
    assert!(
        recent && (offset - bottom).abs() < px(1.),
        "still where it was"
    );
    // Up goes to an item in sight, at the foot.
    w.simulate_keystrokes("up");
    rest(w);
    {
        let l = focused_label(w);
        assert!(on_files(w, &browser), "{l:?} {:?}", at(w));
    }
    let (item, offset, _) = at(w);
    assert!(
        item >= Some(36) && (offset - bottom).abs() < px(1.),
        "{item:?} {offset:?}"
    );
    // Browse, then Recent again: each where it was.
    w.simulate_keystrokes("down home right");
    assert_eq!(focused_label(w).as_deref(), Some("Browse"));
    w.simulate_keystrokes("enter");
    assert!(!at(w).2);
    // Its folder is read behind the scenes.
    until(w, |w| w.update(|_, c| browser.read(c).order.len() == 41));
    w.simulate_keystrokes("end");
    let left = |w: &mut VisualTestContext| {
        rest(w);
        let scroll = w.update(|_, c| browser.read(c).here().scroll.clone());
        let y = scroll.0.borrow().base_handle.offset().y;
        (keyboard_item(w, &browser), y)
    };
    let folder = left(w);
    assert!(folder.1 < px(-500.), "{folder:?}");
    w.simulate_keystrokes("down home");
    assert_eq!(focused_label(w).as_deref(), Some("Recent"));
    w.simulate_keystrokes("enter");
    let (_, offset, recent) = at(w);
    assert!(
        recent && (offset - bottom).abs() < px(1.),
        "{offset:?}, not {bottom:?}"
    );
    w.simulate_keystrokes("down home right enter");
    assert_eq!(left(w), folder);
}

/// Browse's list at phone width: the arrows go through its places and on to
/// the tabs, and no key acts on the folder under it.
#[skaera::test]
fn browse_at_phone_width_is_its_places_to_the_keyboard(cx: &mut TestAppContext) {
    let (root, browser, w) = open(cx, &["a.txt", "b.txt"]);
    w.simulate_keystrokes("right ctrl-a");
    assert_eq!(picks(w, &browser), 2);
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, size(px(390.), px(700.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.browse_root = true;
            s.focus.focus(win);
            c.notify();
        })
    });
    w.run_until_parked();
    let before = keyboard_item(w, &browser);
    w.simulate_keystrokes("delete enter space");
    w.run_until_parked();
    assert!(root.path().join("a.txt").exists() && root.path().join("b.txt").exists());
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    let mut seen = Vec::new();
    for _ in 0..30 {
        w.simulate_keystrokes("down");
        let on = focused_label(w).unwrap();
        if seen.last() == Some(&on) {
            break;
        }
        seen.push(on);
    }
    assert_eq!(keyboard_item(w, &browser), before);
    let home = seen
        .iter()
        .position(|label| label == "Home")
        .unwrap_or_else(|| panic!("{seen:?}"));
    let tab = seen.last().unwrap().clone();
    assert!(
        home + 1 < seen.len() && ["Recent", "Browse"].contains(&tab.as_str()),
        "{seen:?}"
    );
    // Nothing is beside a place; Up from the tabs is the last again.
    w.simulate_keystrokes("up");
    assert_eq!(focused_label(w).as_ref(), seen.get(seen.len() - 2));
    w.simulate_keystrokes("right");
    assert_eq!(focused_label(w).as_ref(), seen.get(seen.len() - 2));
}

/// The window's buttons are for the pointer, Close above all: no key ever
/// puts the focus on one, from anywhere in the window.
#[skaera::test]
fn the_window_buttons_are_never_focused(cx: &mut TestAppContext) {
    let (_root, _, w) = open(cx, &["one", "two", "three"]);
    w.update(|win, c| {
        win.request_decorations(skaera::WindowDecorations::Client);
        c.set_global(skaera::widgets::window::ButtonLayout::parse(
            "appmenu:minimize,maximize,close",
        ));
        c.refresh_windows();
    });
    w.run_until_parked();
    assert!(w.debug_bounds("close-window").is_some());
    let mut seen = std::collections::BTreeSet::new();
    for section in 0..4 {
        for keys in ["right", "up right", "shift-tab"] {
            for _ in 0..8 {
                w.simulate_keystrokes(keys);
                seen.extend(focused_label(w));
            }
        }
        for _ in 0..section {
            w.simulate_keystrokes("tab");
        }
    }
    // It did get along the header, up to the last button before them.
    assert!(seen.contains("Search"), "{seen:?}");
    for button in ["Minimize", "Maximize", "Close"] {
        assert!(!seen.contains(button), "{seen:?}");
    }
}

/// Up from any control in the header leaves the files as they were
/// scrolled, and the focus where it was, for the ring to nudge.
#[skaera::test]
fn up_from_the_header_scrolls_nothing(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..200).map(|i| format!("file-{i:03}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let (_root, browser, w) = open(cx, &names);
    tab_to(w, "Menu");
    w.update(|_, c| {
        let scroll = browser.read(c).here().scroll.clone();
        let handle = scroll.0.borrow().base_handle.clone();
        handle.set_offset(skaera::point(px(0.), px(-200.)));
    });
    let offset = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let scroll = browser.read(c).here().scroll.clone();
            scroll.0.borrow().base_handle.offset().y
        })
    };
    let mut seen = Vec::new();
    for _ in 0..6 {
        let label = focused_label(w);
        w.simulate_keystrokes("up");
        assert_eq!(focused_label(w), label);
        assert_eq!(offset(w), px(-200.), "{label:?}");
        seen.extend(label);
        w.simulate_keystrokes("right");
    }
    assert!(seen.iter().any(|label| label == "Search"), "{seen:?}");
}

/// With nowhere to go back or forward to, Right from the menu goes on along
/// the header, not down into the files, which start nearer.
#[skaera::test]
fn right_from_the_menu_stays_in_the_header(cx: &mut TestAppContext) {
    let (_root, browser, w) = open(cx, &["one", "two", "three"]);
    let mut keys = ["shift-tab", "left", "up", "left"].iter().cycle();
    for _ in 0..40 {
        if focused_label(w).as_deref() == Some("Menu") {
            break;
        }
        w.simulate_keystrokes(keys.next().unwrap());
    }
    assert_eq!(focused_label(w).as_deref(), Some("Menu"));
    // The location's folders, the sort menu, then Search.
    let mut along = Vec::new();
    for _ in 0..5 {
        w.simulate_keystrokes("right");
        along.extend(focused_label(w));
        assert!(!on_files(w, &browser), "{along:?}");
    }
    assert!(along.iter().any(|label| label == "Search"), "{along:?}");
}

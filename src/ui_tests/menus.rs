//! Menus and context menus.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn context_menus_offer_copy_path_and_terminal(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    fs::write(root.path().join("file.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 2));
    let entry = |name: &str, c: &skaera::App| {
        browser
            .read(c)
            .entries
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap()
    };
    w.update(|_, c| {
        let s = browser.read(c);
        let folder = entry("folder", c);
        let file = entry("file.txt", c);
        let targets: std::sync::Arc<[_]> = vec![(folder.name.clone(), folder.inode)].into();
        let names = |rows: Vec<(String, Cmd)>| rows.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        let on_folder = names(s.context_choices(Some(&folder), &targets));
        assert!(on_folder.iter().any(|n| n == "Copy path"));
        assert!(on_folder.iter().any(|n| n == "Open terminal here"));
        let on_file = names(s.context_choices(Some(&file), &targets));
        assert!(on_file.iter().any(|n| n == "Copy path"));
        assert!(!on_file.iter().any(|n| n == "Open terminal here"));
        let background = names(s.context_choices(None, &targets));
        assert!(background.iter().any(|n| n == "Copy location"));
        assert!(background.iter().any(|n| n == "Open terminal here"));
    });
    let path = root.path().join("file.txt");
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::CopyPath(path.clone()), win, c)));
    w.update(|_, c| {
        assert_eq!(
            c.read_from_clipboard().and_then(|i| i.text()).as_deref(),
            path.to_str()
        );
        assert_eq!(
            browser.read(c).operation_message(c).as_deref(),
            Some("Path copied")
        );
    });
}
#[skaera::test]
fn keyboard_shortcuts_overlay_opens_from_keys_and_menu(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    w.simulate_keystrokes("ctrl-shift-/");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Shortcuts))));
    assert!(w.debug_bounds("dialog-surface-search").is_some());
    w.simulate_keystrokes("escape");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Menu, win, c)));
    w.update(|_, c| {
        assert!(
            browser
                .read(c)
                .choices()
                .iter()
                .any(|(n, c)| n == "Keyboard shortcuts" && matches!(c, Cmd::Shortcuts))
        )
    });
}
#[skaera::test]
fn the_folder_menu_has_no_select_items_mode(cx: &mut TestAppContext) {
    // Several items are picked with Ctrl, Shift or a rectangle; there's no
    // separate mode for it.
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Menu, win, c)));
    w.update(|_, c| {
        let names: Vec<_> = browser
            .read(c)
            .choices()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert!(names.iter().any(|n| n == "Settings"), "{names:?}");
        assert!(
            !names
                .iter()
                .any(|n| n == "Select items" || n == "Finish selection"),
            "{names:?}"
        );
    });
}
#[skaera::test]
fn context_targets_and_empty_space(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent, point, px};
    let root = tempfile::tempdir().unwrap();
    for name in ["alpha", "beta"] {
        fs::write(root.path().join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-beta").is_some());
    w.simulate_keystrokes("ctrl-a");
    let target = w.debug_bounds("entry-beta").unwrap().center();
    w.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: target,
        ..Default::default()
    });
    w.run_until_parked();
    w.update(|_,c|{let s=browser.read(c);assert!(matches!(&s.surface,Some(Surface::Context(Some(e),_,group)) if e.name=="beta" && group.len()==2));});
    // Open, Open with…, Quick look, then Properties: of both chosen. The
    // first Down lights the first row, as GTK's menus do.
    w.simulate_keystrokes("down down down down");
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        assert!(matches!(&browser.read(c).surface, Some(Surface::InspectMany(e)) if e.len() == 2))
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    let bounds = w.debug_bounds("directory-content").unwrap();
    w.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: point(bounds.right() - px(12.), bounds.bottom() - px(12.)),
        ..Default::default()
    });
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(&s.surface,Some(Surface::Context(None,_,group)) if group.is_empty()));
        assert!(
            !s.choices()
                .iter()
                .any(|(_, cmd)| matches!(cmd, Cmd::TrashItems(_)))
        );
    });
    w.simulate_keystrokes("down");
    w.simulate_keystrokes("enter");
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::NewFolder))));
}
#[skaera::test]
fn escape_closes_a_header_menu_and_its_popup_at_once(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let button = w.debug_bounds("actions").unwrap();
    // The overflow menu as its real popup, over the menu's own state.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.open(Surface::Menu, win, c);
            let rows = s.menu_rows();
            s.open_popup(button.origin, Some(button), rows, win, c)
                .unwrap();
        })
    });
    w.run_until_parked();
    let popup = w.update(|_, c| browser.read(c).native_context.unwrap());
    // Escape in the popup closes it, as `finish(None)`.
    w.cx.update(|c| popup.update(c, |p, win, c| p.dismiss(win, c)).unwrap());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.native_context.is_none());
        assert!(
            s.surface.is_none(),
            "no in-window copy left for a second Escape"
        );
    });
    assert!(w.debug_bounds("menu-choice-0").is_none());
}
#[skaera::test]
fn context_menu_dismisses_on_outside_press(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("file"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-file").is_some());
    let entry = w.debug_bounds("entry-file").unwrap().center();
    w.simulate_mouse_down(entry, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    assert!(w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Context(..)))));
    let pane = w.debug_bounds("directory-content").unwrap();
    w.simulate_mouse_down(
        point(pane.right() - px(2.), pane.bottom() - px(2.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn pane_padding_accepts_rubber_band_and_context_menu(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("item"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(d.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-item").is_some());
    let item = w.debug_bounds("entry-item").unwrap();
    let pane = w.debug_bounds("directory-content").unwrap();
    for x in [pane.left() + px(1.), pane.right() - px(1.)] {
        let start = point(x, item.bottom() + px(10.));
        w.simulate_mouse_down(start, MouseButton::Left, Default::default());
        w.update(|_, c| assert!(browser.read(c).band.is_some()));
        w.simulate_mouse_move(item.center(), MouseButton::Left, Default::default());
        w.update(|_, c| {
            assert!(
                browser
                    .read(c)
                    .here()
                    .selected
                    .contains_key(std::ffi::OsStr::new("item"))
            )
        });
        w.simulate_mouse_up(item.center(), MouseButton::Left, Default::default());
        w.simulate_mouse_down(start, MouseButton::Right, Default::default());
        w.update(|_, c| {
            assert!(matches!(
                browser.read(c).surface,
                Some(Surface::Context(None, ..))
            ))
        });
        w.simulate_keystrokes("escape");
    }
}
#[skaera::test]
fn main_menu_is_view_only_and_ctrl_r_refreshes(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("item.txt"), b"keep").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-item.txt").is_some());
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.paste_available = true;
            s.dispatch(Cmd::Menu, win, c);
            assert!(s.choices().iter().all(|(_, cmd)| !matches!(
                cmd,
                Cmd::TrashItems(_)
                    | Cmd::RestoreItems(_)
                    | Cmd::NewFolder
                    | Cmd::Rename(_)
                    | Cmd::Copy(_)
                    | Cmd::Cut(_)
                    | Cmd::Paste
            )));
            s.close(win);
            s.focus.focus(win);
        })
    });
    // The view is live, so there is nothing to refresh: no menu offers it,
    // and F5 and Ctrl+R don't reload the folder.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Menu, win, c);
            assert!(s.choices().iter().all(|(name, _)| name != "Refresh"));
            s.close(win);
            s.focus.focus(win);
        })
    });
    let before = w.update(|_, c| browser.read(c).epoch);
    w.simulate_keystrokes("ctrl-r f5");
    w.update(|_, c| assert_eq!(browser.read(c).epoch, before));
}
#[skaera::test]
fn a_closing_context_menu_does_not_close_its_replacement(cx: &mut TestAppContext) {
    use skaera::{point, px};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("file.txt"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-file.txt").is_some());
    let mut clock = TestClock::freeze();
    let at = w.debug_bounds("directory-content").unwrap().center();
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    open_native_menu(&browser, w, at);
    // Opening another context menu removes the first popup at once: a
    // popup still folding away keeps its grab, and Wayland dismisses a new
    // grabbing popup beside it. The replacement opens on the next frame.
    let next = point(at.x + px(150.), at.y);
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.open(Surface::Context(None, next, Vec::new().into()), win, c);
            {
                let rows = s.menu_rows();
                s.open_native_context(next, rows, win, c);
            }
            c.notify();
        })
    });
    w.run_until_parked();
    w.cx.executor()
        .advance_clock(std::time::Duration::from_millis(20));
    w.run_until_parked();
    assert_eq!(w.cx.windows().len(), 2, "only the replacement is open");
    clock.advance(200);
    draw_all_windows(w);
    draw_all_windows(w);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.native_context.is_some());
        assert!(matches!(s.surface, Some(Surface::Context(..))));
    });
}
#[skaera::test]
fn menus_mark_the_current_choice_without_label_text(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            // Folder sort choices are saved, so they need a settings file.
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::ReverseSort, win, c);
            s.dispatch(Cmd::SortMenu, win, c);
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        let rows = s.menu_rows();
        assert!(rows.iter().all(|(label, _)| !label.name.contains('✓')));
        let checked: Vec<_> = rows
            .iter()
            .filter(|(label, _)| label.checked)
            .map(|(label, _)| label.name.as_str())
            .collect();
        assert_eq!(checked, [s.here().sort.label(), "Reverse order"]);
        // A choice that is on is not highlighted like the current location.
        assert!(rows.iter().all(|(label, _)| !label.selected));
    });
}
#[skaera::test]
fn default_sort_order_menu_opens_in_the_dialog(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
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
    w.run_until_parked();
    let click = |w: &mut VisualTestContext, id: &'static str| {
        let at = w.debug_bounds(id).unwrap().center();
        w.simulate_mouse_move(at, None, Default::default());
        w.simulate_click(at, Default::default());
        w.run_until_parked();
    };
    // A click on the row opens the menu under its button, inside the window.
    click(w, "default-order");
    let menu = w.debug_bounds("sort-menu").expect("menu opens");
    let button = w.debug_bounds("default-order").unwrap();
    assert!(menu.top() >= button.top() && menu.right() <= button.right() + skaera::px(1.));
    // Pressing the button again closes it rather than reopening it.
    click(w, "default-order");
    w.update(|_, c| assert!(!browser.read(c).sort_menu));
    click(w, "default-order");
    w.update(|_, c| assert!(browser.read(c).sort_menu));
    // Date modified, newest first: the fourth choice.
    click(w, "sort-menu-choice-3");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.sort_menu);
        assert_eq!(s.default_sort_label(), "Date modified, newest first");
        assert!(matches!(s.surface, Some(Surface::Settings)));
    });
    // From the keyboard: Space opens it on the current order, Down moves,
    // Enter chooses.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            // As Tab would have it: the keyboard in use, on the row.
            s.enter_keyboard();
            s.ring.handle("default-order".into(), c).focus(win)
        })
    });
    w.simulate_keystrokes("space");
    w.update(|_, c| assert!(browser.read(c).sort_menu));
    assert_eq!(
        w.a11y_focused()
            .and_then(|node| node.label().map(str::to_owned)),
        Some("Date modified, newest first".to_owned())
    );
    w.simulate_keystrokes("down");
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.sort_menu);
        assert_eq!(s.default_sort_label(), "Date modified, oldest first");
    });
    // Escape closes the menu, not Settings.
    w.simulate_keystrokes("space");
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.sort_menu);
        assert!(matches!(s.surface, Some(Surface::Settings)));
    });
    // Scrolled, a page passes under the title's shadow: the standard one
    // of Skaera's toolbar view, which fades itself in and out, so it's
    // always laid out, along the page's top.
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(800.), skaera::px(360.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            super::settings::show_scrollable_settings_page(s, win, c)
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.dialog_scroll
                .handle
                .set_offset(skaera::point(skaera::px(0.), skaera::px(-60.)));
            c.notify();
        })
    });
    w.run_until_parked();
    let shadow = w
        .debug_bounds("settings-page-top-shadow")
        .expect("the page's header casts the standard shadow");
    assert_eq!(
        shadow.top(),
        w.debug_bounds("settings-page-content").unwrap().top()
    );
    // There's no footer to cast an edge.
    assert!(w.debug_bounds("settings-page-bottom-shadow").is_none());
    // With no footer, the list runs to the dialog's bottom edge (inside
    // its one-point outline), and its end keeps the dialog's spacing below
    // the last group.
    let list = w.debug_bounds("settings-content").unwrap();
    let dialog = w.debug_bounds("settings").unwrap();
    assert!(
        f32::from(dialog.bottom() - list.bottom()) <= 1.,
        "{list:?} in {dialog:?}"
    );
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let end = s.dialog_scroll.handle.max_offset().height;
            s.dialog_scroll
                .handle
                .set_offset(skaera::point(skaera::px(0.), -end));
            c.notify();
        })
    });
    w.run_until_parked();
    let end = w.debug_bounds("settings-end").unwrap();
    assert!(
        (f32::from(list.bottom() - end.bottom())).abs() < 0.5,
        "{end:?} in {list:?}"
    );
    // Settings closes from the close button in its header.
    let close = w
        .debug_bounds("settings-close")
        .expect("close button in the header");
    let title = w.debug_bounds("settings-content").unwrap();
    assert!(close.bottom() <= title.top(), "{close:?} above {title:?}");
    // Near the corner, as GNOME's dialogs have it: 8 points in from the
    // dialog's one-point outline.
    let dialog = w.debug_bounds("settings").unwrap();
    let from_top = f32::from(close.top() - dialog.top());
    let from_right = f32::from(dialog.right() - close.right());
    assert!(
        (from_top - 9.).abs() < 0.5 && (from_right - 9.).abs() < 0.5,
        "{close:?} in {dialog:?}"
    );
    // A popup of the window's own leaves its buttons looking active.
    w.deactivate_window();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            assert!(!s.looks_active(win));
            let rows = s.label_rows(s.default_sort_choices(), true);
            let at = skaera::point(skaera::px(40.), skaera::px(40.));
            s.open_popup(at, None, rows, win, c).unwrap();
        })
    });
    // Its handle is kept once the update that opened it is done.
    w.update(|win, c| {
        assert!(
            browser.read(c).looks_active(win),
            "a popup of its own keeps it active"
        )
    });
    // So does dragging its files, which hands the keyboard to the drag.
    w.update(|win, c| {
        browser.update(c, |s, _| {
            let popup = s.native_context.take();
            assert!(!s.looks_active(win));
            s.drag_files = Some(crate::DragFiles {
                moving: true,
                forced: false,
                epoch: s.epoch,
                parent: s.here().path.clone(),
                sources: Vec::new().into(),
            });
            assert!(s.looks_active(win), "a file drag keeps it active");
            s.drag_files = None;
            s.native_context = popup;
        })
    });
    w.run_until_parked();
    let popup = w.update(|_, c| browser.read(c).native_context.unwrap());
    w.cx.update(|c| popup.update(c, |p, win, c| p.dismiss(win, c)).unwrap());
    w.run_until_parked();
    w.simulate_mouse_move(close.center(), None, Default::default());
    w.simulate_click(close.center(), Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn sort_menu_stays_inside_a_short_window(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    for height in [420., 520., 900.] {
        let window = w.cx.windows()[0];
        w.cx.simulate_window_resize(window, skaera::size(px(500.), px(height)));
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = false;
                s.close(win);
                s.dispatch(Cmd::Settings, win, c);
                s.dispatch(
                    Cmd::SettingsPage(crate::view::SettingsPage::Sorting),
                    win,
                    c,
                );
            })
        });
        w.run_until_parked();
        // Scroll the row into view, as a person would.
        let content = w.debug_bounds("settings-content").unwrap();
        let row = w.debug_bounds("default-order").unwrap();
        if row.bottom() > content.bottom() {
            w.update(|_, c| {
                browser.update(c, |s, c| {
                    s.dialog_scroll.handle.set_offset(skaera::point(
                        px(0.),
                        content.bottom() - row.bottom() - px(8.),
                    ));
                    c.notify();
                })
            });
            w.run_until_parked();
        }
        let at = w.debug_bounds("default-order").unwrap().center();
        w.simulate_mouse_move(at, None, Default::default());
        w.simulate_click(at, Default::default());
        w.run_until_parked();
        let menu = w.debug_bounds("sort-menu").expect("menu opens");
        let button = w.debug_bounds("default-order").unwrap();
        assert!(
            menu.top() >= px(0.) && menu.bottom() <= px(height),
            "{height}: {menu:?}"
        );
        // It hangs from the row's button, below or above it, never over it.
        let middle = button.center().y;
        assert!(
            menu.top() >= middle || menu.bottom() <= middle,
            "{height}: {menu:?} {button:?}"
        );
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::DefaultSortMenu, win, c)));
    }
}
#[skaera::test]
fn a_click_anywhere_else_in_the_window_closes_a_menu_popup(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("alpha"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    let button = w.debug_bounds("sort").unwrap();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.open(Surface::Sort, win, c);
            let rows = s.menu_rows();
            s.open_popup(button.origin, Some(button), rows, win, c)
                .unwrap();
        })
    });
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).native_context.is_some()));
    // A press on the folder, outside the popup: the menu closes, and the
    // press does nothing else.
    let elsewhere = w.debug_bounds("entry-alpha").unwrap().center();
    w.simulate_click(elsewhere, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.native_context.is_none(), "the popup closed");
        assert!(s.surface.is_none(), "the menu closed");
        assert!(s.here().selected.is_empty(), "the press didn't also select");
    });
}

#[skaera::test]
fn a_click_inside_settings_closes_its_dropdown_popup(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("alpha"), b"").unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).focused().is_some()));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::Settings, win, c);
        })
    });
    until(w, |w| w.debug_bounds("settings-content").is_some());
    let content = w.debug_bounds("settings-content").unwrap();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            let rows = s.label_rows(s.default_sort_choices(), true);
            s.open_popup(content.origin, None, rows, win, c).unwrap();
        })
    });
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).native_context.is_some()));
    // The dialog covers the window: a press on it still reaches the
    // window's popup check, and the dialog stays.
    w.simulate_click(
        content.bottom_right() - skaera::point(skaera::px(8.), skaera::px(8.)),
        Default::default(),
    );
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.native_context.is_none(), "the popup closed");
        assert!(
            matches!(s.surface, Some(Surface::Settings)),
            "Settings stayed"
        );
    });
}

#[skaera::test]
fn a_menus_shortcut_hints_match_the_keyboard_shortcuts_dialog(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("alpha"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    // Every key the dialog lists, each alternative written as it shows it.
    let listed: Vec<&str> = crate::shortcuts::HELP
        .iter()
        .flat_map(|(_, rows)| rows.iter())
        .flat_map(|(_, keys)| keys.split(" or "))
        .collect();
    let mut hints = Vec::new();
    let mut open = |position: Option<skaera::Point<skaera::Pixels>>, w: &mut VisualTestContext| {
        match position {
            Some(position) => w.simulate_event(MouseDownEvent {
                button: MouseButton::Right,
                position,
                ..Default::default()
            }),
            None => w.update(|win, c| browser.update(c, |s, c| s.open(Surface::Menu, win, c))),
        }
        w.run_until_parked();
        w.update(|_, c| {
            for (label, _) in browser.read(c).menu_rows() {
                hints.push((label.name.clone(), label.shortcut));
            }
        });
        w.simulate_keystrokes("escape");
        w.run_until_parked();
    };
    let file = w.debug_bounds("entry-alpha").unwrap().center();
    let empty = w.debug_bounds("directory-content").unwrap().bottom_right()
        - skaera::point(skaera::px(12.), skaera::px(12.));
    open(Some(file), w);
    open(Some(empty), w);
    open(None, w);
    assert!(hints.len() > 10, "{hints:?}");
    for (name, hint) in &hints {
        assert!(hint.is_empty() || listed.contains(hint), "{name}: {hint}");
    }
    // Moving to Trash names its key, as Copy and Rename do.
    assert!(
        hints
            .iter()
            .any(|(name, hint)| name == "Move to Trash" && *hint == "Delete"),
        "{hints:?}"
    );
}

#[skaera::test]
fn a_menu_opened_under_a_still_pointer_lights_nothing_until_it_moves(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    // The pointer where the menu's second row will open.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::SortMenu, win, c)));
    w.run_until_parked();
    let row = w.debug_bounds("menu-choice-1").unwrap().center();
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Close, win, c)));
    w.run_until_parked();
    w.simulate_mouse_move(row, None, Default::default());
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::SortMenu, win, c)));
    w.run_until_parked();
    let lit = |w: &mut VisualTestContext| {
        w.a11y_focused()
            .is_some_and(|node| node.role() != skaera::Role::Menu)
    };
    // Opened under it, still: nothing lit, the menu itself has the focus.
    w.simulate_mouse_move(row, None, Default::default());
    w.run_until_parked();
    assert!(!lit(w));
    // Moved, the row under the pointer lights up.
    w.simulate_mouse_move(
        row + skaera::point(skaera::px(4.), skaera::px(0.)),
        None,
        Default::default(),
    );
    w.run_until_parked();
    assert!(lit(w));
}

#[skaera::test]
fn about_opens_from_menu_and_copies_displayed_details(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.dispatch(Cmd::Menu, win, c);
        })
    });
    let click = |w: &mut VisualTestContext, id: &'static str| {
        let bounds = w.debug_bounds(id).unwrap();
        w.simulate_click(bounds.center(), Default::default());
        w.run_until_parked();
    };
    w.run_until_parked();
    w.simulate_keystrokes("a");
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(w.debug_bounds("about-version").is_some());
    click(w, "about-new");
    assert!(w.debug_bounds("about-page-What's new").is_some());
    w.simulate_keystrokes("enter");
    w.simulate_keystrokes("tab");
    w.simulate_keystrokes("enter");
    assert!(w.debug_bounds("about-system-details").is_some());
    click(w, "about-copy");
    w.update(|_, c| {
        let details = &browser.read(c).about_details;
        assert_eq!(
            details[0].1.as_ref(),
            concat!("Aera ", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(
            c.read_from_clipboard().and_then(|i| i.text()).as_ref(),
            Some(
                &details
                    .iter()
                    .map(|(k, v)| format!("{k}: {v}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        );
    });
    click(w, "about-back");
    click(w, "about-credits");
    assert!(w.debug_bounds("about-page-Credits").is_some());
    click(w, "about-close");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::About, win, c)));
    w.run_until_parked();
    assert!(w.debug_bounds("about-main").is_some());
}

#[skaera::test]
fn about_pages_slide_under_a_stationary_close_button(cx: &mut TestAppContext) {
    use crate::view::AboutPage;
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    let mut clock = TestClock::freeze();
    let dispatch = |w: &mut VisualTestContext, cmd| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = true;
                s.dispatch(cmd, win, c)
            })
        });
        w.run_until_parked();
    };
    let tick = |w: &mut VisualTestContext, clock: &mut TestClock, ms| {
        clock.advance(ms);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    let window = w.cx.windows()[0];
    for width in [800., 360.] {
        w.cx.simulate_window_resize(window, skaera::size(px(width), px(700.)));
        w.run_until_parked();
        dispatch(w, Cmd::About);
        tick(w, &mut clock, 400);
        let bounds = w.debug_bounds("about").unwrap();
        let close = w.debug_bounds("about-close").unwrap();
        assert!(
            close.center().x > bounds.right() - px(48.)
                && close.center().y < bounds.top() + px(48.)
        );
        let home = w.debug_bounds("about-main").unwrap();
        dispatch(w, Cmd::AboutPage(Some(AboutPage::Credits)));
        tick(w, &mut clock, 65);
        let forward = w.debug_bounds("about-page-Credits").unwrap();
        let scale = w.update(|win, _| win.scale_factor());
        let device_x = f32::from(forward.left()) * scale;
        assert!(
            (device_x - device_x.round()).abs() < 0.001,
            "sliding page at {device_x}"
        );
        assert!(forward.left() > home.left() && forward.left() < bounds.right());
        assert!(w.debug_bounds("about-main").unwrap().left() < home.left());
        // The page's own close button comes with it.
        assert!(w.debug_bounds("about-close").unwrap().left() > close.left());
        dispatch(w, Cmd::AboutPage(None));
        assert_eq!(forward, w.debug_bounds("about-page-Credits").unwrap());
        // It turns round, rather than jumping back.
        tick(w, &mut clock, 130);
        assert!(w.debug_bounds("about-page-Credits").unwrap().left() > forward.left());
        tick(w, &mut clock, 600);
        assert_eq!(close, w.debug_bounds("about-close").unwrap());
        assert_eq!(Some(home), w.debug_bounds("about-main"));
        assert!(w.debug_bounds("about-page-Credits").is_none());
        dispatch(w, Cmd::Close);
        tick(w, &mut clock, 400);
    }
}

#[skaera::test]
fn about_credits_leave_room_for_the_scrollbar(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    for width in [800., 320.] {
        w.cx.simulate_window_resize(window, skaera::size(skaera::px(width), skaera::px(600.)));
        w.run_until_parked();
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = false;
                s.dispatch(Cmd::About, win, c);
                s.dispatch(
                    Cmd::AboutPage(Some(crate::view::AboutPage::Credits)),
                    win,
                    c,
                );
            })
        });
        until(w, |w| w.debug_bounds("overlay-scrollbar").is_some());
        let credits = w.debug_bounds("about-credits-content").unwrap();
        let track = w.debug_bounds("overlay-scrollbar").unwrap();
        assert!(credits.right() + skaera::px(crate::design::SPACE_XS) <= track.left());
    }
}

#[skaera::test]
fn about_scrolls_text_on_pixels_under_the_header_shadow(cx: &mut TestAppContext) {
    use skaera::{point, px, size};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    for width in [800., 360.] {
        w.cx.simulate_window_resize(window, size(px(width), px(330.)));
        w.run_until_parked();
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.animations = false;
                s.dispatch(Cmd::About, win, c);
            })
        });
        w.run_until_parked();
        for page in [None, Some(crate::view::AboutPage::Credits)] {
            if page.is_some() {
                w.update(|win, c| {
                    browser.update(c, |s, c| s.dispatch(Cmd::AboutPage(page), win, c))
                });
                w.run_until_parked();
            }
            let selector = if page.is_some() {
                "about-page-Credits"
            } else {
                "about-main"
            };
            let before = w.debug_bounds(selector).unwrap();
            let scale = w.update(|win, _| win.scale_factor());
            for offset in [-12.37, -15.82, 0.] {
                w.update(|_, c| {
                    browser.update(c, |s, c| {
                        let scroll = if page.is_some() {
                            &s.dialog_scroll
                        } else {
                            &s.about_home_scroll
                        };
                        scroll.handle.set_offset(point(px(0.), px(offset)));
                        c.notify();
                    })
                });
                w.run_until_parked();
                let after = w.debug_bounds(selector).unwrap();
                let device_y = f32::from(after.top()) * scale;
                assert!((device_y - device_y.round()).abs() < 0.001);
                assert_eq!(after.left(), before.left());
                // The shared header shadow is always laid out, fading itself
                // in and out with the scroll.
                assert!(w.debug_bounds("about-header-shadow").is_some());
                if offset < 0. {
                    assert!(after.top() < before.top());
                }
            }
        }
    }
}

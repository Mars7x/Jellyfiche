//! Keyboard navigation and focus.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::{
    fs,
    time::{Duration, Instant},
};
#[skaera::test]
fn location_editor_stays_in_header_and_escape_cancels(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let child = root.path().join("child");
    fs::create_dir(&child).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let display_bounds = w.debug_bounds("location").unwrap();
    w.simulate_keystrokes("ctrl-l");
    w.run_until_parked();
    let editor = w.debug_bounds("inline-location").unwrap();
    assert!(editor.bottom() < skaera::px(80.));
    assert_eq!(w.debug_bounds("location").unwrap(), display_bounds);
    assert!(w.debug_bounds("dialog-surface").is_none());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.field
                .as_ref()
                .unwrap()
                .update(c, |field, c| field.set_text("child", c));
        })
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, root.path());
        assert!(s.surface.is_none());
    });
    assert!(w.debug_bounds("inline-location").is_none());
    w.simulate_keystrokes("ctrl-f ctrl-l");
    w.run_until_parked();
    assert!(w.debug_bounds("inline-location").is_some());
    w.update(|window, c| {
        browser.update(c, |s, c| {
            s.field
                .as_ref()
                .unwrap()
                .update(c, |field, c| field.set_text("child", c));
            s.dispatch(Cmd::Apply, window, c);
            assert_eq!(s.here().path, child);
            assert!(s.surface.is_none());
        })
    });
}
#[skaera::test]
fn navigate_large_directory_by_keyboard(cx: &mut TestAppContext) {
    if std::env::var_os("JELLYFICHE_FOCUS_TRIALS").is_none() {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    for i in 0..50_000 {
        fs::write(root.path().join(format!("photo-{i:05}.txt")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.update(|_, c| browser.read(c).entries.len() == 50_000)
    });
    // What a key takes, not how long the movement it starts goes on.
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    for trial in 0..16 {
        w.simulate_keystrokes("end");
        w.run_until_parked();
        let start = Instant::now();
        for _ in 0..32 {
            w.simulate_keystrokes("up");
            w.run_until_parked();
        }
        let elapsed = start.elapsed().as_micros();
        w.update(|_, c| {
            assert_eq!(
                browser.read(c).here().focus.as_deref(),
                // 32 rows of twelve up from the last.
                Some(std::ffi::OsStr::new("photo-49615.txt"))
            )
        });
        println!("focus-trial,{trial},{elapsed}");
    }
}
#[skaera::test]
fn new_file_and_keyboard_undo(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("Trash");
    fs::write(root.path().join("target"), b"original").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-target").is_some());
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.trash_home = Some(home.clone());
            let entry = s
                .entries
                .iter()
                .find(|e| e.name == "target")
                .unwrap()
                .clone();
            s.dispatch(
                Cmd::TrashItems(Some(vec![(entry.name, entry.inode)].into())),
                w,
                c,
            );
        })
    });
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && !root.path().join("target").exists())
    });
    w.simulate_keystrokes("ctrl-z");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("target").exists())
    });
    assert_eq!(fs::read(root.path().join("target")).unwrap(), b"original");
    // Redo trashes it again; undo brings it back once more.
    w.simulate_keystrokes("ctrl-shift-z");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && !root.path().join("target").exists())
    });
    w.simulate_keystrokes("ctrl-z");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("target").exists())
    });
    w.simulate_keystrokes("ctrl-y");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && !root.path().join("target").exists())
    });
    w.simulate_keystrokes("ctrl-z");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("target").exists())
    });
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::NewFile, w, c)));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::NewFile)));
        assert_eq!(s.field.as_ref().unwrap().read(c).text(), "Untitled.txt");
    });
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("Untitled.txt").exists())
    });
    assert!(
        fs::read(root.path().join("Untitled.txt"))
            .unwrap()
            .is_empty()
    );
}
#[skaera::test]
fn tab_reaches_directory_and_down_does_not_jump_sideways(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..12 {
        fs::write(root.path().join(format!("file{i}")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-file0").is_some());
    w.simulate_keystrokes("shift-tab");
    w.update(|win, c| assert!(!browser.read(c).focus.is_focused(win)));
    let mut reached = false;
    for _ in 0..40 {
        w.simulate_keystrokes("tab");
        if w.update(|win, c| browser.read(c).focus.is_focused(win)) {
            reached = true;
            break;
        }
    }
    assert!(reached);
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let name = s.entries[s.order[s.order.len() - 2]].name.clone();
            s.here_mut().focus = Some(name);
            // Drawn, so the file view knows where the keyboard is.
            c.notify();
        })
    });
    let before = w.update(|_, c| browser.read(c).here().focus.clone());
    w.simulate_keystrokes("down");
    w.update(|_, c| assert_eq!(browser.read(c).here().focus, before));
}
/// Tab goes round the window's sections, the sidebar's menu, its places,
/// the header (at the location: Back has nowhere to go) and the files, one
/// stop in each.
#[skaera::test]
fn tab_goes_round_the_sections(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..12 {
        fs::write(root.path().join(format!("file{i}")), []).unwrap();
    }
    let (_, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-file0").is_some());
    let mut seen = Vec::new();
    for _ in 0..8 {
        w.simulate_keystrokes("tab");
        seen.extend(w.a11y_focused().and_then(|n| n.label().map(str::to_owned)));
    }
    assert_eq!(
        seen[..4],
        ["Menu", "Home", "Location", "Files"].map(str::to_owned),
        "{seen:?}"
    );
    assert_eq!(seen[..4], seen[4..]);
}
#[skaera::test]
fn focus_indication_requires_navigation_keys(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("alpha"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    w.simulate_keystrokes("a ctrl-f t");
    w.update(|_, c| assert!(!browser.read(c).keyboard));
    w.simulate_keystrokes("tab");
    w.update(|_, c| assert!(browser.read(c).keyboard));
    w.simulate_mouse_down(
        skaera::point(skaera::px(2.), skaera::px(2.)),
        skaera::MouseButton::Left,
        Default::default(),
    );
    w.update(|_, c| assert!(!browser.read(c).keyboard));
}
#[skaera::test]
fn keyboard_reveal_interpolates_and_reduced_motion_is_direct(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..120 {
        fs::write(root.path().join(format!("item{i}")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.debug_bounds("entry-item0").is_some()
            && w.update(|_, c| browser.read(c).entries.len() == 120)
    });
    let mut clock = TestClock::freeze();
    w.simulate_keystrokes("end");
    let first = w.update(|_, c| {
        browser
            .read(c)
            .here()
            .scroll
            .0
            .borrow()
            .base_handle
            .offset()
            .y
    });
    clock.advance(30);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let second = w.update(|_, c| {
        browser
            .read(c)
            .here()
            .scroll
            .0
            .borrow()
            .base_handle
            .offset()
            .y
    });
    assert!(second < first, "keyboard reveal: {first:?} -> {second:?}");
    // With motion reduced (Jellyfiche's setting turns the app's off too), the
    // next frame is already there: Skaera's glide goes at once.
    w.update(|_, c| {
        c.set_animations_enabled(false);
        browser.update(c, |s, _| s.animations = false)
    });
    w.simulate_keystrokes("home");
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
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
            skaera::px(0.)
        )
    });
}
#[skaera::test]
fn keyboard_ring_tracks_the_owning_scope(cx: &mut TestAppContext) {
    use skaera::{Modifiers, point, px};
    let dir = tempfile::tempdir().unwrap();
    for name in ["alpha", "beta", "gamma"] {
        fs::write(dir.path().join(name), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let mut clock = TestClock::freeze();
    // The ring lies outside its item, with a gap between.
    let ring_for =
        |b: skaera::Bounds<skaera::Pixels>| b.dilate(skaera::px(skaera::widgets::focus::REACH));
    w.simulate_keystrokes("right right");
    w.run_until_parked();
    let beta = w.debug_bounds("entry-beta").unwrap();
    let ring = w.update(|_, c| browser.read(c).ring.clone());
    assert_eq!(ring.trajectory().unwrap().1, ring_for(beta));
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    w.simulate_mouse_move(point(px(20.), px(50.)), None, Modifiers::default());
    w.run_until_parked();
    assert!(ring.trajectory().is_some());
    // It's on the next item at once, its gap still to open; the last one
    // goes where it is.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    let gamma = w.debug_bounds("entry-gamma").unwrap();
    let (now, rest) = ring.trajectory().unwrap();
    assert_eq!(rest, ring_for(gamma));
    assert!(
        now.left() > rest.left() && now.right() < rest.right() && now.left() < gamma.left(),
        "{now:?}"
    );
    assert_eq!(ring.leaving(), Some(ring_for(beta)));
    clock.advance(50);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let (now, _) = ring.trajectory().unwrap();
    assert!(
        now.left() < gamma.left() && now.right() < ring_for(gamma).right(),
        "{now:?}"
    );
    clock.advance(1000);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(
        ring.trajectory().unwrap(),
        (ring_for(gamma), ring_for(gamma))
    );
    // Without animations it moves at once.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            c.notify()
        })
    });
    w.run_until_parked();
    let to = ring_for(gamma);
    assert_eq!(ring.trajectory().unwrap(), (to, to));
    w.simulate_keystrokes("alt-enter");
    w.run_until_parked();
    // GPUI 0.2.2 retains removed debug selectors across frames. Check the current paint predicate.
    w.update(|win, c| assert!(!browser.read(c).directory_has_focus(win)));
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Inspect(_)))));
    // The dialog takes the keyboard itself; Tab goes straight to its file's
    // actions (Close in its header is for the pointer, never a Tab stop).
    w.simulate_keystrokes("tab");
    w.run_until_parked();
    // The animation setting follows the desktop, which may change it back.
    let open_with = ring_for(w.debug_bounds("open-with").unwrap());
    assert_eq!(ring.trajectory().unwrap().1, open_with);
}
#[skaera::test]
fn focus_ring_fades_after_the_keyboard_goes_idle(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for name in ["alpha", "beta"] {
        fs::write(dir.path().join(name), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-beta").is_some());
    let mut clock = TestClock::freeze();
    let ring = w.update(|_, c| browser.read(c).ring.clone());
    let mut rest = |w: &mut VisualTestContext, ms: u64| {
        clock.advance(ms);
        w.cx.executor().advance_clock(Duration::from_millis(ms));
        w.run_until_parked();
    };
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert!(ring.trajectory().is_some());
    rest(w, 2500);
    assert!(
        ring.trajectory().is_some(),
        "still shown within three seconds"
    );
    rest(w, 1000);
    assert!(ring.trajectory().is_none(), "gone after three idle seconds");
    // The selection highlight stays; only the ring goes.
    w.update(|_, c| assert_eq!(browser.read(c).here().selected.len(), 1));
    w.simulate_keystrokes("left");
    w.run_until_parked();
    assert!(ring.trajectory().is_some(), "a key brings it back");
}
#[skaera::test]
fn keyboard_navigation_keeps_the_highlight_with_the_focus(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("inner")).unwrap();
    fs::write(root.path().join("inner/one.txt"), b"").unwrap();
    fs::write(root.path().join("inner/two.txt"), b"").unwrap();
    fs::write(root.path().join("z.txt"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-inner").is_some());
    let selected = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            browser
                .read(c)
                .here()
                .selected
                .keys()
                .map(|n| n.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
    };
    w.update(|win, c| browser.update(c, |s, _| s.focus.focus(win)));
    w.simulate_keystrokes("home");
    assert_eq!(selected(w), ["inner"]);
    // Entering with the keyboard selects the first item there.
    w.simulate_keystrokes("enter");
    until(w, |w| w.debug_bounds("entry-one.txt").is_some());
    until(w, |w| selected(w) == ["one.txt"]);
    // Going back up selects the folder just left, where the ring is.
    w.simulate_keystrokes("alt-up");
    until(w, |w| w.debug_bounds("entry-z.txt").is_some());
    until(w, |w| selected(w) == ["inner"]);
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).here().focus.as_deref(),
            Some(std::ffi::OsStr::new("inner"))
        )
    });
}
#[skaera::test]
fn trash_reselects_next_item_without_enabling_focus_outline(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.here_mut().sort = crate::sorting::Sort::Name;
            s.here_mut().reversed = false;
            s.filter();
            s.here_mut().focus = Some("b".into());
            s.keyboard = false;
            s.animations = true;
            let b = s.entries.iter().find(|e| e.name == "b").unwrap().clone();
            s.here_mut().selected.insert(b.name.clone(), b.inode);
            s.reconciling = true;
            s.animate_confirmed_trash(&[(root.path().join("b"), b.inode)], c);
            let (epoch, entries, _, _) = s.removing.take().unwrap();
            s.skip_remove_once = true;
            s.receive(epoch, crate::ResultMsg::Done(Ok(entries)), c);
            assert_eq!(s.here().focus.as_deref(), Some(std::ffi::OsStr::new("c")));
            assert!(s.here().selected.contains_key(std::ffi::OsStr::new("c")));
            assert!(!s.keyboard);
            let last = s.focused().unwrap();
            s.reconciling = true;
            s.animate_confirmed_trash(&[(root.path().join("c"), last.inode)], c);
            let (epoch, entries, _, _) = s.removing.take().unwrap();
            s.skip_remove_once = true;
            s.receive(epoch, crate::ResultMsg::Done(Ok(entries)), c);
            assert!(s.here().selected.contains_key(std::ffi::OsStr::new("a")));
            assert!(!s.keyboard);
        })
    });
    // The keyboard takes over the selection: the item it is on.
    w.simulate_keystrokes("right");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.keyboard);
        assert_eq!(s.here().selected.len(), 1);
        assert!(s.here().selected.contains_key(std::ffi::OsStr::new("a")));
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Toggle(s.focused().unwrap()), w, c)
        })
    });
    w.simulate_keystrokes("right");
    w.update(|_, c| {
        assert!(
            browser
                .read(c)
                .here()
                .selected
                .contains_key(std::ffi::OsStr::new("a"))
        )
    });
}
#[skaera::test]
fn rename_ring_follows_the_field_while_typing_during_open(cx: &mut TestAppContext) {
    cx.disable_accessibility();
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("original.txt"), b"hello").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-original.txt").is_some());
    w.update(|_, c| {
        c.set_animations_enabled(true);
        browser.update(c, |s, _| s.animations = true);
    });
    let mut clock = TestClock::freeze();
    w.simulate_keystrokes("right ctrl-r");
    w.run_until_parked();
    w.simulate_input("renamed");

    // Layout already has the final bounds. Compare the actual painted edges
    // while the card grows and the ring opens its own small gap.
    let layout = w.debug_bounds("editor-field").expect("rename field");
    let aspect = f32::from(layout.size.width) / f32::from(layout.size.height);
    let mut widths = Vec::new();
    for step in [20, 25, 35, 100, 220] {
        clock.advance(step);
        w.update(|window, c| window.run_next_frame(c));
        w.run_until_parked();
        w.update(|window, c| {
            let scene = window.rendered_scene();
            let accent = c.global::<skaera::widgets::Style>().accent;
            let fill = crate::design::dialog_style().fill;
            let ring = scene
                .quads()
                .iter()
                .find(|q| {
                    q.border_widths.top.0 > 0. && q.border_color.a > 0. && q.border_color.h == accent.h
                })
                .expect("visible keyboard focus")
                .bounds;
            let (field, _) = scene
                .fills()
                .find(|(bounds, color)| {
                    color.a > 0. && color.l == fill.l && color.s == fill.s
                        && (bounds.size.width.0 - aspect * bounds.size.height.0).abs() < 1.
                })
                .expect("rename field fill");
            widths.push(field.size.width.0);
            let reach = skaera::widgets::focus::REACH * window.scale_factor() + 1.;
            for gap in [
                field.left().0 - ring.left().0,
                ring.right().0 - field.right().0,
                field.top().0 - ring.top().0,
                ring.bottom().0 - field.bottom().0,
            ] {
                assert!((0.0..=reach).contains(&gap), "field {field:?}, ring {ring:?}");
            }
        });
    }
    assert!(widths[0] < *widths.last().unwrap(), "exercise the opening motion");
    w.simulate_keystrokes("tab tab enter");
    until(w, |_| root.path().join("renamed.txt").exists());
}

#[skaera::test]
fn naming_forms_keep_suffix_and_allow_keyboard_retry(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("original.txt"), b"hello").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-original.txt").is_some());
    w.simulate_keystrokes("right ctrl-r");
    w.simulate_input("renamed");
    // Round from the field to Cancel, then Rename, in the dialog's header.
    w.simulate_keystrokes("tab tab");
    w.simulate_keystrokes("enter");
    until(w, |_| root.path().join("renamed.txt").exists());
    assert_eq!(fs::read(root.path().join("renamed.txt")).unwrap(), b"hello");
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    w.simulate_keystrokes("ctrl-shift-n enter");
    w.update(|_, c| {
        assert!(matches!(browser.read(c).surface, Some(Surface::NewFolder)));
        assert!(browser.read(c).name_error.is_some());
    });
    w.simulate_input("Documents");
    w.simulate_keystrokes("enter");
    until(w, |_| root.path().join("Documents").is_dir());
}
#[skaera::test]
fn empty_folder_keys_and_clipboard_are_quiet(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.update(|_, c| browser.read(c).status == "This folder is empty")
    });
    // Navigation, activation and clipboard shortcuts have no target: no
    // dialog, focus or selection appears.
    for keys in [
        "down", "end", "enter", "space", "delete", "ctrl-a", "ctrl-c", "ctrl-x",
    ] {
        w.simulate_keystrokes(keys);
        w.run_until_parked();
        w.update(|_, c| {
            let s = browser.read(c);
            assert!(s.surface.is_none(), "{keys} opened a surface");
            assert!(
                s.here().focus.is_none() && s.here().selected.is_empty(),
                "{keys}"
            );
        });
    }
    w.update(|_, c| assert!(browser.read(c).copy.is_none()));
}
#[skaera::test]
fn new_folders_and_files_take_the_focus(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..60 {
        fs::write(root.path().join(format!("a-{i:02}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-a-00.txt").is_some());
    for (cmd, name) in [
        (Cmd::NewFolder, "zz folder"),
        (Cmd::NewFile, "zz notes.txt"),
    ] {
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(cmd, win, c)));
        w.run_until_parked();
        w.simulate_keystrokes("ctrl-a backspace");
        w.simulate_input(name);
        w.simulate_keystrokes("enter");
        // It sorts to the end, out of view, and is brought in, focused and selected.
        until(w, |w| {
            w.update(|_, c| {
                let s = browser.read(c);
                s.here().focus.as_deref() == Some(std::ffi::OsStr::new(name))
                    && s.here().selected.contains_key(std::ffi::OsStr::new(name))
                    && s.here().selected.len() == 1
            })
        });
        let id: &'static str = Box::leak(format!("entry-{name}").into_boxed_str());
        until(w, |w| w.debug_bounds(id).is_some());
    }
}
#[skaera::test]
fn zooming_keeps_the_focused_item_where_it_was(cx: &mut TestAppContext) {
    use skaera::px;
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    for i in 0..300 {
        fs::write(root.path().join(format!("f-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(1000.), px(700.)));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            s.settings_path = Some(prefs.path().join("settings"));
        })
    });
    until(w, |w| w.debug_bounds("entry-f-000.txt").is_some());
    // Focus an item well down the folder and bring it into view.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.here_mut().focus = Some("f-150.txt".into());
            let row = s
                .visible_position(std::ffi::OsStr::new("f-150.txt"))
                .unwrap()
                / s.cols;
            s.reveal_row(row, false);
            c.notify();
        })
    });
    until(w, |w| w.debug_bounds("entry-f-150.txt").is_some());
    w.run_until_parked();
    let before = w.debug_bounds("entry-f-150.txt").unwrap().top();
    for keys in ["ctrl-=", "ctrl-- ctrl--"] {
        w.simulate_keystrokes(keys);
        w.run_until_parked();
        let after = w
            .debug_bounds("entry-f-150.txt")
            .expect("still in view")
            .top();
        assert!(
            (after - before).abs() < px(2.),
            "{keys}: {before:?} -> {after:?}"
        );
    }
}
#[skaera::test]
fn enter_opens_a_file_with_the_tap(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("photo.png"), b"x").unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-photo.png").is_some());
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.focus.focus(win);
            s.enter_keyboard();
            s.here_mut().focus = Some("photo.png".into());
            c.notify();
        })
    });
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.test_launches.as_deref().unwrap().len(), 1);
        assert!(
            s.file_press.as_ref().is_some_and(|p| p.tapped()),
            "the file taps"
        );
    });
    // A folder opens at once, without it.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.file_press = None;
            s.here_mut().focus = Some("folder".into());
        })
    });
    w.simulate_keystrokes("enter");
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, root.path().join("folder"));
        assert!(s.file_press.is_none());
    });
}
#[skaera::test]
fn properties_of_several_items_add_them_all_up(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("alpha/inner")).unwrap();
    fs::create_dir(dir.path().join("beta")).unwrap();
    fs::write(dir.path().join("alpha/inner/x"), vec![0; 1000]).unwrap();
    fs::write(dir.path().join("beta/y"), vec![0; 500]).unwrap();
    fs::write(dir.path().join("gamma.bin"), vec![0; 250]).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-gamma.bin").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    // All three chosen, Properties is of them all, not the first alone.
    w.simulate_keystrokes("ctrl-a alt-enter");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(&browser.read(c).surface, Some(Surface::InspectMany(e)) if e.len() == 3))
    });
    until(w, |w| {
        w.update(|_, c| {
            matches!(
                browser.read(c).folder_size,
                Some(crate::properties::Measured::Done(_))
            )
        })
    });
    w.update(|_, c| {
        let s = browser.read(c);
        // The three, plus inner, x and y inside them.
        assert_eq!(
            s.folder_size,
            Some(crate::properties::Measured::Done(
                crate::properties::Total {
                    bytes: 1750,
                    items: 6
                }
            ))
        );
        let Some(Ok(details)) = &s.details else {
            panic!("no details")
        };
        assert_eq!(details.0[0], ("Selected", "2 folders and 1 file".into()));
    });
    assert!(w.debug_bounds("property-Size").is_some());
    // One item alone still has its own Properties.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Close, win, c)));
    w.simulate_keystrokes("escape right");
    w.run_until_parked();
    w.update(|_, c| browser.update(c, |s, _| s.here_mut().selected.clear()));
    w.simulate_keystrokes("alt-enter");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(
            &browser.read(c).surface,
            Some(Surface::Inspect(_))
        ))
    });
}
#[skaera::test]
fn shortcuts_are_sections_of_key_caps_and_f_keys_do_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("alpha"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1100.), skaera::px(700.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    // The F keys no longer rename, split or open the menu.
    w.simulate_keystrokes("right f2 f3 shift-f10");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(
            s.surface.is_none() && s.pane.is_none(),
            "{:?}",
            s.surface.is_some()
        );
    });
    // Ctrl+R renames instead.
    w.simulate_keystrokes("ctrl-r");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Rename(_)))));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    // The dialog: every section's shortcuts, each row named by what it
    // does, its keys as its description.
    w.simulate_keystrokes("ctrl-?");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Shortcuts))));
    let rows = |w: &mut skaera::VisualTestContext| -> Vec<(String, String)> {
        w.a11y_tree()
            .into_iter()
            .filter(|node| node.role() == skaera::accesskit::Role::ListItem)
            .map(|node| {
                (
                    node.label().unwrap_or_default().to_owned(),
                    node.description().unwrap_or_default().to_owned(),
                )
            })
            // The dialog's rows, each with its keys; not the sidebar's
            // places behind it.
            .filter(|(_, keys)| !keys.is_empty())
            .collect()
    };
    let all = rows(w);
    assert!(
        all.contains(&("Quick look".into(), "Space".into())),
        "{all:?}"
    );
    assert!(all.contains(&("Rename".into(), "Ctrl+R".into())), "{all:?}");
    // Typing filters them: Rename's keys as key caps, Ctrl and R.
    w.simulate_input("rename");
    w.run_until_parked();
    assert_eq!(rows(w), [("Rename".to_owned(), "Ctrl+R".to_owned())]);
}
#[skaera::test]
fn shortcuts_at_phone_width_rise_as_a_sheet(cx: &mut TestAppContext) {
    use crate::view::SHEET_GAP;
    use skaera::px;
    let dir = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(330.), px(700.)));
    w.run_until_parked();
    let mut clock = TestClock::freeze();
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.dispatch(Cmd::Shortcuts, win, c);
        })
    });
    w.run_until_parked();
    // It rises from the window's bottom edge, as Settings does.
    clock.advance(60);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let rising = w.debug_bounds("dialog-surface").unwrap();
    assert!(rising.top() > px(SHEET_GAP + 20.), "{rising:?}");
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let sheet = w.debug_bounds("dialog-surface").unwrap();
    // Across the window from its foot, short of its top.
    assert!(sheet.top() >= px(SHEET_GAP), "{sheet:?}");
    assert_eq!((sheet.left(), sheet.right()), (px(0.), px(330.)));
    assert_eq!(sheet.bottom(), px(700.));
    // Its sections one under another.
    let first = w.debug_bounds("dialog-surface-0-0").unwrap();
    let second = w.debug_bounds("dialog-surface-1-0").unwrap();
    assert_eq!(first.left(), second.left());
    assert!(second.top() > first.bottom());
    drop(clock);
}
#[skaera::test]
fn dialog_scrollbars_sit_inside_their_edge_as_the_file_views_does(cx: &mut TestAppContext) {
    use skaera::px;
    let dir = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(700.), px(320.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    // Settings' (the shortcuts dialog's is Skaera's own `ScrolledWindow`).
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Settings, win, c);
            super::settings::show_scrollable_settings_page(s, win, c);
        })
    });
    until(w, |w| w.debug_bounds("overlay-scrollbar").is_some());
    let bar = w.debug_bounds("overlay-scrollbar").unwrap();
    let area = w.debug_bounds("settings-content").unwrap();
    assert_eq!(bar.right(), area.right());
}
#[skaera::test]
fn at_phone_width_dialogs_and_alerts_are_sheets(cx: &mut TestAppContext) {
    use skaera::px;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(330.), px(700.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.at_start = false;
            s.animations = false;
            s.dispatch(Cmd::Go(s.here().path.clone()), win, c)
        })
    });
    super::browser::until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let entry = w.update(|_, c| browser.read(c).entries[0].clone());
    let mut clock = TestClock::freeze();
    let mut open = |w: &mut skaera::VisualTestContext, cmd: Cmd| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.surface = None;
                s.dialog = Default::default();
                s.dispatch(cmd, win, c)
            })
        });
        w.run_until_parked();
        // Risen all the way.
        clock.advance(600);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
        // Skaera's About dialog is called "about"; Jellyfiche's others by its
        // own name for them.
        w.debug_bounds("dialog-surface")
            .or_else(|| w.debug_bounds("about"))
            .unwrap()
    };
    let items: std::sync::Arc<[(std::ffi::OsString, u64)]> =
        vec![(entry.name.clone(), entry.inode)].into();
    for (what, cmd) in [
        ("Properties", Cmd::Inspect(entry.clone())),
        ("Compress", Cmd::Compress(items)),
        ("About Jellyfiche", Cmd::About),
        // A form too, as libadwaita's dialogs are on a phone.
        ("New folder", Cmd::NewFolder),
    ] {
        let sheet = open(w, cmd);
        // Across the window, rising from its bottom edge.
        assert_eq!((sheet.left(), sheet.right()), (px(0.), px(330.)), "{what}");
        assert_eq!(sheet.bottom(), px(700.), "{what} {sheet:?}");
    }
    // An alert too, as every dialog on a phone.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.surface = None;
            s.dialog = Default::default();
            s.open(Surface::CloseBusy, win, c)
        })
    });
    w.run_until_parked();
    clock.advance(600);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let dialog = w.debug_bounds("dialog-surface").unwrap();
    assert_eq!(
        (dialog.left(), dialog.right()),
        (px(0.), px(330.)),
        "{dialog:?}"
    );
    assert_eq!(dialog.bottom(), px(700.), "{dialog:?}");
}
#[skaera::test]
fn a_sheet_sinks_gently_at_first_then_speeds_away(cx: &mut TestAppContext) {
    use skaera::px;
    let dir = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(px(330.), px(700.)));
    w.run_until_parked();
    let mut clock = TestClock::freeze();
    // Where it's drawn, over all else: it moves as a picture, laid out where
    // it rests.
    let top = |w: &mut VisualTestContext| {
        w.update(|win, _| {
            let scale = win.scale_factor();
            let tall = |(at, _): &(skaera::Bounds<_>, _)| {
                let size: skaera::Size<skaera::ScaledPixels> = at.size;
                size.width.0 >= 329. * scale && size.height.0 > 300. * scale
            };
            let sheet = win.rendered_scene().fills().filter(tall).last();
            px(sheet.expect("the sheet is drawn").0.top().0 / scale)
        })
    };
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.dispatch(Cmd::Shortcuts, win, c);
        })
    });
    clock.advance(400);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let risen = top(w);
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Close, win, c)));
    // A quarter of the way through closing it has barely moved: the first
    // frames were the jumpiest, the whole sheet in view.
    // (A quarter of Skaera's EXIT.)
    clock.advance((skaera::widgets::motion::EXIT * 1000. / 4.) as u64);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let early = top(w) - risen;
    let travel = px(700. - crate::view::SHEET_GAP);
    assert!(
        early > px(0.) && early < travel * 0.1,
        "{early:?} of {travel:?}"
    );
    // Most of the way, it's mostly gone.
    clock.advance(90);
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    let late = top(w) - risen;
    assert!(late > travel * 0.5, "{late:?} of {travel:?}");
    drop(clock);
}
#[skaera::test]
fn the_rename_field_is_named_for_screen_readers(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("alpha.txt"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    until(w, |w| w.debug_bounds("entry-alpha.txt").is_some());
    w.simulate_keystrokes("right ctrl-r");
    w.run_until_parked();
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Rename(_)))));
    let named = w
        .a11y_tree()
        .into_iter()
        .any(|node| node.role() == skaera::Role::TextInput && node.label() == Some("Name"));
    assert!(named, "the rename field is called Name");
}
/// Screen readers follow the keyboard through the folder: the file view
/// holds the focus and names the item the keyboard is on.
#[skaera::test]
fn screen_readers_hear_the_keyboards_item(cx: &mut TestAppContext) {
    use skaera::accesskit::Role;
    let root = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-c").is_some());
    w.simulate_keystrokes("right right");
    let on = w.update(|_, c| browser.read(c).here().focus.clone());
    assert_eq!(on.as_deref(), Some(std::ffi::OsStr::new("b")));
    let nodes = w.a11y_tree_with_ids();
    let (_, grid) = nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Grid && node.label() == Some("Files"))
        .expect("the file view");
    let (item, _) = nodes
        .iter()
        .find(|(_, node)| node.role() == Role::GridCell && node.label() == Some("b"))
        .expect("the item b");
    assert_eq!(grid.active_descendant(), Some(*item));
    assert_eq!(
        w.a11y_focused().map(|node| node.role()),
        Some(Role::Grid),
        "the view has the focus"
    );
}

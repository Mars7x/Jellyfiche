//! Renaming several items at once.
use super::browser::{until, write_ordered};
use crate::{Browser, Cmd, Surface};
use skaera::{EntityInputHandler, TestAppContext};
use std::fs;

#[skaera::test]
fn several_items_rename_together_and_undo_together(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    write_ordered(
        root.path(),
        &["IMG_1.jpg", "IMG_2.jpg", "IMG_3.png", "taken.jpg"],
        b"x",
    );
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-IMG_3.png").is_some());
    // Three chosen; Ctrl+R renames them together.
    w.update(|w, c| {
        browser.update(c, |s, c| {
            for e in s.entries.clone() {
                if e.name.to_string_lossy().starts_with("IMG_") {
                    s.here_mut().selected.insert(e.name.clone(), e.inode);
                    s.here_mut().focus = Some(e.name);
                }
            }
            s.focus.focus(w);
            c.notify();
        })
    });
    w.simulate_keystrokes("ctrl-r");
    w.update(|_, c| {
        assert!(matches!(
            browser.read(c).surface,
            Some(Surface::BatchRename)
        ))
    });
    // Find and replace, previewed as it's typed; extensions stay.
    w.simulate_input("IMG_");
    w.simulate_keystrokes("tab");
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let with = s.batch.as_ref().unwrap().with.clone();
            with.update(c, |f, c| f.replace_text_in_range(None, "Trip ", w, c));
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        let (names, problem) = browser.read(c).batch_plan(c).unwrap();
        assert_eq!(
            names,
            ["Trip 1.jpg", "Trip 2.jpg", "Trip 3.png"].map(std::ffi::OsString::from)
        );
        assert!(problem.is_none());
    });
    assert!(w.debug_bounds("batch-row-2").is_some());
    // A clash with an item outside the batch is shown and refused.
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let with = s.batch.as_ref().unwrap().with.clone();
            with.update(c, |f, c| {
                f.select_all(c);
                f.replace_text_in_range(None, "taken", w, c)
            });
        })
    });
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::BatchMode(true), w, c)));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let t = s.batch.as_ref().unwrap().template.clone();
            t.update(c, |f, c| {
                f.select_all(c);
                f.replace_text_in_range(None, "taken", w, c)
            });
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("batch-problem").is_some());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Apply, w, c)));
    w.update(|_, c| {
        assert!(matches!(
            browser.read(c).surface,
            Some(Surface::BatchRename)
        ))
    });
    // A numbered pattern, numbered by name.
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let t = s.batch.as_ref().unwrap().template.clone();
            t.update(c, |f, c| {
                f.select_all(c);
                f.replace_text_in_range(None, "Lisbon ", w, c)
            });
            s.dispatch(Cmd::BatchInsert(crate::batch_rename::NUMBER), w, c);
            s.dispatch(Cmd::BatchOrder(crate::batch_rename::Order::Name), w, c);
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("batch-problem").is_none());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Apply, w, c)));
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy) && root.path().join("Lisbon 3.png").exists()
    });
    for n in ["Lisbon 1.jpg", "Lisbon 2.jpg", "Lisbon 3.png", "taken.jpg"] {
        assert!(root.path().join(n).exists(), "{n}");
    }
    // The renamed items come back chosen.
    until(w, |w| {
        w.update(|_, c| {
            let mut chosen: Vec<_> = browser.read(c).here().selected.keys().cloned().collect();
            chosen.sort();
            chosen == ["Lisbon 1.jpg", "Lisbon 2.jpg", "Lisbon 3.png"]
        })
    });
    // One undo brings every name back.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Undo, w, c)));
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy) && root.path().join("IMG_3.png").exists()
    });
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 4);
    assert!(root.path().join("IMG_1.jpg").exists());
}

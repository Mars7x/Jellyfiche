//! The quick view: what it goes to, and saving what's edited in it.
use super::{browser::*, quick_text};
use crate::{Browser, Cmd, Surface, quick::Content};
use skaera::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::fs;

fn names(cx: &mut VisualTestContext, browser: &Entity<Browser>) -> Option<String> {
    cx.update(|_, c| match &browser.read(c).surface {
        Some(Surface::QuickLook(e)) => Some(e.name.to_string_lossy().into_owned()),
        _ => None,
    })
}
fn look(cx: &mut VisualTestContext, browser: &Entity<Browser>, name: &str) {
    until(cx, |cx| {
        cx.update(|_, c| browser.read(c).entries.iter().any(|e| e.name == name))
    });
    cx.update(|w, c| {
        browser.update(c, |s, c| {
            let entry = s.entries.iter().find(|e| e.name == name).unwrap().clone();
            s.dispatch(Cmd::QuickLook(entry), w, c);
        })
    });
    cx.run_until_parked();
}
fn click(cx: &mut VisualTestContext, id: &'static str) {
    until(cx, |cx| cx.debug_bounds(id).is_some());
    let at = cx.debug_bounds(id).unwrap().center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}
/// Has the picture there: the tests' own program can't decode one.
fn shows_picture(cx: &mut VisualTestContext, browser: &Entity<Browser>) {
    until(cx, |cx| {
        cx.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Nothing(..))
        })
    });
    cx.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.set_picture(40, 20);
            c.notify();
        });
    });
}
/// A folder with a small JPEG in it.
fn with_picture() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let picture = image::RgbImage::new(40, 20);
    picture.save(root.path().join("Lake.jpg")).unwrap();
    root
}
fn upright(path: &std::path::Path) -> image::metadata::Orientation {
    use image::ImageDecoder;
    let input = std::io::BufReader::new(fs::File::open(path).unwrap());
    let decoder = image::codecs::jpeg::JpegDecoder::new(input);
    decoder.unwrap().orientation().unwrap()
}

#[skaera::test]
fn stepping_goes_past_folders_to_the_next_file(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "c.srt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    fs::create_dir(root.path().join("b")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.txt");
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("c.srt"));
    // What's said in a film is text to look at too.
    until(w, |w| {
        w.update(|_, c| quick_text(&browser, c).as_deref() == Some("c.srt"))
    });
    w.simulate_keystrokes("left");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("a.txt"));
}

#[skaera::test]
fn a_picture_turned_is_saved_beside_it_or_in_its_place(cx: &mut TestAppContext) {
    use image::metadata::Orientation::*;
    let root = with_picture();
    let home = tempfile::tempdir().unwrap();
    let path = root.path().join("Lake.jpg");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.trash_home = Some(home.path().join("Trash"))));
    look(w, &browser, "Lake.jpg");
    let edit = |w: &mut VisualTestContext| {
        shows_picture(w, &browser);
        click(w, "quick-edit");
        // Nothing's changed yet, so there's nothing to save.
        click(w, "quick-save");
        w.update(|_, c| assert!(browser.read(c).menu_shown().is_none()));
        click(w, "quick-turn");
        click(w, "quick-save");
        w.update(|_, c| assert!(browser.read(c).menu_shown().is_some()));
    };
    let save = |w: &mut VisualTestContext, copy| {
        w.update(|win, c| {
            browser.update(c, |s, c| {
                s.close_menu();
                s.dispatch(Cmd::QuickSave { copy }, win, c);
            })
        });
    };
    let copy = root.path().join("Lake (copy).jpg");
    edit(w);
    save(w, true);
    // The view goes to what was saved.
    until(w, |w| {
        names(w, &browser).as_deref() == Some("Lake (copy).jpg")
    });
    assert_eq!((upright(&path), upright(&copy)), (NoTransforms, Rotate270));

    edit(w);
    // The first click only closes the menu.
    click(w, "quick-turn");
    click(w, "quick-turn");
    save(w, false);
    until(w, |_| upright(&copy) == Rotate90);
    let kept = home.path().join("Trash/files/Lake (copy).jpg");
    assert_eq!(upright(&kept), Rotate270);
    assert_eq!(names(w, &browser).as_deref(), Some("Lake (copy).jpg"));
}

#[skaera::test]
fn while_editing_the_arrows_stay_on_the_file_and_escape_stops(cx: &mut TestAppContext) {
    let root = with_picture();
    fs::write(root.path().join("z.txt"), "z").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    click(w, "quick-edit");
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("Lake.jpg"));
    assert!(w.debug_bounds("quick-cancel").is_some());
    w.simulate_keystrokes("escape");
    until(w, |w| w.debug_bounds("quick-cancel").is_none());
    assert_eq!(names(w, &browser).as_deref(), Some("Lake.jpg"));
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("z.txt"));
}

#[skaera::test]
fn its_controls_fit_a_phone(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(390.), px(844.)));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    until(w, |w| w.debug_bounds("quick-edit").is_some());
    let inside = |w: &mut VisualTestContext, ids: &[&'static str]| {
        for id in ids {
            let at = w.debug_bounds(id).unwrap_or_else(|| panic!("no {id}"));
            assert!(
                at.left() >= px(0.) && at.right() <= px(390.),
                "{id}: {at:?}"
            );
            assert!(at.bottom() <= px(844.), "{id}: {at:?}");
        }
    };
    inside(
        w,
        &["quick-name", "quick-close", "quick-open", "quick-edit"],
    );
    click(w, "quick-edit");
    inside(
        w,
        &["quick-cancel", "quick-save", "quick-reset", "quick-turn"],
    );
}

#[test]
fn a_tap_shows_only_what_there_is_a_view_of() {
    let shown = |name: &str| {
        crate::quick::shows(&crate::catalog::Entry {
            name: name.into(),
            version: None,
            inode: 1,
            directory: false,
            link: false,
        })
    };
    for name in [
        "a.pdf", "a.jpg", "a.gif", "a.mkv", "a.avi", "a.vob", "a.flac", "a.m4b", "a.md", "a.rs",
        "a.srt", "a.csv", "a.conf",
    ] {
        assert!(shown(name), "{name}");
    }
    // An app's own files open in that app.
    for name in [
        "a.docx", "a.odt", "a.mid", "a.xlsx", "a.so", "a.zip", "a.iso",
    ] {
        assert!(!shown(name), "{name}");
    }
}
#[skaera::test]
fn a_file_of_no_known_kind_shows_if_its_text(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.whatsit"), "plain words").unwrap();
    fs::write(root.path().join("b.whatsit"), [0, 159, 146, 150]).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.whatsit");
    until(w, |w| {
        w.update(|_, c| quick_text(&browser, c).as_deref() == Some("plain words"))
    });
    w.simulate_keystrokes("right");
    until(w, |w| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Nothing("No preview", _))
        })
    });
}

/// A tall PDF of three pages, as though its worker had opened it: the tests'
/// own program can't be one.
fn shows_pdf(cx: &mut VisualTestContext, browser: &Entity<Browser>) {
    until(cx, |cx| {
        cx.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Nothing(..))
        })
    });
    cx.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.set_pdf(&[(612., 1200.); 3]);
            c.notify();
        });
    });
    cx.run_until_parked();
}
#[skaera::test]
fn a_pdf_scrolls_by_the_keys_and_says_which_page_shows(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.pdf", "b.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    let depth = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|_, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            quick.read(c).scroll().handle.offset().y
        })
    };
    assert!(w.debug_bounds("quick-count").is_some());
    assert!(w.debug_bounds("quick-leaf-0").is_some());
    // Only the pages near the view are there.
    assert!(w.debug_bounds("quick-leaf-2").is_none());
    w.simulate_keystrokes("down");
    assert!(depth(w) < px(0.));
    w.simulate_keystrokes("end");
    let end = depth(w);
    assert!(w.debug_bounds("quick-leaf-2").is_some());
    w.simulate_keystrokes("up");
    assert!(depth(w) > end);
    w.simulate_keystrokes("home");
    assert_eq!(depth(w), px(0.));
    // Left and right still go between files.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("b.txt"));
}

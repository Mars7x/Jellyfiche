//! Dragging and dropping items.
use super::browser::*;
use crate::{Browser, Cmd};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn theme_switch_drops_only_icon_glows(cx: &mut TestAppContext) {
    use crate::{Preview, ResultMsg, catalog::Version, jobs::Pictures};
    use std::ffi::OsStr;
    let root = tempfile::tempdir().unwrap();
    for name in ["photo.png", "logo.svg"] {
        fs::write(
            root.path().join(name),
            include_bytes!("../../tests/fixtures/red.png"),
        )
        .unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.run_until_parked();
    let pixels = image::load_from_memory(include_bytes!("../../tests/fixtures/red.png"))
        .unwrap()
        .into_rgba8();
    w.update(|_, c| {
        browser.update(c, |b, c| {
            for name in ["photo.png", "logo.svg"] {
                let path = root.path().join(name);
                b.receive(
                    b.preview_epoch,
                    ResultMsg::Image(
                        name.into(),
                        Version::readable(&path),
                        Ok(Pictures::from_pixels(pixels.clone())),
                    ),
                    c,
                );
            }
            for name in ["photo.png", "logo.svg"] {
                assert!(matches!(
                    b.previews.get(OsStr::new(name)),
                    Some(Preview::Image(..))
                ));
            }
            // A theme change remakes only the glows drawn on the tile colour.
            b.drop_glows(c);
            assert!(matches!(
                b.previews.get(OsStr::new("photo.png")),
                Some(Preview::Image(..))
            ));
            assert!(!matches!(
                b.previews.get(OsStr::new("logo.svg")),
                Some(Preview::Image(..))
            ));
        })
    });
}
#[skaera::test]
fn pressing_a_file_selects_it_only_when_dragged(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-b.txt").is_some());
    let selected = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let mut v: Vec<_> = browser
                .read(c)
                .here()
                .selected
                .keys()
                .map(|n| n.to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        })
    };
    // A plain press doesn't highlight the item.
    let a = w.debug_bounds("entry-a.txt").unwrap().center();
    w.simulate_mouse_move(a, None, Modifiers::default());
    w.run_until_parked();
    w.simulate_mouse_down(a, MouseButton::Left, Modifiers::default());
    assert!(selected(w).is_empty());
    // Dragging it selects it, so it keeps its highlight once dropped.
    let away = a + skaera::point(skaera::px(40.), skaera::px(40.));
    w.simulate_mouse_move(away, Some(MouseButton::Left), Modifiers::default());
    w.run_until_parked();
    assert_eq!(selected(w), ["a.txt"]);
}
/// Presses and drags an item from `from`, past Skaera's drag threshold.
pub(super) fn drag_from(w: &mut VisualTestContext, from: skaera::Point<skaera::Pixels>) {
    use skaera::{MouseButton, point, px};
    w.simulate_mouse_move(from, None, Default::default());
    w.run_until_parked();
    w.simulate_mouse_down(from, MouseButton::Left, Default::default());
    let to = from + point(px(40.), px(0.));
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
}
/// What the drag under way carries, by name under its folder.
pub(super) fn dragged(
    w: &mut VisualTestContext,
    browser: &skaera::Entity<Browser>,
) -> (std::path::PathBuf, Vec<String>) {
    w.update(|_, c| {
        let drag = browser.read(c).drag_files.clone().expect("a drag");
        let mut names: Vec<_> = drag
            .sources
            .iter()
            .map(|(n, _)| n.to_string_lossy().into_owned())
            .collect();
        names.sort();
        (drag.parent, names)
    })
}
/// Dragging one of several chosen items carries them all; dragging another
/// carries it alone, and it becomes the choice.
#[skaera::test]
fn dragging_a_chosen_item_drags_every_chosen_item(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-c.txt").is_some());
    for name in ["entry-a.txt", "entry-b.txt"] {
        let at = w.debug_bounds(name).unwrap().center();
        w.simulate_mouse_move(at, None, Modifiers::control());
        w.simulate_mouse_down(at, MouseButton::Left, Modifiers::control());
        w.simulate_mouse_up(at, MouseButton::Left, Modifiers::control());
        w.run_until_parked();
    }
    let from = w.debug_bounds("entry-b.txt").unwrap().center();
    drag_from(w, from);
    assert_eq!(
        dragged(w, &browser),
        (root.path().to_owned(), vec!["a.txt".into(), "b.txt".into()])
    );
    // It looks like several: the other, flown in from its tile, peeks out
    // behind, and the count shows.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.drag_visual.as_mut().unwrap().start -= std::time::Duration::from_secs(1)
        })
    });
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    let front = w.debug_bounds("drag-thumbnail").expect("the drag is drawn");
    let behind = w.debug_bounds("drag-stack-0").expect("the other behind it");
    assert!(behind.left() > front.left() && behind.top() < front.top());
    // The count in a pill on the stack's corner (Skaera's `DragIcon`).
    let count = w.debug_bounds("drag-count").expect("the count");
    assert!(count.top() < front.top(), "{count:?} over {front:?}");
    assert!(count.right() > front.right(), "{count:?} past {front:?}");
    assert!(w.debug_bounds("drag-stack-1").is_none(), "only two go");
    // Called off, every item glides back to its own tile, not only the one
    // in front.
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        let s = browser.read(c);
        let back = s.returning_drag.as_ref().expect("it glides back");
        let tile = s
            .frame_bounds
            .borrow()
            .get(std::ffi::OsStr::new("a.txt"))
            .copied();
        assert_eq!(back.stack.len(), 1);
        assert_eq!(back.gather, [tile], "a.txt heads back to its own tile");
    });
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    assert!(
        w.debug_bounds("drag-return-0").is_some(),
        "drawn on its way"
    );
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.returning_drag = None;
            s.animations = false;
        })
    });
    w.run_until_parked();
    let from = w.debug_bounds("entry-c.txt").unwrap().center();
    drag_from(w, from);
    assert_eq!(dragged(w, &browser).1, ["c.txt"]);
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("drag-thumbnail").is_some());
    assert!(
        w.debug_bounds("drag-count").is_none(),
        "one alone has no count"
    );
    assert!(w.debug_bounds("drag-stack-0").is_none());
    w.update(|_, c| {
        let selected: Vec<_> = browser.read(c).here().selected.keys().cloned().collect();
        assert_eq!(selected, ["c.txt"]);
    });
}
#[skaera::test]
fn the_drag_preview_eases_back_to_full_size_after_leaving_a_folder(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for name in ["source", "target"] {
        fs::create_dir(root.path().join(name)).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-target").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let from = w.debug_bounds("entry-source").unwrap().center();
    let target = w.debug_bounds("entry-target").unwrap().center();
    let outside = target + point(px(0.), px(230.));
    let mut clock = TestClock::freeze();
    drag_from(w, from);
    let move_to = |w: &mut VisualTestContext, at| {
        w.simulate_mouse_move(at, MouseButton::Left, Default::default());
        w.run_until_parked();
    };
    let card = |w: &mut VisualTestContext| {
        w.update(|win, _| win.refresh());
        w.run_until_parked();
        let rendered = w.debug_bounds("drag-thumbnail").unwrap();
        let rect = w.update(|win, c| browser.read(c).drag_card_rect(win).0);
        assert_eq!(rendered.size, rect.size);
        rect
    };

    move_to(w, target);
    clock.advance(400);
    let small = card(w);
    assert!(small.size.width < px(crate::design::DRAG_SIZE.0));

    move_to(w, outside);
    let first = card(w);
    assert_eq!(first.size, small.size);
    assert_eq!(first.center() - outside, small.center() - target);
    clock.advance(80);
    let halfway = card(w);
    assert!(halfway.size.width > small.size.width);
    assert!(halfway.size.width < px(crate::design::DRAG_SIZE.0));

    // Reversing halfway through the expansion starts at its current size.
    move_to(w, target);
    assert_eq!(card(w).size, halfway.size);
    clock.advance(200);
    assert_eq!(card(w).size, small.size);

    move_to(w, outside);
    clock.advance(200);
    let full = card(w);
    assert_eq!(full.size.width, px(crate::design::DRAG_SIZE.0));
    assert_eq!(full.center(), outside);
}

#[skaera::test]
fn the_countdown_follows_the_sidebar_row_or_grid_tile_under_the_drag(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("Pictures");
    fs::create_dir(&pictures).unwrap();
    fs::write(home.path().join("photo.txt"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(home.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-Pictures").is_some());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.places = vec![crate::places::Place {
                name: "Pictures".into(),
                path: pictures.clone(),
                icon: "image",
                bookmark: false,
                standard: None,
            }];
            c.notify();
        });
    });
    w.run_until_parked();
    let row = w.debug_bounds("place-destination").unwrap();
    let tile = w.debug_bounds("entry-Pictures").unwrap();
    let from = w.debug_bounds("entry-photo.txt").unwrap().center();
    let mut clock = TestClock::freeze();
    drag_from(w, from);
    let move_to = |w: &mut VisualTestContext, bounds: skaera::Bounds<skaera::Pixels>| {
        for offset in [0., 1.] {
            w.simulate_mouse_move(
                bounds.center() + point(px(offset), px(0.)),
                MouseButton::Left,
                Default::default(),
            );
        }
        w.run_until_parked();
    };
    move_to(w, row);
    clock.advance(300);
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    let fill = w.debug_bounds("drop-countdown").unwrap();
    assert!(row.contains(&fill.center()));
    // The folder would take it: ringed, behind its icon and name.
    assert!(row.contains(&w.debug_bounds("drop-ring").unwrap().center()));

    move_to(w, tile);
    assert!(w.debug_bounds("drop-countdown").unwrap().size.height < px(1.));
    clock.advance(300);
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    let fill = w.debug_bounds("drop-countdown").unwrap();
    assert!(tile.contains(&fill.center()));

    move_to(w, row);
    w.cx.executor().advance_clock(crate::view::SPRING_DELAY);
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, pictures);
        assert!(s.drag_files.is_some());
    });
}

/// A drag resting on a folder opens it, the drag going on, and a drop on a
/// folder inside lands there; resting on a place in the sidebar opens that.
#[skaera::test]
fn a_drag_resting_on_a_folder_opens_it(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"x").unwrap();
    fs::create_dir_all(root.path().join("box/inner")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-box").is_some());
    let from = w.debug_bounds("entry-a.txt").unwrap().center();
    drag_from(w, from);
    let over = w.debug_bounds("entry-box").unwrap().center();
    w.simulate_mouse_move(over, MouseButton::Left, Default::default());
    w.run_until_parked();
    // Passing over isn't enough...
    w.cx.executor().advance_clock(crate::view::SPRING_DELAY / 2);
    w.run_until_parked();
    w.update(|_, c| assert_eq!(browser.read(c).here().path, root.path()));
    // ...though the folder answers: ringed, lifted, filling as the drag
    // rests, the stack smaller so the folder shows.
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    std::thread::sleep(std::time::Duration::from_millis(250));
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    assert!(
        w.debug_bounds("drop-ring").is_some(),
        "the folder is ringed"
    );
    // Filling partway, it's the folder's whole rounded shape cut off at
    // its level, so it follows the folder's curve at any height.
    let fill = w
        .debug_bounds("drop-countdown")
        .expect("the countdown fills");
    let shape = w.debug_bounds("drop-countdown-shape").unwrap();
    assert!(fill.size.height < shape.size.height, "{fill:?} {shape:?}");
    assert_eq!(shape.bottom(), fill.bottom());
    assert!((shape.size.width - fill.size.width).abs() < px(0.5));
    // Ringed in the accent, on its tile: it doesn't lift.
    assert!(w.debug_bounds("drop-ring").is_some(), "ringed");
    w.update(|_, c| assert!(browser.read(c).drop_target.ring(&"box".into()) > 0.9));
    let card = w.debug_bounds("drag-thumbnail").unwrap();
    assert!(card.size.width < px(crate::design::DRAG_SIZE.0), "{card:?}");
    // Ctrl makes it a copy, and shows it.
    w.simulate_modifiers_change(skaera::Modifiers::control());
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    assert!(w.debug_bounds("drag-copy").is_some());
    w.update(|_, c| assert!(!browser.read(c).drag_files.as_ref().unwrap().moving));
    w.simulate_modifiers_change(skaera::Modifiers::default());
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).drag_files.as_ref().unwrap().moving));
    // ...resting is.
    w.cx.executor().advance_clock(crate::view::SPRING_DELAY);
    w.run_until_parked();
    let inside = root.path().join("box");
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, inside);
        assert!(s.drag_files.is_some(), "the drag goes on");
    });
    until(w, |w| w.debug_bounds("entry-inner").is_some());
    // Dropped on a folder there, the file moves in.
    let (drag, target) = w.update(|_, c| {
        let s = browser.read(c);
        let target = s
            .entries
            .iter()
            .find(|e| e.name == "inner")
            .unwrap()
            .clone();
        (s.drag_files.clone().unwrap(), target)
    });
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::DropFiles(drag, target), win, c)));
    // It flies into the folder, which bounces as it takes it.
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.landing.is_some(), "the drop flies in");
        assert!(
            s.drop_target.ring(&"inner".into()) > 0.9,
            "ringed to take it"
        );
    });
    until(w, |_| inside.join("inner/a.txt").exists());
    assert!(!root.path().join("a.txt").exists());

    // Resting on a place in the sidebar opens it too.
    w.simulate_keystrokes("escape");
    w.simulate_mouse_up(over, MouseButton::Left, Default::default());
    w.run_until_parked();
    fs::write(inside.join("b.txt"), b"x").unwrap();
    w.update(|_, c| browser.update(c, |s, c| s.reload(c)));
    until(w, |w| w.debug_bounds("entry-b.txt").is_some());
    let from = w.debug_bounds("entry-b.txt").unwrap().center();
    drag_from(w, from);
    let place = w.debug_bounds("root").expect("the Filesystem place");
    w.simulate_mouse_move(place.center(), MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        place.center() + point(px(1.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    w.run_until_parked();
    w.cx.executor().advance_clock(crate::view::SPRING_DELAY * 2);
    w.run_until_parked();
    w.update(|_, c| assert_eq!(browser.read(c).here().path, std::path::Path::new("/")));
}
/// A drag that moves from a folder onto a file stops counting down: the
/// folder doesn't open under the file the drag now rests on.
#[skaera::test]
fn a_drag_moved_from_a_folder_onto_a_file_opens_nothing(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.path().join(name), b"x").unwrap();
    }
    fs::create_dir(root.path().join("box")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-box").is_some());
    let from = w.debug_bounds("entry-a.txt").unwrap().center();
    drag_from(w, from);
    let over = w.debug_bounds("entry-box").unwrap().center();
    for offset in [0., 1.] {
        w.simulate_mouse_move(
            over + point(px(offset), px(0.)),
            MouseButton::Left,
            Default::default(),
        );
    }
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).spring.is_some(), "counting down"));
    // Tiles hear a move in the order they're drawn, and among search
    // results a file can come before a folder: the file hears the drag
    // arrive before the folder hears it leave.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.drag_hover(&"b.txt".into(), true, win, c);
            s.drag_hover(&"box".into(), false, win, c);
        })
    });
    w.update(|_, c| assert!(browser.read(c).spring.is_none()));
    w.cx.executor().advance_clock(crate::view::SPRING_DELAY * 2);
    w.run_until_parked();
    w.update(|_, c| assert_eq!(browser.read(c).here().path, root.path()));
}
#[skaera::test]
fn background_drag_selects_and_escape_restores(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for name in ["one", "two", "zero"] {
        fs::write(root.path().join(name), b"").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-one").is_some());
    let one = w.debug_bounds("entry-one").unwrap();
    let two = w.debug_bounds("entry-two").unwrap();
    let start = point(two.center().x, two.bottom() + px(4.));
    let end = one.center();
    w.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert!(w.debug_bounds("directory-band").is_some());
    w.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.band.is_none());
        assert_eq!(s.here().selected.len(), 2);
        for n in ["one", "two"] {
            assert!(s.here().selected.contains_key(std::ffi::OsStr::new(n)));
        }
    });
    w.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(two.center(), MouseButton::Left, Modifiers::default());
    w.simulate_keystrokes("escape");
    w.update(|_, c| assert_eq!(browser.read(c).here().selected.len(), 2));
}
#[skaera::test]
fn drag_moves_into_highlighted_directory_without_opening(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("notes.txt"), b"hello").unwrap();
    fs::write(root.path().join("copy.txt"), b"kept").unwrap();
    fs::create_dir(root.path().join("target")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-notes.txt").is_some());
    w.update(|_, cx| browser.update(cx, |s, _| s.test_launches = Some(Vec::new())));
    let drag = |w: &mut VisualTestContext, name: &str, modifiers: skaera::Modifiers| {
        let from = w
            .debug_bounds(format!("entry-{name}").leak())
            .unwrap()
            .center();
        let to = w.debug_bounds("entry-target").unwrap().center();
        w.simulate_mouse_down(from, skaera::MouseButton::Left, modifiers);
        w.simulate_mouse_move(
            from + skaera::point(skaera::px(12.), skaera::px(0.)),
            skaera::MouseButton::Left,
            modifiers,
        );
        w.run_until_parked();
        assert!(w.debug_bounds("drag-thumbnail").is_some());
        w.simulate_mouse_move(to, skaera::MouseButton::Left, modifiers);
        w.simulate_mouse_up(to, skaera::MouseButton::Left, modifiers);
    };
    // A plain drag moves, as in GNOME...
    drag(w, "notes.txt", Default::default());
    until(w, |_| root.path().join("target/notes.txt").exists());
    assert_eq!(
        fs::read(root.path().join("target/notes.txt")).unwrap(),
        b"hello"
    );
    until(w, |_| !root.path().join("notes.txt").exists());
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    until(w, |w| w.debug_bounds("entry-copy.txt").is_some());
    // ...and Ctrl makes it a copy.
    drag(w, "copy.txt", skaera::Modifiers::control());
    until(w, |_| root.path().join("target/copy.txt").exists());
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert!(root.path().join("copy.txt").exists());
    w.update(|_, cx| assert!(browser.read(cx).test_launches.as_ref().unwrap().is_empty()));
}
#[skaera::test]
fn a_native_drag_dropped_in_the_window_moves(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("photos")).unwrap();
    fs::write(root.path().join("photos/a.jpg"), b"a").unwrap();
    fs::create_dir(root.path().join("target")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 2));
    // The desktop hands Jellyfiche's own drag back as paths, as it does for any
    // drop: a folder dragged onto another moves rather than copying.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            let photos = s
                .entries
                .iter()
                .find(|e| e.name == "photos")
                .unwrap()
                .clone();
            let target = s
                .entries
                .iter()
                .find(|e| e.name == "target")
                .unwrap()
                .clone();
            s.drag_files = Some(crate::DragFiles {
                moving: true,
                forced: false,
                epoch: s.epoch,
                parent: root.path().into(),
                sources: vec![(photos.name, photos.inode)].into(),
                names: Default::default(),
            });
            s.dispatch(
                Cmd::ImportFiles(vec![root.path().join("photos")], Some(target)),
                win,
                c,
            );
        })
    });
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy) && root.path().join("target/photos/a.jpg").exists()
    });
    assert!(!root.path().join("photos").exists(), "moved, not copied");
}
#[skaera::test]
fn dropping_on_regular_file_cancels_without_operation(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("source.txt"), b"source").unwrap();
    fs::write(root.path().join("target.txt"), b"target").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-source.txt").is_some());
    let from = w.debug_bounds("entry-source.txt").unwrap().center();
    let to = w.debug_bounds("entry-target.txt").unwrap().center();
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + skaera::point(skaera::px(12.), skaera::px(0.)),
        skaera::MouseButton::Left,
        Default::default(),
    );
    w.simulate_mouse_move(to, skaera::MouseButton::Left, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(
            s.hovered.as_deref(),
            Some(std::ffi::OsStr::new("target.txt"))
        );
        // A file takes no drop: it isn't ringed.
        assert_eq!(s.drop_target.ring(&"target.txt".into()), 0.);
    });
    w.simulate_mouse_up(to, skaera::MouseButton::Left, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.busy);
        assert!(s.drag_files.is_none());
        assert!(s.surface.is_none());
        assert!(s.test_launches.as_ref().unwrap().is_empty());
    });
    assert_eq!(fs::read(root.path().join("source.txt")).unwrap(), b"source");
    assert_eq!(fs::read(root.path().join("target.txt")).unwrap(), b"target");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
}
#[skaera::test]
fn escape_drag_returns_visual_and_preserves_files(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("source.txt"), b"source").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-source.txt").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let from = w.debug_bounds("entry-source.txt").unwrap().center();
    w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + skaera::point(skaera::px(30.), skaera::px(0.)),
        skaera::MouseButton::Left,
        Default::default(),
    );
    w.run_until_parked();
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.drag_files.is_none());
        assert!(s.returning_drag.is_some());
        let visual = s.returning_drag.as_ref().unwrap();
        let bounds = s.frame_bounds.borrow();
        let measured = bounds.get(&visual.name).unwrap();
        assert_eq!(visual.origin, measured.origin);
        assert_eq!(visual.size, measured.size);
        assert!(!s.busy);
    });
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.returning_drag.as_mut().unwrap().start =
                std::time::Instant::now() - std::time::Duration::from_secs(1);
            c.notify();
        })
    });
    until(w, |w| {
        w.update(|_, c| browser.read(c).returning_drag.is_none())
    });
    assert_eq!(fs::read(root.path().join("source.txt")).unwrap(), b"source");
}
#[skaera::test]
fn a_returning_drag_lands_on_its_tiles_highlight(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("notes.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-notes.txt").is_some());
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.animations = false;
            let e = s.entries[0].clone();
            s.here_mut().selected.insert(e.name, e.inode);
        })
    });
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    // What shows through a placeholder where it lands: the selection, so the
    // card coming home matches the tile it merges into.
    w.update(|_, c| {
        assert_eq!(
            browser
                .read(c)
                .tile_colour(std::ffi::OsStr::new("notes.txt")),
            crate::design::FILE_SELECTED()
        )
    });
}
#[skaera::test]
fn completed_self_drop_glides_back_from_the_drawn_card(cx: &mut TestAppContext) {
    for directory in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source");
        if directory {
            fs::create_dir(&path).unwrap();
        } else {
            fs::write(&path, b"keep").unwrap();
        }
        let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
        until(w, |w| w.debug_bounds("entry-source").is_some());
        w.update(|_, c| {
            browser.update(c, |s, _| {
                s.animations = true;
                s.test_launches = Some(vec![]);
            })
        });
        let from = w.debug_bounds("entry-source").unwrap().center();
        let to = from + skaera::point(skaera::px(20.), skaera::px(0.));
        w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
        w.simulate_mouse_move(to, skaera::MouseButton::Left, Default::default());
        w.run_until_parked();
        // Native handoff outcome; the normal Skaera drop handler then rejects
        // this already-completed drop, unlike the native Escape callback.
        w.update(|_, c| browser.update(c, |s, _| s.drag_visual.as_mut().unwrap().native = true));
        // Over its own window Jellyfiche draws the drag. Just picked up, it is
        // still about its tile's size (108 px at the default zoom), easing
        // down to the drag size.
        w.update(|win, _| win.refresh());
        w.run_until_parked();
        let lifting = w
            .debug_bounds("native-drag-card")
            .expect("Jellyfiche draws the drag");
        assert!(
            lifting.size.width > skaera::px(crate::design::DRAG_SIZE.0 + 8.),
            "{lifting:?}"
        );
        // Lifted, it is the drag size, centred on the pointer where the
        // compositor's icon would be, the icon hidden.
        w.update(|_, c| {
            browser.update(c, |s, _| {
                s.drag_visual.as_mut().unwrap().start =
                    std::time::Instant::now() - std::time::Duration::from_secs(1)
            })
        });
        w.update(|win, _| win.refresh());
        w.run_until_parked();
        let card = w
            .debug_bounds("native-drag-card")
            .expect("Jellyfiche draws the drag");
        assert_eq!(
            card.size,
            skaera::size(
                skaera::px(crate::design::DRAG_SIZE.0),
                skaera::px(crate::design::DRAG_SIZE.1)
            )
        );
        assert!(
            (card.center().x - to.x).abs() < skaera::px(1.)
                && (card.center().y - to.y).abs() < skaera::px(1.)
        );
        w.update(|_, c| assert!(browser.read(c).drag_card_shown));
        w.simulate_mouse_up(to, skaera::MouseButton::Left, Default::default());
        w.run_until_parked();
        // Turned down, it glides back from right where the card was: nothing
        // vanishes first, so there is no flicker.
        w.update(|_, c| {
            let s = browser.read(c);
            assert!(s.drag_files.is_none() && s.drag_visual.is_none());
            let returning = s.returning_drag.as_ref().expect("eases back");
            assert_eq!(returning.from, card.origin);
            assert_eq!(returning.entry.directory, directory);
            assert!(!s.busy && s.surface.is_none());
            assert!(s.test_launches.as_ref().unwrap().is_empty());
        });
        assert!(w.debug_bounds("drag-return").is_some());
        assert!(w.debug_bounds("native-drag-card").is_none());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        if !directory {
            assert_eq!(fs::read(path).unwrap(), b"keep");
        }
    }
}
#[skaera::test]
fn own_drags_are_taken_only_where_a_drop_would_do_something(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("dragged")).unwrap();
    fs::create_dir(root.path().join("other")).unwrap();
    fs::write(root.path().join("notes.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let dragged = s
                .entries
                .iter()
                .find(|e| e.name == "dragged")
                .unwrap()
                .clone();
            s.drag_files = Some(crate::DragFiles {
                moving: true,
                forced: false,
                epoch: s.epoch,
                parent: s.here().path.clone(),
                sources: vec![(dragged.name, dragged.inode)].into(),
                names: Default::default(),
            });
            // Declined, so the compositor animates a drop there back: on the
            // dragged folder, on a file, and between tiles.
            for hovered in [Some("dragged"), Some("notes.txt"), None] {
                s.hovered = hovered.map(Into::into);
                assert!(!s.own_drop_accepted(), "{hovered:?}");
            }
            // Taken on another folder, and on the places list, to pin a
            // folder.
            s.hovered = Some("other".into());
            assert!(s.own_drop_accepted());
            s.hovered = None;
            s.over_places(true, c);
        })
    });
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, _| {
            assert!(s.own_drop_accepted());
            s.drag_files = None;
        })
    });
}
#[skaera::test]
fn native_drag_cancel_does_not_start_a_second_return(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("package.flatpak"), b"source").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-package.flatpak").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let from = w.debug_bounds("entry-package.flatpak").unwrap().center();
    w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + skaera::point(skaera::px(30.), skaera::px(0.)),
        skaera::MouseButton::Left,
        Default::default(),
    );
    w.run_until_parked();
    // The headless platform cannot start a compositor drag; inject only the
    // successful native handoff outcome, then exercise real Escape dispatch.
    w.update(|_, c| browser.update(c, |s, _| s.drag_visual.as_mut().unwrap().native = true));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.drag_visual.is_none() && s.drag_files.is_none());
        assert!(s.returning_drag.is_none());
        assert!(!s.busy);
    });
    assert!(w.debug_bounds("drag-return").is_none());
    assert!(w.debug_bounds("entry-package.flatpak").is_some());
    assert_eq!(
        fs::read(root.path().join("package.flatpak")).unwrap(),
        b"source"
    );
}
#[skaera::test]
fn shared_header_seam_drags_and_sidebar_right_enters_files(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("sample"), []).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-sample").is_some());
    let left = w.debug_bounds("places-title").unwrap();
    let right = w.debug_bounds("navigation-live").unwrap();
    assert_eq!(left.top(), right.top());
    assert_eq!(left.size.height, right.size.height);
    // Just left of the seam, in the sidebar header's end padding (its ☰
    // is further in).
    let seam = point(right.left() - px(2.), right.center().y);
    record_window(w);
    w.simulate_mouse_down(seam, MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        seam + point(px(8.), px(0.)),
        MouseButton::Left,
        Default::default(),
    );
    assert_eq!(window_moves(w), 1);
    w.simulate_mouse_up(seam, MouseButton::Left, Default::default());
    w.update(|win, c| {
        browser.update(c, |s, c| {
            assert!(s.ring.existing(&"close-window".into()).is_none());
            s.ring.handle("home".into(), c).focus(win);
        })
    });
    w.simulate_keystrokes("right");
    w.update(|win, c| assert!(browser.read(c).focus.is_focused(win)));
}
#[skaera::test]
fn header_drag_retires_pressed_controls(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    // Plain header controls drag the window from a press, as in GNOME.
    // The location's folder before the last, which goes up.
    let parent_crumb = |w: &mut skaera::VisualTestContext| {
        let n = w.update(|_, c| browser.read(c).crumbs().len());
        let id: &'static str = Box::leak(format!("crumb-{}", n - 2).into_boxed_str());
        w.debug_bounds(id).unwrap()
    };
    let up = parent_crumb(w);
    record_window(w);
    // A press in the header beside it and let go is no move.
    let gap = point(up.center().x, up.top() - px(6.));
    w.simulate_mouse_down(gap, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(gap, MouseButton::Left, Modifiers::default());
    // A click on the folder goes up.
    w.simulate_mouse_down(up.center(), MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(up.center(), MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert_eq!(window_moves(w), 0);
    let parent = root.path().parent().unwrap().to_path_buf();
    w.update(|_, c| assert_eq!(browser.read(c).here().path, parent));
    // A drag from it moves the window, and goes nowhere, even let go there.
    let up = parent_crumb(w);
    w.simulate_mouse_down(up.center(), MouseButton::Left, Modifiers::default());
    let moved = up.center() + point(px(8.), px(0.));
    w.simulate_mouse_move(moved, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(up.center(), MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert_eq!(window_moves(w), 1);
    w.update(|_, c| assert_eq!(browser.read(c).here().path, parent));
    // Compositor-owned move may omit mouse-up: a later click must still work.
    w.simulate_mouse_move(up.center(), None, Modifiers::default());
    w.simulate_click(up.center(), Modifiers::default());
    w.run_until_parked();
    w.update(|_, c| assert_eq!(browser.read(c).here().path, parent.parent().unwrap()));
    // Menu buttons drag the window too, and open as they're let go.
    for (nth, (id, surface)) in [("actions", "Menu"), ("sort", "Sort")]
        .into_iter()
        .enumerate()
    {
        let button = w.debug_bounds(id).unwrap();
        w.simulate_mouse_down(button.center(), MouseButton::Left, Modifiers::default());
        w.simulate_mouse_move(
            button.center() + point(px(8.), px(0.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        w.simulate_mouse_up(button.center(), MouseButton::Left, Modifiers::default());
        w.run_until_parked();
        assert_eq!(window_moves(w), nth + 2, "{id} didn't move the window");
        w.update(|_, c| assert!(browser.read(c).menu_shown().is_none(), "{id} opened"));
        w.simulate_click(button.center(), Modifiers::default());
        w.run_until_parked();
        w.update(|_, c| {
            let s = browser.read(c);
            assert_eq!(
                match s.menu_shown().map(|menu| &menu.of) {
                    Some(crate::MenuOf::Main) => "Menu",
                    Some(crate::MenuOf::Sort) => "Sort",
                    _ => "",
                },
                surface
            );
        });
        w.simulate_keystrokes("escape");
        w.run_until_parked();
    }
}
#[skaera::test]
fn pointer_target_survives_click_and_cancelled_drag_for_delete(cx: &mut TestAppContext) {
    for drag in [false, true] {
        let fixture = tempfile::tempdir().unwrap();
        let folder = fixture.path().join("files");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("first.png"), b"keep").unwrap();
        fs::write(folder.join("second.png"), b"target").unwrap();
        let home = fixture.path().join("data/Trash");
        let (browser, w) = cx.add_window_view(|w, c| Browser::new(folder.clone(), w, c));
        w.update(|_, c| {
            browser.update(c, |s, _| {
                s.trash_home = Some(home.clone());
                s.test_launches = Some(Vec::new());
            })
        });
        until(w, |w| w.debug_bounds("entry-second.png").is_some());
        let at = w.debug_bounds("entry-second.png").unwrap().center();
        if drag {
            w.simulate_mouse_down(at, skaera::MouseButton::Left, Default::default());
            w.simulate_mouse_move(
                at + skaera::point(skaera::px(16.), skaera::px(0.)),
                skaera::MouseButton::Left,
                Default::default(),
            );
            w.run_until_parked();
            w.simulate_keystrokes("escape");
            w.simulate_mouse_up(at, skaera::MouseButton::Left, Default::default());
        } else {
            w.simulate_click(at, Default::default());
        }
        w.update(|_, c| {
            let s = browser.read(c);
            assert_eq!(
                s.focused().unwrap().name,
                std::ffi::OsStr::new("second.png")
            );
            assert!(!s.keyboard, "Pointer focus must not show a keyboard ring");
        });
        // Nothing shows it's chosen, so Delete leaves it; chosen, it goes.
        w.simulate_keystrokes("delete");
        w.run_until_parked();
        assert!(w.update(|_, c| !browser.read(c).busy));
        w.simulate_click(at, skaera::Modifiers::control());
        w.simulate_keystrokes("delete");
        until(w, |w| {
            w.update(|_, c| !browser.read(c).busy && !folder.join("second.png").exists())
        });
        assert_eq!(fs::read(folder.join("first.png")).unwrap(), b"keep");
        assert_eq!(fs::read(home.join("files/second.png")).unwrap(), b"target");
        w.update(|_, c| assert!(!browser.read(c).keyboard));
    }
}
#[skaera::test]
fn overlay_scrollbar_pages_drags_and_hides_without_selecting_files(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    for i in 0..160 {
        fs::write(root.path().join(format!("item-{i:03}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("file-scrollbar").is_some());
    w.update(|_, c| assert_eq!(browser.read(c).file_bar.opacity(), 0.));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.update(|_, c| c.set_animations_enabled(false));
    let track = w.debug_bounds("file-scrollbar").unwrap();
    let click = point(track.center().x, track.bottom() - px(8.));
    w.simulate_mouse_down(click, MouseButton::Left, Default::default());
    w.simulate_mouse_up(click, MouseButton::Left, Default::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.here().scroll.0.borrow().base_handle.offset().y < px(0.));
        assert!(s.here().selected.is_empty());
        assert!(s.band.is_none());
    });
    w.run_until_parked();
    let (start, old) = w.update(|_, c| {
        let s = browser.read(c);
        let h = s.here().scroll.0.borrow().base_handle.clone();
        let g = skaera::widgets::collections::scrollbar::Geometry::new(
            f32::from(h.bounds().size.height),
            f32::from(h.max_offset().height),
            f32::from(h.offset().y),
        )
        .unwrap();
        (
            point(track.center().x, track.top() + px(g.top + g.thumb / 2.)),
            h.offset().y,
        )
    });
    // The press took it to the end: dragged back up, off the bar.
    let end = start + point(px(-45.), px(-60.));
    w.simulate_mouse_down(start, MouseButton::Left, Default::default());
    w.update(|_, c| assert!(browser.read(c).file_bar.is_dragging()));
    w.simulate_mouse_move(end, MouseButton::Left, Default::default());
    w.simulate_mouse_up(end, MouseButton::Left, Default::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.file_bar.is_dragging());
        assert!(s.here().scroll.0.borrow().base_handle.offset().y > old);
        assert!(s.here().selected.is_empty());
    });
    w.simulate_mouse_move(point(px(20.), px(50.)), None, Default::default());
    w.run_until_parked();
    w.update(|_, c| assert!(!browser.read(c).file_bar.is_wide()));
}
#[skaera::test]
fn empty_folder_drag_rectangle_follows_the_pointer(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px, size};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.update(|_, c| browser.read(c).status == "This folder is empty")
    });
    let content = w.debug_bounds("directory-content").unwrap();
    let down = point(content.left() + px(300.), content.top() + px(400.));
    let held = point(down.x + px(120.), down.y + px(90.));
    w.simulate_mouse_down(down, MouseButton::Left, Default::default());
    w.simulate_mouse_move(held, MouseButton::Left, Default::default());
    w.run_until_parked();
    // Without rows the list used to report empty bounds, anchoring the
    // rectangle to the content corner instead of the press.
    let rect = w.debug_bounds("directory-band").unwrap();
    assert_eq!(rect.origin, down);
    assert_eq!(rect.size, size(px(120.), px(90.)));
    w.simulate_mouse_up(held, MouseButton::Left, Default::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.band.is_none() && s.here().selected.is_empty());
    });
}
#[skaera::test]
fn pressing_a_sidebar_place_never_drags_the_window(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1000.), skaera::px(600.)));
    until(w, |w| w.debug_bounds("home").is_some());
    let home = w.debug_bounds("home").unwrap().center();
    w.simulate_mouse_move(home, None, Modifiers::default());
    w.run_until_parked();
    record_window(w);
    let away = home + skaera::point(skaera::px(12.), skaera::px(0.));
    w.simulate_mouse_down(home, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(away, MouseButton::Left, Modifiers::default());
    assert_eq!(window_moves(w), 0);
    // A header control still can.
    let back = w.debug_bounds("back").unwrap().center();
    w.simulate_mouse_up(away, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(back, None, Modifiers::default());
    w.simulate_mouse_down(back, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(
        back + skaera::point(skaera::px(12.), skaera::px(0.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(window_moves(w), 1);
    let _ = browser;
}
#[skaera::test]
fn a_pause_then_a_sudden_drag_never_shows_the_press(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, point, px};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let at = w.debug_bounds("entry-a.txt").unwrap().center();
    // The pointer rests on the item, the button goes down, and it moves off
    // at once: past the slop before the press shows, so it never does.
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.run_until_parked();
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.file_press.as_ref().is_some_and(|p| !p.shown()));
    });
    w.simulate_mouse_move(
        at + point(px(1.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    w.update(|_, c| assert!(browser.read(c).file_press.is_some(), "within the slop"));
    w.simulate_mouse_move(
        at + point(px(12.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    w.update(|_, c| {
        assert!(
            browser.read(c).file_press.is_none(),
            "a drag shows no press"
        )
    });
}
#[skaera::test]
fn a_cancelled_drag_glides_all_the_way_home(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("source.txt"), b"source").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-source.txt").is_some());
    let mut clock = TestClock::freeze();
    let frame = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    let from = w.debug_bounds("entry-source.txt").unwrap().center();
    w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
    w.simulate_mouse_move(
        from + skaera::point(skaera::px(80.), skaera::px(40.)),
        skaera::MouseButton::Left,
        Default::default(),
    );
    w.run_until_parked();
    w.simulate_keystrokes("escape");
    frame(w);
    // Most of the way through its glide, past where it used to be cut off,
    // the card is still there, coming home.
    clock.advance(200);
    frame(w);
    assert!(
        w.debug_bounds("drag-return").is_some(),
        "the card still gliding"
    );
    // Its glide over, it has merged into the tile.
    clock.advance(100);
    frame(w);
    frame(w);
    assert!(w.debug_bounds("drag-return").is_none());
    w.update(|_, c| assert!(browser.read(c).returning_drag.is_none()));
}
#[skaera::test]
fn the_drag_card_gives_way_to_the_icon_before_it_crosses_the_edge(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("source"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-source").is_some());
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let from = w.debug_bounds("entry-source").unwrap().center();
    let away = from + skaera::point(skaera::px(40.), skaera::px(0.));
    w.simulate_mouse_down(from, skaera::MouseButton::Left, Default::default());
    w.simulate_mouse_move(away, skaera::MouseButton::Left, Default::default());
    w.run_until_parked();
    // Jellyfiche's own drag over its window, lifted to its full drag size.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let visual = s.drag_visual.as_mut().unwrap();
            visual.native = true;
            visual.start = std::time::Instant::now() - std::time::Duration::from_secs(1);
        })
    });
    let frame = |w: &mut VisualTestContext| {
        w.update(|win, _| win.refresh());
        w.run_until_parked();
    };
    frame(w);
    w.update(|_, c| assert!(browser.read(c).drag_card_shown));
    // A few points from the window's left edge, the pointer is still in, but
    // the card centred on it would cross the edge: the icon takes over.
    let edge = skaera::point(skaera::px(12.), from.y);
    w.simulate_mouse_move(edge, skaera::MouseButton::Left, Default::default());
    frame(w);
    w.update(|_, c| assert!(!browser.read(c).drag_card_shown));
    assert!(w.debug_bounds("native-drag-card").is_none());
    // Back where it fits, the card returns.
    w.simulate_mouse_move(away, skaera::MouseButton::Left, Default::default());
    frame(w);
    w.update(|_, c| assert!(browser.read(c).drag_card_shown));
}

/// Dropped onto a folder in the sidebar a file goes into it, the row ringed
/// and its name over the rising fill; dropped clear of the places a folder is
/// pinned, and a file goes back.
#[skaera::test]
fn a_drop_in_the_sidebar_goes_into_a_folder_or_pins(cx: &mut TestAppContext) {
    use skaera::{MouseButton, point, px};
    let home = tempfile::tempdir().unwrap();
    let pictures = home.path().join("Pictures");
    let work = home.path().join("Work");
    fs::create_dir(&pictures).unwrap();
    fs::create_dir(&work).unwrap();
    fs::write(home.path().join("photo.txt"), b"x").unwrap();
    let bookmarks = home.path().join("config/bookmarks");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(home.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-photo.txt").is_some());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.bookmarks = Some(bookmarks.clone());
            s.places = vec![crate::places::Place {
                name: "Pictures".into(),
                path: pictures.clone(),
                icon: "image",
                bookmark: false,
                standard: None,
            }];
            c.notify();
        });
    });
    w.run_until_parked();
    let list = w.debug_bounds("place-list").unwrap();
    let clear = point(list.center().x, list.bottom() - px(6.));
    let drag =
        |w: &mut VisualTestContext, name: &'static str, to: skaera::Point<skaera::Pixels>| {
            let from = w.debug_bounds(name).unwrap().center();
            drag_from(w, from);
            for offset in [0., 1.] {
                w.simulate_mouse_move(
                    to + point(px(offset), px(0.)),
                    MouseButton::Left,
                    Default::default(),
                );
            }
            w.run_until_parked();
        };
    let accepted = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).own_drop_accepted());

    // A file has nothing to pin.
    drag(w, "entry-photo.txt", clear);
    assert!(!accepted(w));
    w.simulate_mouse_up(clear, MouseButton::Left, Default::default());
    w.run_until_parked();
    assert!(!bookmarks.exists());

    // A folder does.
    drag(w, "entry-Work", clear);
    assert!(accepted(w));
    w.simulate_mouse_up(clear, MouseButton::Left, Default::default());
    until(w, |_| bookmarks.exists());
    assert!(fs::read_to_string(&bookmarks).unwrap().contains("Work"));
    assert!(work.is_dir(), "pinned where it is");

    let pinned = |browser: &Browser| browser.places.iter().any(|p| p.path == work);
    until(w, |w| w.update(|_, c| pinned(browser.read(c))));

    // Trash takes no drop, and pins nothing.
    let trash = w.debug_bounds("trash").unwrap().center();
    drag(w, "entry-Work", trash);
    assert!(!accepted(w));
    w.simulate_mouse_up(trash, MouseButton::Left, Default::default());
    w.run_until_parked();

    // The last place now is the folder pinned.
    let row = w.debug_bounds("place-destination").unwrap();
    // Not into itself.
    drag(w, "entry-Work", row.center());
    assert!(!accepted(w));
    w.simulate_mouse_up(row.center(), MouseButton::Left, Default::default());
    w.run_until_parked();
    assert!(work.is_dir());

    // From a file's tile straight to it, in one step.
    let tile = w.debug_bounds("entry-Pictures").unwrap().center();
    drag(w, "entry-photo.txt", tile);
    w.simulate_mouse_move(row.center(), MouseButton::Left, Default::default());
    w.run_until_parked();
    assert!(accepted(w));
    // The tile's ring fades out as the place's comes in.
    until(w, |w| {
        w.update(|win, _| win.refresh());
        w.run_until_parked();
        w.debug_bounds("drop-ring")
            .is_some_and(|ring| ring.center() == row.center())
    });
    w.simulate_mouse_up(row.center(), MouseButton::Left, Default::default());
    until(w, |_| work.join("photo.txt").exists());
    assert!(!home.path().join("photo.txt").exists());
}

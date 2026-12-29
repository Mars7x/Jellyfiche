//! The sidebar: places, pins and drives.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn locked_drive_asks_for_a_masked_passphrase(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    // No D-Bus here: the live monitor stops, and the dialog is never submitted.
    w.update(|_, c| browser.update(c, |s, _| s._drive_monitor = skaera::Task::ready(())));
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.drives = vec![crate::drives::Volume {
                id: "/org/freedesktop/UDisks2/block_devices/sdz1".into(),
                name: "Backup".into(),
                mount: None,
                state: "Locked",
                drive: "/org/freedesktop/UDisks2/drives/test".into(),
                locked: true,
                icon: "hard-drive",
                internal: false,
                system: None,
            }];
            c.notify()
        })
    });
    w.run_until_parked();
    // Nothing is mounted, so its menu offers only to unlock it.
    assert!(w.debug_bounds("eject").is_none());
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(
            s.drive_choices("/org/freedesktop/UDisks2/block_devices/sdz1")
                .into_iter()
                .map(|(n, _)| n)
                .collect::<Vec<_>>(),
            ["Unlock"]
        );
    });
    let drive = w.debug_bounds("drive").unwrap().center();
    w.simulate_click(drive, skaera::Modifiers::default());
    w.run_until_parked();
    w.simulate_keystrokes("s e c r e t");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(&s.surface, Some(Surface::Unlock(id)) if id.ends_with("sdz1")));
        let field = s.field.as_ref().unwrap().read(c);
        assert!(field.is_secret());
        assert_eq!(field.text(), "secret");
    });
    w.simulate_keystrokes("escape");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn folders_pin_to_the_sidebar_and_unpin(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let bookmarks = root.path().join("config/gtk-3.0/bookmarks");
    let folder = root.path().join("Pinned work");
    fs::create_dir(&folder).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    w.update(|_, c| browser.update(c, |s, _| s.bookmarks = Some(bookmarks.clone())));
    let menu = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let s = browser.read(c);
            let e = s.entries[0].clone();
            let targets: std::sync::Arc<[_]> = vec![(e.name.clone(), e.inode)].into();
            s.context_choices(Some(&e), &targets)
                .into_iter()
                .map(|(n, _)| n)
                .collect::<Vec<_>>()
        })
    };
    assert!(!menu(w).iter().any(|n| n.contains("sidebar")));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Pin(vec![folder.clone()]), win, c)));
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .places
                .iter()
                .any(|p| p.bookmark && p.path == folder)
        })
    });
    assert!(
        fs::read_to_string(&bookmarks)
            .unwrap()
            .contains("Pinned%20work")
    );
    assert!(menu(w).iter().any(|n| n == "Unpin from sidebar"));
    // Unpinning lives in the place's right-click menu, not on a button.
    assert!(w.debug_bounds("unpin").is_none());
    let place = w.update(|_, c| browser.read(c).place_choices(&folder));
    assert!(
        place
            .iter()
            .any(|(n, cmd)| n == "Unpin from sidebar"
                && matches!(cmd, Cmd::Unpin(p) if p == &folder))
    );
    // A right-click on the row must not navigate or open an in-window menu.
    let row = w.debug_bounds("place-destination").unwrap().center();
    w.simulate_mouse_move(row, None, skaera::Modifiers::default());
    w.run_until_parked();
    w.simulate_event(skaera::MouseDownEvent {
        position: row,
        button: skaera::MouseButton::Right,
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    });
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Unpin(folder.clone()), win, c)));
    until(w, |w| {
        w.update(|_, c| !browser.read(c).places.iter().any(|p| p.path == folder))
    });
    assert_eq!(fs::read_to_string(&bookmarks).unwrap(), "");
}
#[skaera::test]
fn the_sidebar_header_has_the_edge_every_header_has(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    // Short enough that the places scroll.
    w.cx.simulate_window_resize(handle, skaera::size(px(900.), px(330.)));
    let mut clock = TestClock::freeze();
    w.run_until_parked();
    let list = w.debug_bounds("place-list").unwrap();
    // At the top, no edge.
    assert!(w.debug_bounds("sidebar-top-shadow").is_none());
    w.simulate_event(ScrollWheelEvent {
        position: list.center(),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });
    for _ in 0..40 {
        clock.advance(16);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    w.update(|_, c| assert!(browser.read(c).sidebar_scroll.handle.offset().y < px(-24.)));
    // Scrolled, the edge lies along the top of the places, under the header.
    let edge = w
        .debug_bounds("sidebar-top-shadow")
        .expect("the edge shows once scrolled");
    assert_eq!(edge.top(), list.top());
    assert_eq!(
        edge.size.height,
        px(skaera::widgets::navigation::toolbar_view::SHADOW_HEIGHT)
    );
    // Scrolling, the places show their scrollbar, beside them in the
    // sidebar's padding and level with them.
    let bar = w
        .debug_bounds("sidebar-scrollbar")
        .expect("the places have a scrollbar");
    use skaera::widgets::collections::scrollbar::{THIN, THIN_INSET};
    let thumb = bar.right() - px(THIN_INSET + THIN);
    assert!(thumb >= list.right() && bar.right() <= px(crate::design::SIDEBAR_W));
    assert!(bar.top() >= list.top() && bar.bottom() <= list.bottom());
}
#[skaera::test]
fn drives_in_the_sidebar_and_browse(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let mounted = root.path().join("USB");
    fs::create_dir(&mounted).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    // The fixture supplies volumes; stop the live system-bus producer and
    // drain any queued update before installing the deterministic fixture.
    w.update(|_, c| browser.update(c, |s, _| s._drive_monitor = skaera::Task::ready(())));
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.drives = vec![crate::drives::Volume {
                id: "fixture".into(),
                name: "Pocket SSD".into(),
                mount: Some(mounted.clone()),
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
    until(w, |w| w.debug_bounds("drive").is_some());
    assert!(
        w.debug_bounds("eject").is_none(),
        "eject lives in the drive's right-click menu"
    );
    w.update(|_, c| {
        let choices = browser.read(c).drive_choices("fixture");
        assert_eq!(
            choices.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["Open terminal here", "Properties", "Eject"]
        );
        assert!(matches!(&choices[2].1, Cmd::Eject(id) if id == "fixture"));
    });
    // On an internal disk the same volume unmounts, alone.
    w.update(|_, c| {
        browser.update(c, |s, _| s.drives[0].internal = true);
        let choices = browser.read(c).drive_choices("fixture");
        assert_eq!(choices[2].0, "Unmount");
        browser.update(c, |s, _| s.drives[0].internal = false);
    });
    // Mounted, it reads at full strength; unmounted, it is dimmed.
    w.update(|_, c| {
        assert!(!browser.read(c).drive_dimmed("fixture"));
        let mount = browser.update(c, |s, _| s.drives[0].mount.take());
        assert!(browser.read(c).drive_dimmed("fixture"));
        browser.update(c, |s, _| s.drives[0].mount = mount);
    });
    let point = w.debug_bounds("drive").unwrap().center();
    w.simulate_click(point, Default::default());
    w.update(|_, c| assert_eq!(browser.read(c).here().path, mounted));
    // At phone width, Browse's list has it among the places, and opens it.
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(390.), skaera::px(1200.)));
    w.update(|_, c| browser.update(c, |s, _| s.animations = false));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::BrowseRoot, win, c)));
    w.run_until_parked();
    assert!(w.debug_bounds("browse-page").is_some());
    // The same row as the sidebar's, which is hidden at this width.
    let row = "drive";
    let at = w.debug_bounds(row).unwrap().center();
    w.simulate_click(at, Default::default());
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(!s.browse_root);
        assert_eq!(s.here().path, mounted);
    });
}
#[skaera::test]
fn the_places_run_to_the_bottom_of_the_sidebar(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let list = w.debug_bounds("place-list").expect("places listed");
    let window = w.update(|win, _| win.viewport_size());
    // No padding below: rows scrolling out of view meet the window's edge.
    assert_eq!(list.bottom(), window.height, "{list:?} in {window:?}");
}
#[skaera::test]
fn sidebar_places_open_their_properties(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("Pinned");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inside.txt"), b"12345").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let properties = w.update(|_, c| {
        browser
            .read(c)
            .place_choices(&folder)
            .into_iter()
            .find(|(n, _)| n == "Properties")
            .map(|(_, cmd)| cmd)
            .unwrap()
    });
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(properties, win, c)));
    until(w, |w| w.update(|_, c| browser.read(c).details.is_some()));
    w.update(|_, c| {
        let s = browser.read(c);
        let Some(Surface::Inspect(e)) = &s.surface else {
            panic!("Properties isn't open")
        };
        assert!(e.directory);
        assert_eq!(crate::view::properties_title(e), "Pinned");
    });
    // It counts the folder, wherever the window is.
    until(w, |w| {
        w.update(|_, c| {
            matches!(
                browser.read(c).folder_size,
                Some(crate::properties::Measured::Done(t)) if t.bytes == 5
            )
        })
    });
}
#[skaera::test]
fn opening_a_disk_image_asks_before_mounting(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("Fedora.img"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.test_launches = Some(Vec::new());
            let image = s.entries[0].clone();
            s.dispatch(Cmd::Activate(image), win, c);
            assert!(matches!(&s.surface, Some(Surface::Image(path)) if path == &root.path().join("Fedora.img")));
            s.dispatch(Cmd::Close, win, c);
            assert!(s.surface.is_none());
            assert!(s.operation_message(c).is_none());
            assert!(s.test_launches.as_ref().unwrap().is_empty());
        })
    });
}
#[skaera::test]
fn sidebar_and_file_view_headers_line_up(cx: &mut TestAppContext) {
    use skaera::{ScrollDelta, ScrollWheelEvent, point, px, size};
    let root = tempfile::tempdir().unwrap();
    for i in 0..80 {
        std::fs::write(root.path().join(format!("{i:03}.txt")), "").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    // Short enough that the places scroll as well as the files.
    w.cx.simulate_window_resize(handle, size(px(900.), px(330.)));
    let mut clock = TestClock::freeze();
    w.run_until_parked();
    let side = w.debug_bounds("places-title").unwrap();
    let main = w.debug_bounds("navigation-live").unwrap();
    // One bar across the window.
    assert_eq!((side.top(), side.bottom()), (main.top(), main.bottom()));
    let list = w.debug_bounds("place-list").unwrap();
    w.simulate_event(ScrollWheelEvent {
        position: list.center(),
        delta: ScrollDelta::Lines(point(0., -3.)),
        ..Default::default()
    });
    w.update(|_, c| {
        let h = browser.read(c).here().scroll.0.borrow().base_handle.clone();
        h.set_offset(point(px(0.), px(-200.)));
    });
    for _ in 0..40 {
        clock.advance(16);
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    }
    let places = w
        .debug_bounds("sidebar-top-shadow")
        .expect("places scrolled");
    let files = w
        .debug_bounds("page-view-top-shadow")
        .expect("files scrolled");
    // Both scrolled, their edges run level along the bar's bottom.
    assert_eq!(places.top(), side.bottom());
    assert_eq!(files.top(), main.bottom());
}
#[skaera::test]
fn the_sidebar_slides_out_and_in_as_the_window_crosses_its_width(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    w.update(|w, _| w.activate_window());
    w.run_until_parked();
    // As GNOME has it while the window's edge is dragged.
    w.deactivate_window();
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(900.), px(600.)));
    w.run_until_parked();
    let mut clock = TestClock::freeze();
    let frame = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |_, c| c.notify()));
        w.run_until_parked();
    };
    frame(w);
    // The sidebar's width, less the hairline at its edge.
    let width = px(crate::design::SIDEBAR_W - 1.);
    let slot = |w: &mut VisualTestContext| w.debug_bounds("sidebar-slot");
    assert_eq!(slot(w).unwrap().size.width, width);
    // Narrower than it has room for, it slides out at the window's edge, as
    // wide as it was, while the tabs rise at the foot.
    w.cx.simulate_window_resize(handle, size(px(560.), px(600.)));
    frame(w);
    clock.advance(80);
    frame(w);
    let leaving = slot(w).unwrap();
    assert_eq!(leaving.size.width, width);
    assert!(leaving.left() < px(0.), "{leaving:?}");
    let rising = w.debug_bounds("tab-browse").unwrap();
    clock.advance(2000);
    frame(w);
    frame(w);
    assert!(slot(w).is_none());
    assert!(w.debug_bounds("tab-browse").unwrap().top() < rising.top());
    // Wider again, it slides back in.
    w.cx.simulate_window_resize(handle, size(px(900.), px(600.)));
    frame(w);
    clock.advance(80);
    frame(w);
    let coming = slot(w).unwrap();
    assert!(coming.left() < px(0.), "{coming:?}");
    clock.advance(2000);
    frame(w);
    let there = slot(w).unwrap();
    assert_eq!((there.left(), there.size.width), (px(0.), width));
    assert!(w.debug_bounds("tab-browse").is_none());
}
/// A window that has shown a folder beside the sidebar stays in it as it's
/// narrowed: it once went to Browse's list the first time.
#[skaera::test]
fn narrowed_the_first_time_a_window_stays_in_its_folder(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|w, _| w.activate_window());
    w.run_until_parked();
    // As GNOME has it while the window's edge is dragged.
    w.deactivate_window();
    let handle = w.cx.windows()[0];
    for width in [900., 390.] {
        w.cx.simulate_window_resize(handle, size(px(width), px(600.)));
        w.run_until_parked();
    }
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.phone && !s.browse_root);
        assert_eq!(s.here().path, root.path());
    });
}
#[skaera::test]
fn arrow_keys_in_the_sidebar_stop_on_recent(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    assert!(w.debug_bounds("recent").is_some());
    let focused = |w: &mut VisualTestContext, id: &'static str| {
        w.update(|win, c| browser.read(c).ring.handle(id.into(), c).is_focused(win))
    };
    w.update(|win, c| browser.update(c, |s, c| s.ring.handle("home".into(), c).focus(win)));
    // Down from Home goes to Recent, beneath it, and Up comes back.
    w.simulate_keystrokes("down");
    assert!(focused(w, "recent"));
    w.simulate_keystrokes("up");
    assert!(focused(w, "home"));
    w.simulate_keystrokes("down down");
    assert!(!focused(w, "recent") && !focused(w, "home"));
}
/// A plugged-in phone shows with the drives, opens where GVfs browses it,
/// and its folders' path starts from the phone, not GVfs's folder under
/// /run; an iPhone's two (its documents and its photos), named alike, are
/// two rows, each lit and opened alone; not mounted yet, its menu only
/// opens it.
#[skaera::test]
fn a_phone_shows_with_the_drives(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let phone = root.path().join("afc-host");
    fs::create_dir_all(phone.join("DCIM")).unwrap();
    let photos = root.path().join("gphoto2-host");
    fs::create_dir_all(&photos).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s._drive_monitor = skaera::Task::ready(())));
    w.run_until_parked();
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.drives.clear();
            s.devices = vec![
                crate::network::Device {
                    name: "iPhone".into(),
                    uri: "afc://00008130-001058E82140001C/".into(),
                    path: Some(phone.clone()),
                    camera: false,
                    folder: None,
                },
                crate::network::Device {
                    name: "iPhone".into(),
                    uri: "gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/".into(),
                    path: Some(photos.clone()),
                    camera: true,
                    folder: None,
                },
            ];
            c.notify();
        })
    });
    until(w, |w| w.debug_bounds("device").is_some());
    w.update(|_, c| {
        let device = browser.read(c).devices[0].clone();
        let choices = browser.read(c).device_choices(&device);
        assert_eq!(
            choices.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["Unmount"]
        );
        assert!(matches!(&choices[0].1, Cmd::Disconnect(uri) if *uri == device.uri));
    });
    // Pressed, a row opens its own folder; the other row (the documents
    // above, the photos below) opens the other.
    let row = w.debug_bounds("device").unwrap();
    w.simulate_click(row.center(), Default::default());
    let opened = w.update(|_, c| browser.read(c).here().path.clone());
    let (other, at) = if opened == photos {
        (phone.clone(), row.top() - row.size.height / 2.)
    } else {
        assert_eq!(opened, phone);
        (photos.clone(), row.bottom() + row.size.height / 2.)
    };
    w.simulate_click(skaera::point(row.center().x, at), Default::default());
    w.update(|_, c| assert_eq!(browser.read(c).here().path, other));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.go(phone.join("DCIM"), crate::Navigation::Open, c)
        })
    });
    w.update(|_, c| {
        let crumbs = browser.read(c).crumbs();
        assert_eq!(
            crumbs
                .iter()
                .map(|c| c.label.to_string())
                .collect::<Vec<_>>(),
            ["iPhone", "DCIM"]
        );
        assert_eq!(crumbs[0].icon, Some("smartphone"));
    });
    // Not mounted yet, it can only be opened (which mounts it).
    w.update(|_, c| {
        browser.update(c, |s, _| s.devices[0].path = None);
        let device = browser.read(c).devices[0].clone();
        let choices = browser.read(c).device_choices(&device);
        assert_eq!(choices.len(), 1);
        assert!(matches!(&choices[0].1, Cmd::OpenDevice(uri) if *uri == device.uri));
    });
}

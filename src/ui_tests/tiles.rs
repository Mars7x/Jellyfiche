//! Tiles, folder pictures and previews.
use super::browser::*;
use super::quick_text;
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::fs;
#[skaera::test]
fn folder_tab_stays_inside_grid_and_list_frames(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("folder-silhouette").is_some());
    for list in [false, true] {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                s.here_mut().list = list;
                c.notify();
            })
        });
        w.run_until_parked();
        let shape = w.debug_bounds("folder-silhouette").unwrap();
        // At the default zoom, drawn at design::BASE_ZOOM of its size, in
        // whole pixels: 144 x 117 in a tile, 42 x 34 in a list row.
        let zoom = crate::design::BASE_ZOOM;
        let (width, height) = if list { (42., 34.) } else { (144., 117.) };
        assert_eq!(shape.size.width, skaera::px((width * zoom).round()));
        assert_eq!(shape.size.height, skaera::px((height * zoom).round()));
        assert!(w.debug_bounds("folder-tab").is_none());
        assert!(w.debug_bounds("folder-body").is_none());
    }
    // Whole points at every grid size: at 75%, 125% and 150% the height
    // 117 x zoom fell between pixels.
    for zoom in crate::preferences::ZOOM_LEVELS {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                s.here_mut().list = false;
                s.preferences.grid_zoom = zoom;
                c.notify();
            })
        });
        w.run_until_parked();
        let shape = w.debug_bounds("folder-silhouette").unwrap();
        for v in [shape.size.width, shape.size.height] {
            assert_eq!(f32::from(v).fract(), 0., "{shape:?} at {zoom}%");
        }
    }
}
#[skaera::test]
fn folder_tray_holds_only_the_contents_there_are(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for (folder, count) in [("few", 2), ("many", 5)] {
        fs::create_dir(root.path().join(folder)).unwrap();
        for i in 0..count {
            fs::write(root.path().join(folder).join(format!("{i}.txt")), b"x").unwrap();
        }
    }
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.debug_bounds("folder-tray-few").is_some() && w.debug_bounds("folder-tray-many").is_some()
    });
    let few = w.debug_bounds("folder-tray-few").unwrap();
    let many = w.debug_bounds("folder-tray-many").unwrap();
    // At 100% zoom, two larger miniatures in one row are 2 x 36 + 6,
    // padded by 6 (90 x 48), and five fill two rows of three, 3 x 26 + 2 x 5
    // padded by 6 (100 x 69). The default zoom (design::BASE_ZOOM) draws
    // them at three quarters, each miniature and gap on whole pixels.
    assert_eq!(few.size.width, skaera::px(69.));
    assert_eq!(few.size.height, skaera::px(37.));
    assert_eq!(many.size.width, skaera::px(78.));
    assert_eq!(many.size.height, skaera::px(54.));
    // The folder sits on whole device pixels, wherever the grid puts its
    // tile: an edge across a pixel drew as a faint dark line. A width that
    // splits into fractional columns puts tiles between pixels.
    let scale = w.update(|win, _| win.scale_factor());
    for width in [1000.3, 1001.7, 999.45] {
        w.simulate_resize(skaera::size(skaera::px(width), skaera::px(700.)));
        w.run_until_parked();
        let folder = w.debug_bounds("folder-silhouette").unwrap();
        for v in [folder.origin.x, folder.origin.y] {
            let device = f32::from(v) * scale;
            assert!(
                (device - device.round()).abs() < 1e-3,
                "{folder:?} at {scale}x, {width}"
            );
        }
    }
}
#[skaera::test]
fn return_reuses_exact_texture_and_rejects_modified_source(cx: &mut TestAppContext) {
    use crate::{Preview, ResultMsg, catalog::Version, jobs::Pictures};
    use std::{ffi::OsStr, sync::Arc};
    let root = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let path = root.path().join("sample.png");
    fs::write(&path, include_bytes!("../../tests/fixtures/red.png")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| {
        w.update(|_, c| {
            matches!(
                browser.read(c).previews.get(OsStr::new("sample.png")),
                Some(Preview::Failed(..) | Preview::Image(..))
            )
        })
    });
    let pixels = image::load_from_memory(include_bytes!("../../tests/fixtures/red.png"))
        .unwrap()
        .into_rgba8();
    let texture = w.update(|_, c| {
        browser.update(c, |b, c| {
            b.receive(
                b.preview_epoch,
                ResultMsg::Image(
                    "sample.png".into(),
                    Version::readable(&path),
                    Ok(Pictures::from_pixels(pixels)),
                ),
                c,
            );
            let Some(Preview::Image(img)) = b.previews.get(OsStr::new("sample.png")) else {
                panic!()
            };
            img.tile.clone()
        })
    });
    for changed in [false, true] {
        w.update(|_, c| {
            browser.update(c, |b, c| {
                b.go(away.path().to_owned(), crate::Navigation::Open, c)
            })
        });
        until(w, |w| {
            w.update(|_, c| browser.read(c).status == "This folder is empty")
        });
        if changed {
            fs::write(&path, b"changed source").unwrap();
        }
        w.update(|_, c| {
            browser.update(c, |b, c| {
                b.go(root.path().to_owned(), crate::Navigation::Open, c)
            })
        });
        until(w, |w| {
            w.update(|_, c| {
                matches!(
                    browser.read(c).previews.get(OsStr::new("sample.png")),
                    Some(Preview::Failed(..) | Preview::Image(..))
                )
            })
        });
        w.update(|_, c| {
            let preview = browser.read(c).previews.get(OsStr::new("sample.png"));
            if changed {
                assert!(matches!(preview, Some(Preview::Failed(..))));
            } else {
                assert!(
                    matches!(preview,Some(Preview::Image(img)) if Arc::ptr_eq(&img.tile,&texture))
                );
            }
        });
    }
}
/// What a scrolled tile's painted from has everything that changes it, and
/// it's drawn itself while anything else goes on.
#[skaera::test]
fn a_scrolled_tile_is_drawn_again_for_what_changes_it(cx: &mut TestAppContext) {
    use crate::{Preview, ResultMsg, catalog::Version, jobs::Pictures};
    use std::ffi::OsStr;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("sample.png");
    let red = include_bytes!("../../tests/fixtures/red.png");
    fs::write(&path, red).unwrap();
    fs::write(root.path().join("other.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let settled = |b: &Browser| {
        matches!(
            b.previews.get(OsStr::new("sample.png")),
            Some(Preview::Failed(..) | Preview::Image(..))
        )
    };
    until(w, |w| w.update(|_, c| settled(browser.read(c))));
    let mut clock = TestClock::freeze();
    w.update(|_, c| {
        browser.update(c, |b, c| {
            let e = b.entries.iter().find(|e| e.name == "sample.png");
            let e = e.unwrap().clone();
            let arrive = |b: &mut Browser, c: &mut _| {
                let pixels = image::load_from_memory(red).unwrap().into_rgba8();
                let picture = Ok(Pictures::from_pixels(pixels));
                let version = Version::readable(&path);
                let picture = ResultMsg::Image("sample.png".into(), version, picture);
                b.receive(b.preview_epoch, picture, c);
            };
            b.animations = true;
            arrive(b, c);
            // Coming in, it's drawn itself.
            assert_eq!(b.tile_look(&e, false, false), None);
            clock.advance(200);
            let look = b.tile_look(&e, false, false);
            assert!(look.is_some());
            assert_eq!(b.tile_look(&e, false, false), look);
            assert_ne!(b.tile_look(&e, true, false), look, "selected");
            let zoom = std::mem::replace(&mut b.preferences.grid_zoom, 150);
            assert_ne!(b.tile_look(&e, false, false), look, "zoomed");
            b.preferences.grid_zoom = zoom;
            assert_eq!(b.tile_look(&e, false, false), look);
            b.animations = false;
            arrive(b, c);
            let other = b.tile_look(&e, false, false);
            assert!(other.is_some() && other != look, "another picture");
            // Under the keyboard, and in a list, always itself.
            b.here_mut().focus = Some(e.name.clone());
            assert_eq!(b.tile_look(&e, false, true), None);
            b.here_mut().list = true;
            assert_eq!(b.tile_look(&e, false, false), None);
        })
    });
}
#[skaera::test]
fn folder_properties_count_the_folder_size(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("album/nested")).unwrap();
    fs::write(root.path().join("album/a"), vec![0; 1500]).unwrap();
    fs::write(root.path().join("album/nested/b"), vec![0; 500]).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    let folder = w.update(|_, c| browser.read(c).entries[0].clone());
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Inspect(folder), win, c)));
    until(w, |w| {
        w.update(|_, c| {
            matches!(
                browser.read(c).folder_size,
                Some(crate::properties::Measured::Done(_))
            )
        })
    });
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).folder_size.as_ref().unwrap().describe(),
            "2.0 kB, 3 items"
        )
    });
    w.simulate_keystrokes("escape");
    w.update(|_, c| assert!(browser.read(c).size_token.is_none()));
}
#[skaera::test]
fn quick_look_previews_text_and_steps_through_the_folder(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a-notes.txt"), "first line\nsecond line").unwrap();
    fs::write(root.path().join("b-data.bin"), [0u8, 1, 2]).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 2));
    let first = w.update(|_, c| {
        let s = browser.read(c);
        s.entries[s.order[0]].clone()
    });
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::QuickLook(first), win, c)));
    until(w, |w| w.update(|_, c| quick_text(&browser, c).is_some()));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(&s.surface, Some(Surface::QuickLook(e)) if e.name == "a-notes.txt"));
    });
    let text = w.update(|_, c| quick_text(&browser, c));
    assert_eq!(text.as_deref(), Some("first line\nsecond line"));
    assert!(w.debug_bounds("quick-look").is_some());
    // Right steps to the next item, which has no preview: just its details.
    w.simulate_keystrokes("right");
    w.run_until_parked();
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(&s.surface, Some(Surface::QuickLook(e)) if e.name == "b-data.bin"));
        let quick = s.quick.as_ref().unwrap().read(c);
        assert!(matches!(
            quick.content(),
            crate::quick::Content::Nothing(..)
        ));
        assert_eq!(
            s.here().focus.as_deref(),
            Some(std::ffi::OsStr::new("b-data.bin"))
        );
    });
    // The last item stays put; Left goes back.
    w.simulate_keystrokes("right left");
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(&browser.read(c).surface, Some(Surface::QuickLook(e)) if e.name == "a-notes.txt"))
    });
    w.simulate_keystrokes("space");
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    // The one last seen is the one that's chosen, not the one it opened on.
    let chosen = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let mut names: Vec<_> = browser.read(c).here().selected.keys().cloned().collect();
            names.sort();
            names
        })
    };
    w.simulate_keystrokes("home");
    assert_eq!(chosen(w), ["a-notes.txt"]);
    w.simulate_keystrokes("space right space");
    w.run_until_parked();
    assert_eq!(chosen(w), ["b-data.bin"]);
    // Several chosen stay as they are.
    w.simulate_keystrokes("ctrl-a space left space");
    w.run_until_parked();
    assert_eq!(chosen(w).len(), 2);
}
#[skaera::test]
fn rapid_nested_folder_clicks_have_no_cooldown(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent, MouseUpEvent};
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("first/second/third")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let mut expected = root.path().to_path_buf();
    for (name, selector, count) in [
        ("first", "entry-first", 1),
        ("second", "entry-second", 2),
        ("third", "entry-third", 3),
    ] {
        until(w, |w| w.debug_bounds(selector).is_some());
        // Keep the test inside the old 600 ms guard even on slow CI.
        w.update(|_, c| {
            browser.update(c, |s, _| {
                if let Some((_, _, when)) = &mut s.last_activation {
                    *when = std::time::Instant::now();
                }
            })
        });
        let position = w.debug_bounds(selector).unwrap().center();
        w.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        w.simulate_event(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        expected.push(name);
        w.update(|_, c| assert_eq!(browser.read(c).here().path, expected));
    }
}
#[skaera::test]
fn visible_preview_entries_are_not_evicted(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.previews.clear();
            s.resident.clear();
            s.touched.clear();
            for (name, tick) in [("visible", 1), ("offscreen", 2)] {
                s.previews
                    .insert(name.into(), crate::Preview::Failed("fixture".into()));
                s.touched.insert(name.into(), tick);
            }
            s.paint_start = 3;
            s.protected_previews.insert("visible".into());
            assert!(s.evict_cold(c));
            assert!(s.previews.contains_key(std::ffi::OsStr::new("visible")));
            assert!(!s.previews.contains_key(std::ffi::OsStr::new("offscreen")));
            assert!(!s.evict_cold(c));
        })
    });
}
#[skaera::test]
fn filename_truncation_keeps_an_ellipsis_and_complete_extension(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (_, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|w, c| {
        let style = w.text_style();
        for (name, suffix) in [
            ("Pokemon Ultra Moon with a very long title.3ds", ".3ds"),
            (
                "An archive with a very long name and many files.tar.gz",
                ".tar.gz",
            ),
            ("日本語のとても長いファイル名がここにあります.txt", ".txt"),
        ] {
            let mut wrapper = c.text_system().line_wrapper(style.font(), skaera::px(13.));
            let tail = crate::design::caption_overflow(name, Some(suffix));
            let mut runs = vec![style.to_run(name.len())];
            let actual =
                wrapper.truncate_line(name.to_owned().into(), skaera::px(144.), &tail, &mut runs);
            assert!(actual.ends_with(&format!("…{suffix}")), "{actual}");
            let short = format!("a{suffix}");
            let mut runs = vec![style.to_run(short.len())];
            assert_eq!(
                wrapper
                    .truncate_line(short.clone().into(), skaera::px(144.), &tail, &mut runs)
                    .as_ref(),
                short
            );
        }
    });
}
#[skaera::test]
fn thumbnails_setting_hides_and_restores_previews(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("photo.png"),
        include_bytes!("../../tests/fixtures/red.png"),
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.settings_path = Some(prefs.path().join("settings"))
        })
    });
    // The test binary cannot act as a decoder worker, so a requested preview
    // stays pending or fails; what matters is whether it is requested.
    let shown = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            browser
                .read(c)
                .previews
                .contains_key(std::ffi::OsStr::new("photo.png"))
        })
    };
    until(w, |w| shown(w));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::ToggleThumbnails, win, c)));
    w.run_until_parked();
    // Off: the tile falls back to its type icon and is not requested again.
    for _ in 0..5 {
        w.update(|window, _| window.refresh());
        w.run_until_parked();
        w.update(|_, c| {
            let s = browser.read(c);
            assert!(s.preferences.hide_thumbnails);
            assert!(!s.previews.contains_key(std::ffi::OsStr::new("photo.png")));
        });
    }
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::ToggleThumbnails, win, c)));
    until(w, |w| shown(w));
    let saved = fs::read_to_string(prefs.path().join("settings")).unwrap();
    assert!(saved.contains("show_thumbnails=true"));
}
#[skaera::test]
fn list_view_counts_folder_items(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder");
    fs::create_dir(&folder).unwrap();
    for name in ["one", "two", ".hidden"] {
        fs::write(folder.join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let window = w.cx.windows()[0];
    w.cx.simulate_window_resize(window, skaera::size(skaera::px(1000.), skaera::px(600.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::View, win, c)
        })
    });
    let counts = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            browser
                .read(c)
                .folder_counts
                .values()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        })
    };
    // Hidden items aren't counted while they're hidden.
    until(w, |w| counts(w) == [Some(2)]);
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Hidden, win, c)));
    until(w, |w| counts(w).contains(&Some(3)));
}
#[skaera::test]
fn emptying_a_folder_fades_its_message_in(cx: &mut TestAppContext) {
    use crate::ResultMsg;
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("last.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    // Its last item gone, the folder's message fades in.
    fs::remove_file(root.path().join("last.txt")).unwrap();
    w.update(|_, c| {
        browser.update(c, |b, c| {
            b.animations = true;
            b.receive(b.epoch, ResultMsg::Done(Ok(Vec::new())), c);
            assert!(b.emptied.is_some());
        })
    });
    until(w, |w| {
        w.update(|win, _| win.refresh());
        w.debug_bounds("empty-message").is_some()
    });
    // A folder opened empty shows it straight away.
    let empty = tempfile::tempdir().unwrap();
    let (other, w2) = cx.add_window_view(|w, c| Browser::new(empty.path().into(), w, c));
    w2.run_until_parked();
    w2.update(|_, c| assert!(other.read(c).emptied.is_none()));
}
#[skaera::test]
fn folder_trays_ease_to_new_contents(cx: &mut TestAppContext) {
    use crate::{Entry, Preview, ResultMsg};
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("box")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let entry = |name: &str| Entry {
        name: name.into(),
        inode: 1,
        directory: false,
        link: false,
        version: None,
    };
    let change = |w: &mut skaera::VisualTestContext, names: &[&str]| {
        w.update(|_, c| {
            browser.update(c, |b, c| {
                b.animations = true;
                let v = names.iter().map(|n| entry(n)).collect();
                b.receive(
                    b.preview_epoch,
                    ResultMsg::Folder("box".into(), None, Ok(v)),
                    c,
                );
                match b.previews.get(std::ffi::OsStr::new("box")) {
                    Some(Preview::Folder(_, _, _, change)) => change.clone(),
                    _ => panic!("a folder preview"),
                }
            })
        })
    };
    // Settled on one listing (the folder may have listed itself already)...
    change(w, &["a.txt"]);
    assert!(change(w, &["a.txt"]).is_none());
    // ...a different one eases from it, as showing hidden files adds to the
    // tray.
    let eased = change(w, &["a.txt", ".hidden"]).expect("eases from the old tray");
    assert_eq!(eased.from, vec![std::ffi::OsString::from("a.txt")]);
    // The same contents again don't animate.
    assert!(change(w, &["a.txt", ".hidden"]).is_none());
}
#[skaera::test]
fn folder_previews_follow_the_folders_sort_order(cx: &mut TestAppContext) {
    use crate::Preview;
    let root = tempfile::tempdir().unwrap();
    let inside = root.path().join("box");
    fs::create_dir(&inside).unwrap();
    // Alphabetically a to g; by date, g is newest and a oldest.
    for (i, name) in ["a", "b", "c", "d", "e", "f", "g"].into_iter().enumerate() {
        let path = inside.join(format!("{name}.txt"));
        fs::write(&path, b"x").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i as u64),
            )
            .unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let tray = |w: &mut VisualTestContext| {
        w.update(|win, c| {
            win.refresh();
            match browser.read(c).previews.get(std::ffi::OsStr::new("box")) {
                Some(Preview::Folder(v, _, _, change)) => Some((
                    v.iter()
                        .map(|e| e.name.to_string_lossy().into_owned())
                        .collect::<Vec<_>>(),
                    change.is_some(),
                )),
                _ => None,
            }
        })
    };
    // Sorted by name, the preview shows the first six by name.
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.preferences
                .set_default(Some(crate::preferences::SortOrder {
                    key: crate::sorting::Sort::Name,
                    reversed: false,
                }))
        })
    });
    until(w, |w| {
        tray(w).is_some_and(|(names, _)| names.first().map(String::as_str) == Some("a.txt"))
    });
    assert_eq!(
        tray(w).unwrap().0,
        ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt"]
    );
    // Sorted by date instead, it lists again, newest first, and eases there.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.preferences
                .set_default(Some(crate::preferences::SortOrder {
                    key: crate::sorting::Sort::Date,
                    reversed: false,
                }));
            c.notify();
        })
    });
    until(w, |w| {
        tray(w).is_some_and(|(names, _)| names.first().map(String::as_str) == Some("g.txt"))
    });
    let (names, eased) = tray(w).unwrap();
    assert_eq!(
        names,
        ["g.txt", "f.txt", "e.txt", "d.txt", "c.txt", "b.txt"]
    );
    assert!(eased, "the tray eases to its new order");
}
#[skaera::test]
fn folders_animate_filling_and_emptying(cx: &mut TestAppContext) {
    use crate::{Entry, Preview, ResultMsg};
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("box")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let list = |w: &mut skaera::VisualTestContext, names: &[&str]| {
        w.update(|_, c| {
            browser.update(c, |b, c| {
                b.animations = true;
                let v = names
                    .iter()
                    .map(|n| Entry {
                        name: (*n).into(),
                        inode: 1,
                        directory: false,
                        link: false,
                        version: None,
                    })
                    .collect();
                b.receive(
                    b.preview_epoch,
                    ResultMsg::Folder("box".into(), None, Ok(v)),
                    c,
                );
                match b.previews.get(std::ffi::OsStr::new("box")) {
                    Some(Preview::Folder(_, _, _, change)) => change.clone(),
                    _ => panic!("a folder preview"),
                }
            })
        })
    };
    list(w, &[]);
    list(w, &[]);
    // Gaining its first item, the folder fills from empty...
    let filled = list(w, &["a.txt"]).expect("filling animates");
    assert!(filled.from.is_empty());
    // ...and losing it, the tray stays to fade out rather than vanishing.
    let emptied = list(w, &[]).expect("emptying animates");
    assert_eq!(emptied.from, vec![std::ffi::OsString::from("a.txt")]);
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    assert!(
        w.debug_bounds("folder-tray-box").is_some(),
        "the emptied folder's tray fades out"
    );
}
#[skaera::test]
fn a_quick_click_opens_a_folder_at_once_without_the_tap(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder");
    fs::create_dir(&folder).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-folder").is_some());
    let at = w.debug_bounds("entry-folder").unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.run_until_parked();
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    // No wait for a tap: the folder is open, and nothing is pressed.
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, folder);
        assert!(s.file_press.is_none());
    });
}
#[skaera::test]
fn standard_folders_wear_their_icon(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let downloads = root.path().join("Downloads");
    fs::create_dir(&downloads).unwrap();
    fs::create_dir(root.path().join("Plain")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.found_places = vec![crate::places::Place {
                name: "Downloads".into(),
                bookmark: false,
                icon: "download",
                path: downloads.clone(),
                standard: Some(2),
            }];
            s.filter_places();
            c.notify();
        })
    });
    until(w, |w| w.debug_bounds("entry-Downloads").is_some());
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.folder_emblem(&downloads), Some("download"));
        assert_eq!(s.folder_emblem(&root.path().join("Plain")), None);
    });
    // Only the standard folder draws one.
    let emblem = w.debug_bounds("folder-emblem").expect("emblem drawn");
    let tile = w.debug_bounds("entry-Downloads").unwrap();
    assert!(tile.contains(&emblem.center()), "{emblem:?} in {tile:?}");
    // It's drawn knowing the folder's centre, which a press scales it
    // about: without it, it scaled about its own and jumped a pixel.
    crate::design::UNANCHORED_ICONS.with(|n| n.set(0));
    w.update(|_, c| browser.update(c, |_, c| c.notify()));
    w.run_until_parked();
    assert_eq!(crate::design::UNANCHORED_ICONS.with(|n| n.get()), 0);
}
#[skaera::test]
fn a_folder_changed_from_inside_shows_its_new_tray_without_easing(cx: &mut TestAppContext) {
    use crate::Preview;
    let root = tempfile::tempdir().unwrap();
    let inside = root.path().join("box");
    fs::create_dir(&inside).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let tray = |w: &mut VisualTestContext| {
        w.update(
            |_, c| match browser.read(c).previews.get(std::ffi::OsStr::new("box")) {
                Some(Preview::Folder(v, _, _, change)) => Some((v.len(), change.is_some())),
                _ => None,
            },
        )
    };
    until(w, |w| tray(w) == Some((0, false)));
    // Into the empty folder, a file arrives there, and back up: the change
    // wasn't watched from here, so the folder simply shows its contents.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(inside.clone()), win, c)));
    until(w, |w| {
        w.update(|_, c| browser.read(c).here().path == inside)
    });
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(inside.join("pasted.txt"), b"x").unwrap();
    w.update(|_, c| browser.update(c, |s, _| s.reconcile(true)));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(root.path().into()), win, c)));
    until(w, |w| {
        w.update(|win, _| win.refresh());
        matches!(tray(w), Some((1, _)))
    });
    assert_eq!(
        tray(w),
        Some((1, false)),
        "no easing for a change made elsewhere"
    );
}
#[skaera::test]
fn trays_ease_when_items_move_out_of_a_folder_from_its_parent(cx: &mut TestAppContext) {
    use crate::Preview;
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("box")).unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(root.path().join("box").join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.animations = true));
    let tray = |w: &mut VisualTestContext| {
        w.update(
            |_, c| match browser.read(c).previews.get(std::ffi::OsStr::new("box")) {
                Some(Preview::Folder(v, _, _, change)) => Some((v.len(), change.clone())),
                _ => None,
            },
        )
    };
    until(w, |w| tray(w).is_some());
    // Moved out while the parent is open, as a paste there does: once with
    // the watcher's full refresh and once with a plain one.
    for (name, invalidate, left) in [("a.txt", true, 2), ("b.txt", false, 1)] {
        // Let the folder's modification time move on.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::rename(root.path().join("box").join(name), root.path().join(name)).unwrap();
        w.update(|_, c| browser.update(c, |s, _| s.reconcile(invalidate)));
        let started = std::time::Instant::now();
        let change = loop {
            w.update(|win, c| {
                win.refresh();
                browser.update(c, |_, c| c.notify())
            });
            w.run_until_parked();
            let (count, change) = tray(w).expect("the old tray stays until the new one");
            if count == left {
                break change;
            }
            assert!(started.elapsed().as_secs_f32() < 0.5, "refreshed promptly");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(
            change.expect("eases to its new contents").from.len(),
            left + 1
        );
    }
}
#[skaera::test]
fn resizing_the_window_reflows_at_once(cx: &mut TestAppContext) {
    use skaera::{px, size};
    let root = tempfile::tempdir().unwrap();
    for i in 0..12 {
        fs::write(root.path().join(format!("{i:02}.txt")), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, size(px(1400.), px(700.)));
    until(w, |w| w.debug_bounds("entry-05.txt").is_some());
    let _clock = TestClock::freeze();
    let frame = |w: &mut VisualTestContext| {
        w.update(|window, _| window.refresh());
        w.run_until_parked();
    };
    frame(w);
    let cols = w.update(|_, c| browser.read(c).cols);
    let wraps: &'static str = Box::leak(format!("entry-{:02}.txt", cols - 1).into_boxed_str());
    // A little narrower, with the same columns, so every lane is a fraction
    // of a pixel wide: each tile still sits on a whole pixel, so its frame,
    // name and backing move together rather than a pixel apart.
    w.cx.simulate_window_resize(handle, size(px(1381.), px(700.)));
    frame(w);
    assert_eq!(w.update(|_, c| browser.read(c).cols), cols);
    for i in 0..cols {
        let tile = w
            .debug_bounds(Box::leak(format!("entry-{i:02}.txt").into_boxed_str()))
            .unwrap();
        let scale = w.update(|win, _| win.scale_factor());
        assert_eq!(
            (f32::from(tile.left()) * scale).fract(),
            0.,
            "{i}: {tile:?}"
        );
    }
    let before = w.debug_bounds(wraps).unwrap();
    // Narrower, fewer columns: with the clock stopped, items are already in
    // their new places, the grid keeping up with the window's edge.
    w.cx.simulate_window_resize(handle, size(px(1000.), px(700.)));
    frame(w);
    let fewer = w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.reflow.is_none());
        s.cols
    });
    assert!(fewer < cols);
    // On a later row, right under the item in its column on the first.
    let above: &'static str =
        Box::leak(format!("entry-{:02}.txt", (cols - 1) % fewer).into_boxed_str());
    let above = w.debug_bounds(above).unwrap();
    let moved = w.debug_bounds(wraps).unwrap();
    assert!(moved.top() > before.top());
    assert_eq!(moved.left(), above.left());
}

#[skaera::test]
fn hover_and_a_click_fill_the_tile_in_place(cx: &mut TestAppContext) {
    use crate::design::{FILE_HOVER, FILE_SELECTED, FILE_SELECTED_HOVER, MAIN};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("alpha"), b"").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-alpha").is_some());
    let tile = w.debug_bounds("entry-alpha").unwrap();
    let shade = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.read(c).tile_colour(std::ffi::OsStr::new("alpha")))
    };
    assert_eq!(shade(w), MAIN());
    // Hovered: the grid's hover fill (Skaera's).
    w.simulate_mouse_move(tile.center(), None, Default::default());
    w.run_until_parked();
    assert_eq!(shade(w), FILE_HOVER());
    // Selected with a Ctrl+click: the grey selected fill, in place.
    w.simulate_click(tile.center(), skaera::Modifiers::control());
    w.run_until_parked();
    assert_eq!(shade(w), FILE_SELECTED_HOVER());
    // The pointer gone, only chosen.
    w.simulate_mouse_move(Default::default(), None, Default::default());
    w.run_until_parked();
    assert_eq!(shade(w), FILE_SELECTED());
}

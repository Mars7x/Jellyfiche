//! File operations: Trash, clipboard, archives, undo and naming.
use super::browser::*;
use crate::{Browser, Cmd, Surface};
use skaera::TestAppContext;
use std::fs;
#[skaera::test]
fn trash_requires_confirmation_and_cancel_is_safe(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("Trash");
    let item = root.path().join("discard");
    fs::write(&item, b"data").unwrap();
    use std::os::unix::fs::MetadataExt;
    let files = crate::trash::put(
        root.path(),
        std::ffi::OsStr::new("discard"),
        fs::metadata(&item).unwrap().ino(),
        &home,
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(files.clone(), w, c));
    until(w, |w| w.update(|_, c| !browser.read(c).entries.is_empty()));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            // Clicked where its buttons are laid out: still, not growing in.
            s.animations = false;
            s.trash_home = Some(home.clone());
            s.dispatch(Cmd::EmptyTrash, w, c);
        })
    });
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::EmptyTrash(_))))
    });
    assert!(files.join("discard").is_file());
    // It can't be taken back, so the keyboard starts on Cancel: Enter keeps
    // the Trash as it is. (The dialog takes the keyboard as it's first
    // drawn; screen readers hear it from the frame after.)
    w.run_until_parked();
    w.update(|win, _| win.refresh());
    w.run_until_parked();
    let cancel = w
        .a11y_focused()
        .and_then(|node| node.label().map(str::to_owned));
    assert_eq!(cancel.as_deref(), Some("Cancel"));
    w.simulate_keystrokes("enter");
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    assert!(files.join("discard").is_file());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::EmptyTrash, w, c)));
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::EmptyTrash(_))))
    });
    w.simulate_keystrokes("escape");
    assert!(files.join("discard").is_file());
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::EmptyTrash, w, c)));
    until(w, |w| w.debug_bounds("empty-trash").is_some());
    let confirm = w.debug_bounds("empty-trash").unwrap().center();
    w.simulate_click(confirm, Default::default());
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && !files.join("discard").exists())
    });
}
/// A password-protected ZIP asks for its password in a dialog; a wrong
/// one asks again, saying so; the right one extracts it.
#[skaera::test]
fn a_password_protected_zip_asks_for_its_password(cx: &mut TestAppContext) {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let mut writer = zip::ZipWriter::new(fs::File::create(root.path().join("locked.zip")).unwrap());
    writer
        .start_file(
            "secret.txt",
            zip::write::SimpleFileOptions::default()
                .with_aes_encryption(zip::AesMode::Aes256, "hunter2"),
        )
        .unwrap();
    writer.write_all(b"the contents").unwrap();
    writer.finish().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-locked.zip").is_some());
    let activate = |w: &mut skaera::VisualTestContext| {
        w.update(|w, c| {
            browser.update(c, |s, c| {
                let entry = s
                    .entries
                    .iter()
                    .find(|e| e.name == "locked.zip")
                    .unwrap()
                    .clone();
                s.dispatch(Cmd::Activate(entry), w, c);
            })
        })
    };
    activate(w);
    let asking = |w: &mut skaera::VisualTestContext| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::ArchivePassword(..))))
    };
    until(w, |w| asking(w));
    // Not a failure: no "Couldn’t finish" notice, and the field hides
    // what's typed.
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.name_error.is_none());
        assert!(s.field.as_ref().unwrap().read(c).is_secret());
    });
    w.simulate_input("wrong");
    w.simulate_keystrokes("enter");
    until(w, |w| {
        asking(w) && w.update(|_, c| browser.read(c).name_error.is_some())
    });
    w.simulate_input("hunter2");
    w.simulate_keystrokes("enter");
    until(w, |_| root.path().join("locked/secret.txt").exists());
    assert_eq!(
        fs::read(root.path().join("locked/secret.txt")).unwrap(),
        b"the contents"
    );
}
#[skaera::test]
fn archive_click_extracts_and_open_with_remains_available(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("payload"), b"contents").unwrap();
    use std::os::unix::fs::MetadataExt;
    crate::archive::create(
        root.path(),
        &[(
            "payload".into(),
            fs::metadata(root.path().join("payload")).unwrap().ino(),
        )],
        "sample.zip".as_ref(),
        crate::archive::Format::Zip,
        || false,
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.debug_bounds("entry-sample.zip").is_some());
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let entry = s
                .entries
                .iter()
                .find(|e| e.name == "sample.zip")
                .unwrap()
                .clone();
            s.dispatch(Cmd::Activate(entry), w, c);
        })
    });
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && root.path().join("sample/payload").exists())
    });
    // The extracted folder takes the focus and selection once it's listed.
    until(w, |w| {
        w.update(|_, c| {
            let s = browser.read(c);
            s.here().focus.as_deref() == Some(std::ffi::OsStr::new("sample"))
                && s.here()
                    .selected
                    .contains_key(std::ffi::OsStr::new("sample"))
        })
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(root.path().join("preferences"));
            s.test_launches = Some(Vec::new());
            let entry = s
                .entries
                .iter()
                .find(|e| e.name == "sample.zip")
                .unwrap()
                .clone();
            let targets = std::sync::Arc::from([(entry.name.clone(), entry.inode)]);
            let choices = s.context_choices(Some(&entry), &targets);
            assert!(
                choices.iter().any(|(label, command)| label == "Open with"
                    && matches!(command, Cmd::Launch(_, true)))
            );
            assert!(!choices.iter().any(|(label, _)| label == "Open"));
            assert!(
                choices
                    .iter()
                    .any(|(_, command)| matches!(command, Cmd::Extract(..)))
            );
            s.dispatch(Cmd::Launch(entry, true), w, c);
            assert_eq!(
                s.test_launches.as_ref().unwrap(),
                &vec![(root.path().join("sample.zip"), true)]
            );
            s.dispatch(Cmd::Settings, w, c);
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("archive-opening").is_none());
}
#[skaera::test]
fn browsing_shortcuts_switch_editors_and_cut_paste_moves_once(cx: &mut TestAppContext) {
    use skaera::Focusable;
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(root.path().join("sample.txt"), b"contents").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-sample.txt").is_some());
    w.simulate_keystrokes("ctrl-f ctrl-l");
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Location))));
    w.simulate_keystrokes("ctrl-f");
    w.update(|w, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Search)));
        assert!(
            s.field
                .as_ref()
                .unwrap()
                .read(c)
                .focus_handle(c)
                .is_focused(w)
        );
    });
    w.simulate_keystrokes("escape");
    w.update(|w, c| {
        browser.update(c, |s, _| {
            s.here_mut().focus = Some("sample.txt".into());
            s.enter_keyboard();
            s.focus.focus(w);
        })
    });
    w.simulate_keystrokes("ctrl-x");
    w.update(|_, c| assert!(browser.read(c).copy.as_ref().unwrap().cut));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Go(dest.clone()), w, c)));
    w.simulate_keystrokes("ctrl-v");
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert_eq!(fs::read(dest.join("sample.txt")).unwrap(), b"contents");
    assert!(!root.path().join("sample.txt").exists());
    w.update(|_, c| assert!(browser.read(c).copy.is_none()));
    // The moved item is selected where it arrived.
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .here()
                .selected
                .contains_key(std::ffi::OsStr::new("sample.txt"))
        })
    });
}
#[skaera::test]
fn pasted_items_are_selected_together(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(root.path().join("one.txt"), b"1").unwrap();
    fs::write(root.path().join("two.txt"), b"2").unwrap();
    fs::write(dest.join("old.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            for e in s.entries.clone() {
                if !e.directory {
                    s.here_mut().selected.insert(e.name, e.inode);
                }
            }
            s.dispatch(Cmd::Copy(None), w, c);
            s.dispatch(Cmd::Go(dest.clone()), w, c);
        })
    });
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 1));
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Paste, w, c)));
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    until(w, |w| {
        w.update(|_, c| {
            let s = browser.read(c);
            let mut selected: Vec<_> = s.here().selected.keys().cloned().collect();
            selected.sort();
            selected == ["one.txt", "two.txt"] && s.here().focus.is_some()
        })
    });
}
#[skaera::test]
fn incoming_copy_command_uses_current_directory_and_preserves_source(cx: &mut TestAppContext) {
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let file = source.path().join("incoming.txt");
    fs::write(&file, b"external").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dest.path().into(), w, c));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::ImportFiles(vec![file.clone()], None), w, c)
        })
    });
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert_eq!(
        fs::read(dest.path().join("incoming.txt")).unwrap(),
        b"external"
    );
    assert!(file.exists());
}
#[skaera::test]
fn confirmed_trash_starts_before_scan_and_keeps_failed_or_replaced_items(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["done", "failed", "replaced"] {
        fs::write(root.path().join(name), b"data").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            s.reconciling = true;
            s.trash_animation_path = Some(root.path().to_owned());
            let inode = |name: &str| s.entries.iter().find(|e| e.name == name).unwrap().inode;
            let done = inode("done");
            let replaced = inode("replaced");
            s.animate_confirmed_trash(
                &[
                    (root.path().join("done"), done),
                    (root.path().join("replaced"), replaced.wrapping_add(1)),
                    (root.path().join("elsewhere/failed"), inode("failed")),
                ],
                c,
            );
            let (_, queued, _, names) = s
                .removing
                .as_ref()
                .expect("fade begins without a scan result");
            assert_eq!(names.len(), 1);
            assert!(names.contains(std::ffi::OsStr::new("done")));
            assert_eq!(queued.len(), 2);
            assert_eq!(s.entries.len(), 3, "keep source pixels during fade");
            assert!(s.trash_animation_path.is_none());
        })
    });
}
#[skaera::test]
fn closing_dialog_retains_properties_and_compression_layout(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("sample.txt"), b"sample").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-sample.txt").is_some());
    w.update(|window, c| {
        browser.update(c, |s, c| {
            let entry = s
                .entries
                .iter()
                .find(|e| e.name == "sample.txt")
                .unwrap()
                .clone();
            s.dispatch(Cmd::Inspect(entry), window, c);
        })
    });
    until(w, |w| w.update(|_, c| browser.read(c).details.is_some()));
    w.run_until_parked();
    let before = w.debug_bounds("dialog-surface").unwrap();
    let body = w.debug_bounds("properties-content").unwrap();
    w.update(|window, c| {
        browser.update(c, |s, _| {
            s.animations = true;
            s.close(window);
        })
    });
    w.run_until_parked();
    // As it goes it sinks a little (Skaera's dialogs), drawn as it was.
    let after = w.debug_bounds("dialog-surface").unwrap();
    assert_eq!((before.size, before.left()), (after.size, after.left()));
    let shown = w.debug_bounds("properties-content").unwrap();
    assert_eq!((body.size, body.left()), (shown.size, shown.left()));
    w.update(|window, c| {
        browser.update(c, |s, c| {
            let entry = s.entries.iter().find(|e| e.name == "sample.txt").unwrap();
            let items: std::sync::Arc<[(std::ffi::OsString, u64)]> =
                vec![(entry.name.clone(), entry.inode)].into();
            s.dispatch(Cmd::Compress(items), window, c);
        })
    });
    w.run_until_parked();
    let before = w.debug_bounds("dialog-surface").unwrap();
    let choices = w.debug_bounds("archive-zip").unwrap();
    w.update(|window, c| {
        browser.update(c, |s, _| {
            s.close(window);
        })
    });
    w.run_until_parked();
    let after = w.debug_bounds("dialog-surface").unwrap();
    assert_eq!((before.size, before.left()), (after.size, after.left()));
    let shown = w.debug_bounds("archive-zip").unwrap();
    assert_eq!((choices.size, choices.left()), (shown.size, shown.left()));
    assert!(w.debug_bounds("archive-zst").is_some());
}
#[skaera::test]
fn archive_box_has_a_centered_type_and_the_standard_frame(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("photos.zip"), b"PK").unwrap();
    let (_browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-photos.zip").is_some());
    w.run_until_parked();
    let art = w.debug_bounds("archive-art").expect("drawn as an archive");
    let tile = w.debug_bounds("entry-photos.zip").unwrap();
    assert!(tile.contains(&art.center()));
    let label = w.debug_bounds("archive-type").unwrap();
    assert_eq!(label.center().x, art.center().x);
    assert!(label.center().y > art.center().y && label.bottom() < art.bottom());
    // A folder's 144 x 117, at the default zoom (design::BASE_ZOOM).
    let zoom = crate::design::BASE_ZOOM;
    assert_eq!(
        art.size,
        skaera::size(
            skaera::px((144. * zoom).round()),
            skaera::px((117. * zoom).round())
        )
    );
}
#[skaera::test]
fn compress_selection_uses_chosen_format_and_keeps_sources(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("one.txt"), b"one").unwrap();
    fs::write(root.path().join("two.txt"), b"two").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 2));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            let items: Vec<_> = s
                .entries
                .iter()
                .map(|e| (e.name.clone(), e.inode))
                .collect();
            s.dispatch(Cmd::Compress(items.into()), win, c);
        })
    });
    w.run_until_parked();
    w.simulate_keystrokes("ctrl-a");
    w.simulate_input("bundle");
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::ArchiveFormat(crate::archive::Format::TarZst), win, c)
        })
    });
    w.update(|_, c| {
        assert_eq!(
            browser
                .read(c)
                .field
                .as_ref()
                .unwrap()
                .read(c)
                .text()
                .to_string(),
            "bundle"
        )
    });
    w.simulate_keystrokes("enter");
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    w.update(|_, c| {
        let s = browser.read(c);
        let state = match &s.surface {
            Some(Surface::Notice(message)) => message.as_str(),
            Some(Surface::Compress(..)) => "still in compression dialog",
            _ => "other",
        };
        assert!(
            root.path().join("bundle.tar.zst").exists(),
            "{state}; files: {:?}",
            fs::read_dir(root.path())
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect::<Vec<_>>()
        );
    });
    assert!(root.path().join("one.txt").exists());
    assert!(root.path().join("two.txt").exists());
    assert!(!root.path().join("bundle.zip").exists());
}
#[skaera::test]
fn unavailable_trash_keeps_file_and_reports_failure(cx: &mut TestAppContext) {
    let fixture = tempfile::tempdir().unwrap();
    let file = fixture.path().join("keep.txt");
    fs::write(&file, b"keep").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(fixture.path().into(), w, c));
    until(w, |w| w.update(|_, c| !browser.read(c).entries.is_empty()));
    w.update(|_, c| browser.update(c, |s, _| s.trash_home = None));
    w.simulate_keystrokes("right delete");
    // It says so in the corner, and stays there, the error a click away.
    until(w, |w| {
        w.update(|_, c| browser.read(c).notice.error.is_some())
    });
    assert_eq!(fs::read(file).unwrap(), b"keep");
    w.update(|_, c| {
        let s = browser.read(c);
        let message = s.operation_message(c).unwrap_or_default();
        assert!(message.starts_with("Couldn’t finish"), "{message}");
        let failed = s
            .toasts
            .read(c)
            .current()
            .and_then(|(_, toast)| toast.outcome());
        assert_eq!(
            failed,
            Some(skaera::widgets::toast::Outcome::Failure),
            "a failure stays until closed"
        );
        assert!(!s.notice.undo);
    });
    w.run_until_parked();
    assert!(w.debug_bounds("notice-details").is_some());
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::NoticeDetails, win, c)));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(
            matches!(s.surface, Some(Surface::Notice(_))),
            "Details shows it in full"
        );
        assert!(s.operation_message(c).is_none());
    });
}
/// Done, a job says so in a card in the corner: what it acted on, with its
/// picture, and Undo, which puts it back.
#[skaera::test]
fn a_finished_job_reports_with_its_item_and_undo(cx: &mut TestAppContext) {
    let fixture = tempfile::tempdir().unwrap();
    let folder = fixture.path().join("docs");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("notes.txt");
    fs::write(&path, b"keep").unwrap();
    let home = fixture.path().join("data/Trash");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(folder.clone(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.trash_home = Some(home.clone())));
    until(w, |w| w.update(|_, c| !browser.read(c).entries.is_empty()));
    w.simulate_keystrokes("right delete");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && browser.read(c).operation_message(c).is_some())
    });
    w.update(|_, c| {
        let s = browser.read(c);
        let subject = s.notice.subject.as_ref().expect("what it acted on");
        assert_eq!(subject.entry.name, "notes.txt");
        assert!(s.notice.undo, "it can be undone");
        assert!(s.notice.error.is_none());
    });
    w.run_until_parked();
    // The folded sheet includes its own transparent side margins.
    let picture = w.debug_bounds("toast-picture").unwrap();
    let sheet = w.debug_bounds("paper-sheet").unwrap();
    assert!(picture.contains(&sheet.center()));
    assert!(sheet.size.height <= picture.size.height && sheet.size.width <= picture.size.width);
    assert!(w.debug_bounds("notice-undo").is_some());
    assert!(w.debug_bounds("toast-dismiss").is_some());
    // Undo puts it back, its card naming no item: what's chosen now isn't
    // what it undid.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Undo, win, c)));
    until(w, |_| path.exists());
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.operation_message(c).as_deref(), Some("Undone"));
        assert!(s.notice.subject.is_none());
    });
    // Closed, it goes.
    w.update(|_, c| browser.update(c, |s, c| s.dismiss_notice(c)));
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).operation_message(c).is_none()));
}
#[skaera::test]
fn delete_scope_and_restore_from_trash(cx: &mut TestAppContext) {
    let fixture = tempfile::tempdir().unwrap();
    let folder = fixture.path().join("docs");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("next-z"), b"keep").unwrap();
    let path = folder.join("aa-notes");
    fs::write(&path, b"original").unwrap();
    let home = fixture.path().join("data/Trash");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(folder.clone(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.trash_home = Some(home.clone())));
    until(w, |w| w.update(|_, c| !browser.read(c).entries.is_empty()));
    w.simulate_keystrokes("ctrl-f delete escape");
    assert!(path.is_file());
    w.simulate_keystrokes("right delete");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && !path.exists())
    });
    until(w, |w| {
        w.update(|_, c| {
            browser.read(c).here().focus.as_deref() == Some(std::ffi::OsStr::new("next-z"))
        })
    });
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).operation_message(c).as_deref(),
            Some("Moved aa-notes to Trash")
        )
    });
    assert_eq!(fs::read(home.join("files/aa-notes")).unwrap(), b"original");
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::ShowTrash, win, c)));
    until(w, |w| {
        w.update(|_, c| {
            browser.read(c).here().path == home.join("files")
                && browser.read(c).here().focus.is_some()
        })
    });
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::RestoreItems(None), win, c)));
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert_eq!(fs::read(&path).unwrap(), b"original");
    w.update(|_, c| assert!(!matches!(browser.read(c).surface, Some(Surface::Notice(_)))));
}
#[skaera::test]
fn compressing_shows_the_archive_handle(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    let mut zipping = arriving(root.path(), "backup.zip", 500_000);
    zipping.zip = Some(crate::progress::Zip::Closing);
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = false;
            s.operations = vec![fake_job(1, "Compressing", vec![zipping])];
            c.notify();
        })
    });
    w.run_until_parked();
    // In the grid the archive's handle shows the progress, in place of the bar.
    let zip = w.debug_bounds("zipping").expect("the archive shows");
    let tile = w.debug_bounds("incoming-backup.zip").unwrap();
    assert!(tile.contains(&zip.center()));
}
#[skaera::test]
fn running_copy_shows_progress_and_incoming_items(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("here.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-here.txt").is_some());
    for list in [false, true] {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                s.animations = false;
                s.here_mut().list = list;
                s.operations = vec![fake_job(
                    1,
                    "Copying 2 items to here",
                    vec![
                        arriving(root.path(), "movie.mkv", 500_000),
                        arriving(root.path(), "here.txt", 0),
                    ],
                )];
                c.notify();
            })
        });
        w.run_until_parked();
        // The new item shows in place; an existing name isn't doubled, and
        // isn't shown as replaced before its copy starts.
        assert!(
            w.debug_bounds("incoming-movie.mkv").is_some(),
            "list {list}"
        );
        assert!(w.debug_bounds("incoming-here.txt").is_none());
        assert!(w.debug_bounds("entry-here.txt").is_some());
        assert!(w.debug_bounds("toast-progress").is_some());
        let text = w.update(|_, c| {
            browser.read(c).operations[0]
                .progress
                .lock()
                .unwrap()
                .detail()
        });
        assert_eq!(text, "0 of 2, 0.5 of 4.0 MB");
    }
    // Replacing: once its copy starts, the item it replaces shows the bar.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.operations[0].progress.lock().unwrap().items[1].done = 10;
            c.notify();
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("incoming-here.txt").is_some());
    // Once it lands, the placeholder goes.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            for item in &mut s.operations[0].progress.lock().unwrap().items {
                item.finished = true;
            }
            c.notify();
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("incoming-movie.mkv").is_none());
    assert!(w.debug_bounds("entry-here.txt").is_some());
}
#[skaera::test]
fn jobs_run_side_by_side_and_cancel_one_at_a_time(cx: &mut TestAppContext) {
    use std::sync::atomic::Ordering;
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.run_until_parked();
    // Two jobs start at once, each with its own cancel flag. Each reports
    // whether it was cancelled by the time it runs.
    let flags = w.update(|_, c| {
        browser.update(c, |s, c| {
            let mut flags = Vec::new();
            for title in ["First", "Second"] {
                let cancel = s.cancel.clone();
                flags.push(cancel.clone());
                s.operation(
                    title.into(),
                    move || {
                        if cancel.load(Ordering::Acquire) {
                            Err(std::io::ErrorKind::Interrupted.into())
                        } else {
                            Ok(())
                        }
                    },
                    c,
                );
            }
            assert_eq!(s.operations.len(), 2, "the second job doesn't wait");
            flags
        })
    });
    assert!(!std::sync::Arc::ptr_eq(&flags[0], &flags[1]));
    // Cancel stops only its own job.
    let first = w.update(|_, c| browser.read(c).operations[0].id);
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::CancelOperation(first), win, c)));
    assert!(flags[0].load(Ordering::Acquire));
    assert!(!flags[1].load(Ordering::Acquire));
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).operation_message(c).as_deref(),
            Some("Cancelled")
        )
    });
}

/// A long path wraps under its name in Properties, inside the dialog, and
/// leaves the name its room: it was once squeezed to a letter a line.
#[skaera::test]
fn a_long_path_in_properties_wraps_under_its_name(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let deep = root.path().join("a-folder-with-a-long-name/".repeat(5));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("sample.txt"), "x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(deep, w, c));
    until(w, |w| w.debug_bounds("entry-sample.txt").is_some());
    w.simulate_keystrokes("ctrl-a alt-enter");
    until(w, |w| w.update(|_, c| browser.read(c).details.is_some()));
    w.run_until_parked();
    let body = w.debug_bounds("properties-content").unwrap();
    let path = w.debug_bounds("property-row-Location").unwrap();
    let kind = w.debug_bounds("property-row-Kind").unwrap();
    assert!(path.left() >= body.left() && path.right() <= body.right());
    // Taller than a row of one line, for the path's lines under the name,
    // but nowhere near the name's eight letters each on a line.
    let more = path.size.height - kind.size.height;
    assert!(more > skaera::px(0.) && more < skaera::px(90.), "{more:?}");
}
/// An item that can't be copied asks what to do, over the window, and hears
/// each answer: Escape stops, and the tick goes with Skip.
#[skaera::test]
fn an_item_that_cannot_be_copied_asks_to_be_skipped(cx: &mut TestAppContext) {
    use jellyfiche_core::progress::{Answer, Problem, Shared};
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let progress = Shared::default();
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.operations.push(crate::Job {
                id: 7,
                title: "Copying 3 items".into(),
                progress: progress.clone(),
                cancel: Default::default(),
                visible: true,
                subject: None,
            });
            s.busy = true;
        })
    });
    let ask = |w: &mut skaera::VisualTestContext| {
        {
            let mut state = progress.lock().unwrap();
            state.answer = None;
            state.question = Some(Problem {
                path: root.path().join("photos/a.jpg"),
                reason: "You don’t have permission".into(),
                moving: false,
            });
        }
        until(w, |w| w.debug_bounds("skip-alike").is_some());
    };
    let answer = || progress.lock().unwrap().answer;
    ask(w);
    w.simulate_keystrokes("escape");
    assert_eq!(answer(), Some(Answer::Stop));
    // Answered, it isn't asked again before the copy hears.
    w.run_until_parked();
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
    ask(w);
    let tick = w.debug_bounds("skip-alike").unwrap().center();
    w.simulate_click(tick, Default::default());
    w.run_until_parked();
    let skip = w.debug_bounds("skip").unwrap().center();
    w.simulate_click(skip, Default::default());
    assert_eq!(answer(), Some(Answer::Skip { alike: true }));
    // The next problem is another: it starts unticked.
    ask(w);
    w.update(|_, c| assert!(!browser.read(c).skip_alike));
    // Cancelled from its card meanwhile, the question goes.
    progress.lock().unwrap().question = None;
    until(w, |w| w.update(|_, c| browser.read(c).surface.is_none()));
}
/// What was skipped is on the card at the end, which lists it and tries it
/// again.
#[skaera::test]
fn what_was_skipped_is_listed_and_tried_again(cx: &mut TestAppContext) {
    use jellyfiche_core::progress::Answer;
    let fixture = tempfile::tempdir().unwrap();
    let (folder, to) = (fixture.path().join("photos"), fixture.path().join("to"));
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir(&to).unwrap();
    fs::write(folder.join("keep.txt"), b"keep").unwrap();
    // Sockets, which can't be copied.
    for name in ["a.sock", "b.sock"] {
        drop(std::os::unix::net::UnixListener::bind(folder.join(name)).unwrap());
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(to.clone(), w, c));
    let (items, into) = ([(folder.clone(), None)], to.clone());
    let progress = w.update(|_, c| {
        browser.update(c, |s, c| {
            let title = "Copying 1 item to to".to_owned();
            let conflict = crate::operations::Conflict::Fail;
            s.operation(
                title,
                move || crate::operations::paste_files(&items, &into, false, conflict, || false),
                c,
            );
            s.operations.last().unwrap().progress.clone()
        })
    });
    // A test's window and its copy share a thread, so another answers.
    let person = std::thread::spawn(move || {
        while progress.lock().unwrap().waiting().is_none() {
            std::thread::yield_now();
        }
        progress
            .lock()
            .unwrap()
            .answer(Answer::Skip { alike: true });
    });
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    person.join().unwrap();
    assert!(to.join("photos/keep.txt").exists());
    assert!(!to.join("photos/a.sock").exists());
    w.update(|_, c| {
        let s = browser.read(c);
        let message = s.operation_message(c);
        assert_eq!(message.as_deref(), Some("2 items were skipped"));
        assert_eq!(s.notice.skipped.as_ref().unwrap().len(), 2);
    });
    // Put right, they go where they were going.
    for name in ["a.sock", "b.sock"] {
        fs::remove_file(folder.join(name)).unwrap();
        fs::write(folder.join(name), b"mended").unwrap();
    }
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::NoticeDetails, win, c)));
    until(w, |w| w.debug_bounds("retry-skipped").is_some());
    let again = w.debug_bounds("retry-skipped").unwrap().center();
    w.simulate_click(again, Default::default());
    until(w, |w| w.update(|_, c| !browser.read(c).busy));
    assert_eq!(fs::read(to.join("photos/b.sock")).unwrap(), b"mended");
}

/// Recent is shown over the folder it was opened from: from the Trash, its
/// button to empty it stays behind.
#[skaera::test]
fn recent_opened_from_the_trash_has_no_empty_trash(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("Trash");
    let item = root.path().join("discard");
    fs::write(&item, b"data").unwrap();
    use std::os::unix::fs::MetadataExt;
    let files = crate::trash::put(
        root.path(),
        std::ffi::OsStr::new("discard"),
        fs::metadata(&item).unwrap().ino(),
        &home,
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| {
        let mut browser = Browser::new(files, w, c);
        browser.trash_home = Some(home);
        browser.animations = false;
        browser
    });
    until(w, |w| w.debug_bounds("empty-trash-action").is_some());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.here_mut().recent = true;
            c.notify();
        })
    });
    w.run_until_parked();
    assert!(w.debug_bounds("empty-trash-action").is_none());
}

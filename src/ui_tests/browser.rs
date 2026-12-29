//! Browsing: navigation, clicks, reconciliation and shared test helpers.
use crate::{Browser, Cmd, Surface};
use skaera::{TestAppContext, VisualTestContext};
use std::{
    fs,
    time::{Duration, Instant},
};
/// Freezes the motion clock for this test thread; `advance` replaces sleeping
/// so animation assertions do not depend on scheduling. Dropping it restores
/// the real clock, including when an assertion fails.
pub(super) struct TestClock(Instant);
impl TestClock {
    pub(super) fn freeze() -> Self {
        let now = Instant::now();
        crate::motion::freeze_clock(Some(now));
        Self(now)
    }
    pub(super) fn advance(&mut self, ms: u64) {
        self.0 += Duration::from_millis(ms);
        crate::motion::freeze_clock(Some(self.0));
    }
}
impl Drop for TestClock {
    fn drop(&mut self) {
        crate::motion::freeze_clock(None);
    }
}
/// Resizes the window with motion off, for a test of what it comes to rest as:
/// the sidebar otherwise slides as it crosses the width it needs.
pub(super) fn resize_at_once(w: &mut VisualTestContext, width: f32, height: f32) {
    let motion = w.update(|_, c| {
        let motion = c.animations_enabled();
        c.set_animations_enabled(false);
        motion
    });
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(width), skaera::px(height)));
    w.run_until_parked();
    w.update(|_, c| c.set_animations_enabled(motion));
}
/// Writes `names` with strictly decreasing modification times, so the
/// newest-first date order is the given order. Files written back to back can
/// otherwise share or straddle a coarse kernel timestamp tick.
pub(super) fn write_ordered(dir: &std::path::Path, names: &[&str], contents: &[u8]) {
    let newest = std::time::SystemTime::now();
    for (i, name) in names.iter().enumerate() {
        let path = dir.join(name);
        fs::write(&path, contents).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(newest - Duration::from_secs(i as u64 + 1))
            .unwrap();
    }
}
/// Two clicks at `p` close enough together to count as a double click.
pub(crate) fn double_click(w: &mut VisualTestContext, p: skaera::Point<skaera::Pixels>) {
    use skaera::{MouseButton, MouseDownEvent, MouseUpEvent};
    for count in 1..=2 {
        w.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: p,
            click_count: count,
            ..Default::default()
        });
        w.simulate_event(MouseUpEvent {
            button: MouseButton::Left,
            position: p,
            click_count: count,
            ..Default::default()
        });
    }
    w.run_until_parked();
}
/// From now, records what the window is asked to do (a move, the window
/// menu) instead of doing it: Skaera's `window::record_actions`.
pub(super) fn record_window(w: &mut VisualTestContext) {
    w.update(|_, c| skaera::widgets::window::record_actions(c));
}
/// How many window moves a header has started since `record_window`.
pub(super) fn window_moves(w: &mut VisualTestContext) -> usize {
    w.update(|_, c| {
        skaera::widgets::window::recorded_actions(c)
            .into_iter()
            .filter(|action| *action == skaera::widgets::window::WindowAction::Move)
            .count()
    })
}
pub(super) fn until(
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let start = Instant::now();
    loop {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if done(cx) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "File operation did not settle"
        );
        std::thread::sleep(Duration::from_millis(5));
        // Pictures that came one after another are waited for together.
        cx.executor().advance_clock(Duration::from_millis(5));
    }
}
#[skaera::test]
fn startup_viewport_probe(cx: &mut TestAppContext) {
    let Some(root) = std::env::var_os("JELLYFICHE_STARTUP_FIXTURE") else {
        return;
    };
    let path = std::path::PathBuf::from(root);
    let start = Instant::now();
    let initial = crate::jobs::InitialScan::start(&path);
    let scheduled = start.elapsed();
    let (browser, w) = cx.add_window_view(|w, c| Browser::with_scan(path, initial, w, c));
    loop {
        w.run_until_parked();
        if w.debug_bounds("entry-photo-0000.txt").is_some() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::yield_now();
    }
    let ready = start.elapsed();
    w.simulate_keystrokes("home right");
    w.update(|_, c| assert!(browser.read(c).here().focus.is_some()));
    println!(
        "startup-probe,{},{}",
        scheduled.as_micros(),
        ready.as_micros()
    );
}
#[skaera::test]
fn a_clash_found_late_waits_for_the_dialog_that_is_open(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("note.txt"), b"old").unwrap();
    fs::write(root.path().join("note.txt"), b"new").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dest.clone(), w, c));
    until(w, |w| w.debug_bounds("entry-note.txt").is_some());
    let files = crate::file_clipboard::Files {
        items: vec![(root.path().join("note.txt"), None)],
        cut: false,
    };
    w.update(|win, c| {
        c.write_to_clipboard(files.clipboard().unwrap());
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Paste, win, c);
            // Before it's known what clashes, another dialog is opened.
            s.dispatch(Cmd::NewFolder, win, c);
            assert!(s.any_busy(c), "the window doesn't close over it");
        })
    });
    until(w, |w| w.update(|_, c| !browser.read(c).clashes.is_empty()));
    w.run_until_parked();
    w.update(|_, c| {
        assert!(matches!(browser.read(c).surface, Some(Surface::NewFolder)));
    });
    // It's asked once that's closed.
    w.simulate_keystrokes("escape");
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Conflict(..))))
    });
}
#[skaera::test]
fn a_setting_switched_back_at_once_stays_switched_back(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("settings");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    // Both before the first is known to be saved.
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(path.clone());
            s.dispatch(Cmd::SetDoubleClick(true), win, c);
            s.dispatch(Cmd::SetDoubleClick(false), win, c);
        })
    });
    w.run_until_parked();
    assert!(!crate::preferences::load(&path).unwrap().double_click);
    w.update(|_, c| assert!(!browser.read(c).preferences.double_click));
}
#[skaera::test]
fn settings_keep_the_windows_size_and_are_saved_again_after_a_failure(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let kept = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    let folder = kept.path().join("folder");
    let path = folder.join("settings");
    // Nothing can be saved where a file is in the way.
    fs::write(&folder, b"").unwrap();
    let change = |w: &mut VisualTestContext, cmd: Cmd| {
        w.update(|win, c| browser.update(c, |s, c| s.dispatch(cmd, win, c)))
    };
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.settings_path = Some(path.clone());
            s.preferences.window_size = Some((900, 700));
        })
    });
    change(w, Cmd::SetDoubleClick(true));
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Notice(_))))
    });
    w.simulate_keystrokes("escape");
    fs::remove_file(&folder).unwrap();
    change(w, Cmd::ToggleExtensions);
    until(w, |_| path.exists());
    until(w, |w| {
        w.update(|_, c| {
            browser
                .read(c)
                .saved_preferences
                .lock()
                .unwrap()
                .double_click
        })
    });
    let saved = crate::preferences::load(&path).unwrap();
    assert_eq!(saved.window_size, Some((900, 700)));
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.preferences.double_click);
        assert_eq!(s.preferences.window_size, Some((900, 700)));
    });
}
#[skaera::test]
fn pasting_onto_an_existing_name_asks_first(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("note.txt"), b"old").unwrap();
    fs::write(dest.join("other.txt"), b"other").unwrap();
    fs::write(root.path().join("note.txt"), b"new").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dest.clone(), w, c));
    until(w, |w| w.debug_bounds("directory-content").is_some());
    let files = crate::file_clipboard::Files {
        items: vec![(root.path().join("note.txt"), None)],
        cut: false,
    };
    w.update(|_, c| c.write_to_clipboard(files.clipboard().unwrap()));
    w.simulate_keystrokes("ctrl-v");
    until(w, |w| w.debug_bounds("conflict-keep").is_some());
    // Nothing is copied until a choice is made; one clashing item offers no Skip.
    w.update(|_, c| match &browser.read(c).surface {
        Some(Surface::Conflict(_, names)) => {
            assert_eq!(&names[..], [std::ffi::OsString::from("note.txt")]);
        }
        _ => panic!("expected the name clash prompt"),
    });
    assert!(!dest.join("note (2).txt").exists());
    // The alert sets the two files side by side and offers Keep Both and
    // Replace (Skaera's `AlertDialog`).
    {
        use skaera::accesskit::Role;
        let nodes = w.a11y_tree();
        let named = |role: Role, start: &str| {
            nodes
                .iter()
                .any(|n| n.role() == role && n.label().is_some_and(|l| l.starts_with(start)))
        };
        assert!(named(Role::AlertDialog, "Item already exists"));
        assert!(named(Role::Group, "Already there, 3 bytes"));
        assert!(named(Role::Group, "Coming in"));
        assert!(named(Role::Button, "Keep both") && named(Role::Button, "Replace"));
        assert!(!named(Role::Button, "Skip"));
    }
    let keep = w.debug_bounds("conflict-keep").unwrap().center();
    w.simulate_click(keep, Default::default());
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && dest.join("note (2).txt").is_file())
    });
    assert_eq!(fs::read(dest.join("note.txt")).unwrap(), b"old");
    assert_eq!(fs::read(dest.join("note (2).txt")).unwrap(), b"new");
    // Pasting something without a clash goes straight through.
    fs::write(root.path().join("fresh.txt"), b"fresh").unwrap();
    let files = crate::file_clipboard::Files {
        items: vec![(root.path().join("fresh.txt"), None)],
        cut: false,
    };
    w.update(|_, c| c.write_to_clipboard(files.clipboard().unwrap()));
    w.simulate_keystrokes("ctrl-v");
    until(w, |w| {
        w.update(|_, c| !browser.read(c).busy && dest.join("fresh.txt").is_file())
    });
    w.update(|_, c| assert!(browser.read(c).surface.is_none()));
}
#[skaera::test]
fn file_clicks_survive_refresh_and_distinguish_rapid_targets(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent, MouseUpEvent};
    let root = tempfile::tempdir().unwrap();
    write_ordered(root.path(), &["one.txt", "two.txt"], &[]);
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-two.txt").is_some());
    for (name, count) in [("one.txt", 1), ("two.txt", 2), ("two.txt", 3)] {
        let position = w
            .debug_bounds(if name == "one.txt" {
                "entry-one.txt"
            } else {
                "entry-two.txt"
            })
            .unwrap()
            .center();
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
    }
    w.update(|_, c| assert_eq!(browser.read(c).test_launches.as_ref().unwrap().len(), 2));
    let position = w.debug_bounds("entry-one.txt").unwrap().center();
    w.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    w.update(|_, c| browser.update(c, |s, _| s.reconcile(false)));
    until(w, |w| w.update(|_, c| !browser.read(c).reconciling));
    w.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    w.update(|_, c| assert_eq!(browser.read(c).test_launches.as_ref().unwrap().len(), 3));
}
#[skaera::test]
fn rapid_toolbar_sequence_toggles_overflow(cx: &mut TestAppContext) {
    use skaera::{MouseButton, MouseDownEvent, MouseUpEvent};
    let fixture = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(fixture.path().to_owned(), w, c));
    w.run_until_parked();
    let pos = w.debug_bounds("actions").unwrap().center();
    for count in 1..=6 {
        w.simulate_event(MouseDownEvent {
            position: pos,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        w.simulate_event(MouseUpEvent {
            position: pos,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        w.run_until_parked();
        w.update(|_, c| assert_eq!(browser.read(c).menu_shown().is_some(), count % 2 == 1));
    }
}
#[skaera::test]
fn reconciliation_stages_removal_then_reflows_and_fades_additions(cx: &mut TestAppContext) {
    use crate::ResultMsg;
    let dir = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
        fs::write(dir.path().join(name), b"x").unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(dir.path().to_owned(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.animations = true;
            let remaining = s
                .entries
                .iter()
                .filter(|e| e.name != "b")
                .cloned()
                .collect::<Vec<_>>();
            s.reconciling = true;
            s.receive(s.epoch, ResultMsg::Done(Ok(remaining.clone())), c);
            assert_eq!(s.entries.len(), 3, "keep removed item until fade finishes");
            assert!(
                s.removing
                    .as_ref()
                    .unwrap()
                    .3
                    .contains(std::ffi::OsStr::new("b"))
            );
            let (epoch, entries, _, _) = s.removing.take().unwrap();
            s.skip_remove_once = true;
            s.receive(epoch, ResultMsg::Done(Ok(entries)), c);
            assert_eq!(s.entries.len(), 2);
            assert_eq!(
                s.reflow.as_ref().unwrap().positions[std::ffi::OsStr::new("c")].1,
                2
            );
            let mut added = remaining;
            let mut new_entry = added[0].clone();
            new_entry.name = "new".into();
            added.push(new_entry);
            s.reconciling = true;
            s.receive(s.epoch, ResultMsg::Done(Ok(added)), c);
            assert!(
                !s.reflow
                    .as_ref()
                    .unwrap()
                    .positions
                    .contains_key(std::ffi::OsStr::new("new"))
            );
            s.animations = false;
            s.reflow = None;
            s.reconciling = true;
            s.receive(s.epoch, ResultMsg::Done(Ok(Vec::new())), c);
            assert!(s.entries.is_empty());
            assert!(s.removing.is_none() && s.reflow.is_none());
        })
    });
}
#[skaera::test]
fn mouse_history_and_file_activation(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, NavigationDirection, point, px};
    let fixture = tempfile::tempdir().unwrap();
    let parent = fixture.path().to_owned();
    let child = parent.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join("notes.txt"), b"hello").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(parent.clone(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-child").is_some());
    let folder = w.debug_bounds("entry-child").unwrap().center();
    w.simulate_click(folder, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(s.here().path, child);
    });
    until(w, |w| w.debug_bounds("entry-notes.txt").is_some());
    let p = w.debug_bounds("entry-notes.txt").unwrap().center();
    w.simulate_click(p, Modifiers::default());
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.surface.is_none());
        assert_eq!(
            s.test_launches.as_deref().unwrap(),
            &[(child.join("notes.txt"), false)]
        );
    });
    // Opening it by click doesn't highlight it.
    w.update(|_, c| assert!(browser.read(c).here().selected.is_empty()));
    w.simulate_click(
        p,
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    w.simulate_keystrokes("alt-enter");
    let side = |w: &mut VisualTestContext, dir| {
        let b = MouseButton::Navigate(dir);
        let pos = point(px(200.), px(200.));
        w.simulate_mouse_down(pos, b, Modifiers::default());
        w.simulate_mouse_up(pos, b, Modifiers::default());
    };
    side(w, NavigationDirection::Back);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(matches!(s.surface, Some(Surface::Inspect(_))));
        assert_eq!(s.here().path, child);
        assert_eq!(s.here().selected.len(), 1);
    });
    w.simulate_keystrokes("escape enter");
    w.update(|_, c| assert_eq!(browser.read(c).test_launches.as_ref().unwrap().len(), 2));
    side(w, NavigationDirection::Back);
    w.update(|_, c| {
        assert_eq!(browser.read(c).here().path, parent);
    });
    side(w, NavigationDirection::Forward);
    w.update(|_, c| {
        assert_eq!(browser.read(c).here().path, child);
    });
    // The mouse's back button, with the menu open, only closes it; the
    // menu closes at once, as GNOME's do.
    w.update(|win, c| browser.update(c, |s, c| s.dispatch(Cmd::Menu, win, c)));
    w.run_until_parked();
    side(w, NavigationDirection::Back);
    w.simulate_keystrokes("escape");
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.surface.is_none());
        assert!(s.menu_shown().is_none());
        assert_eq!(s.here().path, child);
    });
}
#[skaera::test]
fn hidden_files_persist_and_feed_the_first_scan_of_a_new_session(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".secret"), b"x").unwrap();
    let config = tempfile::tempdir().unwrap();
    let path = config.path().join("preferences");
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.settings_path = Some(path.clone());
            s.dispatch(Cmd::Hidden, w, c);
        })
    });
    until(w, |w| w.debug_bounds("entry-.secret").is_some());
    let prefs = crate::preferences::load(&path).unwrap();
    assert!(prefs.show_hidden);
    let initial = crate::jobs::InitialScan::configured(
        root.path(),
        prefs.for_directory(root.path()),
        prefs.show_hidden,
    );
    let (next, next_window) = cx.add_window_view(|w, c| {
        let mut s = Browser::with_scan(root.path().into(), initial, w, c);
        s.settings_path = Some(path.clone());
        s.preferences = prefs.clone();
        s.set_saved_preferences(prefs);
        s
    });
    until(next_window, |w| w.debug_bounds("entry-.secret").is_some());
    next_window.update(|_, c| assert!(next.read(c).here().hidden));
    next_window.update(|w, c| next.update(c, |s, c| s.dispatch(Cmd::Hidden, w, c)));
    assert!(!crate::preferences::load(&path).unwrap().show_hidden);
}
/// The rows of the menu that's open.
pub(super) fn menu_rows(browser: &Browser) -> Vec<(crate::design::ChoiceLabel, Cmd)> {
    let menu = browser.menu_shown().expect("a menu is open");
    menu.rows.clone()
}
/// What the open menu offers, by name.
pub(super) fn menu_choices(browser: &Browser) -> Vec<(String, Cmd)> {
    menu_rows(browser)
        .into_iter()
        .map(|(label, cmd)| (label.name, cmd))
        .collect()
}
/// Whether a menu of an item, or of the folder, is open: whose, and how many
/// items it's for.
pub(super) fn context_of(browser: &Browser) -> Option<(Option<String>, usize)> {
    match &browser.menu_shown()?.of {
        crate::MenuOf::Context(item, targets) => Some((
            item.as_ref().map(|e| e.name.to_string_lossy().into_owned()),
            targets.len(),
        )),
        _ => None,
    }
}
/// Presses the open menu's row called `name`.
pub(super) fn choose(browser: &skaera::Entity<Browser>, w: &mut VisualTestContext, name: &str) {
    let rows = w.update(|_, c| menu_choices(browser.read(c)));
    let at = rows.iter().position(|(row, _)| row == name);
    let at = at.unwrap_or_else(|| panic!("the menu offers no {name}"));
    let row: &'static str = format!("menu-choice-{at}").leak();
    let bounds = w.debug_bounds(row).expect("the row is drawn");
    w.simulate_mouse_move(bounds.center(), None, Default::default());
    w.simulate_click(bounds.center(), Default::default());
    w.run_until_parked();
}
#[skaera::test]
fn double_click_to_open_selects_on_one_click(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
    let root = tempfile::tempdir().unwrap();
    let prefs = tempfile::tempdir().unwrap();
    fs::write(root.path().join("notes.txt"), b"hello").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.test_launches = Some(vec![]);
            s.settings_path = Some(prefs.path().join("settings"));
            s.dispatch(Cmd::SetDoubleClick(true), win, c);
        })
    });
    assert!(
        fs::read_to_string(prefs.path().join("settings"))
            .unwrap()
            .contains("\ndouble_click=true\n")
    );
    until(w, |w| w.debug_bounds("entry-notes.txt").is_some());
    let p = w.debug_bounds("entry-notes.txt").unwrap().center();
    w.simulate_mouse_move(p, None, Modifiers::default());
    w.run_until_parked();
    let click = |w: &mut VisualTestContext, count| {
        w.simulate_event(MouseDownEvent {
            position: p,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: count,
            first_mouse: false,
        });
        w.simulate_event(MouseUpEvent {
            position: p,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: count,
        });
        w.run_until_parked();
    };
    // One click selects it without opening it.
    click(w, 1);
    w.update(|_, c| {
        let s = browser.read(c);
        assert!(s.test_launches.as_deref().unwrap().is_empty());
        assert!(
            s.here()
                .selected
                .contains_key(std::ffi::OsStr::new("notes.txt"))
        );
    });
    // The second click of a double click opens it.
    click(w, 2);
    w.update(|_, c| {
        assert_eq!(
            browser.read(c).test_launches.as_deref().unwrap(),
            &[(root.path().join("notes.txt"), false)]
        );
    });
}
pub(super) fn fake_job(id: u64, title: &str, items: Vec<crate::progress::Item>) -> crate::Job {
    let progress = crate::progress::Shared::default();
    progress.lock().unwrap().items = items;
    crate::Job {
        subject: None,
        id,
        title: title.into(),
        progress,
        cancel: Default::default(),
        visible: true,
    }
}
pub(super) fn arriving(dir: &std::path::Path, name: &str, done: u64) -> crate::progress::Item {
    crate::progress::Item {
        dir: dir.into(),
        name: name.into(),
        directory: false,
        total: 2_000_000,
        done,
        finished: false,
        zip: None,
    }
}
#[skaera::test]
fn a_quick_click_opens_a_file_at_once_while_its_tap_plays(cx: &mut TestAppContext) {
    use skaera::{Modifiers, MouseButton};
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("photo.png"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.test_launches = Some(vec![])));
    until(w, |w| w.debug_bounds("entry-photo.png").is_some());
    let at = w.debug_bounds("entry-photo.png").unwrap().center();
    w.simulate_mouse_move(at, None, Modifiers::default());
    w.run_until_parked();
    w.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    // The file opens straight away, and its tap is still pressing in.
    w.update(|_, c| {
        let s = browser.read(c);
        assert_eq!(
            s.test_launches.as_deref().unwrap(),
            &[(root.path().join("photo.png"), false)]
        );
        assert!(s.file_press.as_ref().is_some_and(|p| {
            let (_, animating, finished) = p.sample();
            p.tapped() && animating && !finished
        }));
    });
}

/// The file selected or under the keyboard is named in full, with its size, at
/// the page's foot; a folder, with how much is in it. The pointer names
/// nothing.
#[skaera::test]
fn the_chosen_file_is_said_with_its_size(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("beach.jpg.bin"), vec![0; 131_700]).unwrap();
    fs::create_dir(root.path().join("album")).unwrap();
    for name in ["one", "two"] {
        fs::write(root.path().join("album").join(name), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-album").is_some());
    let rest = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.executor()
            .advance_clock(skaera::widgets::feedback::tooltip::DELAY * 2);
        w.run_until_parked();
    };
    let says = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            browser.update(c, |s, _| {
                let entry = s.told_entry()?;
                Some((entry.name.clone(), s.cell_texts(&entry).0))
            })
        })
    };
    // The pointer resting on one says nothing.
    let file = w.debug_bounds("entry-beach.jpg.bin").unwrap().center();
    w.simulate_mouse_move(file, None, skaera::Modifiers::default());
    rest(w);
    assert!(w.debug_bounds("item-status").is_none());
    // Selecting it does.
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let name = std::ffi::OsString::from("beach.jpg.bin");
            let entry = s.entries.iter().find(|e| e.name == name).cloned().unwrap();
            s.here_mut().selected.insert(entry.name, entry.inode);
            c.notify();
        })
    });
    rest(w);
    let pill = w.debug_bounds("item-status").expect("the pill");
    let page = w.debug_bounds("page-view").unwrap();
    assert!(page.contains(&pill.center()) && pill.center().x > page.center().x);
    assert_eq!(says(w), Some(("beach.jpg.bin".into(), "131.7 kB".into())));
    // So does the keyboard, on another.
    w.simulate_keystrokes("end");
    w.simulate_keystrokes("home");
    until(w, |w| says(w) == Some(("album".into(), "2 items".into())));
}
/// On a phone, a toast and the pill saying what's selected are both just over the
/// floating tabs.
#[skaera::test]
fn whats_at_a_phones_foot_is_just_over_the_tabs(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let handle = w.cx.windows()[0];
    w.cx.simulate_window_resize(handle, skaera::size(skaera::px(390.), skaera::px(800.)));
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.at_start = false;
            s.animations = false;
            s.dispatch(Cmd::Go(s.here().path.clone()), win, c)
        })
    });
    until(w, |w| w.debug_bounds("entry-a.txt").is_some());
    let over = |w: &mut VisualTestContext, what: &'static str| {
        let tabs = w.debug_bounds("tab-bar").unwrap();
        let at = w.debug_bounds(what)?;
        Some(f32::from(tabs.top() - at.bottom()))
    };
    let close =
        |gap: Option<f32>| gap.is_some_and(|gap| (gap - crate::design::SPACE_S).abs() <= 1.);
    w.simulate_keystrokes("right");
    until(w, |w| w.debug_bounds("item-status").is_some());
    w.run_until_parked();
    let gap = over(w, "item-status");
    assert!(close(gap), "the pill: {gap:?}");
    let (tabs, pill) = (w.debug_bounds("tab-bar"), w.debug_bounds("item-status"));
    let past = f32::from(pill.unwrap().right() - tabs.unwrap().right());
    assert!(past.abs() <= 1., "level with the tabs' end: {past}");
    w.update(|_, c| {
        browser.update(c, |s, c| {
            let toast = skaera::widgets::Toast::new("Moved a.txt to Trash");
            s.toasts.update(c, |toasts, c| toasts.push(toast, c))
        })
    });
    until(w, |w| w.debug_bounds("toast").is_some());
    w.run_until_parked();
    let gap = over(w, "toast");
    assert!(close(gap), "the toast: {gap:?}");
    // Its buttons are where the pill was, which comes back after it.
    until(w, |w| w.debug_bounds("item-status").is_none());
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.toasts.update(c, |toasts, c| {
                let id = toasts.current().unwrap().0;
                toasts.dismiss(id, c)
            })
        })
    });
    until(w, |w| w.debug_bounds("item-status").is_some());
}
/// Files scrolling under a still pointer: it's always the one there now
/// that's lit and spoken of, never one that has gone.
#[skaera::test]
fn whats_under_a_still_pointer_follows_the_scroll(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for i in 0..200 {
        fs::write(root.path().join(format!("f-{i:03}")), []).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.debug_bounds("entry-f-000").is_some());
    let at = w.debug_bounds("entry-f-000").unwrap().center();
    w.simulate_mouse_move(at, None, skaera::Modifiers::default());
    w.run_until_parked();
    let hovered = |w: &mut VisualTestContext| w.update(|_, c| browser.read(c).hovered.clone());
    assert_eq!(hovered(w), Some("f-000".into()));
    for to in [-300., -1500., -1540., 0.] {
        w.update(|_, c| {
            browser.update(c, |s, c| {
                let scroll = s.here().scroll.0.borrow().base_handle.clone();
                scroll.set_offset(skaera::point(skaera::px(0.), skaera::px(to)));
                c.notify();
            })
        });
        w.run_until_parked();
        let there = (0..200).map(|i| format!("f-{i:03}")).find(|name| {
            let selector: &'static str = format!("entry-{name}").leak();
            w.debug_bounds(selector).is_some_and(|b| b.contains(&at))
        });
        assert_eq!(hovered(w), there.map(Into::into), "scrolled to {to}");
    }
}

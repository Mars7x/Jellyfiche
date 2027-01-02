//! The picker driven in test windows, from an app's request to its answer.
use super::{
    Drives, Picker, Setup,
    found::Place,
    request::{Answer, Ask, Choice, Filter, Kind, Pattern},
    service::{Asked, Reply},
    types::Types,
};
use crate::places;
use async_channel::{Receiver, Sender};
use jellyfiche_core::usual;
use skaera::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

#[track_caller]
fn until(w: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let start = Instant::now();
    loop {
        w.update(|window, _| window.refresh());
        w.run_until_parked();
        if done(w) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "The picker did not settle"
        );
        std::thread::sleep(Duration::from_millis(5));
        w.executor().advance_clock(Duration::from_millis(5));
    }
}

/// A home folder: two files opened lately, `b.png` the last; `Pictures`,
/// with a folder in it; and `Downloads`.
struct Home(tempfile::TempDir);
impl Home {
    fn new() -> Self {
        let home = Home(tempfile::tempdir().unwrap());
        for folder in ["Pictures/Trips", "Downloads", "Documents"] {
            fs::create_dir_all(home.at(folder)).unwrap();
        }
        for file in [
            "Documents/a.txt",
            "Pictures/b.png",
            "Pictures/c.txt",
            "Pictures/Trips/d.png",
        ] {
            fs::write(home.at(file), b"x").unwrap();
        }
        let mut xbel = String::from("<?xml version=\"1.0\"?>\n<xbel version=\"1.0\">\n");
        for (hour, file) in ["Documents/a.txt", "Pictures/b.png"].iter().enumerate() {
            let uri = url::Url::from_file_path(home.at(file)).unwrap();
            let t = format!("2026-12-20T1{hour}:00:00Z");
            xbel.push_str(&format!(
                "<bookmark href=\"{uri}\" added=\"{t}\" modified=\"{t}\" visited=\"{t}\"/>\n"
            ));
        }
        xbel.push_str("</xbel>\n");
        fs::write(home.at("recent.xbel"), xbel).unwrap();
        home
    }
    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }
    fn setup(&self) -> Setup {
        let place = |name: &str, icon, standard| places::Place {
            name: name.into(),
            bookmark: false,
            icon,
            path: self.at(name),
            standard: Some(standard),
        };
        Setup {
            home: self.0.path().to_owned(),
            places: vec![
                place("Documents", "file-text", 1),
                place("Downloads", "download", 2),
                place("Pictures", "image", 3),
            ],
            memory: Some(self.at("state/picker")),
            usual: None,
            suggested: None,
            histories: vec![self.at("recent.xbel")],
            downloads: Some(self.at("Downloads")),
            preferences: Default::default(),
            types: Arc::new(Types::default()),
            recent: true,
            start: Place::Recent,
            lately: vec![self.at("Pictures"), self.at("Documents")],
        }
    }
}

fn ask(kind: Kind) -> Ask {
    Ask {
        app: "test".into(),
        kind,
        parent: None,
        title: "Open".into(),
        accept: "Open".into(),
        filters: Vec::new(),
        filter: 0,
        choices: Vec::new(),
        folder: None,
    }
}
fn open(several: bool, folders: bool) -> Ask {
    ask(Kind::Open { several, folders })
}
fn globs(name: &str, glob: &str) -> Filter {
    Filter {
        name: name.into(),
        patterns: vec![Pattern::Glob(glob.into())],
    }
}

struct Asking {
    picker: Entity<Picker>,
    answer: Receiver<Option<Answer>>,
    withdraw: Sender<()>,
}
impl Asking {
    #[track_caller]
    fn answered(&self, w: &mut VisualTestContext) -> Option<Answer> {
        let start = Instant::now();
        loop {
            w.run_until_parked();
            if let Ok(answer) = self.answer.try_recv() {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "No answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn waiting(&self) -> bool {
        self.answer.try_recv().is_err()
    }
}

fn start<'a>(
    cx: &'a mut TestAppContext,
    home: &Home,
    ask: Ask,
) -> (Asking, &'a mut VisualTestContext) {
    start_as(cx, home.setup(), ask)
}
fn start_as(
    cx: &mut TestAppContext,
    mut setup: Setup,
    ask: Ask,
) -> (Asking, &mut VisualTestContext) {
    setup.settle(&ask);
    let (reply, answer) = Reply::new();
    let (withdraw, withdrawn) = async_channel::bounded(1);
    let asked = Asked {
        ask,
        reply,
        withdrawn,
    };
    cx.update(crate::design::sync_style);
    let (picker, w) = cx.add_window_view(|window, cx| Picker::new(asked, setup, window, cx));
    w.simulate_resize(size(px(900.), px(620.)));
    let asking = Asking {
        picker,
        answer,
        withdraw,
    };
    (asking, w)
}
fn shows(w: &mut VisualTestContext, name: &str) -> bool {
    w.debug_bounds(name.to_owned().leak()).is_some()
}
#[track_caller]
fn click(w: &mut VisualTestContext, name: &str) {
    until(w, |w| shows(w, name));
    let at = w.debug_bounds(name.to_owned().leak()).unwrap().center();
    w.simulate_click(at, Modifiers::default());
}

#[skaera::test]
fn it_opens_on_recent_and_gives_the_file_chosen(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    w.update(|_, cx| {
        let s = asking.picker.read(cx);
        assert_eq!(s.place, Place::Recent);
        let names: Vec<_> = s
            .entries
            .iter()
            .map(|e| Path::new(&e.name).file_name().unwrap())
            .collect();
        assert_eq!(names, ["b.png", "a.txt"], "newest first");
    });
    assert!(!shows(w, "accept"), "nothing to finish with yet");
    click(w, "file-a.txt");
    until(w, |w| shows(w, "accept"));
    assert!(asking.waiting());
    click(w, "accept");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Documents/a.txt")]
    );
}

#[skaera::test]
fn a_second_click_finishes_and_a_folder_opens(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    click(w, "place-Pictures");
    click(w, "file-Trips");
    until(w, |w| shows(w, "file-d.png"));
    // Home, Pictures, Trips.
    assert!(shows(w, "path-2") && !shows(w, "path-3"));
    click(w, "back");
    until(w, |w| shows(w, "file-c.txt") && !shows(w, "path-2"));
    click(w, "forward");
    until(w, |w| shows(w, "file-d.png"));
    // Out by the path, the folder on it a page to come back to.
    click(w, "path-1");
    until(w, |w| shows(w, "file-c.txt"));
    click(w, "back");
    until(w, |w| shows(w, "file-d.png"));
    click(w, "back");
    until(w, |w| shows(w, "file-c.txt"));
    let at = w.debug_bounds("file-c.txt").unwrap().center();
    crate::ui_tests::browser::double_click(w, at);
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Pictures/c.txt")]
    );
}

#[skaera::test]
fn several_are_ticked_across_folders(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(true, false));
    click(w, "file-a.txt");
    click(w, "place-Pictures");
    click(w, "file-c.txt");
    // Ticked and let go of again.
    click(w, "file-b.png");
    std::thread::sleep(super::DOUBLE_CLICK);
    click(w, "file-b.png");
    until(w, |w| shows(w, "stack-2"));
    click(w, "accept");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Documents/a.txt"), home.at("Pictures/c.txt")]
    );
}

#[skaera::test]
fn the_keyboard_alone_picks_a_file(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    w.simulate_keystrokes("right right");
    until(w, |w| shows(w, "accept"));
    w.simulate_keystrokes("enter");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Documents/a.txt")]
    );
}

fn go(asking: &Asking, w: &mut VisualTestContext, folder: &Path) {
    asking.picker.update_in(w, |picker, window, cx| {
        picker.go_to_place(Place::Folder(folder.to_owned()), window, cx)
    });
}
/// The name of the item the keyboard is on.
fn on(asking: &Asking, w: &mut VisualTestContext) -> Option<PathBuf> {
    w.run_until_parked();
    w.update(|_, cx| {
        let picker = asking.picker.read(cx);
        let entry = picker.entries.get(picker.cursor?)?;
        Some(PathBuf::from(&entry.name))
    })
}

#[skaera::test]
fn the_keyboard_keeps_its_place_between_folders(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(true, false));
    go(&asking, w, home.0.path());
    until(w, |w| shows(w, "file-Pictures"));
    w.simulate_keystrokes("right right right");
    assert_eq!(on(&asking, w), Some(home.at("Pictures")));
    // Into a folder, it's on the first item; out again, on the folder.
    w.simulate_keystrokes("enter");
    until(w, |w| shows(w, "file-Trips"));
    assert_eq!(on(&asking, w), Some(home.at("Pictures/Trips")));
    w.simulate_keystrokes("backspace");
    until(w, |w| shows(w, "file-Pictures"));
    assert_eq!(on(&asking, w), Some(home.at("Pictures")));
    // And up from a folder come to some other way.
    w.simulate_keystrokes("enter");
    until(w, |w| shows(w, "file-Trips"));
    w.simulate_keystrokes("alt-up");
    until(w, |w| shows(w, "file-Pictures"));
    assert_eq!(on(&asking, w), Some(home.at("Pictures")));
}

/// Twenty files in Downloads, opened there.
fn start_on_many<'a>(
    cx: &'a mut TestAppContext,
    home: &Home,
) -> (Asking, &'a mut VisualTestContext) {
    for n in 0..20 {
        fs::write(home.at(&format!("Downloads/{n:02}.png")), b"x").unwrap();
    }
    let (asking, w) = start(cx, home, open(true, false));
    go(&asking, w, &home.at("Downloads"));
    until(w, |w| shows(w, "file-00.png"));
    (asking, w)
}

#[skaera::test]
fn left_leaves_the_files_from_any_row(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start_on_many(cx, &home);
    w.simulate_keystrokes("right down");
    let in_files =
        |w: &mut VisualTestContext| w.update(|w, cx| asking.picker.read(cx).focus.is_focused(w));
    assert!(in_files(w));
    w.simulate_keystrokes("left");
    assert!(!in_files(w), "to the places, not the row above");
    w.simulate_keystrokes("right");
    assert!(in_files(w), "back to the files");
    // The last item is as far as Right goes.
    w.simulate_keystrokes("end right");
    assert!(in_files(w));
    assert_eq!(on(&asking, w), Some(home.at("Downloads/19.png")));
}

#[skaera::test]
fn the_keyboards_item_stays_clear_of_the_card(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start_on_many(cx, &home);
    w.simulate_keystrokes("right space");
    until(w, |w| shows(w, "accept"));
    for _ in 0..3 {
        w.simulate_keystrokes("down");
        w.cx.executor().advance_clock(Duration::from_secs(1));
        until(w, |w| {
            let name = on(&asking, w).unwrap();
            let name = name.file_name().unwrap().to_str().unwrap().to_owned();
            let item = w.debug_bounds(Box::leak(format!("file-{name}").into_boxed_str()));
            let button = w.debug_bounds("accept").unwrap();
            item.is_some_and(|item| item.bottom() <= button.top())
        });
    }
}

#[skaera::test]
fn shift_chooses_from_the_keyboards_item_and_back(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start_on_many(cx, &home);
    let chosen = |w: &mut VisualTestContext| -> Vec<String> {
        w.run_until_parked();
        w.update(|_, cx| {
            let paths = asking.picker.read(cx).chosen.iter();
            paths
                .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
                .collect()
        })
    };
    w.simulate_keystrokes("right space right right right");
    assert_eq!(chosen(w), ["00"]);
    w.simulate_keystrokes("shift-right shift-right");
    assert_eq!(chosen(w), ["00", "03", "04", "05"]);
    w.simulate_keystrokes("shift-left");
    assert_eq!(chosen(w), ["00", "03", "04"]);
}

#[skaera::test]
fn the_keyboard_goes_between_a_search_and_its_results(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start_on_many(cx, &home);
    w.simulate_keystrokes("right");
    w.simulate_input("1");
    until(w, |w| shows(w, "file-11.png") && !shows(w, "file-00.png"));
    let state = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|w, cx| {
            let picker = asking.picker.read(cx);
            (picker.focus.is_focused(w), picker.query(cx))
        })
    };
    w.simulate_keystrokes("down");
    assert_eq!(state(w), (true, "1".into()));
    assert!(on(&asking, w).is_some());
    // What's typed there goes on with the search.
    w.simulate_input("2");
    until(w, |w| shows(w, "file-12.png") && !shows(w, "file-11.png"));
    assert_eq!(state(w), (false, "12".into()));
    w.simulate_keystrokes("down backspace");
    assert_eq!(state(w), (false, "1".into()));
    until(w, |w| shows(w, "file-11.png"));
    // Escape goes back to the field, then out.
    w.simulate_keystrokes("down escape");
    assert_eq!(state(w), (false, "1".into()));
    w.simulate_keystrokes("escape escape");
    until(w, |w| shows(w, "file-00.png"));
    assert!(asking.waiting());
}

#[skaera::test]
fn the_focus_ring_hides_once_the_keys_rest(cx: &mut TestAppContext) {
    let home = Home::new();
    let (_asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    let hidden = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|w, _| !w.focus_visible())
    };
    w.simulate_keystrokes("right");
    assert!(!hidden(w));
    w.cx.executor().advance_clock(Duration::from_millis(3001));
    assert!(hidden(w));
    w.simulate_keystrokes("right");
    assert!(!hidden(w));
}

#[skaera::test]
fn typing_searches_and_escape_steps_back_out(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    // In Recent, all of home.
    w.simulate_keystrokes("d");
    until(w, |w| shows(w, "file-d.png") && !shows(w, "file-b.png"));
    w.simulate_keystrokes("escape escape");
    until(w, |w| shows(w, "file-b.png"));
    // Opened by its keys, it takes what's typed next.
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    w.simulate_input("d.p");
    until(w, |w| shows(w, "file-d.png") && !shows(w, "file-b.png"));
    w.update(|_, cx| assert_eq!(asking.picker.read(cx).query(cx), "d.p"));
    w.simulate_keystrokes("escape escape");
    until(w, |w| shows(w, "file-b.png"));
    assert!(asking.waiting());
    w.simulate_keystrokes("escape");
    assert_eq!(asking.answered(w), None, "cancelled");
}

#[skaera::test]
fn a_shortcut_closes_the_sort_menu(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    let picker = asking.picker.clone();
    picker.update(w, |picker, cx| {
        picker.sorting = true;
        cx.notify();
    });
    w.run_until_parked();
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    assert!(!picker.read_with(w, |picker, _| picker.sorting));
    // The search has the keyboard, not the button the menu was from.
    w.simulate_input("d.p");
    until(w, |w| shows(w, "file-d.png") && !shows(w, "file-b.png"));
    w.update(|_, cx| assert_eq!(picker.read(cx).query(cx), "d.p"));
}

#[skaera::test]
fn what_a_search_found_is_given_by_its_whole_path(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    w.simulate_keystrokes("d");
    until(w, |w| shows(w, "file-d.png") && !shows(w, "file-b.png"));
    click(w, "file-d.png");
    click(w, "accept");
    let paths = asking.answered(w).unwrap().paths;
    assert!(
        paths.len() == 1 && paths[0].is_absolute() && paths[0].is_file(),
        "{paths:?}"
    );
}

#[skaera::test]
fn only_the_types_asked_for_are_shown(cx: &mut TestAppContext) {
    let home = Home::new();
    let mut ask = open(false, false);
    ask.filters = vec![globs("Pictures", "*.png"), globs("Text", "*.txt")];
    let (asking, w) = start(cx, &home, ask);
    click(w, "place-Pictures");
    until(w, |w| shows(w, "file-b.png"));
    assert!(
        !shows(w, "file-c.txt") && shows(w, "file-Trips"),
        "folders stay"
    );
    w.update(|_, cx| asking.picker.update(cx, |s, cx| s.set_filter(1, cx)));
    until(w, |w| shows(w, "file-c.txt") && !shows(w, "file-b.png"));
    click(w, "file-c.txt");
    click(w, "accept");
    assert_eq!(asking.answered(w).unwrap().filter.unwrap().name, "Text");
}

#[skaera::test]
fn a_folder_is_chosen_by_going_into_it(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, true));
    // Recent holds the folders recent files are in.
    until(w, |w| {
        shows(w, "file-Pictures") && shows(w, "file-Documents")
    });
    assert!(!shows(w, "accept"));
    click(w, "file-Pictures");
    until(w, |w| shows(w, "file-Trips"));
    assert!(!shows(w, "file-b.png"));
    click(w, "file-Trips");
    until(w, |w| shows(w, "path-2"));
    click(w, "accept");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Pictures/Trips")]
    );
}

#[skaera::test]
fn an_app_can_take_its_request_back(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-b.png"));
    asking.withdraw.try_send(()).unwrap();
    assert_eq!(asking.answered(w), None);
}

#[skaera::test]
fn folders_kept_out_of_recent_stay_out(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, open(false, false));
    until(w, |w| shows(w, "file-a.txt"));
    let out = home.at("Documents");
    w.update(|_, cx| {
        asking.picker.update(cx, |s, cx| {
            s.setup.preferences.set_hidden_from_recent(out, true);
            s.look(cx);
        })
    });
    until(w, |w| shows(w, "file-b.png") && !shows(w, "file-a.txt"));
}

fn save(home: &Home, name: &str) -> Ask {
    let mut ask = ask(Kind::Save { name: name.into() });
    ask.folder = Some(home.at("Pictures"));
    ask.filters = vec![globs("PNG", "*.png"), globs("JPEG", "*.jpg")];
    ask
}

#[skaera::test]
fn saving_starts_on_the_name_without_its_extension(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, save(&home, "Lake.png"));
    until(w, |w| shows(w, "saving-in-0"));
    w.simulate_input("Hill");
    w.update(|_, cx| asking.picker.update(cx, |s, cx| s.set_filter(1, cx)));
    // The second it offers.
    click(w, "save-in-1");
    w.run_until_parked();
    w.simulate_keystrokes("shift-tab");
    click(w, "accept");
    let answer = asking.answered(w).unwrap();
    assert_eq!(answer.paths, [home.at("Documents/Hill.jpg")]);
    assert_eq!(answer.filter.unwrap().name, "JPEG");
}

#[skaera::test]
fn a_file_thats_there_is_replaced_only_when_told(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, save(&home, "b.png"));
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, cx| asking.picker.read(cx).notice.is_some())
    });
    // The keyboard is on Cancel.
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, cx| asking.picker.read(cx).notice.is_none())
    });
    assert!(asking.waiting());
    w.simulate_keystrokes("enter");
    until(w, |w| shows(w, "go"));
    click(w, "go");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Pictures/b.png")]
    );
}

#[skaera::test]
fn another_folder_keeps_the_name_and_can_be_made(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, save(&home, "Lake.png"));
    w.simulate_resize(size(px(super::CARD_WIDTH), px(440.)));
    click(w, "another-folder");
    // From Home, with the places a step back, and the form another.
    until(w, |w| shows(w, "file-Pictures") && shows(w, "choose"));
    click(w, "back");
    click(w, "place-Pictures");
    // An existing file gives its name, and its folder.
    click(w, "file-b.png");
    until(w, |w| shows(w, "saving-in-0"));
    w.update(|_, cx| assert_eq!(asking.picker.read(cx).file_name(cx), "b.png"));
    click(w, "another-folder");
    click(w, "back");
    click(w, "back");
    until(w, |w| {
        w.update(|_, cx| asking.picker.read(cx).card) && shows(w, "saving-in-0")
    });
    click(w, "another-folder");
    click(w, "file-Pictures");
    until(w, |w| shows(w, "file-Trips"));
    click(w, "new-folder");
    until(w, |w| shows(w, "go"));
    w.simulate_input("Hills");
    click(w, "go");
    until(w, |w| {
        w.update(|_, cx| asking.picker.read(cx).place == Place::Folder(home.at("Pictures/Hills")))
    });
    assert!(home.at("Pictures/Hills").is_dir());
    click(w, "choose");
    // One the form offers from now on, and has chosen.
    until(w, |w| {
        w.update(|_, cx| asking.picker.read(cx).folder == home.at("Pictures/Hills"))
            && shows(w, "saving-in-0")
    });
    click(w, "accept");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Pictures/Hills/b.png")]
    );
}

#[skaera::test]
fn escape_leaves_the_folders_for_the_form_then_cancels(cx: &mut TestAppContext) {
    let home = Home::new();
    let (asking, w) = start(cx, &home, save(&home, "Lake.png"));
    w.simulate_resize(size(px(super::CARD_WIDTH), px(440.)));
    click(w, "another-folder");
    until(w, |w| shows(w, "file-Pictures"));
    for _ in 0..2 {
        w.simulate_keystrokes("escape");
        w.run_until_parked();
    }
    until(w, |w| w.update(|_, cx| asking.picker.read(cx).card));
    assert!(asking.waiting());
    w.simulate_keystrokes("escape");
    assert_eq!(asking.answered(w), None);
}

#[skaera::test]
fn an_apps_own_settings_are_answered(cx: &mut TestAppContext) {
    let home = Home::new();
    let mut ask = save(&home, "Lake.png");
    ask.choices = vec![Choice {
        id: "notes".into(),
        label: "With notes".into(),
        options: Vec::new(),
        value: "false".into(),
    }];
    let (asking, w) = start(cx, &home, ask);
    click(w, "choice-row-0");
    click(w, "accept");
    let choices = asking.answered(w).unwrap().choices;
    assert_eq!(choices, [("notes".to_string(), "true".to_string())]);
}

#[skaera::test]
fn files_saved_together_replace_nothing(cx: &mut TestAppContext) {
    let home = Home::new();
    let names = vec!["b.png".into(), "new.png".into()];
    let (asking, w) = start(cx, &home, ask(Kind::SaveInto { names }));
    click(w, "place-Pictures");
    click(w, "accept");
    assert_eq!(
        asking.answered(w).unwrap().paths,
        [home.at("Pictures/b (2).png"), home.at("Pictures/new.png")]
    );
}

#[skaera::test]
fn everything_fits_a_phone(cx: &mut TestAppContext) {
    let home = Home::new();
    let (_asking, w) = start(cx, &home, open(true, false));
    w.simulate_resize(size(px(360.), px(700.)));
    // The sidebar gives up its room.
    until(w, |w| !shows(w, "place-Home"));
    click(w, "file-a.txt");
    until(w, |w| shows(w, "accept"));
    for part in [
        "back",
        "path",
        "search",
        "close-window",
        "accept",
        "foot",
        "file-a.txt",
        "file-b.png",
    ] {
        let at = w
            .debug_bounds(part.to_owned().leak())
            .unwrap_or_else(|| panic!("{part}"));
        assert!(
            at.left() >= px(0.) && at.right() <= px(360.),
            "{part}: {at:?}"
        );
    }
    let (a, b) = (
        w.debug_bounds("file-a.txt").unwrap(),
        w.debug_bounds("file-b.png").unwrap(),
    );
    assert_eq!(a.top(), b.top(), "two across");
    // Recent is there at once, over the places.
    assert!(!shows(w, "place-Pictures"));
    click(w, "back");
    click(w, "place-Pictures");
    until(w, |w| shows(w, "file-Trips") && !shows(w, "place-Pictures"));
    // What was ticked still is.
    assert!(shows(w, "accept"));
}

#[skaera::test]
fn the_save_form_and_its_folders_fit_its_window(cx: &mut TestAppContext) {
    let home = Home::new();
    let ask = save(&home, "Lake.png");
    let height = super::card::height(&ask, 4);
    let (_asking, w) = start(cx, &home, ask);
    let window = size(px(super::CARD_WIDTH), px(height));
    w.simulate_resize(window);
    let fits = |w: &mut VisualTestContext, parts: &[&str]| {
        for part in parts {
            until(w, |w| shows(w, part));
            let at = w.debug_bounds(part.to_string().leak()).unwrap();
            assert!(
                at.left() >= px(0.) && at.right() <= window.width && at.bottom() <= window.height,
                "{part}: {at:?}"
            );
        }
    };
    fits(w, &["cancel", "accept", "another-folder"]);
    for id in ["cancel", "accept"] {
        assert_eq!(w.debug_bounds(id).unwrap().size.height, px(34.), "{id}");
    }
    click(w, "another-folder");
    fits(
        w,
        &["back", "path", "new-folder", "choose", "file-Pictures"],
    );
    assert_eq!(w.debug_bounds("choose").unwrap().size.height, px(34.));
}

#[skaera::test]
fn without_a_history_it_opens_on_home(cx: &mut TestAppContext) {
    let home = Home::new();
    let mut setup = home.setup();
    (setup.recent, setup.memory) = (false, None);
    let mut ask = open(false, false);
    ask.folder = Some(home.at("Pictures"));
    let (asking, w) = start_as(cx, setup, ask);
    until(w, |w| shows(w, "file-Pictures"));
    assert!(!shows(w, "place-Recent"));
    w.update(|_, cx| {
        let home = Place::Folder(home.0.path().to_owned());
        assert_eq!(asking.picker.read(cx).place, home)
    });
}

#[skaera::test]
fn it_opens_where_the_app_comes_back_to(cx: &mut TestAppContext) {
    let home = Home::new();
    let trips = Place::Folder(home.at("Pictures/Trips"));
    for time in 0..3 {
        let (asking, w) = start(cx, &home, open(false, false));
        if time < 2 {
            until(w, |w| shows(w, "file-b.png"));
            w.update(|_, cx| assert_eq!(asking.picker.read(cx).place, Place::Recent));
            click(w, "place-Pictures");
            click(w, "file-Trips");
        }
        until(w, |w| shows(w, "file-d.png"));
        w.update(|_, cx| assert_eq!(asking.picker.read(cx).place, trips));
        // It's a place of its own too, once it's usual.
        assert_eq!(shows(w, "place-Trips"), time == 2, "time {time}");
        click(w, "file-d.png");
        click(w, "accept");
        assert!(asking.answered(w).is_some());
        w.run_until_parked();
    }
    // Nothing's kept of a folder kept out of Recent.
    let (asking, w) = start(cx, &home, open(false, false));
    click(w, "place-Recent");
    until(w, |w| shows(w, "file-a.txt"));
    let before = fs::read(home.at("state/picker")).unwrap();
    w.update(|_, cx| {
        asking.picker.update(cx, |s, _| {
            let out = home.at("Documents");
            s.setup.preferences.set_hidden_from_recent(out, true)
        })
    });
    click(w, "file-a.txt");
    click(w, "accept");
    assert!(asking.answered(w).is_some());
    w.run_until_parked();
    assert_eq!(fs::read(home.at("state/picker")).unwrap(), before);
}

/// A browser suggests the folder a website last used, and one of its own for
/// a website that's new.
#[test]
fn each_website_opens_where_it_comes_back_to() {
    let home = Home::new();
    let file = home.at("state/picker");
    let opens = |suggested: &str| {
        let mut ask = open(false, false);
        ask.folder = Some(home.at(suggested));
        let mut setup = home.setup();
        setup.settle(&ask);
        setup.start
    };
    let used = |folder: &str| usual::note(&file, "test", false, &home.at(folder)).unwrap();
    assert_eq!(opens("Pictures"), Place::Recent);
    used("Pictures");
    assert_eq!(opens("Pictures"), Place::Recent, "once isn't a habit");
    used("Documents");
    used("Pictures");
    used("Documents");
    // Two websites, each in its own folder; a new one, on Recent.
    let pictures = Place::Folder(home.at("Pictures"));
    assert_eq!(opens("Pictures"), pictures);
    assert_eq!(opens("Documents"), Place::Folder(home.at("Documents")));
    assert_eq!(opens("Downloads"), Place::Recent);
    // The portal gives a Flatpak browser's last file, there or not.
    assert_eq!(opens("Pictures/b.png"), pictures);
    assert_eq!(opens("Pictures/gone.png"), pictures);
}

fn stick(mount: Option<PathBuf>) -> crate::drives::Volume {
    crate::drives::Volume {
        id: "/org/freedesktop/UDisks2/block_devices/sdz1".into(),
        name: "Travel".into(),
        mount,
        state: "",
        drive: String::new(),
        locked: false,
        icon: "usb-stick",
        internal: false,
        system: None,
    }
}

#[skaera::test]
fn a_drive_shows_while_its_plugged_in(cx: &mut TestAppContext) {
    let home = Home::new();
    fs::create_dir(home.at("stick")).unwrap();
    fs::write(home.at("stick/e.txt"), b"x").unwrap();
    let (asking, w) = start(cx, &home, open(true, false));
    until(w, |w| shows(w, "file-a.txt"));
    assert!(!shows(w, "place-Travel"));
    w.update(|_, cx| cx.set_global(Drives(vec![stick(Some(home.at("stick")))])));
    click(w, "place-Travel");
    click(w, "file-e.txt");
    until(w, |w| shows(w, "accept"));
    // Pulled out, it takes its file along and the window goes back.
    w.update(|_, cx| cx.set_global(Drives(Vec::new())));
    until(w, |w| shows(w, "file-a.txt") && !shows(w, "place-Travel"));
    w.update(|_, cx| assert!(asking.picker.read(cx).chosen.is_empty()));
    // One not in use is offered too; one still locked isn't.
    w.update(|_, cx| cx.set_global(Drives(vec![stick(None)])));
    until(w, |w| shows(w, "place-Travel"));
    let locked = crate::drives::Volume {
        locked: true,
        ..stick(None)
    };
    w.update(|_, cx| cx.set_global(Drives(vec![locked])));
    until(w, |w| !shows(w, "place-Travel"));
}

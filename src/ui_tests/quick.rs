//! The quick view: what it goes to, and saving what's edited in it.
use super::{browser::*, quick_text};
use crate::{Browser, Cmd, Surface, quick::Content};
use skaera::{
    Entity, Modifiers, MouseButton, MouseExitEvent, ScrollDelta, ScrollWheelEvent, TestAppContext,
    TouchHold, TouchHoldEvent, TouchPhase, VisualTestContext, point, px, size,
};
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
/// Waits until it's out of its file, all of it in its place.
fn opened(cx: &mut VisualTestContext, browser: &Entity<Browser>) {
    until(cx, |cx| {
        cx.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap();
            !quick.read(c).is_opening()
        })
    });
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
fn quick_view_highlights_fill_their_backing(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    // All but the rim, which is a point on each side.
    for id in ["quick-name", "quick-close", "quick-edit"] {
        until(w, |w| w.debug_bounds(id).is_some());
        let at = w.debug_bounds(id).unwrap();
        assert_eq!(at.size.height, px(42.), "{id}");
    }
    click(w, "quick-edit");
    for id in ["quick-cancel", "quick-save"] {
        until(w, |w| w.debug_bounds(id).is_some());
        assert_eq!(w.debug_bounds(id).unwrap().size.height, px(34.), "{id}");
    }
    for id in ["quick-reset", "quick-turn"] {
        until(w, |w| w.debug_bounds(id).is_some());
        let at = w.debug_bounds(id).unwrap();
        assert_eq!(at.size.height, px(42.), "{id}");
    }
}

fn zoom_of(w: &mut VisualTestContext, browser: &Entity<Browser>) -> (f32, bool) {
    w.run_until_parked();
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.read(c).zoomed_in()
    })
}
/// Zoomed in only what it shows is there, until a tap; whole again, all is.
#[skaera::test]
fn it_zooms_by_the_keys_the_wheel_and_two_clicks(cx: &mut TestAppContext) {
    let root = with_picture();
    fs::write(root.path().join("z.txt"), "z").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    opened(w, &browser);
    assert_eq!(zoom_of(w, &browser), (1., false));
    w.simulate_keystrokes("ctrl-=");
    assert_eq!(zoom_of(w, &browser), (1.5, true));
    until(w, |w| w.debug_bounds("quick-name").is_none());
    w.simulate_keystrokes("ctrl-0");
    assert_eq!(zoom_of(w, &browser), (1., false));
    until(w, |w| w.debug_bounds("quick-name").is_some());

    let middle = point(px(500.), px(325.));
    let wheel = |y: f32, modifiers: Modifiers| ScrollWheelEvent {
        position: middle,
        delta: ScrollDelta::Lines(point(0., y)),
        modifiers,
        touch_phase: TouchPhase::Moved,
    };
    w.simulate_mouse_move(middle, None, Modifiers::default());
    w.simulate_event(wheel(3., Modifiers::control()));
    assert_eq!(zoom_of(w, &browser), (1.25, true));
    // Without Ctrl it moves what shows, and goes to no other file.
    w.simulate_event(wheel(-3., Modifiers::default()));
    assert_eq!(zoom_of(w, &browser), (1.25, true));
    assert_eq!(names(w, &browser).as_deref(), Some("Lake.jpg"));
    w.simulate_event(wheel(-3., Modifiers::control()));
    assert_eq!(zoom_of(w, &browser), (1., false));

    let twice = |w: &mut VisualTestContext| {
        for click_count in 1..=2 {
            if click_count == 2 {
                w.executor().advance_clock(std::time::Duration::from_millis(75));
                w.run_until_parked();
                if !zoom_of(w, &browser).1 {
                    let quick = quick_of(w, &browser);
                    assert!(w.update(|_, c| quick.read(c).has_controls()));
                }
            }
            let (button, modifiers) = (MouseButton::Left, Modifiers::default());
            w.simulate_event(skaera::MouseDownEvent {
                position: middle,
                button,
                modifiers,
                click_count,
                first_mouse: false,
            });
            w.simulate_event(skaera::MouseUpEvent {
                position: middle,
                button,
                modifiers,
                click_count,
            });
        }
    };
    twice(w);
    assert_eq!(zoom_of(w, &browser), (2.5, true));
    // A quick second press takes priority. A tap alone reveals controls promptly.
    w.simulate_click(middle, Modifiers::default());
    let pause = std::time::Duration::from_millis(75);
    w.cx.executor().advance_clock(pause);
    assert_eq!(zoom_of(w, &browser), (2.5, true));
    w.cx.executor().advance_clock(skaera::widgets::picture::MEDIA_TAP_DELAY - pause);
    assert_eq!(zoom_of(w, &browser), (2.5, false));
    // Paused media keeps its controls until explicitly dismissed.
    let later = std::time::Instant::now() + crate::quick::LEAVE;
    crate::motion::freeze_clock(Some(later));
    w.cx.executor().advance_clock(crate::quick::LEAVE);
    assert_eq!(zoom_of(w, &browser), (2.5, false));
    w.simulate_click(middle, Modifiers::default());
    w.cx.executor().advance_clock(skaera::widgets::picture::MEDIA_TAP_DELAY);
    assert_eq!(zoom_of(w, &browser), (2.5, true));
    crate::motion::freeze_clock(None);
    // The next file is whole.
    w.simulate_keystrokes("right");
    assert_eq!(zoom_of(w, &browser), (1., false));
    assert_eq!(names(w, &browser).as_deref(), Some("z.txt"));
}
#[skaera::test]
fn a_zoomed_pdf_keeps_its_place(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.pdf"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    opened(w, &browser);
    // Part way down, at rest: Page Down would still be gliding.
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.scroll().handle.set_offset(point(px(0.), px(-400.)));
            c.notify();
        });
    });
    let first = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.debug_bounds("quick-leaf-0").unwrap()
    };
    let middle = |w: &mut VisualTestContext| w.update(|w, _| w.viewport_size().height / 2.);
    let (was, half) = (first(w), middle(w));
    let share = (half - was.top()) / was.size.height;
    w.simulate_keystrokes("ctrl-=");
    until(w, |w| {
        (first(w).size.width / was.size.width - 1.5).abs() < 0.01
    });
    let now = first(w);
    let moved = (half - now.top()) / now.size.height;
    assert!((moved - share).abs() < 0.01, "{share} {moved}");
}

/// Scrolled, a folder and a PDF go by without the window being drawn for each
/// step.
#[skaera::test]
fn scrolling_leaves_the_window_be(cx: &mut TestAppContext) {
    cx.disable_accessibility();
    let root = tempfile::tempdir().unwrap();
    for at in 0..400 {
        fs::write(root.path().join(format!("f{at:03}.txt")), "").unwrap();
    }
    fs::write(root.path().join("a.pdf"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    until(w, |w| w.debug_bounds("entry-a.pdf").is_some());
    let mut clock = TestClock::freeze();
    let mut scrolls = |w: &mut VisualTestContext| {
        let mut wheel = |steps: usize| {
            for _ in 0..steps {
                w.simulate_event(ScrollWheelEvent {
                    position: point(px(600.), px(400.)),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-7.))),
                    modifiers: Modifiers::default(),
                    touch_phase: TouchPhase::Moved,
                });
                clock.advance(16);
                w.update(|w, c| w.run_next_frame(c));
                w.run_until_parked();
            }
            w.update(|_, c| browser.read(c).drawn)
        };
        // Clear of the header, whose edge has come in.
        let before = wheel(60);
        wheel(40) - before
    };
    let drawn = scrolls(w);
    assert!(drawn <= 6, "a folder was drawn {drawn} times for 40 steps");
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    let drawn = scrolls(w);
    assert!(drawn <= 6, "a PDF was drawn {drawn} times for 40 steps");
}

/// Two fingers zoom about the point between them, a PDF's pages too.
#[skaera::test]
fn two_fingers_zoom(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.pdf"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    opened(w, &browser);
    let first = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.debug_bounds("quick-leaf-0").unwrap()
    };
    let at = point(px(500.), px(400.));
    let pinch = |w: &mut VisualTestContext, scale: f32, phase: TouchPhase| {
        w.simulate_event(skaera::PinchEvent {
            position: at,
            scale,
            delta: Default::default(),
            phase,
            modifiers: Modifiers::default(),
        });
    };
    let was = first(w);
    let share = |page: skaera::Bounds<skaera::Pixels>| (at.y - page.top()) / page.size.height;
    pinch(w, 1., TouchPhase::Started);
    for _ in 0..50 {
        pinch(w, 1.01, TouchPhase::Moved);
        w.run_until_parked();
    }
    let now = first(w);
    let (scale, times) = (now.size.width / was.size.width, 1.01_f32.powi(50));
    assert!((scale - times).abs() < 0.01, "{scale} {times}");
    assert!((share(now) - share(was)).abs() < 0.01);
    pinch(w, 1., TouchPhase::Ended);
    assert!(zoom_of(w, &browser).1);
    // Closed as far as they go, it's whole, with its controls back.
    pinch(w, 1., TouchPhase::Started);
    pinch(w, 0.1, TouchPhase::Moved);
    pinch(w, 1., TouchPhase::Ended);
    assert_eq!(zoom_of(w, &browser), (1., false));
}

/// A name leaves with its file, as the next one's comes.
#[skaera::test]
fn names_go_with_their_files(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "a.txt");
    until(w, |w| w.debug_bounds("quick-name").is_some());
    assert!(w.debug_bounds("quick-name-beside").is_none());
    let middle = point(px(500.), px(325.));
    let swipe = |x: f32, touch_phase| ScrollWheelEvent {
        position: middle,
        delta: ScrollDelta::Pixels(point(px(x), px(0.))),
        touch_phase,
        ..Default::default()
    };
    w.simulate_mouse_move(middle, None, Modifiers::default());
    w.simulate_event(swipe(-300., TouchPhase::Moved));
    w.run_until_parked();
    let here = w.debug_bounds("quick-name").unwrap().center().x;
    let next = w.debug_bounds("quick-name-beside").unwrap().center().x;
    assert!(here < px(500.) && next > px(500.), "{here:?} {next:?}");
    assert!((next - here - px(550.)).abs() < px(2.), "{here:?} {next:?}");
}

/// Opened from the keyboard, then clicked: its menu has nothing chosen yet.
#[skaera::test]
fn a_press_takes_over_from_the_keyboard(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.enter_keyboard()));
    look(w, &browser, "Lake.jpg");
    w.update(|_, c| assert!(browser.read(c).keyboard));
    click(w, "quick-name");
    w.update(|_, c| {
        assert!(browser.read(c).menu.is_some());
        assert!(!browser.read(c).keyboard);
    });
}

/// Tab stays among its controls, and closed, the keyboard is on the file.
#[skaera::test]
fn tab_stays_in_the_preview(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| !browser.read(c).entries.is_empty()));
    w.simulate_keystrokes("right");
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    until(w, |w| w.debug_bounds("quick-edit").is_some());
    let inside = |w: &mut VisualTestContext| {
        w.update(|w, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            let focus = quick.read(c).focus.clone();
            focus.contains_focused(w, c)
        })
    };
    // The button it's on has these, not the preview.
    w.simulate_keystrokes("tab");
    for key in ["space", "enter"] {
        w.simulate_keystrokes(key);
        w.run_until_parked();
        w.update(|_, c| {
            let surface = &browser.read(c).surface;
            assert!(matches!(surface, Some(Surface::QuickLook(_))), "{key}");
        });
        // It was the name, whose menu goes again.
        w.simulate_keystrokes("escape");
        w.run_until_parked();
        assert!(inside(w), "{key}");
    }
    w.simulate_keystrokes("shift-tab");
    // More of them than it has controls, each way.
    for key in ["tab", "shift-tab"] {
        for _ in 0..7 {
            w.simulate_keystrokes(key);
            w.run_until_parked();
            assert!(inside(w), "{key}");
        }
    }
    w.simulate_keystrokes("escape");
    until(w, |w| w.debug_bounds("quick-look").is_none());
    w.run_until_parked();
    w.update(|w, c| {
        let s = browser.read(c);
        assert!(s.focus.is_focused(w));
        assert_eq!(s.here().focus.as_deref(), Some("Lake.jpg".as_ref()));
    });
}

fn with_sound() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("Silence.wav"), silence()).unwrap();
    root
}
/// A minute of it, as a WAV.
pub(crate) fn silence() -> Vec<u8> {
    let (rate, long) = (8000u32, 480_000u32);
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + long).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    // Plain samples, of one channel.
    wav.extend([1, 0, 1, 0]);
    wav.extend(rate.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    // A byte each.
    wav.extend([1, 0, 8, 0]);
    wav.extend(b"data");
    wav.extend(long.to_le_bytes());
    wav.resize(wav.len() + long as usize, 128);
    wav
}
/// What plays waits until it's out of its file, looking as though it plays.
#[skaera::test]
fn it_plays_once_it_has_opened(cx: &mut TestAppContext) {
    let root = with_sound();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| c.set_animations_enabled(true));
    look(w, &browser, "Silence.wav");
    let quick = quick_of(w, &browser);
    until(w, |w| {
        w.update(|_, c| {
            let quick = quick.read(c);
            if !quick.is_about_there() && quick.plays().is_some() {
                assert!(quick.awaits());
                assert_eq!(quick.plays(), Some(true));
            }
            quick.is_about_there() && quick.plays().is_some()
        })
    });
    until(w, |w| w.update(|_, c| !quick.read(c).awaits()));
    w.run_until_parked();
    assert_eq!(w.update(|_, c| quick.read(c).plays()), Some(true));
}
/// The seek bar does the same for a pointer, a touchpad and a finger, each of
/// which says it another way.
#[skaera::test]
fn the_seek_bar_goes_with_whatever_moves_it(cx: &mut TestAppContext) {
    let root = with_sound();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Silence.wav");
    opened(w, &browser);
    let seeking = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            quick.read(c).seeking()
        })
    };
    until(w, |w| {
        seeking(w).is_some() && w.debug_bounds("quick-seek").is_some()
    });
    let bar = w.debug_bounds("quick-seek").unwrap();
    let wide = bar.size.width;
    let at = |share: f32| point(bar.left() + wide * share, bar.center().y);
    let shows = |w: &mut VisualTestContext, second: f64, held: bool, how: &str| {
        w.run_until_parked();
        let (at, has) = seeking(w).unwrap();
        // It plays on for a moment between them.
        assert!((at - second).abs() < 1., "{how}: {at}, not {second}");
        assert_eq!(has, held, "{how}");
    };
    let none = Modifiers::default();
    let left = |position| MouseExitEvent {
        position,
        pressed_button: None,
        modifiers: none,
    };
    let scroll = |share: f32, touch_phase| ScrollWheelEvent {
        position: at(0.5),
        delta: ScrollDelta::Pixels(point(wide * share, px(0.))),
        touch_phase,
        ..Default::default()
    };

    w.simulate_mouse_move(at(0.5), None, none);
    w.simulate_mouse_down(at(0.5), MouseButton::Left, none);
    shows(w, 30., true, "pressed");
    w.simulate_mouse_move(at(0.75), MouseButton::Left, none);
    shows(w, 45., true, "dragged");
    w.simulate_mouse_up(at(0.75), MouseButton::Left, none);
    shows(w, 45., false, "let go");

    w.simulate_mouse_down(at(0.1), MouseButton::Left, none);
    shows(w, 6., true, "preview");
    w.simulate_keystrokes("escape");
    w.simulate_mouse_up(at(0.1), MouseButton::Left, none);
    shows(w, 45., false, "cancelled");
    // Two fingers on a touchpad take it from where it is, over the bar.
    w.simulate_mouse_move(at(0.5), None, none);
    w.simulate_event(scroll(-0.75, TouchPhase::Moved));
    w.run_until_parked();
    let (now, held) = seeking(w).unwrap();
    assert!(held && (5.0..44.0).contains(&now), "scrolled: {now}");
    w.simulate_event(scroll(0., TouchPhase::Ended));
    shows(w, now, false, "scrolled and let go");

    // A finger on the screen that slides at once has it come to the finger.
    w.simulate_event(scroll(0., TouchPhase::Started));
    w.simulate_event(scroll(0.1, TouchPhase::Moved));
    w.simulate_event(left(at(0.5)));
    shows(w, 36., true, "slid");
    w.simulate_event(scroll(0.1, TouchPhase::Moved));
    shows(w, 42., true, "slid on");
    w.simulate_event(scroll(0., TouchPhase::Ended));
    shows(w, 42., false, "slid and let go");

    // One held still has it too, whether or not it moves before it lifts.
    let hold = TouchHoldEvent {
        position: at(0.25),
        phase: TouchHold::Held,
    };
    w.simulate_mouse_move(at(0.25), None, none);
    w.simulate_event(hold.clone());
    shows(w, 15., true, "held");
    // Held longer it's a right click too, which doesn't let go.
    w.simulate_mouse_down(at(0.25), MouseButton::Right, none);
    w.simulate_mouse_up(at(0.25), MouseButton::Right, none);
    shows(w, 15., true, "held on");
    // The pointer is taken off the window as it lifts.
    let away = point(px(-10000.), px(-10000.));
    w.simulate_mouse_move(away, None, none);
    w.simulate_event(left(away));
    shows(w, 15., false, "held and lifted");
    w.simulate_mouse_move(at(0.75), None, none);
    w.simulate_event(TouchHoldEvent {
        position: at(0.75),
        ..hold.clone()
    });
    // Moving on, it comes as a pointer.
    w.simulate_event(TouchHoldEvent {
        position: at(0.75),
        phase: TouchHold::Pulled,
    });
    w.simulate_mouse_down(at(0.75), MouseButton::Left, none);
    w.simulate_mouse_move(at(0.8), MouseButton::Left, none);
    shows(w, 48., true, "held and slid");
    w.simulate_mouse_up(at(0.8), MouseButton::Left, none);
    assert!(!seeking(w).unwrap().1);

    // Pulled up from the bar, it hardly moves for as much, however it's held.
    let up = |share: f32, by: f32| at(share) - point(px(0.), px(by));
    w.simulate_mouse_down(at(0.5), MouseButton::Left, none);
    w.simulate_mouse_move(up(0.5, 200.), MouseButton::Left, none);
    shows(w, 30., true, "pulled up");
    let was = seeking(w).unwrap().0;
    w.simulate_mouse_move(up(0.7, 200.), MouseButton::Left, none);
    w.run_until_parked();
    let now = seeking(w).unwrap().0;
    assert!(now > was && now - was < 6., "fine: {was} {now}");
    // Back on the bar it goes far again, and stays with the hand.
    w.simulate_mouse_move(at(0.7), MouseButton::Left, none);
    w.simulate_mouse_move(at(1.), MouseButton::Left, none);
    shows(w, 60., true, "to the end");
    w.simulate_mouse_up(at(1.), MouseButton::Left, none);
    w.simulate_event(scroll(0., TouchPhase::Started));
    let rise = |x: f32, y: f32| ScrollWheelEvent {
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        ..scroll(0., TouchPhase::Moved)
    };
    w.simulate_event(rise(0., -200.));
    shows(w, 30., true, "a finger pulled up");
    let was = seeking(w).unwrap().0;
    w.simulate_event(rise(100., 0.));
    w.run_until_parked();
    let now = seeking(w).unwrap().0;
    assert!(now > was && now - was < 6., "a finger, fine: {was} {now}");
    w.simulate_event(scroll(0., TouchPhase::Ended));
    assert!(!seeking(w).unwrap().1);
}
/// On the video or the cover itself, a swipe is still to the next file.
#[skaera::test]
fn only_the_bar_is_gone_through(cx: &mut TestAppContext) {
    let root = with_sound();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Silence.wav");
    opened(w, &browser);
    until(w, |w| w.debug_bounds("quick-seek").is_some());
    w.simulate_event(fingers(0., 0., TouchPhase::Started));
    w.simulate_event(fingers(-60., 0., TouchPhase::Moved));
    w.run_until_parked();
    let quick = w.update(|_, c| browser.read(c).quick.clone().unwrap());
    let held = w.update(|_, c| quick.read(c).seeking().unwrap().1);
    assert!(!held);
}

/// Recent names a file by its whole path. Here it's by its own, cut to fit.
#[skaera::test]
fn a_long_title_fits_beside_the_close_button(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let name = format!("{}.txt", "2c851beec8c".repeat(12));
    fs::write(root.path().join(&name), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| {
        w.update(|_, c| browser.read(c).entries.iter().any(|e| e.name == *name))
    });
    let whole = root.path().join(&name);
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let mut entry = s.entries[0].clone();
            entry.name = whole.clone().into();
            s.dispatch(Cmd::QuickLook(entry), w, c);
        })
    });
    for (wide, high) in [(1000., 650.), (390., 844.)] {
        w.simulate_resize(size(px(wide), px(high)));
        w.run_until_parked();
        until(w, |w| w.debug_bounds("quick-name").is_some());
        let title = w.debug_bounds("quick-name").unwrap();
        let close = w.debug_bounds("quick-close").unwrap();
        assert!(title.left() >= px(16.), "{title:?}");
        assert!(title.right() < close.left(), "{title:?} {close:?}");
        let said = w.update(|w, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            quick.read(c).title(w)
        });
        assert!(said.starts_with("2c851") && said.contains('…'), "{said}");
    }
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
fn whats_being_saved_isnt_changed_meanwhile(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    click(w, "quick-edit");
    let quick = w.update(|_, c| browser.read(c).quick.clone().unwrap());
    let turned =
        |w: &mut VisualTestContext| w.update(|_, c| quick.read(c).change().map(|c| c.turn));
    click(w, "quick-turn");
    assert_eq!(turned(w), Some(3));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    w.update(|_, c| quick.update(c, |quick, c| quick.saving(Some(stop.clone()), c)));
    click(w, "quick-turn");
    click(w, "quick-reset");
    assert_eq!(turned(w), Some(3));
    // It couldn't be saved, and can be changed again.
    // Escape stops the saving, and the edit is still there to be changed.
    w.simulate_keystrokes("escape");
    assert!(stop.load(std::sync::atomic::Ordering::Acquire));
    assert!(w.update(|_, c| quick.read(c).change()).is_some());
    w.update(|_, c| quick.update(c, |quick, c| quick.saving(None, c)));
    click(w, "quick-turn");
    assert_eq!(turned(w), Some(2));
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
    inside(w, &["quick-name", "quick-close", "quick-edit"]);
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
        "a.srt", "a.csv", "a.conf", "a.docx", "a.odt", "a.pptx", "a.xlsx", "a.ods", "a.zip",
        "a.tar.gz", "a.ttf", "a.stl",
    ] {
        assert!(shown(name), "{name}");
    }
    // An app's own files open in that app.
    for name in [
        "a.doc", "a.mid", "a.xls", "a.so", "a.iso", "a.blend", "a.deb",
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

/// A link shows the file it leads to, whatever either's called, and says if
/// that's gone. It isn't edited: that would put a file in the link's place.
#[skaera::test]
fn a_link_shows_what_it_leads_to(cx: &mut TestAppContext) {
    use std::os::unix::fs::symlink;
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("words.txt"), "plain words").unwrap();
    let root = tempfile::tempdir().unwrap();
    symlink(
        elsewhere.path().join("words.txt"),
        root.path().join("a.png"),
    )
    .unwrap();
    symlink("nowhere.txt", root.path().join("b.txt")).unwrap();
    symlink(elsewhere.path(), root.path().join("c.txt")).unwrap();
    symlink("a.png", root.path().join("d")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let nothing = |w: &mut VisualTestContext, expected: &str| {
        until(w, |w| {
            w.update(|_, c| {
                let quick = browser.read(c).quick.as_ref().unwrap().read(c);
                matches!(quick.content(), Content::Nothing(_, why) if &**why == expected)
            })
        });
    };
    let words = |w: &mut VisualTestContext| {
        until(w, |w| {
            w.update(|_, c| quick_text(&browser, c).as_deref() == Some("plain words"))
        });
        assert!(w.debug_bounds("quick-edit").is_none());
    };
    look(w, &browser, "a.png");
    words(w);
    w.simulate_keystrokes("right");
    nothing(w, "The file it links to is missing");
    w.simulate_keystrokes("right");
    nothing(w, "Folder");
    w.simulate_keystrokes("right");
    words(w);
}

/// A tap on a link shows the file, but goes into a folder, and opens what
/// there's no view of.
#[skaera::test]
fn a_tap_follows_a_link(cx: &mut TestAppContext) {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("words.txt"), "plain words").unwrap();
    fs::write(elsewhere.path().join("sheet.xls"), "x").unwrap();
    symlink(elsewhere.path().join("words.txt"), root.path().join("a")).unwrap();
    symlink(
        elsewhere.path().join("sheet.xls"),
        root.path().join("b.txt"),
    )
    .unwrap();
    symlink(elsewhere.path(), root.path().join("c.txt")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    until(w, |w| w.update(|_, c| browser.read(c).entries.len() == 3));
    let tap = |w: &mut VisualTestContext, name: &str| {
        w.update(|w, c| {
            browser.update(c, |s, c| {
                s.test_launches = Some(vec![]);
                s.fingered = true;
                let entry = s.entries.iter().find(|e| e.name == name).unwrap().clone();
                let cmd = s.open_item_cmd(crate::view::item::Source::Folder, &entry);
                s.dispatch(cmd.unwrap(), w, c);
            })
        });
    };
    tap(w, "b.txt");
    until(w, |w| {
        w.update(|_, c| browser.read(c).test_launches.as_ref().unwrap().len() == 1)
    });
    assert!(w.update(|_, c| browser.read(c).quick.is_none()));
    tap(w, "a");
    until(w, |w| {
        w.update(|_, c| {
            browser.read(c).quick.is_some()
                && quick_text(&browser, c).as_deref() == Some("plain words")
        })
    });
    w.simulate_keystrokes("escape");
    until(w, |w| w.update(|_, c| browser.read(c).surface.is_none()));
    tap(w, "c.txt");
    until(w, |w| {
        w.update(|_, c| browser.read(c).here().path == root.path().join("c.txt"))
    });
    assert!(w.update(|_, c| browser.read(c).surface.is_none()));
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
    opened(w, &browser);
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

/// A PDF with "red fox" near the top of its first page, and under it a link to
/// the web and one to its last page.
fn with_links(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Browser>, &mut VisualTestContext) {
    use jellyfiche_core::{
        pdf_links::{Leads, Link},
        pdf_text::{Area, Words},
    };
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.pdf"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    opened(w, &browser);
    let area = |left: f32, top: f32, wide: f32| Area {
        left,
        top,
        right: left + wide,
        bottom: top + 20.,
    };
    let letters = "red_fox".chars().enumerate();
    let letters = letters.filter(|(_, letter)| *letter != '_');
    let words = Words::new(
        letters.map(|(at, letter)| (area(100. + 10. * at as f32, 100., 10.), letter.to_string())),
    );
    let links = vec![
        Link {
            area: area(100., 100., 30.),
            leads: Leads::Web("https://example.com/fox".into()),
        },
        Link {
            area: area(100., 140., 80.),
            leads: Leads::Page(2, Some(300.)),
        },
    ];
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.set_page(0, words, links);
            c.notify();
        });
    });
    w.run_until_parked();
    (root, browser, w)
}
fn depth(w: &mut VisualTestContext, browser: &Entity<Browser>) -> skaera::Pixels {
    w.run_until_parked();
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        -quick.read(c).scroll().handle.offset_now().y
    })
}
fn chosen(w: &mut VisualTestContext, browser: &Entity<Browser>) -> Option<String> {
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.read(c).chosen_text()
    })
}
fn copied(w: &mut VisualTestContext) -> Option<String> {
    w.update(|_, c| c.read_from_clipboard().and_then(|item| item.text()))
}

#[skaera::test]
fn a_pdfs_links_are_followed(cx: &mut TestAppContext) {
    let (_root, browser, w) = with_links(cx);
    let none = Modifiers::default();
    let web = w.debug_bounds("quick-link-0").unwrap();
    // Text over a link can still be chosen.
    let (from, to) = (web.origin + point(px(2.), px(9.)), web.center());
    w.simulate_mouse_down(from, MouseButton::Left, none);
    w.simulate_mouse_move(to, MouseButton::Left, none);
    w.simulate_mouse_up(to, MouseButton::Left, none);
    w.run_until_parked();
    assert!(chosen(w, &browser).is_some());
    assert_eq!(w.opened_url(), None);
    w.simulate_click(to, none);
    assert_eq!(w.opened_url().as_deref(), Some("https://example.com/fox"));
    assert_eq!(depth(w, &browser), px(0.));

    let page = w.debug_bounds("quick-link-1").unwrap().center();
    w.simulate_click(page, none);
    let there = depth(w, &browser);
    let last = w.debug_bounds("quick-leaf-2").unwrap();
    // The place it leads to is just clear of the header.
    let scale = last.size.width / px(612.);
    let place = last.top() + px(300. * scale);
    assert!((place - px(64.)).abs() < px(1.), "{place:?}");
    w.simulate_keystrokes("home");
    assert!(depth(w, &browser) < there);
    // By the keys too, after the controls.
    w.simulate_keystrokes("shift-tab enter");
    w.simulate_event(skaera::KeyUpEvent {
        keystroke: skaera::Keystroke::parse("enter").unwrap(),
        keycode: None,
    });
    assert_eq!(names(w, &browser).as_deref(), Some("a.pdf"));
    assert_eq!(depth(w, &browser), there);
    // The link's far off now, and the keyboard is the preview's again.
    w.simulate_keystrokes("home");
    assert_eq!(depth(w, &browser), px(0.));
}
/// A PDF's password is asked for in its place, and the keys that go between
/// files still do until some of it's typed.
#[skaera::test]
fn a_locked_pdf_asks_for_its_password(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.pdf", "b.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let wrong = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Locked(lock) if lock.is_wrong())
        })
    };
    let locked = |w: &mut VisualTestContext| {
        look(w, &browser, "a.pdf");
        shows_pdf(w, &browser);
        opened(w, &browser);
        w.update(|_, c| {
            let quick = browser.read(c).quick.clone().unwrap();
            quick.update(c, |quick, c| {
                quick.set_locked(c);
                c.notify();
            });
        });
        w.run_until_parked();
    };
    locked(w);
    assert!(!wrong(w));
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("b.txt"));
    // The keyboard is the preview's again.
    w.simulate_keystrokes("left space");
    until(w, |w| w.update(|_, c| browser.read(c).surface.is_none()));

    locked(w);
    w.simulate_keystrokes("o p e n");
    w.simulate_keystrokes("space left right c");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("a.pdf"));
    // Told it isn't right, it asks again, with what was typed to type over.
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        quick.update(c, |quick, c| {
            quick.set_locked(c);
            c.notify();
        });
    });
    w.run_until_parked();
    assert!(wrong(w));
    // Enter tries it. The tests' own program can't open one.
    w.simulate_keystrokes("enter");
    until(w, |w| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Nothing(..))
        })
    });
    w.simulate_keystrokes("escape");
    until(w, |w| w.update(|_, c| browser.read(c).surface.is_none()));
}
/// A long text is all there: its end is come to by a key, and only what's near
/// the view is laid out.
#[skaera::test]
fn a_long_text_is_all_there(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let lines: Vec<String> = (0..60_000).map(|at| format!("line {at}")).collect();
    let text = lines.join("\n");
    assert!(text.len() > 64 << 10);
    fs::write(root.path().join("a.txt"), &text).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.txt");
    until(w, |w| w.update(|_, c| quick_text(&browser, c).is_some()));
    assert!(w.update(|_, c| quick_text(&browser, c)) == Some(text));
    opened(w, &browser);
    w.simulate_keystrokes("end");
    let end = depth(w, &browser);
    assert!(end > px(60_000. * 15.), "{end:?}");
    // It stays at the end once that has been laid out.
    assert_eq!(depth(w, &browser), end);
    w.simulate_keystrokes("home");
    assert_eq!(depth(w, &browser), px(0.));
}
#[skaera::test]
fn all_of_a_pdfs_text_is_copied(cx: &mut TestAppContext) {
    let (_root, browser, w) = with_links(cx);
    w.simulate_keystrokes("ctrl-a");
    assert_eq!(chosen(w, &browser).as_deref(), Some("red fox"));
    w.simulate_keystrokes("ctrl-c");
    w.run_until_parked();
    assert_eq!(copied(w).as_deref(), Some("red fox"));
    // The folder behind has nothing chosen by it.
    w.update(|_, c| assert!(browser.read(c).here().selected.len() <= 1));
}
/// As the compositor's touches reach the window: held, a finger has a word; it
/// goes on for more, and what can be done with them is there as it lifts.
#[skaera::test]
fn a_finger_held_on_text_chooses_it(cx: &mut TestAppContext) {
    let (_root, browser, w) = with_links(cx);
    let none = Modifiers::default();
    let link = w.debug_bounds("quick-link-0").unwrap();
    let letter = link.size.width / 3.;
    let fox = link.origin + point(letter * 5.5, link.size.height / 2.);
    let hold = |w: &mut VisualTestContext, position, phase| {
        w.simulate_event(TouchHoldEvent { position, phase });
        w.run_until_parked();
    };
    let menu = |w: &mut VisualTestContext| {
        w.run_until_parked();
        w.update(|_, c| browser.read(c).menu_shown().is_some())
    };
    // Nothing's written there.
    hold(w, fox + point(px(300.), px(300.)), TouchHold::Held);
    assert_eq!(chosen(w, &browser), None);
    hold(w, fox, TouchHold::Held);
    assert_eq!(chosen(w, &browser).as_deref(), Some("fox"));
    assert!(!menu(w));
    hold(w, fox, TouchHold::Pulled);
    w.simulate_mouse_move(fox, None, none);
    w.simulate_mouse_down(fox, MouseButton::Left, none);
    let red = link.center();
    w.simulate_mouse_move(red, MouseButton::Left, none);
    assert_eq!(chosen(w, &browser).as_deref(), Some("red fox"));
    assert!(!menu(w));
    w.simulate_mouse_up(red, MouseButton::Left, none);
    assert!(menu(w));
    assert_eq!(w.opened_url(), None, "it isn't a tap on the link");
    w.update(|win, c| {
        browser.update(c, |s, c| {
            s.close_menu();
            s.dispatch(Cmd::CopyChosen, win, c);
        })
    });
    assert_eq!(copied(w).as_deref(), Some("red fox"));
    // Held longer, it's a right press; and it does nothing as it lifts.
    hold(w, red, TouchHold::Held);
    w.simulate_mouse_down(red, MouseButton::Right, none);
    assert!(menu(w));
    w.update(|_, c| browser.update(c, |s, _| s.close_menu()));
    w.simulate_event(MouseExitEvent::default());
    // A tap lets go of it.
    let empty = fox + point(px(300.), px(300.));
    w.simulate_click(empty, none);
    assert_eq!(chosen(w, &browser), None);
    assert!(!menu(w));
}

fn fingers(x: f32, y: f32, touch_phase: TouchPhase) -> ScrollWheelEvent {
    ScrollWheelEvent {
        position: point(px(500.), px(325.)),
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        touch_phase,
        ..Default::default()
    }
}
/// Goes on by `frames` of 16 ms each.
fn go_on(w: &mut VisualTestContext, clock: &mut TestClock, frames: usize) {
    for _ in 0..frames {
        clock.advance(16);
        w.update(|w, c| w.run_next_frame(c));
        w.run_until_parked();
    }
}

/// The file's own picture is out of its place while the preview has it, and
/// back once it's closed; the folder can be used before that.
#[skaera::test]
fn a_preview_comes_out_of_its_file_and_goes_back(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    let out = |w: &mut VisualTestContext| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.clone();
            quick.is_some_and(|quick| quick.read(c).has_picture_of("Lake.jpg".as_ref()))
        })
    };
    let mut clock = TestClock::freeze();
    go_on(w, &mut clock, 60);
    assert!(out(w));
    w.simulate_keystrokes("escape");
    go_on(w, &mut clock, 2);
    assert!(out(w), "on its way back");
    assert!(names(w, &browser).is_none());
    w.update(|w, c| assert!(browser.read(c).focus.contains_focused(w, c)));
    // Opened again on the way, it turns round.
    look(w, &browser, "Lake.jpg");
    go_on(w, &mut clock, 60);
    w.update(|_, c| {
        let quick = browser.read(c).quick.clone().unwrap();
        assert!(!quick.read(c).is_closing());
    });
    w.simulate_keystrokes("escape");
    go_on(w, &mut clock, 40);
    w.update(|_, c| assert!(browser.read(c).quick.is_none()));
    assert!(!out(w));
}

/// Pulled down it closes, and a long text only from its top.
#[skaera::test]
fn a_pull_down_closes_a_preview(cx: &mut TestAppContext) {
    let root = with_picture();
    fs::write(root.path().join("a.pdf"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    let mut clock = TestClock::freeze();
    let mut pull = |w: &mut VisualTestContext, by: f32, times: usize| {
        w.simulate_mouse_move(point(px(500.), px(325.)), None, Modifiers::default());
        w.simulate_event(fingers(0., 0., TouchPhase::Started));
        for _ in 0..times {
            w.simulate_event(fingers(0., by, TouchPhase::Moved));
            go_on(w, &mut clock, 1);
        }
        // Held there.
        go_on(w, &mut clock, 20);
        w.simulate_event(fingers(0., 0., TouchPhase::Ended));
        go_on(w, &mut clock, 60);
        names(w, &browser).is_some()
    };
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    assert!(pull(w, 5., 10), "not far enough");
    assert!(pull(w, -5., 60), "nor up");
    assert!(!pull(w, 5., 40));
    look(w, &browser, "a.pdf");
    shows_pdf(w, &browser);
    assert!(pull(w, -5., 60), "it scrolls");
    assert!(pull(w, 5., 40), "back towards its top");
    assert!(pull(w, 5., 40), "to its top");
    assert!(!pull(w, 5., 40));
}

/// Past the last file there's nothing to come: the pages stay.
#[skaera::test]
fn a_swipe_past_the_last_file_goes_nowhere(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "b.txt");
    opened(w, &browser);
    w.simulate_mouse_move(point(px(500.), px(325.)), None, Modifiers::default());
    for phase in [TouchPhase::Moved; 8]
        .into_iter()
        .chain([TouchPhase::Ended])
    {
        w.simulate_event(fingers(-100., 0., phase));
        w.run_until_parked();
        let name = w.debug_bounds("quick-name").unwrap().center().x;
        assert!((name - px(500.)).abs() < px(1.), "{name:?}");
    }
    assert_eq!(names(w, &browser).as_deref(), Some("b.txt"));
    // The other way there is one.
    for phase in [TouchPhase::Moved; 8]
        .into_iter()
        .chain([TouchPhase::Ended])
    {
        w.simulate_event(fingers(100., 0., phase));
        w.run_until_parked();
    }
    until(w, |w| names(w, &browser).as_deref() == Some("a.txt"));
}

/// However hard it's flicked, the last file comes to rest where it is: it
/// doesn't go by and come in again.
#[skaera::test]
fn a_hard_flick_stops_at_the_last_file(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "a.txt");
    opened(w, &browser);
    w.simulate_mouse_move(point(px(500.), px(325.)), None, Modifiers::default());
    let mut clock = TestClock::freeze();
    w.update(|_, c| c.set_animations_enabled(true));
    w.simulate_event(fingers(0., 0., TouchPhase::Started));
    for _ in 0..4 {
        w.simulate_event(fingers(-90., 0., TouchPhase::Moved));
        go_on(w, &mut clock, 1);
    }
    w.simulate_event(fingers(0., 0., TouchPhase::Ended));
    let mut places = Vec::new();
    for _ in 0..120 {
        go_on(w, &mut clock, 1);
        let quick = w.update(|_, c| browser.read(c).quick.clone().unwrap());
        let (offset, last) = w.update(|_, c| quick.read(c).swiped_to());
        if last {
            places.push(offset);
        }
    }
    // In from the one before, a little by at the most, and back.
    assert!(places.len() > 60, "{places:?}");
    let by = places.iter().copied().fold(0., f32::max);
    assert!(by < 0.35, "{places:?}");
    let first_by = places.iter().position(|at| *at >= 0.);
    let after = &places[first_by.unwrap_or(places.len())..];
    assert!(after.iter().all(|at| *at > -0.05), "{places:?}");
    assert_eq!(places.last(), Some(&0.));
}

/// Fingers resting on a touchpad, which tells of no start, hold the last file
/// where they have it.
#[skaera::test]
fn the_last_file_stays_with_the_fingers(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.txt", "b.txt"] {
        fs::write(root.path().join(name), name).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "a.txt");
    opened(w, &browser);
    w.simulate_mouse_move(point(px(500.), px(325.)), None, Modifiers::default());
    let mut clock = TestClock::freeze();
    w.update(|_, c| c.set_animations_enabled(true));
    let swiped_to = |w: &mut VisualTestContext| {
        let quick = w.update(|_, c| browser.read(c).quick.clone().unwrap());
        w.update(|_, c| quick.read(c).swiped_to())
    };
    while !swiped_to(w).1 {
        w.simulate_event(fingers(-60., 0., TouchPhase::Moved));
        go_on(w, &mut clock, 1);
    }
    let (held, _) = swiped_to(w);
    assert!(held < -0.1, "{held}");
    go_on(w, &mut clock, 12);
    assert_eq!(swiped_to(w), (held, true));
    w.simulate_event(fingers(0., 0., TouchPhase::Ended));
    go_on(w, &mut clock, 90);
    assert_eq!(swiped_to(w), (0., true));
}

/// Its controls hide themselves after a while: should that come as it closes,
/// the folder keeps the keyboard.
#[skaera::test]
fn a_closing_preview_never_takes_the_keyboard_back(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "Lake.jpg");
    shows_picture(w, &browser);
    let mut clock = TestClock::freeze();
    go_on(w, &mut clock, 60);
    w.simulate_mouse_move(point(px(500.), px(325.)), None, Modifiers::default());
    w.simulate_keystrokes("escape");
    go_on(w, &mut clock, 1);
    clock.advance(crate::quick::LEAVE.as_millis() as u64);
    w.cx.executor().advance_clock(crate::quick::LEAVE);
    w.run_until_parked();
    w.update(|w, c| assert!(browser.read(c).focus.contains_focused(w, c)));
}

/// A tap shows a file here and a click opens it in its app, at any size and
/// whichever click opens; each has its setting. A tap opens a folder too.
#[skaera::test]
fn a_tap_shows_a_file_and_a_click_opens_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), "a").unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    let press = |w: &mut VisualTestContext, id: &'static str, finger: bool| {
        until(w, |w| w.debug_bounds(id).is_some());
        let at = w.debug_bounds(id).unwrap().center();
        if finger {
            w.simulate_event(ScrollWheelEvent {
                position: at,
                delta: ScrollDelta::Pixels(Default::default()),
                touch_phase: TouchPhase::Started,
                ..Default::default()
            });
        }
        w.simulate_mouse_move(at, None, Modifiers::default());
        w.simulate_click(at, Modifiers::default());
        if finger {
            let position = point(px(-10000.), px(-10000.));
            w.simulate_event(MouseExitEvent {
                position,
                pressed_button: None,
                modifiers: Modifiers::default(),
            });
        }
        w.run_until_parked();
    };
    let launched = |w: &mut VisualTestContext| {
        w.update(|_, c| browser.update(c, |s, _| s.test_launches.replace(vec![]).unwrap().len()))
    };
    let set = |w: &mut VisualTestContext, cmd: Cmd| {
        w.update(|w, c| browser.update(c, |s, c| s.dispatch(cmd, w, c)));
        w.run_until_parked();
    };
    let kept = tempfile::tempdir().unwrap();
    w.update(|_, c| {
        browser.update(c, |s, _| {
            s.test_launches = Some(vec![]);
            s.settings_path = Some(kept.path().join("settings"));
            // In the folder, not the list a narrow window starts on.
            s.at_start = false;
        })
    });
    // Which click opens, and whether what it is, is a finger's, shown here.
    for (wide, double) in [(1000., false), (1000., true), (390., false), (390., true)] {
        w.simulate_resize(size(px(wide), px(800.)));
        set(w, Cmd::SetDoubleClick(double));
        for changed in [false, true] {
            for finger in [true, false] {
                press(w, "entry-a.txt", finger);
                let shows = names(w, &browser).is_some();
                let opens = launched(w) == 1;
                let how = format!("{wide} {double} {changed} {finger}");
                // The mouse only chooses, by one click of two.
                let acts = finger || !double;
                assert_eq!(shows, acts && finger != changed, "{how}");
                assert_eq!(opens, acts && finger == changed, "{how}");
                if shows {
                    w.simulate_keystrokes("escape");
                    until(w, |w| w.debug_bounds("quick-look").is_none());
                }
                // Not the second of a double click.
                w.update(|_, c| browser.update(c, |s, _| s.last_activation = None));
            }
            set(w, Cmd::ToggleTapPreview);
            set(w, Cmd::ToggleClickPreview);
        }
    }
    press(w, "entry-folder", true);
    let inside = root.path().join("folder");
    until(w, |w| {
        w.update(|_, c| browser.read(c).here().path == inside)
    });
}

fn quick_of(
    w: &mut VisualTestContext,
    browser: &Entity<Browser>,
) -> Entity<crate::quick::QuickView> {
    w.update(|_, c| browser.read(c).quick.clone().unwrap())
}

#[skaera::test]
fn words_are_found_in_a_text_and_gone_to(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let mut lines: Vec<String> = (0..3000).map(|at| format!("line {at}")).collect();
    lines[2500] = "a Lighthouse at last".into();
    lines[10] = "the lighthouse".into();
    fs::write(root.path().join("a.txt"), lines.join("\n")).unwrap();
    fs::write(root.path().join("b.txt"), "another").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.txt");
    until(w, |w| w.update(|_, c| quick_text(&browser, c).is_some()));
    opened(w, &browser);
    let quick = quick_of(w, &browser);
    let found = |w: &mut VisualTestContext| w.update(|_, c| quick.read(c).found());
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    assert!(w.debug_bounds("quick-find-next").is_some());
    w.simulate_input("LIGHT");
    until(w, |w| found(w) == Some((1, 2)));
    let first = depth(w, &browser);
    // Keys go to the field now: these neither step nor scroll.
    w.simulate_keystrokes("left right");
    assert_eq!(names(w, &browser).as_deref(), Some("a.txt"));
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert_eq!(found(w), Some((2, 2)));
    assert!(depth(w, &browser) > first + px(20_000.));
    // Round to the first, and back again.
    w.simulate_keystrokes("enter");
    assert_eq!(found(w), Some((1, 2)));
    w.simulate_keystrokes("shift-enter");
    assert_eq!(found(w), Some((2, 2)));
    w.simulate_input("x");
    until(w, |w| found(w) == Some((0, 0)));
    // Escape empties it, then closes it, then closes the preview.
    w.simulate_keystrokes("escape escape");
    w.run_until_parked();
    assert!(!w.update(|_, c| quick.read(c).finds()));
    assert_eq!(names(w, &browser).as_deref(), Some("a.txt"));
    // The next file has nothing left of it.
    w.simulate_keystrokes("ctrl-f");
    w.run_until_parked();
    click(w, "quick-close");
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("b.txt"));
    assert_eq!(found(w), None);
}

#[skaera::test]
fn words_are_found_in_a_table_and_brought_into_view(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let rows: Vec<String> = (0..500)
        .map(|at| {
            (0..40)
                .map(|on| format!("cell {at}x{on}"))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect();
    fs::write(root.path().join("a.csv"), rows.join("\n")).unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.csv");
    until(w, |w| {
        w.update(|_, c| {
            let quick = browser.read(c).quick.as_ref().unwrap().read(c);
            matches!(quick.content(), Content::Table(_))
        })
    });
    opened(w, &browser);
    let quick = quick_of(w, &browser);
    w.simulate_keystrokes("ctrl-f");
    w.simulate_input("cell 400x39");
    until(w, |w| {
        w.update(|_, c| quick.read(c).found()) == Some((1, 1))
    });
    assert!(depth(w, &browser) > px(10_000.));
    let across = w.update(|_, c| quick.read(c).table_across());
    assert!(across > 1000.);
    // The keyboard goes along it too.
    w.simulate_keystrokes("escape escape shift-left");
    assert!(w.update(|_, c| quick.read(c).table_across()) < across);
}

#[skaera::test]
fn a_file_that_comes_beside_the_one_shown_can_be_gone_to(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("a.txt"), "a").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "a.txt");
    opened(w, &browser);
    let quick = quick_of(w, &browser);
    // The watch waits a moment for a burst of changes to settle.
    let next = |w: &mut VisualTestContext| {
        w.cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        w.update(|_, c| quick.read(c).has_next())
    };
    assert!(!next(w));
    fs::write(root.path().join("b.txt"), "b").unwrap();
    until(w, |w| next(w));
    fs::remove_file(root.path().join("b.txt")).unwrap();
    until(w, |w| !next(w));
}

#[skaera::test]
fn an_archive_and_a_folder_list_what_is_in_them(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("all/in")).unwrap();
    fs::write(root.path().join("all/in/a.txt"), "a").unwrap();
    let mut made = zip::ZipWriter::new(fs::File::create(root.path().join("b.zip")).unwrap());
    let plain = zip::write::SimpleFileOptions::default();
    made.start_file("top/in/a.txt", plain).unwrap();
    made.finish().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    for (name, rows) in [("b.zip", 3), ("all", 1)] {
        look(w, &browser, name);
        let quick = quick_of(w, &browser);
        until(w, |w| {
            w.update(|_, c| match quick.read(c).content() {
                Content::Rows(_) => quick.read(c).content().rows() == Some(rows),
                _ => false,
            })
        });
        until(w, |w| w.debug_bounds("quick-does").is_some());
        w.simulate_keystrokes("escape");
        w.run_until_parked();
    }
    look(w, &browser, "all");
    opened(w, &browser);
    click(w, "quick-does");
    until(w, |w| {
        w.update(|_, c| browser.read(c).entries.iter().any(|e| e.name == "in"))
    });
}

/// One that's been gone past has its Open with button still: the focus is on the one of
/// the file shown, only.
#[skaera::test]
fn a_file_beside_the_one_shown_shares_no_focus_with_it(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    for name in ["a.dat", "b.dat"] {
        fs::write(root.path().join(name), [0, 1, 2, 0, 255]).unwrap();
    }
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    // The next file's there at once: a test's window runs no frames.
    w.update(|_, c| {
        c.set_animations_enabled(false);
        browser.update(c, |s, _| s.animations = false);
    });
    look(w, &browser, "a.dat");
    until(w, |w| w.debug_bounds("quick-does").is_some());
    w.simulate_keystrokes("right");
    until(w, |w| names(w, &browser).as_deref() == Some("b.dat"));
    until(w, |w| w.debug_bounds("quick-name-beside").is_none());
    until(w, |w| w.debug_bounds("quick-does").is_some());
    let middle = point(px(500.), px(325.));
    w.simulate_mouse_move(middle, None, Modifiers::default());
    w.simulate_event(ScrollWheelEvent {
        position: middle,
        delta: ScrollDelta::Pixels(point(px(300.), px(0.))),
        touch_phase: TouchPhase::Moved,
        ..Default::default()
    });
    w.run_until_parked();
    assert!(w.debug_bounds("quick-name-beside").is_some());
    let ring = w.update(|_, c| browser.read(c).ring.clone());
    w.update(|win, _| ring.existing(&"quick-does".into()).unwrap().focus(win));
    w.update(|window, _| window.refresh());
    w.run_until_parked();
    let named = w
        .a11y_focused()
        .and_then(|node| node.label().map(str::to_owned));
    assert_eq!(named.as_deref(), Some("Open with"));
}

#[skaera::test]
fn a_picture_is_cropped_by_a_pointer_a_finger_and_the_keys(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Lake.jpg");
    opened(w, &browser);
    shows_picture(w, &browser);
    click(w, "quick-edit");
    until(w, |w| w.debug_bounds("quick-crop").is_some());
    let whole = w.debug_bounds("quick-crop").unwrap();
    let corner = |share: f32| {
        point(
            whole.left() + whole.size.width * share,
            whole.top() + whole.size.height * share,
        )
    };
    let none = Modifiers::default();
    let near = |w: &mut VisualTestContext, share: f32| {
        w.run_until_parked();
        let now = w.debug_bounds("quick-crop").unwrap();
        let (wide, tall) = (
            now.size.width / whole.size.width,
            now.size.height / whole.size.height,
        );
        assert!(
            (wide - share).abs() < 0.02 && (tall - share).abs() < 0.02,
            "{wide} {tall}, not {share}"
        );
    };
    w.simulate_mouse_down(corner(1.), MouseButton::Left, none);
    w.simulate_mouse_move(corner(0.75), MouseButton::Left, none);
    w.simulate_mouse_up(corner(0.75), MouseButton::Left, none);
    near(w, 0.75);
    // A finger, from the corner where it is now.
    let finger = |by, touch_phase| ScrollWheelEvent {
        position: corner(0.75),
        delta: ScrollDelta::Pixels(by),
        touch_phase,
        ..Default::default()
    };
    w.simulate_event(finger(point(px(0.), px(0.)), TouchPhase::Started));
    w.simulate_event(finger(corner(0.5) - corner(0.75), TouchPhase::Moved));
    w.simulate_event(finger(point(px(0.), px(0.)), TouchPhase::Ended));
    near(w, 0.5);
    assert_eq!(names(w, &browser).as_deref(), Some("Lake.jpg"));
    click(w, "quick-save");
    until(w, |w| {
        w.update(|_, c| browser.read(c).menu_shown().is_some())
    });
    w.simulate_keystrokes("down enter");
    let copy = root.path().join("Lake (copy).jpg");
    until(w, |_| copy.exists());
    let made = image::open(&copy).unwrap();
    assert_eq!((made.width(), made.height()), (20, 10));
}

#[skaera::test]
fn ten_seconds_on_and_back(cx: &mut TestAppContext) {
    let root = with_sound();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Silence.wav");
    opened(w, &browser);
    until(w, |w| w.debug_bounds("quick-on").is_some());
    let quick = quick_of(w, &browser);
    let at = |w: &mut VisualTestContext| w.update(|_, c| quick.read(c).seeking().unwrap().0);
    let was = at(w);
    click(w, "quick-on");
    assert!((at(w) - was - 10.).abs() < 1., "{}", at(w));
    w.simulate_keystrokes("shift-right");
    assert!((at(w) - was - 20.).abs() < 1.5, "{}", at(w));
    click(w, "quick-back");
    w.simulate_keystrokes("shift-left shift-left shift-left");
    assert!(at(w) < 1.5, "{}", at(w));
    assert_eq!(names(w, &browser).as_deref(), Some("Silence.wav"));
}

/// The press that opens it may last, and the key repeats itself meanwhile.
#[skaera::test]
fn space_held_down_stops_a_sound_once(cx: &mut TestAppContext) {
    let root = with_sound();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    look(w, &browser, "Silence.wav");
    opened(w, &browser);
    let quick = quick_of(w, &browser);
    let plays = |w: &mut VisualTestContext| w.update(|_, c| quick.read(c).plays().unwrap());
    let space = |w: &mut VisualTestContext, is_held| {
        w.simulate_event(skaera::KeyDownEvent {
            keystroke: skaera::Keystroke::parse("space").unwrap(),
            is_held,
            keycode: None,
        });
        w.run_until_parked();
    };
    until(w, |w| plays(w));
    space(w, true);
    std::thread::sleep(std::time::Duration::from_millis(100));
    w.run_until_parked();
    assert!(plays(w), "the press that opened it");
    space(w, false);
    until(w, |w| !plays(w));
    for _ in 0..3 {
        space(w, true);
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    w.run_until_parked();
    assert!(!plays(w));
    assert_eq!(names(w, &browser).as_deref(), Some("Silence.wav"));
}

/// A click puts the controls away too, with nothing playing, and a hand that
/// shakes doesn't bring them back.
#[skaera::test]
fn a_click_puts_the_controls_away(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "Lake.jpg");
    opened(w, &browser);
    shows_picture(w, &browser);
    let quick = quick_of(w, &browser);
    let shown = |w: &mut VisualTestContext| w.update(|_, c| quick.read(c).has_controls());
    let to = |w: &mut VisualTestContext, x: f32| {
        w.simulate_mouse_move(point(px(x), px(420.)), None, Modifiers::default());
        w.run_until_parked();
    };
    let click = |w: &mut VisualTestContext| {
        w.simulate_click(point(px(300.), px(420.)), Modifiers::default());
        w.executor().advance_clock(skaera::widgets::picture::MEDIA_TAP_DELAY);
        w.run_until_parked();
    };
    to(w, 300.);
    assert!(shown(w));
    click(w);
    assert!(!shown(w), "put away");
    to(w, 302.);
    assert!(!shown(w), "a hand that shakes");
    click(w);
    assert!(shown(w), "back by a click");
    click(w);
    to(w, 360.);
    assert!(shown(w), "back by moving");
}

/// A finger's tap does the same, though it's told as a pointer that comes, and
/// goes off the window after.
#[skaera::test]
fn a_tap_puts_the_controls_away(cx: &mut TestAppContext) {
    let root = with_picture();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1000.), px(650.)));
    look(w, &browser, "Lake.jpg");
    opened(w, &browser);
    shows_picture(w, &browser);
    let quick = quick_of(w, &browser);
    let tap = |w: &mut VisualTestContext| {
        let (at, away) = (point(px(300.), px(420.)), point(px(-10000.), px(-10000.)));
        let none = Modifiers::default();
        w.simulate_event(ScrollWheelEvent {
            position: at,
            ..fingers(0., 0., TouchPhase::Started)
        });
        w.simulate_mouse_move(at, None, none);
        w.simulate_click(at, none);
        w.simulate_mouse_move(away, None, none);
        w.simulate_event(MouseExitEvent {
            position: away,
            pressed_button: None,
            modifiers: none,
        });
        w.executor().advance_clock(skaera::widgets::picture::MEDIA_TAP_DELAY);
        w.run_until_parked();
        w.update(|_, c| quick.read(c).has_controls())
    };
    w.simulate_mouse_move(point(px(500.), px(300.)), None, Modifiers::default());
    w.simulate_mouse_move(point(px(520.), px(300.)), None, Modifiers::default());
    assert!(w.update(|_, c| quick.read(c).has_controls()));
    assert!(!tap(w), "put away");
    assert!(tap(w), "back");
    assert!(!tap(w), "and away again");
}

struct Fading;
impl skaera::Render for Fading {
    fn render(
        &mut self,
        _: &mut skaera::Window,
        _: &mut skaera::Context<Self>,
    ) -> impl skaera::IntoElement {
        use skaera::{ParentElement, Styled};
        let picture = crate::quick::QuickView::fading_picture(0.25);
        skaera::div().relative().size_full().child(picture)
    }
}
/// The folder's picture of a video goes bit by bit, not all at once.
#[skaera::test]
fn a_videos_small_picture_fades(cx: &mut TestAppContext) {
    let (_, w) = cx.add_window_view(|_, _| Fading);
    w.run_until_parked();
    w.update(|w, _| {
        let drawn = w.rendered_scene().polychrome_sprites();
        assert_eq!(drawn.len(), 1);
        assert!((drawn[0].opacity - 0.25).abs() < 0.001);
    });
}

#[skaera::test]
fn quick_view_keeps_folder_order_and_restores_a_paused_clip(cx: &mut TestAppContext) {
    let root = with_picture();
    fs::write(root.path().join("Middle.txt"), "skip").unwrap();
    fs::write(
        root.path().join("Video.mp4"),
        include_bytes!("../../tests/fixtures/poster-black-start.mp4"),
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(1040.), px(720.)));
    look(w, &browser, "Lake.jpg");
    opened(w, &browser);
    shows_picture(w, &browser);
    let quick = quick_of(w, &browser);
    assert!(w.debug_bounds("media-filmstrip").is_none());
    w.simulate_keystrokes("right");
    assert_eq!(names(w, &browser).as_deref(), Some("Middle.txt"));
    w.simulate_keystrokes("right");
    assert_eq!(names(w, &browser).as_deref(), Some("Video.mp4"));
    until(w, |w| w.update(|_, cx| quick.read(cx).plays().is_some()));
    // Keyboard navigation slides the page. Its playback controls take over
    // once the video is more than halfway into the window.
    let mut clock = TestClock::freeze();
    go_on(w, &mut clock, 45);
    assert!(w.debug_bounds("media-filmstrip").is_none());
    let seek = w.debug_bounds("quick-seek").unwrap();
    let play = w.debug_bounds("quick-play").unwrap();
    assert!(play.right() < seek.left());
    assert!((f32::from(play.center().y - seek.center().y)).abs() < 1.);
    assert!(w.debug_bounds("quick-back").is_none() && w.debug_bounds("quick-on").is_none());
    let at = seek.center();
    w.simulate_click(at, Modifiers::default());
    w.run_until_parked();
    let before = w.update(|_, cx| quick.read(cx).seeking().unwrap().0);
    assert!(before > 0.);
    w.simulate_keystrokes("left");
    assert_eq!(names(w, &browser).as_deref(), Some("Middle.txt"));
    w.simulate_keystrokes("right");
    w.run_until_parked();
    assert_eq!(names(w, &browser).as_deref(), Some("Video.mp4"));
    until(w, |w| {
        w.update(|_, cx| quick.read(cx).plays() == Some(false))
    });
    let after = w.update(|_, cx| quick.read(cx).seeking().unwrap().0);
    assert!((after - before).abs() < 1., "{before} to {after}");
}

#[skaera::test]
fn phone_playback_uses_the_space_above_the_seek_bar(cx: &mut TestAppContext) {
    let root = with_picture();
    fs::write(
        root.path().join("Video.mp4"),
        include_bytes!("../../tests/fixtures/poster-black-start.mp4"),
    )
    .unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.simulate_resize(size(px(360.), px(720.)));
    look(w, &browser, "Video.mp4");
    opened(w, &browser);
    until(w, |w| {
        w.debug_bounds("quick-play").is_some() && w.debug_bounds("quick-seek").is_some()
    });
    assert!(w.debug_bounds("media-filmstrip").is_none());
    let seek = w.debug_bounds("quick-seek").unwrap();
    assert!(seek.bottom() <= px(720.));
    assert!(w.debug_bounds("quick-back").is_none() && w.debug_bounds("quick-on").is_none());
    let play = w.debug_bounds("quick-play").unwrap();
    assert!((f32::from(play.center().x) - 180.).abs() < 1.);
    assert!((f32::from(play.center().y) - 360.).abs() < 1.);
    assert!(play.bottom() < seek.top());
    click(w, "quick-play");
    let quick = quick_of(w, &browser);
    until(w, |w| {
        w.update(|_, cx| quick.read(cx).plays() == Some(false))
    });
    let frame = w.debug_bounds("quick-video-frame").unwrap();
    let mut clock = TestClock::freeze();
    let at = point(px(60.), px(280.));
    w.simulate_click(at, Modifiers::default());
    w.executor().advance_clock(skaera::widgets::picture::MEDIA_TAP_DELAY);
    for visible in [false, true] {
        if visible {
            w.simulate_mouse_move(point(px(140.), px(280.)), None, Modifiers::default());
        }
        for _ in 0..20 {
            go_on(w, &mut clock, 1);
            assert_eq!(w.debug_bounds("quick-video-frame"), Some(frame));
        }
        assert_eq!(w.debug_bounds("quick-seek").is_some(), visible);
    }
    drop(clock);
    click(w, "quick-play");
    until(w, |w| {
        w.update(|_, cx| quick.read(cx).plays() == Some(true))
    });
}

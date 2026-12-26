//! Network locations, against a stand-in for gio.
use super::browser::until;
use crate::{Browser, Cmd, Surface};
use skaera::{EntityInputHandler, TestAppContext};
use std::path::Path;

#[skaera::test]
fn servers_connect_after_a_login_and_disconnect(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let gio = crate::network::tests::fake_gio(tools.path());
    let browse = tools.path().join("browse");
    std::fs::write(browse.join("holiday.jpg"), b"x").unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| browser.update(c, |s, _| s.gio = Some(gio.clone())));
    w.run_until_parked();
    // Nothing connected: no Network section, and no button to connect.
    assert!(w.debug_bounds("share").is_none());
    assert!(w.debug_bounds("connect-server").is_none());
    // An address typed in the location bar connects; the server asks who
    // is connecting.
    w.update(|w, c| browser.update(c, |s, c| s.dispatch(Cmd::Location, w, c)));
    w.update(|_, c| assert!(matches!(browser.read(c).surface, Some(Surface::Location))));
    w.update(|w, c| {
        browser.update(c, |s, c| {
            let field = s.field.clone().unwrap();
            field.update(c, |f, c| {
                f.select_all(c);
                f.replace_text_in_range(None, "smb://nas/photos", w, c)
            });
            s.dispatch(Cmd::Apply, w, c)
        })
    });
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Login)))
    });
    // A wrong password is turned down, and asked again.
    let log_in = |w: &mut skaera::VisualTestContext, password: &'static str| {
        w.update(|w, c| {
            browser.update(c, |s, c| {
                let form = s.login.as_ref().unwrap();
                let (user, pass) = (form.user.clone(), form.password.clone());
                user.update(c, |f, c| {
                    f.select_all(c);
                    f.replace_text_in_range(None, "me", w, c)
                });
                pass.update(c, |f, c| {
                    f.select_all(c);
                    f.replace_text_in_range(None, password, w, c)
                });
                s.dispatch(Cmd::Apply, w, c)
            })
        });
    };
    log_in(w, "guess");
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Notice(_))))
    });
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::ConnectTo("smb://nas/photos".into(), None, None), w, c)
        })
    });
    until(w, |w| {
        w.update(|_, c| matches!(browser.read(c).surface, Some(Surface::Login)))
    });
    // The right one opens the share where it's browsed, listed in Network.
    log_in(w, "secret");
    until(w, |w| w.debug_bounds("entry-holiday.jpg").is_some());
    w.update(|_, c| assert_eq!(browser.read(c).here().path, browse));
    until(w, |w| w.debug_bounds("share").is_some());
    // Disconnected, the tab goes Home.
    w.update(|w, c| {
        browser.update(c, |s, c| {
            s.dispatch(Cmd::Disconnect("smb://nas/photos/".into()), w, c)
        })
    });
    w.run_until_parked();
    w.update(|_, c| assert_ne!(browser.read(c).here().path, browse));
    let args = std::fs::read_to_string(tools.path().join("args")).unwrap();
    assert!(args.contains("-u"), "unmounted");
    assert!(!args.contains("secret"), "never in gio's arguments");
}

/// `gio mount -o` runs until it's stopped, and only prints when something is
/// plugged in: each window used to leave one behind for good.
#[skaera::test]
fn closing_a_window_ends_its_watch_for_devices(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let (gio, started) = (tools.path().join("gio"), tools.path().join("started"));
    let script = format!(
        "#!/bin/sh\n[ \"$1 $2\" = \"mount -o\" ] || exit 1\necho $$ > {0}.new\nmv {0}.new {0}\nexec sleep 60\n",
        started.display()
    );
    // Written by a shell, so no other test's fork holds it open for writing,
    // which would keep it from running.
    let written = std::process::Command::new("sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 700 \"$0\""])
        .args([gio.as_os_str(), script.as_ref()])
        .status()
        .unwrap();
    assert!(written.success());
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().to_owned(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, c| {
            s.gio = Some(gio.to_string_lossy().into_owned());
            s.watch_devices(c);
        })
    });
    until(w, |_| started.exists());
    let id = std::fs::read_to_string(&started).unwrap();
    let process = Path::new("/proc").join(id.trim());
    assert!(process.exists());
    drop(browser);
    w.update(|w, _| w.remove_window());
    w.run_until_parked();
    let closed = std::time::Instant::now();
    while process.exists() {
        assert!(closed.elapsed().as_secs() < 3, "gio is still running");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// None has the icon of a row nobody gave one.
#[skaera::test]
fn whats_plugged_in_or_connected_has_a_menu_with_icons(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let (browser, w) = cx.add_window_view(|w, c| Browser::new(root.path().into(), w, c));
    w.update(|_, c| {
        browser.update(c, |s, _| {
            let camera = crate::network::Device {
                name: "Camera".into(),
                uri: "gphoto2://camera/".into(),
                path: None,
                camera: true,
                folder: None,
            };
            let phone = crate::network::Device {
                name: "Phone".into(),
                uri: "mtp://phone/".into(),
                path: Some(root.path().into()),
                camera: false,
                folder: None,
            };
            s.devices = vec![camera.clone(), phone.clone()];
            let share = crate::network::Share {
                name: "photos on nas".into(),
                uri: "smb://nas/photos".into(),
                path: root.path().into(),
            };
            let icons = |choices| {
                let rows = s.label_rows(choices, true).into_iter();
                rows.map(|(label, _)| (label.name, label.symbol))
                    .collect::<Vec<_>>()
            };
            let of = |name: &str, symbol| (name.to_owned(), symbol);
            assert_eq!(icons(s.device_choices(&camera)), [of("Mount", "camera")]);
            assert_eq!(icons(s.device_choices(&phone)), [of("Unmount", "eject")]);
            assert_eq!(
                icons(s.share_choices(&share)),
                [of("Copy address", "copy"), of("Disconnect", "eject")]
            );
            for (label, _) in s.label_rows(s.place_choices(root.path()), true) {
                assert_ne!(label.symbol, "menu", "{}", label.name);
            }
        })
    });
}

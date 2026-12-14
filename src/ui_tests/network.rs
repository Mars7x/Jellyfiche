//! Network locations, against a stand-in for gio.
use super::browser::until;
use crate::{Browser, Cmd, Surface};
use skaera::{EntityInputHandler, TestAppContext};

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

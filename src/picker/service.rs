//! The desktop's file picker, as Jellyfiche: `jellyfiche --portal` answers
//! xdg-desktop-portal's file chooser over D-Bus. The portal starts it when an
//! app first asks (`data/io.github.Mars7x.Jellyfiche.Picker.service`),
//! and it stops by itself once nothing has asked for a while.
//!
//! Each request waits, on the bus's own thread, for its window to answer.
//! Every request is answered: a window that goes without choosing, however it
//! goes, has cancelled ([`Reply`]).
use super::request::{Answer, Ask, Call, Options};
use async_channel::{Receiver, Sender};
use zbus::{ObjectServer, zvariant::OwnedObjectPath};

pub const NAME: &str = "io.github.Mars7x.Jellyfiche.Picker";
const PATH: &str = "/org/freedesktop/portal/desktop";

/// The portal's word for how a request ended.
const PICKED: u32 = 0;
const CANCELLED: u32 = 1;
const FAILED: u32 = 2;

/// Where a window's answer goes. Dropped unanswered, it cancels.
pub struct Reply(Option<Sender<Option<Answer>>>);
impl Reply {
    pub fn new() -> (Self, Receiver<Option<Answer>>) {
        let (send, receive) = async_channel::bounded(1);
        (Reply(Some(send)), receive)
    }
    pub fn send(&mut self, answer: Answer) {
        if let Some(to) = self.0.take() {
            let _ = to.try_send(Some(answer));
        }
    }
}
impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(to) = self.0.take() {
            let _ = to.try_send(None);
        }
    }
}

/// A request on its way to a window.
pub struct Asked {
    pub ask: Ask,
    pub reply: Reply,
    /// Says something, or closes, once the app no longer wants it.
    pub withdrawn: Receiver<()>,
}

struct FileChooser {
    windows: Sender<Asked>,
}

impl FileChooser {
    async fn ask(
        &self,
        handle: OwnedObjectPath,
        ask: Ask,
        server: &ObjectServer,
    ) -> (u32, Options) {
        let (withdraw, withdrawn) = async_channel::bounded(1);
        // For the app to take its request back by.
        let request = Request { withdraw };
        let listed = server.at(&handle, request).await.unwrap_or(false);
        let (reply, answer) = Reply::new();
        let asked = Asked {
            ask,
            reply,
            withdrawn,
        };
        let result = match self.windows.send(asked).await {
            Ok(()) => answer.recv().await.ok().flatten(),
            Err(_) => return (FAILED, Options::new()),
        };
        if listed {
            let _ = server.remove::<Request, _>(&handle).await;
        }
        match result {
            Some(answer) => (PICKED, answer.wire()),
            None => (CANCELLED, Options::new()),
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    async fn open_file(
        &self,
        handle: OwnedObjectPath,
        app_id: &str,
        parent_window: &str,
        title: &str,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Options) {
        let mut ask = Ask::read(Call::Open, parent_window, title, options);
        ask.app = app_id.to_owned();
        self.ask(handle, ask, server).await
    }
    async fn save_file(
        &self,
        handle: OwnedObjectPath,
        app_id: &str,
        parent_window: &str,
        title: &str,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Options) {
        let mut ask = Ask::read(Call::Save, parent_window, title, options);
        ask.app = app_id.to_owned();
        self.ask(handle, ask, server).await
    }
    async fn save_files(
        &self,
        handle: OwnedObjectPath,
        app_id: &str,
        parent_window: &str,
        title: &str,
        options: Options,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> (u32, Options) {
        let mut ask = Ask::read(Call::SaveFiles, parent_window, title, options);
        ask.app = app_id.to_owned();
        self.ask(handle, ask, server).await
    }
}

/// One request while it's open, for the app to close.
struct Request {
    withdraw: Sender<()>,
}
#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Request {
    async fn close(&self) {
        let _ = self.withdraw.try_send(());
    }
}

/// Adds the file that tells xdg-desktop-portal of the picker, for the user alone.
/// It looks only outside the sandbox. Where that is.
pub fn offer() -> std::io::Result<std::path::PathBuf> {
    let dir = jellyfiche_core::dirs::data_dir()
        .ok_or(std::io::ErrorKind::NotFound)?
        .join("xdg-desktop-portal/portals");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join("jellyfiche.portal");
    std::fs::write(&file, include_str!("../../data/jellyfiche.portal"))?;
    Ok(file)
}

/// Starts answering on `connection`; requests arrive at the receiver.
pub async fn serve(connection: &zbus::Connection) -> zbus::Result<Receiver<Asked>> {
    let (windows, asked) = async_channel::unbounded();
    connection
        .object_server()
        .at(PATH, FileChooser { windows })
        .await?;
    // Last, so nothing is asked before there's something to answer.
    connection.request_name(NAME).await?;
    Ok(asked)
}

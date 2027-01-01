//! Map the browser's authorized locations and commands to Jellyfiche Quick Look.
use super::*;

use skaera::{ClipboardItem, Div, Window, div};
pub struct Frame {
    pub origin: quick::Origin,
    pub image: Option<std::sync::Arc<skaera::RenderImage>>,
}
pub type Frames = Rc<std::cell::RefCell<std::collections::HashMap<Place, Frame>>>;

#[derive(Clone)]
pub enum Cmd {
    Close,
    QuickStep(i32),
    QuickTurn(i32),
    CopyChosen,
    CopyText(String),
    File(&'static str, Place, u64),
}
#[derive(Default)]
pub struct Session {
    items: Option<Rc<view::Files>>,
    at: usize,
    opening: bool,
}
impl Browser {
    pub fn open(&mut self, items: Rc<view::Files>, at: usize, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.previews = Session {
            items: Some(items),
            at,
            opening: true,
        };
        cx.notify();
    }
    pub fn current_preview(&self) -> Option<Place> {
        Some(self.previews.items.as_ref()?.item(self.previews.at)?.0)
    }
    pub(super) fn preview_origin(&self) -> Option<quick::Origin> {
        let frame = self.frames.borrow().get(&self.current_preview()?)?.origin;
        let viewport = self.scroll.0.borrow().base_handle.bounds();
        let visible = frame.bounds.intersect(&viewport).size.height;
        (visible > frame.bounds.size.height * 0.5).then_some(frame)
    }
    fn next_file(&self, at: usize, by: i32) -> Option<usize> {
        let files = self.previews.items.as_ref()?;
        jellyfiche_core::catalog::next_file(at, by, false, |i| files.entry(i))
            .map(|(index, _)| index)
    }
    fn preview_item(&self, at: usize) -> Option<quick::Item> {
        let (place, entry) = self.previews.items.as_ref()?.item(at)?;
        let source = Source::new(&place, &self.library).ok()?;
        // Use a stable, grant-relative identity for playback history. Reads go
        // through Source and the coordinated snapshot held by the page.
        Some(quick::Item {
            path: PathBuf::from(place.root.to_string()).join(&place.relative),
            entry,
            fixed: true,
            small: self
                .frames
                .borrow()
                .get(&place)
                .and_then(|f| f.image.clone()),
            leads: None,
            source,
        })
    }
    fn show_preview(
        &mut self,
        at: usize,
        by: i32,
        slides: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.preview_item(at) else {
            return;
        };
        self.previews.at = at;
        let beside = [-1, 1].map(|delta| self.preview_item(self.next_file(at, delta)?));
        if let Some(view) = self.quick.clone().filter(|v| !v.read(cx).is_closing()) {
            view.update(cx, |v, cx| v.show(item, beside, by, slides, w, cx));
        } else {
            self.present_quick(item, beside, self.preview_origin(), w, cx)
        }
    }
    pub fn update_preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.previews.opening) {
            self.show_preview(self.previews.at, 0, false, w, cx);
        }
        if let Some(view) = self.quick.clone()
            && view.read(cx).is_gone()
        {
            view.update(cx, |v, cx| v.drop_pictures(cx));
            self.quick = None;
            self.previews = Default::default();
        }
    }
    pub fn dispatch(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        self.close_menu();
        if matches!(cmd, Cmd::Close | Cmd::File(..))
            && let Some(view) = self.quick.clone()
        {
            let into = self.preview_origin();
            view.update(cx, |v, cx| v.close(into, cx));
        }
        match cmd {
            Cmd::Close => {}
            Cmd::File(id, place, inode) => self.file_action(id, place, inode, cx),
            Cmd::QuickStep(by) | Cmd::QuickTurn(by) => {
                if let Some(at) = self.next_file(self.previews.at, by) {
                    self.show_preview(at, by, matches!(cmd, Cmd::QuickStep(_)), w, cx)
                }
            }
            Cmd::CopyChosen => {
                if let Some(view) = self.quick.clone() {
                    view.update(cx, |v, cx| v.copy_chosen(cx));
                }
            }
            Cmd::CopyText(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
        }
        cx.notify()
    }
    pub fn quick_menu(&mut self, cx: &mut Context<Self>) {
        if let Some((p, entry)) = self
            .previews
            .items
            .as_ref()
            .and_then(|f| f.item(self.previews.at))
        {
            self.show_actions(p, entry.inode, view::MenuAt::Button("quick-name"), cx);
        }
    }
    pub fn preview_layer(&self, cx: &mut Context<Self>) -> Div {
        let view = self.quick.clone().unwrap();
        div()
            .size_full()
            .children(self.quick_view(cx))
            .on_key_down(cx.listener(move |s, e: &skaera::KeyDownEvent, w, cx| {
                if s.menu_shown().is_some() {
                    return;
                }
                let key = e.keystroke.key.as_str();
                if view.update(cx, |v, cx| v.key(key, e.is_held, w, cx)) {
                    cx.stop_propagation();
                    return;
                }
                match key {
                    "escape" => s.dispatch(Cmd::Close, w, cx),
                    "left" | "right" if !view.read(cx).typing_find(w, cx) => {
                        let by = if key == "left" { -1 } else { 1 };
                        if let Some(at) = s.next_file(s.previews.at, by) {
                            s.show_preview(at, by, true, w, cx)
                        }
                    }
                    _ => {}
                }
            }))
    }
}

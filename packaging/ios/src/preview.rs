//! Map the browser's authorized locations and commands to Jellyfiche Quick Look.
use super::*;

use skaera::{
    ClipboardItem, Div, Pixels, Point, Window, div,
    widgets::{Menu, MenuItem, PopoverMenu},
};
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
    File(&'static str),
}
#[derive(Default)]
pub struct Session {
    items: Option<Rc<view::Files>>,
    at: usize,
    opening: bool,
    menu: Option<(Option<Point<Pixels>>, Vec<(String, Cmd)>)>,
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
            menu: None,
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
        let Some(view) = self.quick.clone() else {
            return;
        };
        self.previews.menu = None;
        let into = self.preview_origin();
        match cmd {
            Cmd::Close => view.update(cx, |v, cx| v.close(into, cx)),
            Cmd::QuickStep(by) | Cmd::QuickTurn(by) => {
                if let Some(at) = self.next_file(self.previews.at, by) {
                    self.show_preview(at, by, matches!(cmd, Cmd::QuickStep(_)), w, cx)
                }
            }
            Cmd::CopyChosen => view.update(cx, |v, cx| v.copy_chosen(cx)),
            Cmd::CopyText(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Cmd::File(id) => {
                let Some((place, entry)) = self
                    .previews
                    .items
                    .as_ref()
                    .and_then(|files| files.item(self.previews.at))
                else {
                    return;
                };
                view.update(cx, |v, cx| v.close(into, cx));
                self.file_action(id, place, entry.inode, cx)
            }
        }
        cx.notify()
    }
    pub fn menu_shown(&self) -> Option<&[(String, Cmd)]> {
        self.previews
            .menu
            .as_ref()
            .map(|(_, items)| items.as_slice())
    }
    pub fn choice_menu(
        &mut self,
        rows: Vec<(String, Cmd)>,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.previews.menu = Some((Some(at), rows));
        cx.notify()
    }
    pub fn quick_menu(&mut self, cx: &mut Context<Self>) {
        let mut rows = vec![("Copy".into(), Cmd::File("copy"))];
        if !self.recent {
            rows.extend([
                ("Move".into(), Cmd::File("move")),
                ("Rename".into(), Cmd::File("rename")),
                ("Delete".into(), Cmd::File("delete")),
            ]);
        }
        self.previews.menu = Some((None, rows));
        cx.notify();
    }
    pub fn preview_layer(&self, cx: &mut Context<Self>) -> Div {
        let view = self.quick.clone().unwrap();
        let layer = div()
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
            }));
        let Some((point, rows)) = &self.previews.menu else {
            return layer;
        };
        let mut menu = Menu::new();
        for (i, (label, cmd)) in rows.iter().enumerate() {
            let owner = cx.entity().downgrade();
            let cmd = cmd.clone();
            menu = menu.item(
                MenuItem::new(format!("quick-{i}"), label.clone()).on_activate(move |w, cx| {
                    let _ = owner.update(cx, |s, cx| s.dispatch(cmd.clone(), w, cx));
                }),
            );
        }
        let owner = cx.entity().downgrade();
        let menu = PopoverMenu::new("quick-menu", menu)
            .glass(true)
            .touch(true)
            .open(true)
            .on_close(move |_, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.previews.menu = None;
                    cx.notify()
                });
            });
        layer.child(if let Some(point) = point {
            menu.at(*point)
        } else {
            menu.anchor(
                self.menu_buttons
                    .borrow()
                    .get("quick-name")
                    .copied()
                    .unwrap_or_default(),
            )
        })
    }
}

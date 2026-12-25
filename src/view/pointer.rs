//! Clicks and presses.
use super::*;

impl Browser {
    pub(super) fn accept_file_click(
        &mut self,
        ev: &ClickEvent,
        name: &std::ffi::OsStr,
        inode: u64,
    ) -> bool {
        let pressed = self.pressed.take();
        if !ev.standard_click()
            || !pressed.is_some_and(|(_, n, i)| n == name && i == inode)
            || self.press_origin.as_ref() != Some(&self.here().path)
        {
            return false;
        }
        if super::moved_click(ev) {
            return false;
        }
        let plain = !ev.modifiers().control && !ev.modifiers().shift && !self.select;
        // With double-click to open, a single click only selects. A tap opens.
        if plain && self.preferences.double_click && !self.fingered && ev.click_count() == 1 {
            let hit = matches!(self.surface, Some(Surface::Search))
                .then(|| {
                    self.search_hits
                        .iter()
                        .position(|h| h.path.as_os_str() == name && h.inode == inode)
                })
                .flatten();
            if let Some(pos) = hit {
                self.result_index = Some(pos);
                self.result_clicked = false;
            } else {
                let tab = self.here_mut();
                tab.selected.clear();
                tab.selected.insert(name.to_os_string(), inode);
                tab.anchor = Some(name.to_os_string());
            }
            return false;
        }
        let path = self.here().path.join(name);
        if ev.click_count() > 1
            && self.last_activation.as_ref().is_some_and(|(p, i, when)| {
                crate::motion::elapsed(*when) < std::time::Duration::from_millis(600)
                    && p == &path
                    && *i == inode
            })
        {
            return false;
        }
        if plain {
            self.last_activation = Some((path, inode, crate::motion::now()));
        }
        true
    }

    /// Opens what a click chose, at once. A file's tap plays on while its
    /// app starts, which takes longer than the tap, so it is seen without
    /// holding the file back. A folder's contents replace it, so a quick
    /// click drops the tap; held long enough to show, it springs back.
    pub(super) fn open_clicked(&mut self, cmd: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let folder = match &cmd {
            Cmd::Activate(e) => e.directory,
            Cmd::OpenMatch(hit) => hit.directory,
            _ => false,
        };
        if folder
            && self
                .file_press
                .as_ref()
                .is_some_and(motion::FilePress::tapped)
        {
            self.file_press = None;
        }
        self.dispatch(cmd, w, cx)
    }

    /// Enter opens an item with the same tap a quick click plays. A folder
    /// opens at once, without it, as it does for a click.
    pub(super) fn key_tap(&mut self, name: &std::ffi::OsStr, inode: u64, directory: bool) {
        if directory || !self.animations {
            return;
        }
        let mut press = motion::FilePress::new(self.here().path.join(name), inode);
        press.release();
        self.file_press = Some(press);
    }

    pub(super) fn start_file_press(
        &mut self,
        name: &std::ffi::OsStr,
        inode: u64,
        at: Point<Pixels>,
    ) {
        self.press_origin = Some(self.here().path.clone());
        self.press_point = Some(at);
        self.file_press = self
            .animations
            .then(|| motion::FilePress::new(self.here().path.join(name), inode));
    }

    /// The pointer moved with the button down. Past `SLOP` from where it went
    /// down it is a drag: a press that hasn't shown yet never will, and one
    /// that has springs back now, before the drag itself begins.
    pub(crate) fn pointer_moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(origin) = self.press_point else {
            return;
        };
        if (at - origin).magnitude() <= motion::FilePress::SLOP as f64 {
            return;
        }
        self.press_point = None;
        match &mut self.file_press {
            Some(press) if !press.shown() => self.file_press = None,
            Some(press) => press.release_now(),
            None => return,
        }
        cx.notify();
    }
}

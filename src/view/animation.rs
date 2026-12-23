//! Per-frame animation and scroll stepping that runs before layout.
use super::*;

impl Browser {
    pub(super) fn advance_motion(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self
            .previews
            .values()
            .any(|p| matches!(p, Preview::Image(image) if image.reveal().1))
        {
            w.request_animation_frame();
        }
        // The return ends where its glide does: cut short (as it was, at an
        // older, shorter length), the card vanished still mostly opaque and
        // short of its tile, a flicker.
        if self.returning_drag.as_ref().is_some_and(|v| {
            !self.animations
                || crate::motion::elapsed(v.start).as_secs_f32() >= directory::DRAG_RETURN_SECONDS
        }) {
            self.returning_drag = None;
        }
        if self
            .removing
            .as_ref()
            .is_some_and(|(_, _, m, _)| !self.animations || !m.sample().2)
        {
            if let Some((epoch, entries, _, _)) = self.removing.take() {
                self.skip_remove_once = true;
                self.receive(epoch, ResultMsg::Done(Ok(entries)), cx);
            }
        } else if self.removing.is_some() {
            w.request_animation_frame();
        }
        if let Some(reflow) = &self.reflow {
            if !self.animations
                || !motion::reveal(crate::motion::elapsed(reflow.start)).1
                || reflow.cols != self.cols.max(1)
                || reflow.list != self.here().list
            {
                self.reflow = None;
            } else {
                w.request_animation_frame();
            }
        }
        if let Some(press) = &self.file_press {
            let (_, active, done) = press.sample();
            if !self.animations || done {
                self.file_press = None;
            } else if active {
                w.request_animation_frame();
            }
        }
        self.paint_start = self.clock;
    }
}

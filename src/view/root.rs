//! The window root and its window-level input handlers.
use super::*;

impl Browser {
    pub(super) fn window_root(&mut self, cx: &mut Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let mut root = div()
            .size_full()
            .relative()
            // Every pointer move with the button down, wherever it lands, is
            // checked against the press point, to tell a click from a drag.
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, w, _| {
                        // A finger says when it comes down; what it taps is
                        // then pressed as by a mouse, before it leaves.
                        let (down, gone) = (owner.clone(), owner.clone());
                        w.on_mouse_event(move |e: &skaera::ScrollWheelEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture
                                && e.touch_phase == skaera::TouchPhase::Started
                            {
                                let _ = down.update(cx, |s, _| s.fingered = true);
                            }
                        });
                        w.on_mouse_event(move |_: &skaera::MouseExitEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = gone.update(cx, |s, _| s.fingered = false);
                            }
                        });
                        let owner = owner.clone();
                        w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && e.dragging() {
                                let _ = owner.update(cx, |s, cx| s.pointer_moved(e.position, cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .flex()
            .bg(skaera::widgets::Style::with_current(|s| s.main))
            .text_color(skaera::widgets::Style::with_current(|s| s.text))
            .text_size(skaera::widgets::text::BODY.px())
            .font_family(self.ui_font.clone())
            // Inter Medium is the base weight: Regular renders thin on Linux's
            // grayscale antialiasing, light on dark. Secondary text is Regular,
            // headings and titles Semibold.
            .font_weight(FontWeight::MEDIUM)
            .line_height(px(BODY_LINE))
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                // Ctrl+Q closes from anywhere: a field, a menu or a dialog.
                let m = e.keystroke.modifiers;
                if e.keystroke.key == "q" && m.control && !m.shift && !m.alt && !m.platform {
                    cx.stop_propagation();
                    if !e.is_held && !matches!(s.surface, Some(Surface::CloseBusy)) {
                        s.dispatch(Cmd::CloseWindow, w, cx);
                        cx.notify();
                    }
                    return;
                }
                if e.keystroke.modifiers.control
                    && matches!(e.keystroke.key.as_str(), "c" | "x")
                    && s.field.as_ref().is_some_and(|f| {
                        f.read(cx).focus_handle(cx).is_focused(w)
                            && !f.read(cx).selected_range().is_empty()
                    })
                {
                    s.copy = None;
                    cx.notify();
                }
                if focus::navigation_key(&e.keystroke.key) && !s.keyboard {
                    s.enter_keyboard();
                    cx.notify();
                }
                if s.keyboard {
                    s.ring_woken = !s.ring_drawn;
                    if s.ring_woken {
                        cx.notify();
                    }
                }
            }))
            // Ctrl and Shift decide copy or move while the drag is under
            // way, as GNOME's do, its "+" showing a copy.
            .on_modifiers_changed(cx.listener(|s, e: &ModifiersChangedEvent, _, cx| {
                if let Some(drag) = &mut s.drag_files {
                    let forced = e.modifiers.shift;
                    let moving = forced || !e.modifiers.control;
                    if (drag.moving, drag.forced) != (moving, forced) {
                        drag.moving = moving;
                        drag.forced = forced;
                        cx.notify();
                    }
                }
            }))
            .capture_any_mouse_up(cx.listener(|s, e: &MouseUpEvent, _, cx| {
                if e.button == MouseButton::Left
                    && let Some(press) = &mut s.file_press
                {
                    s.press_point = None;
                    press.release();
                    cx.notify();
                }
            }))
            .capture_any_mouse_down(cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                if let MouseButton::Navigate(direction) = e.button {
                    cx.stop_propagation();
                    w.prevent_default();
                    if matches!(
                        s.surface,
                        None | Some(Surface::Search) | Some(Surface::Location)
                    ) {
                        s.pressed = None;
                        s.dispatch(
                            match direction {
                                NavigationDirection::Back => Cmd::Back,
                                NavigationDirection::Forward => Cmd::Forward,
                            },
                            w,
                            cx,
                        );
                    }
                    return;
                }
                s.pressed = None;
                s.file_press = None;
                s.press_origin = None;
                if s.keyboard {
                    s.keyboard = false;

                    cx.notify();
                }
            }))
            // Before the file view hears them: Space previews the keyboard's
            // item (as Files' does), where the view would choose it, and Left
            // leaves the first column, where the view would go to the row
            // before.
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let key = &e.keystroke;
                if !key.modifiers.modified()
                    && (key.key == "space" || key.key == "left" && s.in_first_column())
                    && matches!(s.surface, None | Some(Surface::Search))
                    && s.focus.is_focused(w)
                {
                    s.key(e, w, cx);
                }
            }))
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                // The second pane sits inside the first: a key it left goes
                // on to Skaera (Tab, an arrow at an edge), not to the first.
                if !std::mem::take(&mut s.pane_keyed) {
                    s.key(e, w, cx);
                }
            }));
        // Window-level capture follows presses let go outside the content hitbox.
        let owner = cx.weak_entity();
        root = root.child(
            canvas(
                |_, _, _| {},
                move |_, _, w, _| {
                    w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                            return;
                        }
                        let _ = owner.update(cx, |s, cx| {
                            if let Some(press) = &mut s.file_press {
                                press.release();
                                cx.notify();
                            }
                            // A rubber band (the file view's) ends with the
                            // press, wherever it's let go.
                            s.band = None;
                        });
                    });
                },
            )
            .absolute()
            .inset_0(),
        );
        root
    }
}

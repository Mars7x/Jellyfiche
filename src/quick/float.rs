//! What's laid out in one place and drawn in another: all of it moved, scaled
//! and faded as one, and cut to what it's seen through where it ends up.
use skaera::{
    AnyElement, App, Bounds, Element, ElementId, Float, GlobalElementId, IntoElement, LayoutId,
    Pixels, Window,
};
use std::rc::Rc;

pub(super) struct Floating {
    child: AnyElement,
    now: Rc<dyn Fn() -> Float>,
}
/// `child`, drawn as `now` says. While that says it's moving, it goes on by
/// itself, and nothing else is drawn again for it.
pub(super) fn floating(child: impl IntoElement, now: impl Fn() -> Float + 'static) -> Floating {
    Floating {
        child: child.into_any_element(),
        now: Rc::new(now),
    }
}
impl IntoElement for Floating {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl Element for Floating {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(w, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(w, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        w.paint_floating(bounds.center(), self.now.clone(), cx, |w, cx| {
            self.child.paint(w, cx);
        });
    }
}

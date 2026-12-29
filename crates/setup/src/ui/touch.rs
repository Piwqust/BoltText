//! The shade under the pointer, as in BoltText (`crates/app/src/motion/touch.rs`): it comes quickly and goes a little slower, and
//! under a press it is one step deeper.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui_kit::{
    App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Position, Style, Window, fill, px,
};

use super::motion::{COMES, GOES, PRESSED, RELEASED, arriving, passed};

/// How strong the shade is: not at all, under the pointer, pressed.
const NONE: f32 = 0.0;
const UNDER: f32 = 1.0;
const DOWN: f32 = 2.0;

#[derive(Clone, Copy, Default)]
struct Shade {
    from: f32,
    to: f32,
    since: Option<Instant>,
    over: bool,
    down: bool,
}

impl Shade {
    fn takes(&self) -> u64 {
        match self.to {
            DOWN => PRESSED,
            UNDER if self.from > UNDER => RELEASED,
            UNDER => COMES,
            _ => GOES,
        }
    }

    fn strength(&self, now: Instant) -> f32 {
        let part = self.since.map_or(1.0, |since| passed(since, self.takes(), now));
        self.from + (self.to - self.from) * arriving(part)
    }

    /// Goes to where it has to be, from where it is `now`; without that it is there at once. Whether there is anything new.
    fn turn(&mut self, now: Option<Instant>) -> bool {
        let wanted = match (self.over, self.down) {
            (true, true) => DOWN,
            (true, false) => UNDER,
            _ => NONE,
        };
        if wanted == self.to {
            return false;
        }
        self.from = now.map_or(wanted, |now| self.strength(now));
        (self.to, self.since) = (wanted, now);
        true
    }
}

/// To be put first into a box with an id: it fills the box and lies behind the rest.
pub struct Touch {
    /// Under the pointer, and pressed.
    pub inks: [Hsla; 2],
    pub radius: f32,
}

impl Touch {
    fn colour(&self, strength: f32) -> Hsla {
        let [under, down] = self.inks;
        let alpha =
            if strength <= UNDER { under.a * strength } else { under.a + (down.a - under.a) * (strength - UNDER) };
        Hsla { a: alpha, ..if strength > UNDER { down } else { under } }
    }
}

impl Element for Touch {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some("touch".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style { position: Position::Absolute, ..Style::default() };
        style.inset.top = px(0.0).into();
        style.inset.left = px(0.0).into();
        style.inset.right = px(0.0).into();
        style.inset.bottom = px(0.0).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(id) = id else { return };
        let shade = window.with_element_state(id, |state: Option<Rc<RefCell<Shade>>>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let now = cx.background_executor().now();
        let (strength, moves) = {
            let mut shade = shade.borrow_mut();
            // The pointer has not moved, or its listener would have heard of it: something else has.
            let over = hitbox.is_hovered(window);
            if shade.over != over {
                shade.over = over;
                shade.down &= over;
                shade.turn(None);
            }
            (shade.strength(now), shade.since.is_some_and(|since| passed(since, shade.takes(), now) < 1.0))
        };
        if moves {
            window.request_animation_frame();
        }
        if strength > 0.001 {
            window.paint_quad(fill(bounds, self.colour(strength)).corner_radii(px(self.radius)));
        }
        let (view, softly) = (window.current_view(), !cx.reduce_motion());
        let change = move |shade: &RefCell<Shade>, cx: &mut App, act: &dyn Fn(&mut Shade)| {
            let mut shade = shade.borrow_mut();
            act(&mut shade);
            if shade.turn(softly.then(|| cx.background_executor().now())) {
                cx.notify(view);
            }
        };
        window.on_mouse_event({
            let (shade, hitbox) = (shade.clone(), hitbox.clone());
            move |_: &MouseMoveEvent, phase, window, cx| {
                let over = hitbox.is_hovered(window);
                if phase == DispatchPhase::Capture && shade.borrow().over != over {
                    change(&shade, cx, &|shade| (shade.over, shade.down) = (over, shade.down && over));
                }
            }
        });
        window.on_mouse_event({
            let (shade, hitbox) = (shade.clone(), hitbox.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                    change(&shade, cx, &|shade| (shade.over, shade.down) = (true, true));
                }
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && shade.borrow().down {
                change(&shade, cx, &|shade| shade.down = false);
            }
        });
    }
}

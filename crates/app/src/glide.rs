//! The wheel moves lists softly: what one notch asks for is given over a few frames instead of all at once.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui_kit::{
    App, DispatchPhase, Hitbox, HitboxBehavior, IntoElement, ScrollDelta, ScrollEvent, ScrollHandle, Styled as _,
    UniformListScrollHandle, Window, canvas, point, px,
};

use crate::settings::Settings;

/// How far one line of the wheel goes, in points.
const LINE: f32 = 30.0;

#[derive(Clone)]
pub struct Glide {
    handle: ScrollHandle,
    /// The way still to go, and when the last piece of it was gone.
    left: Rc<Cell<(f32, Option<Instant>)>>,
}

impl Glide {
    pub fn new(handle: &ScrollHandle) -> Self {
        Self { handle: handle.clone(), left: Rc::default() }
    }

    pub fn of_list(list: &UniformListScrollHandle) -> Self {
        Self::new(&list.0.borrow().base_handle)
    }

    /// Goes over what scrolls, as its brother and after it: so it hears of the wheel first.
    pub fn layer(&self) -> impl IntoElement + use<> {
        let (mover, hearer) = (self.clone(), self.clone());
        canvas(
            move |bounds, window, _| {
                mover.step(window);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |_, hitbox, window, _| hearer.listen(hitbox, window),
        )
        .absolute()
        .inset_0()
    }

    /// The place nearest to this one that the list can be at.
    fn within(&self, y: f32) -> f32 {
        y.clamp(-f32::from(self.handle.max_offset().y).max(0.0), 0.0)
    }

    fn step(&self, window: &mut Window) {
        let (left, seen) = self.left.get();
        if left == 0.0 {
            return;
        }
        let passed = seen.map_or(1.0 / 60.0, |seen| seen.elapsed().as_secs_f32()).clamp(0.004, 0.05);
        let part = if left.abs() < 0.6 { left } else { left * (1.0 - (-passed * 17.0).exp()) };
        let now = self.handle.offset();
        self.handle.set_offset(point(now.x, px(self.within(f32::from(now.y) + part))));
        self.left.set(if left == part { (0.0, None) } else { (left - part, Some(Instant::now())) });
        window.request_animation_frame();
    }

    fn listen(self, hitbox: Hitbox, window: &mut Window) {
        let view = window.current_view();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx: &mut App| {
            let ScrollDelta::Lines(lines) = event.delta else { return };
            let ours = phase == DispatchPhase::Bubble && hitbox.should_handle_scroll(window);
            if !ours || lines.y == 0.0 || event.modifiers.secondary(cx) || !cx.global::<Settings>().smooth_scrolling {
                return;
            }
            let (now, (left, seen)) = (f32::from(self.handle.offset().y), self.left.get());
            let way = self.within(now + left + lines.y * LINE) - now;
            if way.abs() < 0.5 {
                // At its end: whatever is around it may take the wheel.
                return;
            }
            self.left.set((way, seen.or_else(|| Some(Instant::now()))));
            cx.notify(view);
            cx.stop_propagation();
        });
    }
}

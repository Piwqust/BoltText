//! The wheel moves lists softly: what one notch asks for is given over a few frames instead of all at once.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui_kit::{
    App, DispatchPhase, Hitbox, HitboxBehavior, IntoElement, ScrollDelta, ScrollEvent, ScrollHandle, Styled as _,
    UniformListScrollHandle, Window, canvas, point, px,
};

use crate::settings::Settings;

/// How far one line of the wheel goes, in points.
const LINE: f32 = 30.0;

/// A way that is not at its end.
#[derive(Clone, Copy, Default)]
struct Way {
    left: f32,
    /// When the last piece of it was gone, and where the list was put then.
    since: Option<Instant>,
    at: f32,
}

#[derive(Clone)]
pub struct Glide {
    handle: ScrollHandle,
    way: Rc<Cell<Way>>,
}

impl Glide {
    pub fn new(handle: &ScrollHandle) -> Self {
        Self { handle: handle.clone(), way: Rc::default() }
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

    /// What is still to go. Nothing, if somebody else has moved the list since: a key, the bar at the side, a touchpad.
    fn way(&self) -> Way {
        let way = self.way.get();
        let is_ours = (f32::from(self.handle.offset().y) - way.at).abs() < 1.0;
        if is_ours { way } else { Way::default() }
    }

    /// Brings a row into view that begins so far down in the list and is so high, with something `around` it, as softly as the
    /// wheel does. False if the list has not been drawn yet and knows nothing of its size.
    pub fn show(&self, top: f32, high: f32, around: f32, cx: &App) -> bool {
        let (now, room) = (f32::from(self.handle.offset().y), f32::from(self.handle.bounds().size.height));
        if room < high {
            return false;
        }
        let around = around.min((room - high) / 2.0);
        // From all the places where it can be seen the nearest one.
        let to = self.within(now.clamp(around - top, room - high - around - top));
        if to == now {
            return true;
        }
        if cx.global::<Settings>().smooth_scrolling && !cx.reduce_motion() {
            self.way.set(Way { left: to - now, since: Some(Instant::now()), at: now });
        } else {
            self.handle.set_offset(point(self.handle.offset().x, px(to)));
        }
        true
    }

    fn step(&self, window: &mut Window) {
        let Way { left, since, .. } = self.way();
        if left == 0.0 {
            return self.way.set(Way::default());
        }
        let passed = since.map_or(1.0 / 60.0, |since| since.elapsed().as_secs_f32()).clamp(0.004, 0.05);
        let part = if left.abs() < 0.6 { left } else { left * (1.0 - (-passed * 17.0).exp()) };
        let now = self.handle.offset();
        let at = self.within(f32::from(now.y) + part);
        self.handle.set_offset(point(now.x, px(at)));
        // A list that has become shorter ends the way where it ends itself.
        let is_over = left == part || (at - f32::from(now.y) - part).abs() > 0.01;
        self.way.set(if is_over { Way::default() } else { Way { left: left - part, since: Some(Instant::now()), at } });
        window.request_animation_frame();
    }

    fn listen(self, hitbox: Hitbox, window: &mut Window) {
        let view = window.current_view();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx: &mut App| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let ScrollDelta::Lines(lines) = event.delta else {
                // A touchpad is soft by itself.
                return self.way.set(Way::default());
            };
            if lines.y == 0.0 || event.modifiers.secondary(cx) || !cx.global::<Settings>().smooth_scrolling {
                return;
            }
            let (now, Way { left, since, .. }) = (f32::from(self.handle.offset().y), self.way());
            let way = self.within(now + left + lines.y * LINE) - now;
            if way.abs() < 0.5 {
                self.way.set(Way::default());
                if left == 0.0 {
                    // At its end: whatever is around it may take the wheel.
                    return;
                }
            } else {
                self.way.set(Way { left: way, since: since.or_else(|| Some(Instant::now())), at: now });
            }
            cx.notify(view);
            cx.stop_propagation();
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        Context, InteractiveElement as _, Modifiers, ParentElement as _, PlatformInput, Render,
        StatefulInteractiveElement as _, TestAppContext, VisualTestContext, div, test::TestWindowExt as _,
    };

    use super::*;

    struct Rows {
        count: usize,
        scroll: ScrollHandle,
        glide: Glide,
    }

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = (0..self.count).map(|_| div().flex_none().h(px(20.0)));
            let list = div().id("rows").size_full().flex().flex_col().track_scroll(&self.scroll).overflow_y_scroll();
            div().relative().w(px(200.0)).h(px(100.0)).child(list.children(rows)).child(self.glide.layer())
        }
    }

    fn turn(delta: ScrollDelta, cx: &mut VisualTestContext) {
        let event = ScrollEvent {
            position: point(px(50.0), px(50.0)),
            delta,
            modifiers: Modifiers::default(),
            ..ScrollEvent::default()
        };
        cx.update(|window, cx| window.dispatch_event(PlatformInput::Scroll(event), cx).propagate);
        frames(1, cx);
    }

    fn frames(count: usize, cx: &mut VisualTestContext) {
        for _ in 0..count {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
    }

    #[gpui_kit::test]
    fn a_list_goes_where_the_wheel_wants_it(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Settings::default()));
        let scroll = ScrollHandle::new();
        let handle = scroll.clone();
        let (view, cx) = cx.add_window_view(move |_, _| Rows { count: 50, glide: Glide::new(&scroll), scroll });
        let at = || f32::from(handle.offset().y);
        frames(2, cx);

        // Softly, and in the end as far as was asked for.
        turn(ScrollDelta::Lines(point(0.0, -3.0)), cx);
        assert!(at() < 0.0 && at() > -90.0, "{}", at());
        frames(200, cx);
        assert!((at() + 90.0).abs() < 0.01, "{}", at());
        // Back over the beginning: it stays there.
        turn(ScrollDelta::Lines(point(0.0, 9.0)), cx);
        frames(200, cx);
        assert_eq!(at(), 0.0);
        // Another turn takes back what is left of the first.
        turn(ScrollDelta::Lines(point(0.0, -3.0)), cx);
        turn(ScrollDelta::Lines(point(0.0, 3.0)), cx);
        frames(200, cx);
        assert!(at().abs() < 1.0, "{}", at());

        // The list gets shorter on the way.
        turn(ScrollDelta::Lines(point(0.0, -20.0)), cx);
        view.update(cx, |rows, cx| {
            rows.count = 8;
            cx.notify();
        });
        frames(200, cx);
        assert_eq!(at(), -60.0, "eight rows of 20 in a window of 100");

        // Whoever puts it somewhere else on the way has the last word.
        view.update(cx, |rows, cx| {
            rows.count = 50;
            cx.notify();
        });
        frames(2, cx);
        turn(ScrollDelta::Lines(point(0.0, -9.0)), cx);
        handle.set_offset(point(px(0.0), px(-400.0)));
        frames(50, cx);
        assert_eq!(at(), -400.0);

        // A touchpad moves it by itself, at once.
        turn(ScrollDelta::Lines(point(0.0, -9.0)), cx);
        let before = at();
        turn(ScrollDelta::Pixels(point(px(0.0), px(10.0))), cx);
        let after = at();
        assert!((after - before - 10.0).abs() < 0.01, "{before} {after}");
        frames(50, cx);
        assert_eq!(at(), after);

        // Without softness it is there at once.
        cx.update(|_, cx| {
            cx.set_global(Settings::default());
            cx.global_mut::<Settings>().smooth_scrolling = false;
        });
        turn(ScrollDelta::Lines(point(0.0, 1.0)), cx);
        let after = at();
        frames(50, cx);
        assert_eq!(at(), after);
    }
}

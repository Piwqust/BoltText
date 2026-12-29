//! The shade under the pointer. Everything in the window that can be pressed answers in the same way: the shade comes quickly
//! and goes a little slower, and under a press it is one step deeper.
//!
//! What gets under a pointer that rests, as rows do when a list is scrolled, is lit at once and goes out at once: there it is
//! the list that moves, not the hand.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui_kit::{
    App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Position, SharedString,
    Style, Window, ease_out_quint, fill, point, px,
};

use super::lit::Lamps;
use crate::theme::{Look, u};

/// Milliseconds until the shade is there, until it is gone, and the same for a press.
const COMES: u64 = 100;
const GOES: u64 = 170;
const PRESSED: u64 = 50;
const RELEASED: u64 = 150;

/// How strong the shade is: not at all, under the pointer, pressed.
const NONE: f32 = 0.0;
const UNDER: f32 = 1.0;
const DOWN: f32 = 2.0;

/// Where the shade is on its way.
#[derive(Clone, Copy, Default)]
pub(super) struct Shade {
    from: f32,
    to: f32,
    since: Option<Instant>,
    over: bool,
    down: bool,
    /// The system has said that the pointer is in this window. In a check nobody says it.
    within: bool,
}

impl Shade {
    fn wanted(&self) -> f32 {
        match (self.over, self.down) {
            (true, true) => DOWN,
            (true, false) => UNDER,
            _ => NONE,
        }
    }

    fn takes(&self) -> u64 {
        match self.to {
            DOWN => PRESSED,
            UNDER if self.from > UNDER => RELEASED,
            UNDER => COMES,
            _ => GOES,
        }
    }

    pub(super) fn strength(&self, now: Instant) -> f32 {
        let Some(since) = self.since else { return self.to };
        let takes = super::time(self.takes()).as_secs_f32();
        // It is on its way in the first picture already, or the answer would come a picture late.
        let part = ((now.saturating_duration_since(since).as_secs_f32() + 0.012) / takes).min(1.0);
        self.from + (self.to - self.from) * ease_out_quint()(part)
    }

    pub(super) fn is_moving(&self, now: Instant) -> bool {
        self.since.is_some_and(|since| now.saturating_duration_since(since) < super::time(self.takes()))
    }

    /// Goes to where it has to be, from where it is `now`; without that it is there at once. Whether there is anything new to
    /// draw.
    fn turn(&mut self, now: Option<Instant>) -> bool {
        let wanted = self.wanted();
        if wanted == self.to {
            return false;
        }
        self.from = now.map_or(wanted, |now| self.strength(now));
        (self.to, self.since) = (wanted, now);
        true
    }
}

/// The shade itself, behind whatever else is in its box.
pub struct Touch {
    /// Under the pointer, and pressed.
    inks: [Hsla; 2],
    radius: f32,
    /// How far the shade keeps from the edges at the sides and from the upper and the lower one. All of the box answers.
    away: (f32, f32),
    /// What it is called by those that are lit by it and do not stand right beside it.
    name: Option<SharedString>,
    /// It is there without the pointer too: the ground of what is chosen.
    always: bool,
}

impl Touch {
    /// `inks`: under the pointer, and pressed. `radius`: of the corners, in points of the interface.
    pub fn new(inks: [Hsla; 2], radius: f32) -> Self {
        Self { inks, radius, away: (0.0, 0.0), name: None, always: false }
    }

    /// Nothing is seen of it: it only tells others that the pointer is there.
    pub fn unseen(name: impl Into<SharedString>) -> Self {
        Self::new([gpui_kit::transparent_black(); 2], 0.0).named(name)
    }

    pub fn named(self, name: impl Into<SharedString>) -> Self {
        Self { name: Some(name.into()), ..self }
    }

    pub fn away(self, sides: f32, ends: f32) -> Self {
        Self { away: (sides, ends), ..self }
    }

    pub fn always(self) -> Self {
        Self { always: true, ..self }
    }

    fn colour(&self, strength: f32) -> Hsla {
        let [under, down] = self.inks;
        let alpha = match strength {
            s if s <= UNDER => under.a * s,
            s => under.a + (down.a - under.a) * (s - UNDER),
        };
        Hsla { a: alpha, ..if strength > UNDER { down } else { under } }
    }
}

/// A box with an id that answers the pointer. To be called before anything else is put into the box: the shade lies behind it.
pub trait Touched: ParentElement + Sized {
    /// `radius`: of its corners, in points of the interface.
    fn touched(self, look: &Look, radius: f32) -> Self {
        self.child(Touch::new([look.hover, look.pressed], radius))
    }

    /// Only its words and signs answer, and those that are named after this group.
    fn felt(self, group: impl Into<SharedString>) -> Self {
        self.child(Touch::unseen(group))
    }
}

impl<E: ParentElement> Touched for E {}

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
        if let Some(name) = &self.name {
            Lamps::light(name, &shade, window, cx);
        }
        let softly = !cx.reduce_motion();
        let now = cx.background_executor().now();
        // Nothing lights up while something is carried over it, except for places where it can be put down.
        let is_over = |hitbox: &Hitbox, window: &Window, cx: &App| hitbox.is_hovered(window) && !cx.has_active_drag();
        let (strength, moves) = {
            let mut shade = shade.borrow_mut();
            // The pointer has not moved, or its listener would have heard of it: something else has, or it has left the window.
            shade.within |= window.is_window_hovered();
            let gone = shade.within && !window.is_window_hovered();
            let over = is_over(hitbox, window, cx) && !gone;
            if shade.over != over {
                shade.over = over;
                shade.down &= over;
                shade.turn((gone && softly).then_some(now));
                // What is lit by it has been laid out already.
                window.request_animation_frame();
            }
            (shade.strength(now), shade.is_moving(now))
        };
        if moves {
            window.request_animation_frame();
        }
        let strength = if self.always { strength.max(UNDER) } else { strength };
        if strength > 0.001 {
            let size = |points: f32| u(points).to_pixels(window.rem_size());
            let (radius, sides, ends) = (size(self.radius), size(self.away.0), size(self.away.1));
            let mut place = bounds;
            place.origin += point(sides, ends);
            place.size.width -= sides * 2.0;
            place.size.height -= ends * 2.0;
            window.paint_quad(fill(place, self.colour(strength)).corner_radii(radius));
        }
        let view = window.current_view();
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
                if phase == DispatchPhase::Capture {
                    let (over, within) = (is_over(&hitbox, window, cx), window.is_window_hovered());
                    if shade.borrow().over != over {
                        change(&shade, cx, &|shade| {
                            shade.over = over;
                            shade.down &= over;
                            shade.within = within;
                        });
                    }
                }
            }
        });
        window.on_mouse_event({
            let (shade, hitbox) = (shade.clone(), hitbox.clone());
            // On its way up: a button inside of this box keeps its press for itself.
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{
        Context, InteractiveElement as _, IntoElement, Modifiers, Render, Styled as _, TestAppContext,
        VisualTestContext, div, test::TestWindowExt as _,
    };

    use super::*;

    struct Rows;

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let ink = gpui_kit::black();
            let row = |n: usize| div().id(n).h(px(20.0)).child(Touch::new([ink.opacity(0.1), ink.opacity(0.2)], 4.0));
            div().size_full().child(row(0)).child(row(1))
        }
    }

    #[gpui_kit::test]
    fn the_shade_follows_the_pointer_and_then_rests(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Rows);
        // One picture. Whether anything asks for another one.
        let goes_on = |cx: &mut VisualTestContext, later: u64| {
            cx.executor().advance_clock(Duration::from_millis(later));
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
                window.simulate_next_frame(cx) > 0
            })
        };
        cx.simulate_mouse_move(point(px(5.0), px(300.0)), None, Modifiers::default());
        assert!(!goes_on(cx, 300));
        cx.simulate_mouse_move(point(px(5.0), px(5.0)), None, Modifiers::default());
        assert!(goes_on(cx, 20), "the shade is on its way");
        assert!(!goes_on(cx, 200), "a pointer that rests costs nothing");
        // From one row to the next: one goes out, the other one lights up.
        cx.simulate_mouse_move(point(px(5.0), px(25.0)), None, Modifiers::default());
        assert!(goes_on(cx, 20) && !goes_on(cx, 200));
    }
}

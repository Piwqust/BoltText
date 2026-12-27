//! Things in a row, as tabs are: when one comes, goes or is carried to another place, the others go to their new places
//! instead of standing there at once. They move only then. When the window or a name gets wider they follow at once.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Window, ease_out_quint, point, px,
};

use super::MOVES;

/// Where the things of a row stand once they have been laid out: the number of each, its left edge counted from the first
/// one, and its width.
pub type Places = Rc<RefCell<Vec<(usize, f32, f32)>>>;

/// One row in one picture.
#[derive(Clone)]
pub struct Line {
    /// Where the first one stands. Everything is counted from there: so nothing seems to move when the row itself does.
    first: Rc<Cell<Option<Pixels>>>,
    places: Places,
    /// Another number for another order.
    order: u64,
}

impl Line {
    pub fn new(order: u64, places: &Places) -> Self {
        places.borrow_mut().clear();
        Self { first: Rc::default(), places: places.clone(), order }
    }

    /// Where the row begins in the window, once it has been drawn.
    pub fn first(&self) -> Option<f32> {
        self.first.get().map(f32::from)
    }
}

pub struct Settle {
    number: usize,
    line: Line,
    /// In the hand: where its left edge is drawn, whatever its place is.
    held: Option<f32>,
    child: AnyElement,
}

impl Settle {
    pub fn new(number: usize, line: &Line, held: Option<f32>, child: impl IntoElement) -> Self {
        Self { number, line: line.clone(), held, child: child.into_any_element() }
    }
}

/// Where a thing stood in the last picture, and how far from there it was drawn.
#[derive(Clone, Copy)]
struct Place {
    x: f32,
    order: u64,
    held: bool,
    from: f32,
    since: Option<Instant>,
}

impl Place {
    fn shift(&self, now: Instant) -> f32 {
        let Some(since) = self.since else { return 0.0 };
        let part = now.saturating_duration_since(since).as_secs_f32() / super::time(MOVES).as_secs_f32();
        if part >= 1.0 { 0.0 } else { self.from * (1.0 - ease_out_quint()(part)) }
    }

    /// It is laid out at `x` now. How far from there it is to be drawn.
    fn go(&mut self, x: f32, order: u64, held: Option<f32>, softly: bool, now: Instant) -> f32 {
        let seen = self.x + self.shift(now);
        if let Some(held) = held {
            *self = Self { x, order, held: true, from: held - x, since: Some(now) };
            return held - x;
        }
        if std::mem::take(&mut self.held) {
            // Let go: from where the hand was.
            self.since = Some(now);
            self.from += self.x - x;
        } else if self.order != order && self.x != x {
            (self.from, self.since) = (seen - x, Some(now));
        }
        (self.x, self.order) = (x, order);
        if !softly {
            self.since = None;
        }
        self.shift(now)
    }
}

impl Element for Settle {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(("settle", self.number).into())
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let first = self.line.first.get().unwrap_or(bounds.origin.x);
        self.line.first.set(Some(first));
        let x = f32::from(bounds.origin.x - first);
        self.line.places.borrow_mut().push((self.number, x, bounds.size.width.into()));
        let (now, softly) = (cx.background_executor().now(), !cx.reduce_motion());
        let (order, held) = (self.line.order, self.held);
        let shift = id.map_or(0.0, |id| {
            window.with_element_state(id, |place: Option<Place>, _| {
                let mut place = place.unwrap_or(Place { x, order, held: false, from: 0.0, since: None });
                (place.go(x, order, held, softly, now), place)
            })
        });
        if held.is_none() && shift != 0.0 {
            window.request_animation_frame();
        }
        window.with_element_offset(point(px(shift.round()), px(0.0)), |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_tab_goes_to_its_new_place_only_when_the_order_is_another() {
        let start = Instant::now();
        let at = |milliseconds: u64| start + Duration::from_millis(milliseconds);
        let mut place = Place { x: 100.0, order: 1, held: false, from: 0.0, since: None };
        assert_eq!(place.go(130.0, 1, None, true, at(0)), 0.0, "a name before it has got longer");
        // The one before it was closed.
        assert_eq!(place.go(30.0, 2, None, true, at(10)), 100.0);
        let halfway = place.go(30.0, 2, None, true, at(60));
        assert!(halfway > 0.0 && halfway < 50.0, "{halfway}");
        // Another one is closed meanwhile: it goes on from where it is seen.
        let next = place.go(0.0, 3, None, true, at(60));
        assert!((next - halfway - 30.0).abs() < 0.01, "{halfway} {next}");
        assert_eq!(place.go(0.0, 3, None, true, at(400)), 0.0);
        // Without animations it stands there.
        assert_eq!(place.go(70.0, 4, None, false, at(500)), 0.0);
    }

    #[test]
    fn a_tab_in_the_hand_stays_in_the_hand_and_then_goes_home() {
        let start = Instant::now();
        let at = |milliseconds: u64| start + Duration::from_millis(milliseconds);
        let mut place = Place { x: 100.0, order: 1, held: false, from: 0.0, since: None };
        assert_eq!(place.go(100.0, 1, Some(120.0), true, at(0)), 20.0);
        // It has changed places with its neighbour, and nobody sees that by it.
        assert_eq!(place.go(200.0, 2, Some(170.0), true, at(100)), -30.0);
        // The hand rested for a while.
        assert_eq!(place.go(200.0, 2, None, true, at(3000)), -30.0);
        assert!(place.go(200.0, 2, None, true, at(3050)) > -30.0);
        assert_eq!(place.go(200.0, 2, None, true, at(3400)), 0.0);
    }
}

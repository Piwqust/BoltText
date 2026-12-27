//! The plate under the chosen one of a few words in a row: it slides from one word to the next. It knows where they stand
//! from the same picture, so it never lags behind them, and when the row itself gets another size it is there at once.

use std::{cell::RefCell, rc::Rc, time::Instant};

use gpui_kit::{
    App, BorderStyle, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId,
    Pixels, Position, Style, Styled as _, Window, canvas, ease_out_quint, px, quad,
};

use super::MOVES;
use crate::theme::u;

type Spots = Rc<RefCell<Vec<Bounds<Pixels>>>>;

/// To be put into the row before the words, and a `spot` into each of them.
pub struct Plate {
    now: usize,
    spots: Spots,
    ground: Hsla,
    line: Hsla,
    radius: f32,
}

impl Plate {
    pub fn new(now: usize, ground: Hsla, line: Hsla, radius: f32) -> Self {
        Self { now, spots: Spots::default(), ground, line, radius }
    }

    /// Tells the plate where a word stands. They have to come in their order.
    pub fn spot(&self) -> impl IntoElement + use<> {
        let spots = self.spots.clone();
        canvas(move |bounds, _, _| spots.borrow_mut().push(bounds), |_, (), _, _| ()).absolute().inset_0()
    }
}

/// Where it was going when it was drawn last. Places are counted from the left edge of the row.
#[derive(Clone, Copy)]
struct Way {
    now: usize,
    row: f32,
    from: (f32, f32),
    since: Option<Instant>,
}

impl Way {
    /// The left edge and the width of the plate, for a word that has these.
    fn place(&self, to: (f32, f32), now: Instant) -> (f32, f32) {
        let Some(since) = self.since else { return to };
        let part = now.saturating_duration_since(since).as_secs_f32() / super::time(MOVES).as_secs_f32();
        let part = ease_out_quint()(part.min(1.0));
        (self.from.0 + (to.0 - self.from.0) * part, self.from.1 + (to.1 - self.from.1) * part)
    }
}

impl Element for Plate {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some("plate".into())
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
        (style.inset.top, style.inset.left) = (px(0.0).into(), px(0.0).into());
        (style.inset.right, style.inset.bottom) = (px(0.0).into(), px(0.0).into());
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        row: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let spots = self.spots.borrow();
        let (Some(id), Some(spot)) = (id, spots.get(self.now)) else { return };
        let of = |spot: &Bounds<Pixels>| (f32::from(spot.origin.x - row.origin.x), f32::from(spot.size.width));
        let (now, wide) = (cx.background_executor().now(), f32::from(row.size.width));
        let (softly, chosen, to) = (!cx.reduce_motion(), self.now, of(spot));
        let ((left, width), moves) = window.with_element_state(id, |way: Option<Way>, _| {
            let mut way = way.unwrap_or(Way { now: chosen, row: wide, from: to, since: None });
            if way.row != wide || !softly {
                way = Way { now: chosen, row: wide, from: to, since: None };
            } else if way.now != chosen {
                // From where it is seen now, also when it was still on its way.
                let from = spots.get(way.now).map_or(to, |last| way.place(of(last), now));
                way = Way { now: chosen, row: wide, from, since: Some(now) };
            }
            let place = way.place(to, now);
            ((place, place != to), way)
        });
        if moves {
            window.request_animation_frame();
        }
        let mut place = *spot;
        place.origin.x = row.origin.x + px(left);
        place.size.width = px(width);
        let radius = u(self.radius).to_pixels(window.rem_size());
        window.paint_quad(quad(place, radius, self.ground, px(1.0), self.line, BorderStyle::Solid));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_plate_goes_from_one_word_to_the_next() {
        let start = Instant::now();
        let way = Way { now: 1, row: 200.0, from: (0.0, 50.0), since: Some(start) };
        let to = (50.0, 90.0);
        assert_eq!(way.place(to, start), (0.0, 50.0));
        let (left, width) = way.place(to, start + Duration::from_millis(40));
        assert!(left > 0.0 && left < 50.0 && width > 50.0 && width < 90.0, "{left} {width}");
        assert_eq!(way.place(to, start + Duration::from_millis(400)), to);
    }
}

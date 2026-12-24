//! Things over the text. They are placed after the text has been laid out in the same frame, so they never lag behind
//! it, and none of them is ever cut off by an edge of the window.

use std::panic::Location;

use gpui_kit::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, Context, Corners, Edges, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, Point, Position, Size, Style, Window,
    point, px, quad, size,
};

use crate::editor::Editor;

/// How near something may come to the edge of the editor.
const EDGE: f32 = 8.0;

/// On which side of its target something stands, as long as there is room.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Above,
    Below,
}

/// How it stands along that side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Along {
    Start,
    Middle,
    End,
}

/// Where something of this size goes beside `target`: on the other side if there is no room, and never over the edge.
pub fn beside(
    room: Bounds<Pixels>,
    target: Bounds<Pixels>,
    own: Size<Pixels>,
    (side, along, gap): (Side, Along, f32),
) -> Point<Pixels> {
    let (gap, edge) = (px(gap), px(EDGE));
    let (above, below) = (target.top() - gap - own.height, target.bottom() + gap);
    // Above the text is the title of the window: there it may go to the very edge.
    let (fits_above, fits_below) = (above >= room.top(), below + own.height <= room.bottom() - edge);
    let y = match side {
        Side::Above if fits_above || !fits_below => above,
        Side::Below if fits_below || !fits_above => below,
        Side::Above => below,
        Side::Below => above,
    };
    let x = match along {
        Along::Start => target.left(),
        Along::Middle => target.center().x - own.width / 2.0,
        Along::End => target.right() - own.width,
    };
    let within = |at: Pixels, own: Pixels, from: Pixels, to: Pixels| at.min(to - edge - own).max(from + edge);
    point(
        within(x, own.width, room.left(), room.right()).round(),
        y.min(room.bottom() - edge - own.height).max(room.top()).round(),
    )
}

type Place = Box<dyn FnOnce(&mut Editor, Size<Pixels>, &mut Window, &mut Context<Editor>) -> Option<Point<Pixels>>>;

/// Something that floats. `place` gets its size and says where it goes, or that it is not to be seen now.
pub struct Float {
    editor: Entity<Editor>,
    place: Option<Place>,
    child: AnyElement,
    shown: bool,
}

impl Float {
    pub fn new(
        editor: &Entity<Editor>,
        child: impl IntoElement,
        place: impl FnOnce(&mut Editor, Size<Pixels>, &mut Window, &mut Context<Editor>) -> Option<Point<Pixels>> + 'static,
    ) -> Self {
        Self { editor: editor.clone(), place: Some(Box::new(place)), child: child.into_any_element(), shown: false }
    }
}

/// Takes no room of its own.
fn nowhere(window: &mut Window, cx: &mut App) -> LayoutId {
    window.request_layout(Style { position: Position::Absolute, ..Style::default() }, None, cx)
}

impl Element for Float {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (nowhere(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let own = self.child.layout_as_root(room, window, cx);
        let Some(place) = self.place.take() else { return };
        let origin = self.editor.update(cx, |editor, cx| place(editor, own, window, cx));
        if let Some(origin) = origin {
            self.shown = true;
            #[cfg(test)]
            self.editor.update(cx, |editor, _| editor.tools.cards.push(Bounds::new(origin, own)));
            self.child.prepaint_at(origin, window, cx);
        }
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
        if self.shown {
            self.child.paint(window, cx);
        }
    }
}

/// A plain shape: a line that shows where something will go, a veil over what is being moved, a ring.
pub struct Shape {
    pub bounds: Bounds<Pixels>,
    pub fill: Hsla,
    pub radius: f32,
    /// Its width and its colour.
    pub border: Option<(f32, Hsla)>,
}

type Draw = Box<dyn FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> Vec<Shape>>;

/// Shapes over the text. The mouse goes through them.
pub struct Shapes {
    editor: Entity<Editor>,
    draw: Option<Draw>,
}

impl Shapes {
    pub fn new(
        editor: &Entity<Editor>,
        draw: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> Vec<Shape> + 'static,
    ) -> Self {
        Self { editor: editor.clone(), draw: Some(Box::new(draw)) }
    }
}

impl Element for Shapes {
    type RequestLayoutState = ();
    type PrepaintState = Vec<Shape>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (nowhere(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Shape> {
        let Some(draw) = self.draw.take() else { return Vec::new() };
        self.editor.update(cx, |editor, cx| draw(editor, window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        shapes: &mut Vec<Shape>,
        window: &mut Window,
        _: &mut App,
    ) {
        for shape in shapes {
            let (width, colour) = shape.border.unwrap_or((0.0, gpui_kit::transparent_black()));
            window.paint_quad(quad(
                shape.bounds,
                Corners::all(px(shape.radius)),
                shape.fill,
                Edges::all(px(width)),
                colour,
                BorderStyle::Solid,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(target: [f32; 4], own: [f32; 2], how: (Side, Along, f32)) -> (f32, f32) {
        let room = Bounds::new(point(px(100.0), px(50.0)), size(px(400.0), px(300.0)));
        let target = Bounds::new(point(px(target[0]), px(target[1])), size(px(target[2]), px(target[3])));
        let place = beside(room, target, size(px(own[0]), px(own[1])), how);
        (place.x.into(), place.y.into())
    }

    #[test]
    fn nothing_goes_over_the_edge() {
        use Along::*;
        use Side::*;
        assert_eq!(at([200.0, 200.0, 40.0, 20.0], [100.0, 30.0], (Above, Middle, 6.0)), (170.0, 164.0));
        assert_eq!(at([200.0, 60.0, 40.0, 20.0], [100.0, 30.0], (Above, Middle, 6.0)), (170.0, 86.0));
        assert_eq!(at([200.0, 320.0, 40.0, 20.0], [100.0, 30.0], (Below, Start, 6.0)), (200.0, 284.0));
        assert_eq!(at([480.0, 200.0, 10.0, 20.0], [100.0, 30.0], (Below, Start, 6.0)), (392.0, 226.0));
        assert_eq!(at([102.0, 200.0, 10.0, 20.0], [100.0, 30.0], (Below, End, 6.0)), (108.0, 226.0));
        // Too tall for both sides: it stays in the window.
        assert_eq!(at([200.0, 200.0, 10.0, 20.0], [100.0, 200.0], (Below, Start, 6.0)), (200.0, 142.0));
    }
}

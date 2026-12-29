//! The two ends of what is selected: a bar with a ball, as on the icon of the program. Whoever has selected a letter too many
//! pulls it back by them, and the other end stays where it is.

use bolttext_core::{Selection, buffer::Lines as _};
use gpui_kit::{Context, Pixels, Point, Window, point, px};

use super::{Drag, Editor, EditorEvent, layout::Rect, shape::Figure};
use crate::{motion, settings::Settings};

const NAMES: [&str; 2] = ["start-of-selection", "end-of-selection"];
const RADIUS: f32 = 3.5;
/// So near to the middle of a ball the pointer has it.
const REACH: f32 = 8.0;

/// One of them as it is painted, in points of the column of text.
pub(super) struct End {
    pub bar: Rect,
    pub ball: Rect,
}

#[derive(Default)]
pub(super) struct Ends {
    /// The start and the end, in the window: the middle of the ball, and the place in the text that it holds.
    places: [Option<(Point<Pixels>, Point<Pixels>)>; 2],
    /// The one under the pointer.
    under: Option<usize>,
    /// How far the hand is from the place it pulls.
    pub grip: Point<Pixels>,
    /// The hand holds one of them.
    held: bool,
}

impl Editor {
    /// Where they stand. `left`: where the column of text begins.
    pub(super) fn place_ends(
        &mut self,
        selected: &Figure,
        left: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<End> {
        self.ends.places = [None; 2];
        self.ends.held &= self.drag.is_some();
        let settings = cx.global::<Settings>();
        let (wanted, zoom) = (settings.selection_ends, settings.interface_zoom);
        // Several selections at once would be a forest of them.
        if !wanted || !self.others.is_empty() || !self.focus.is_focused(window) {
            return Vec::new();
        }
        let range = self.selection.range();
        let first = self.rope().line_of(range.start);
        // What goes as far as the end of a line ends there, and not before the next one.
        let last = self.rope().line_of(range.end);
        let last = if last > first && self.rope().line_range(last).start == range.end { last - 1 } else { last };
        // They come out of the selection once the hand has let go of it.
        let whole = motion::share("ends-there", self.drag.is_none() || self.ends.held, window, cx);
        let mut all = Vec::new();
        for (n, line, strip) in [(0, first, selected.rows().first()), (1, last, selected.rows().last())] {
            // An end that is out of sight has none, and a drawing is selected as a whole.
            let seen = self.frame.lines.iter().any(|p| p.number == line && p.layout.drawn.is_none());
            let Some(strip) = strip.filter(|_| seen) else { continue };
            let near = motion::share(NAMES[n], self.ends.under == Some(n), window, cx);
            let r = (RADIUS + near) * zoom * (0.35 + 0.65 * whole);
            let (x, y) = match n {
                0 => (strip.x, strip.y - r * 0.6),
                _ => (strip.x + strip.w, strip.y + strip.h + r * 0.6),
            };
            let origin = self.frame.bounds.origin;
            let at = |x: f32, y: f32| point(origin.x + px(left + x), origin.y + px(y));
            self.ends.places[n] = Some((at(x, y), at(x, strip.y + strip.h / 2.0)));
            all.push(End {
                bar: Rect { x: x - 1.0, y: strip.y, w: 2.0, h: strip.h },
                ball: Rect { x: x - r, y: y - r, w: r * 2.0, h: r * 2.0 },
            });
        }
        all
    }

    /// Whether a handle stands at this end of what is selected.
    pub(super) fn is_held(&self, place: usize) -> bool {
        self.ends.places[(place != self.selection.range().start) as usize].is_some()
    }

    /// The handle under the pointer: 0 is that of the start.
    pub(super) fn end_at(&self, position: Point<Pixels>, zoom: f32) -> Option<usize> {
        let far = |n: usize| {
            let (ball, _) = self.ends.places[n]?;
            let (x, y) = (f32::from(position.x - ball.x), f32::from(position.y - ball.y));
            Some((x.hypot(y), n)).filter(|(far, _)| *far <= REACH * zoom)
        };
        [far(0), far(1)].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, n)| n)
    }

    /// Whether another one is under the pointer now.
    pub(super) fn hover_end(&mut self, position: Point<Pixels>, zoom: f32) -> bool {
        let now = self.end_at(position, zoom);
        std::mem::replace(&mut self.ends.under, now) != now
    }

    /// The hand has taken one of them. From now on it is as if the text had been selected from the other end.
    pub(super) fn take_end(&mut self, n: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((_, place)) = self.ends.places[n] else { return };
        let range = self.selection.range();
        let (anchor, head) = if n == 0 { (range.end, range.start) } else { (range.start, range.end) };
        self.glide = 0.0;
        self.tools_pressed();
        self.buffer.seal();
        self.goal = None;
        self.drag = Some(Drag::Letters);
        self.drag_from = anchor..anchor;
        self.selection = Selection { anchor, head };
        (self.ends.grip, self.ends.held) = (position - place, true);
        self.wake_caret(cx);
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// The middle of both balls in the window.
    #[cfg(test)]
    pub fn balls(&self) -> [Option<Point<Pixels>>; 2] {
        self.ends.places.map(|place| place.map(|(ball, _)| ball))
    }
}

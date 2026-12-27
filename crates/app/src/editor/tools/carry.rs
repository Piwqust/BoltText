//! Things that are moved with the mouse: blocks, rows and columns, selected text, the edge of a picture.

use bolttext_core::{
    Selection,
    buffer::Lines as _,
    markdown::{Align, Row},
};

use super::{float::Shape, float::Shapes, *};
use crate::editor::{
    Drag,
    tables::{Change, for_cell},
};

/// What is being moved.
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// The lines of a whole block.
    Block(Range<usize>),
    /// A row or a column of the table with this first line.
    Row(usize, usize),
    Column(usize, usize),
    /// The selected text.
    Text,
    /// A picture by its left or its right edge: where it begins in the text, whether it is the left one.
    Picture(usize, bool),
}

pub struct Carry {
    pub what: What,
    /// Where the button went down.
    from: Point<Pixels>,
    /// It has been moved far enough to mean it.
    moved: bool,
    at: Point<Pixels>,
    /// Ctrl is held: the text stays where it was too.
    copy: bool,
}

/// Where it will go.
enum Goal {
    /// Before this line, with the height of the line that shows it.
    Line(usize, Pixels),
    /// Before the row or the column with this number.
    Between(usize, Bounds<Pixels>),
    Text(usize),
    Width(f32, Bounds<Pixels>),
}

impl Editor {
    /// The button went down on something that can be moved.
    pub(super) fn take_up(&mut self, what: What, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.tools.carry = Some(Carry { what, from: at, moved: false, at, copy: false });
        self.drag = Some(Drag::Carry);
        cx.notify();
    }

    /// Takes the selected text up if the button went down on it.
    pub(in crate::editor) fn take_text(&mut self, at: usize, point: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let range = self.selection.range();
        if range.is_empty() || !range.contains(&at) || self.file.readonly || self.filling {
            return false;
        }
        self.take_up(What::Text, point, cx);
        true
    }

    /// The mouse has moved with something in hand. False: there is nothing.
    pub(in crate::editor) fn carry_to(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // On a Mac it is ⌥ that turns moving into copying.
        let held = window.modifiers();
        let copy = if cfg!(target_os = "macos") { held.alt } else { held.control };
        let Some(carry) = &mut self.tools.carry else { return false };
        carry.moved |= !is_near(carry.from, at);
        (carry.at, carry.copy) = (at, copy);
        cx.notify();
        true
    }

    /// The button is up. What was hardly moved was only clicked.
    pub(in crate::editor) fn put_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(carry) = &self.tools.carry else { return };
        let (what, moved, copy, at) = (carry.what.clone(), carry.moved, carry.copy, carry.at);
        let goal = if moved { self.goal(window, cx) } else { None };
        self.tools.carry = None;
        cx.notify();
        if !moved {
            return match what {
                What::Block(lines) => {
                    self.tools.block = Some(lines.clone());
                    self.open_tool(Open::Menu(lines), cx);
                }
                What::Row(line, row) => {
                    self.open_tool(Open::Cells(table::Part { line, row: Some(row), column: None }), cx)
                }
                What::Column(line, column) => {
                    self.open_tool(Open::Cells(table::Part { line, row: None, column: Some(column) }), cx);
                }
                What::Text => {
                    let at = self.at_point(at, window, cx);
                    self.select(Selection::caret(at), super::super::Bring::Near, cx);
                }
                What::Picture(..) => {}
            };
        }
        let steps = |from: usize, to: usize| (to != from && to != from + 1).then(|| to - (to > from) as usize);
        match (what, goal) {
            (What::Block(lines), Some(Goal::Line(to, _))) => self.move_block(lines, to, cx),
            (What::Row(line, from), Some(Goal::Between(to, _))) => {
                if let Some(to) = steps(from, to) {
                    self.change_table(line, Change::MoveRow(from, to), cx);
                }
            }
            (What::Column(line, from), Some(Goal::Between(to, _))) => {
                if let Some(to) = steps(from, to) {
                    self.change_table(line, Change::MoveColumn(from, to), cx);
                }
            }
            (What::Text, Some(Goal::Text(to))) => self.move_text(to, copy, cx),
            (What::Picture(start, _), Some(Goal::Width(width, _))) => self.widen_picture(start, width, cx),
            _ => {}
        }
        self.tools.block = None;
        self.tools.table = None;
    }

    /// Words that are taken with all of their format take its marks along.
    fn with_marks(&self, range: Range<usize>) -> Range<usize> {
        let Some(doc) = self.doc.as_ref() else { return range };
        let lines = self.rope().line_of(range.start)..self.rope().line_of(range.end) + 1;
        let mut out = range.clone();
        for inline in doc.inlines_of(lines) {
            let inside = inline.inside();
            if inline.full == inline.range && range.start <= inside.start && inside.end <= range.end {
                out = out.start.min(inline.range.start)..out.end.max(inline.range.end);
            }
        }
        out
    }

    /// Puts the selected text somewhere else; `copy` leaves it here too.
    fn move_text(&mut self, to: usize, copy: bool, cx: &mut Context<Self>) {
        let range = self.with_marks(self.selection.range());
        if range.is_empty()
            || (range.start..=range.end).contains(&to) && !(copy && (to == range.start || to == range.end))
        {
            return;
        }
        let text = self.rope().text(range.clone()).into_owned();
        let into_cell = !self.row_places(self.rope().line_of(to)).is_empty();
        let text = if into_cell { for_cell(&text) } else { text };
        let start = if copy || to <= range.start { to } else { to - range.len() };
        let after = Selection { anchor: start, head: start + text.len() };
        let mut edits = vec![(to..to, text)];
        if !copy {
            edits.push((range, String::new()));
        }
        edits.sort_by_key(|(range, _)| range.start);
        self.replace_many(&edits, after, cx);
    }

    /// Where what is in hand would go now.
    fn goal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Goal> {
        let carry = self.tools.carry.as_ref()?;
        let (what, at) = (carry.what.clone(), carry.at);
        match what {
            What::Block(_) => self.line_goal(at.y).map(|(line, y)| Goal::Line(line, y)),
            What::Text => Some(Goal::Text(self.at_point(at, window, cx))),
            What::Row(line, _) => {
                let shape = self.table_shape(line, window, cx)?;
                let near = |y: &Pixels| (f32::from(*y - at.y)).abs();
                let (number, y) = shape
                    .rows
                    .iter()
                    .enumerate()
                    .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
                    .map(|(n, y)| (n, *y))?;
                let line = Bounds::new(point(shape.left(), y - px(1.0)), size(shape.width(), px(2.0)));
                Some(Goal::Between(number + shape.first_row, line))
            }
            What::Column(line, _) => {
                let shape = self.table_shape(line, window, cx)?;
                let near = |x: &Pixels| (f32::from(*x - at.x)).abs();
                let (number, x) = shape
                    .columns
                    .iter()
                    .enumerate()
                    .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
                    .map(|(n, x)| (n, *x))?;
                let (top, bottom) = (*shape.rows.first()?, *shape.rows.last()?);
                Some(Goal::Between(number, Bounds::new(point(x - px(1.0), top), size(px(2.0), bottom - top))))
            }
            What::Picture(start, left) => {
                let picture = self.picture_of(start + 1)?;
                let centred = picture.align == Some(Align::Center);
                let (picture, carry) = (picture.bounds, self.tools.carry.as_ref()?);
                // One in the middle grows on both sides.
                let by = f32::from(at.x - carry.from.x) * if left { -1.0 } else { 1.0 };
                let by = if centred { by * 2.0 } else { by };
                let (_, room) = self.column();
                let width = (f32::from(picture.size.width) + by).clamp(50.0_f32.min(room), room).round();
                let height = f32::from(picture.size.height) * width / f32::from(picture.size.width).max(1.0);
                let x = match left {
                    _ if centred => picture.center().x - px(width / 2.0),
                    true => picture.right() - px(width),
                    false => picture.left(),
                };
                Some(Goal::Width(width, Bounds::new(point(x, picture.top()), size(px(width), px(height)))))
            }
        }
    }

    /// The place between two blocks that is nearest to a height: the line it is before, and where to show it.
    pub(super) fn line_goal(&self, y: Pixels) -> Option<(usize, Pixels)> {
        let doc = self.doc.as_ref()?;
        let meta = self.front_matter().map_or(0, |m| m.end);
        let mut best: Option<(f32, usize, Pixels)> = None;
        let mut line = self.frame.lines.first()?.number;
        let last = self.frame.lines.last()?.number;
        while line <= last {
            let Some(block) = doc.outer(line) else {
                line += 1;
                continue;
            };
            let lines = self.with_section(block.lines.clone());
            let next = lines.end.max(line + 1);
            if let Some(place) = self.box_of(&lines).filter(|_| block.lines.start >= meta) {
                let seen = |n: usize| self.frame.lines.iter().any(|p| p.number == n);
                let ends = [
                    seen(block.lines.start).then_some((block.lines.start, place.top() - px(5.0))),
                    // The last lines of a drawing are not on the screen by themselves.
                    (seen(next - 1) || last >= next).then_some((next, place.bottom() + px(5.0))),
                ];
                for (at, edge) in ends.into_iter().flatten() {
                    let far = f32::from(edge - y).abs();
                    if best.as_ref().is_none_or(|b| far < b.0) {
                        best = Some((far, at, edge));
                    }
                }
            }
            line = next;
        }
        best.map(|(_, at, edge)| (at, edge))
    }

    /// What shows where something will go, and what is meant by an open menu.
    pub(super) fn draw_shapes(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let menu = match &self.tools.open {
            Some(Open::Menu(lines)) => Some(lines.clone()),
            _ => None,
        };
        let cells = match &self.tools.open {
            Some(Open::Cells(part)) => Some(part.clone()),
            _ => None,
        };
        let coming = self.tools.coming;
        let still = self.tools.carry.is_none() && self.tools.picture.is_none() && coming.is_none();
        if still && menu.is_none() && cells.is_none() {
            return;
        }
        let (accent, paper) = (look.accent, look.paper);
        let draw = move |e: &mut Editor, window: &mut Window, cx: &mut Context<Editor>| {
            let none = gpui_kit::transparent_black();
            let plain = |bounds, fill, radius| Shape { bounds, fill, radius, border: None };
            let mut shapes = Vec::new();
            if let Some(place) = menu.as_ref().and_then(|lines| e.box_of(lines)) {
                let wide = place.dilate(px(4.0));
                shapes.push(plain(wide, accent.opacity(0.07), 8.0));
            }
            if let Some(place) = cells.as_ref().and_then(|part| e.part_box(part, window, cx)) {
                shapes.push(plain(place, accent.opacity(0.1), 0.0));
            }
            if let Some(place) = e.tools.picture.and_then(|at| e.picture_of(at + 1)).map(|p| p.bounds) {
                let border = Some((2.0, accent));
                shapes.push(Shape { bounds: place.dilate(px(3.0)), fill: none, radius: 10.0, border });
            }
            if let Some((_, y)) = coming.and_then(|y| e.line_goal(y)) {
                let (left, room) = e.column();
                shapes.push(plain(Bounds::new(point(left, y - px(1.0)), size(px(room), px(2.0))), accent, 1.0));
            }
            let Some(carry) = e.tools.carry.as_ref().filter(|c| c.moved) else { return shapes };
            // What is in hand is dimmed where it stands.
            let veil = match carry.what.clone() {
                What::Block(lines) => e.box_of(&lines),
                What::Row(line, row) => e.part_box(&table::Part { line, row: Some(row), column: None }, window, cx),
                What::Column(line, column) => {
                    e.part_box(&table::Part { line, row: None, column: Some(column) }, window, cx)
                }
                _ => None,
            };
            shapes.extend(veil.map(|place| plain(place, paper.opacity(0.6), 0.0)));
            match e.goal(window, cx) {
                Some(Goal::Line(_, y)) => {
                    let (left, room) = e.column();
                    shapes.push(plain(Bounds::new(point(left, y - px(1.0)), size(px(room), px(2.0))), accent, 1.0));
                }
                Some(Goal::Between(_, line)) => shapes.push(plain(line, accent, 1.0)),
                Some(Goal::Text(at)) => {
                    if let Some(spot) = e.window_spot(at, window, cx) {
                        let place = Bounds::new(spot.origin - point(px(1.0), px(0.0)), size(px(2.0), spot.size.height));
                        shapes.push(plain(place, accent, 1.0));
                    }
                }
                Some(Goal::Width(_, place)) => {
                    shapes.push(Shape {
                        bounds: place,
                        fill: accent.opacity(0.08),
                        radius: 8.0,
                        border: Some((2.0, accent)),
                    });
                }
                None => {}
            }
            shapes
        };
        all.push(Shapes::new(&cx.entity(), draw).into_any_element());
    }

    /// The number of a row of a table, counted from its head on; nothing for the line under the head.
    pub(super) fn row_number(row: Row) -> Option<usize> {
        match row {
            Row::Head => Some(0),
            Row::Rule => None,
            Row::Body(n) => Some(n as usize + 1),
        }
    }

    /// Before which line pictures that are dropped here go.
    pub(in crate::editor) fn drop_line(&self, y: Pixels) -> usize {
        self.line_goal(y).map_or(self.rope().line_count(), |(line, _)| line)
    }
}

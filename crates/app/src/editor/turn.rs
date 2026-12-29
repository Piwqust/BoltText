//! A section that is folded or opened: what stands under it goes to its new place like a curtain, and the section is seen
//! above its edge for as long as there is any of it. Only finished lines are moved, none is laid out for it.

use std::{ops::Range, time::Instant};

use bolttext_core::buffer::Lines as _;
use gpui_kit::{App, Context};

use super::{Editor, Placed, element::Drawn, fold::section};
use crate::motion;

/// The lines of the last picture before it was turned.
pub(super) struct Turn {
    /// The heading, and where it stood.
    line: usize,
    y: f64,
    /// What stood under it.
    old: Vec<Placed>,
    opens: bool,
    since: Instant,
    version: u64,
}

/// Lines that are drawn together, and the strip outside of which nothing of them is seen.
pub(super) type Band = (Range<usize>, Option<(f32, f32)>);

impl Editor {
    /// The section under this heading is about to be folded or opened.
    pub(super) fn begin_turn(&mut self, line: usize, opens: bool, cx: &App) {
        self.turn = None;
        let Some(heading) = self.frame.lines.iter().find(|placed| placed.number == line) else { return };
        if cx.reduce_motion() || !self.live {
            return;
        }
        let old = self.frame.lines.iter().filter(|placed| placed.number > line).cloned().collect();
        self.turn = Some(Turn { line, y: heading.y, old, opens, since: Instant::now(), version: self.version() });
    }

    /// Puts the lines of this picture where they are on their way.
    pub(super) fn turn_lines(&mut self, lines: &mut Vec<Drawn>, height: f32, cx: &mut Context<Self>) -> Vec<Band> {
        let whole = |lines: &Vec<Drawn>| vec![(0..lines.len(), None)];
        let version = self.version();
        let Some(turn) = self.turn.as_ref().filter(|turn| turn.version == version) else {
            self.turn = None;
            return whole(lines);
        };
        let part = motion::moved(turn.since, cx);
        let found = self.frame.lines.iter().position(|placed| placed.number == turn.line);
        let under = self.doc.as_ref().and_then(|doc| section(doc, turn.line, self.rope().line_count()));
        let (Some(at), Some(under), true) = (found, under, part < 1.0) else {
            self.turn = None;
            return whole(lines);
        };
        let heading = &self.frame.lines[at];
        let top = heading.y as f32 + heading.layout.height;
        // Where the end of the text comes into the window the heading itself goes to another place.
        let moved = (heading.y - turn.y) as f32;
        let old = |inside: bool| -> Vec<Drawn> {
            let lines = turn.old.iter().filter(|placed| under.contains(&placed.number) == inside);
            lines.map(|placed| Drawn::at_rest(placed.y as f32 + moved, placed.layout.clone())).collect()
        };
        let of_section = self.frame.lines[at + 1..].iter().filter(|placed| under.contains(&placed.number)).count();
        let far = |end: Option<f32>| (end.unwrap_or(height) - top).clamp(0.0, (height - top).max(0.0));
        let tail = lines.split_off((at + 1).min(lines.len()));
        let (front, shift, inside, after): (f32, f32, Vec<Drawn>, Vec<Drawn>) = if turn.opens {
            let end = self.frame.lines.get(at + 1 + of_section).map(|placed| placed.y as f32);
            let shift = far(end) * part;
            (top + shift, shift, tail.into_iter().take(of_section).collect(), old(false))
        } else {
            let shift = far(old(false).first().map(|line| line.y)) * (1.0 - part);
            (top + shift, shift, old(true), tail)
        };
        let (head, middle) = (lines.len(), inside.len());
        lines.extend(inside);
        lines.extend(after.into_iter().map(|line| line.moved(shift)));
        let end = lines.len();
        vec![
            (0..head, None),
            (head..head + middle, Some((top, front))),
            (head + middle..end, Some((front, height.max(front)))),
        ]
    }

    /// Which lines of the last picture were drawn together, for tests.
    #[cfg(test)]
    pub(super) fn bands_now(&mut self, height: f32, cx: &mut Context<Self>) -> (Vec<f32>, Vec<Band>) {
        let mut lines: Vec<Drawn> =
            self.frame.lines.iter().map(|placed| Drawn::at_rest(placed.y as f32, placed.layout.clone())).collect();
        let bands = self.turn_lines(&mut lines, height, cx);
        (lines.iter().map(|line| line.y).collect(), bands)
    }

    /// Whether a section is on its way: the carets under it are not where they are seen.
    pub(super) fn is_turning(&self) -> bool {
        self.turn.is_some()
    }
}

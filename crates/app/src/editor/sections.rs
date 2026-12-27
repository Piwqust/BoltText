//! Moving a section as a whole: a heading with everything under it, its smaller headings too.

use std::ops::Range;

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::Doc,
};
use gpui_kit::Context;

use super::{Editor, EditorEvent};

/// The lines of a section with its heading, and where the one it changes places with stands: right before or after it,
/// under the same larger heading. Headings in quotes and lists belong to those.
fn neighbours(doc: &Doc, line: usize, down: bool, count: usize) -> Option<(Range<usize>, Range<usize>)> {
    let free = |line: usize| doc.line(line).quote == 0 && doc.line(line).lists == 0;
    let headings: Vec<_> = doc.headings.iter().filter(|h| free(h.line)).collect();
    let here = headings.partition_point(|h| h.line <= line).checked_sub(1)?;
    let level = headings[here].level;
    let end = |at: usize| headings[at + 1..].iter().find(|h| h.level <= level).map_or(count, |h| h.line);
    let ours = headings[here].line..end(here);
    let theirs = if down {
        let next = headings.iter().position(|h| h.line == ours.end).filter(|at| headings[*at].level == level)?;
        ours.end..end(next)
    } else {
        // The first heading before it that is not smaller.
        let before = (0..here).rev().find(|at| headings[*at].level <= level)?;
        (headings[before].level == level).then(|| headings[before].line..ours.start)?
    };
    Some((ours, theirs))
}

impl Editor {
    /// Puts the section with the caret before the one above it, or behind the one below.
    pub(super) fn move_section(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let count = self.rope().line_count();
        let Some((ours, theirs)) = neighbours(&doc, self.caret_line(), down, count) else { return };
        let (first, second) = if down { (ours.clone(), theirs) } else { (theirs, ours.clone()) };
        // The empty lines between two sections stay where they are: the last one may have none behind it.
        let written = |lines: &Range<usize>| {
            let end = lines.clone().rev().find(|line| !self.is_empty_line(*line)).map_or(lines.start, |line| line + 1);
            lines.start..end
        };
        let (a, b) = (written(&first), written(&second));
        let place = |lines: &Range<usize>| self.start_of(lines.start)..self.end_of(lines.end - 1);
        let (one, two) = (place(&a), place(&b));
        let (one_text, two_text) = (self.text_of(one.clone()), self.text_of(two.clone()));
        let between = self.text_of(one.end..two.start);
        // Without an empty line the last words of one would run into the heading of the other.
        let gap = if a.end == b.start { format!("{between}\n") } else { between.clone() };
        let text = format!("{two_text}{gap}{one_text}");

        // Where everything is afterwards: places in the text, and the lines that are folded.
        let (one_now, two_now) = (one.start + two_text.len() + gap.len(), one.start);
        let follow = |at: usize| {
            if two.contains(&at) || at == two.end {
                at - two.start + two_now
            } else if one.contains(&at) || at == one.end {
                at - one.start + one_now
            } else {
                at.min(one.start + text.len())
            }
        };
        let after = Selection { anchor: follow(self.selection.anchor), head: follow(self.selection.head) };
        let gap_lines = gap.matches('\n').count();
        let first_now = a.start + (b.end - b.start) - 1 + gap_lines;
        let line_now = |line: usize| {
            if a.contains(&line) {
                Some(line - a.start + first_now)
            } else if b.contains(&line) {
                Some(line - b.start + a.start)
            } else {
                None
            }
        };
        let moved: Vec<usize> = self.folded_lines().iter().filter_map(|line| line_now(*line)).collect();
        let version = self.version();
        self.buffer.seal();
        self.replace(one.start..two.end, &text, after, Doing::Other, cx);
        if self.version() != version {
            self.fold_only(a.start..a.start + text.matches('\n').count() + 1, moved);
            cx.emit(EditorEvent::Moved);
        }
    }
}

#[cfg(test)]
mod tests {
    use bolttext_core::markdown::parse;

    use super::*;

    #[test]
    fn a_section_changes_places_with_its_equal() {
        let doc = parse("text\n# A\n## a\n### x\n## b\n> # quote\n# B\n## c\n");
        let of = |line, down| neighbours(&doc, line, down, doc.lines.len());
        assert_eq!(of(1, true), Some((1..6, 6..9)));
        assert_eq!(of(6, false), Some((6..9, 1..6)));
        assert_eq!(of(3, true), None, "there is no other one of its kind");
        assert_eq!(of(2, true), Some((2..4, 4..6)), "what is under it goes along");
        assert_eq!(of(5, false), Some((4..6, 2..4)), "a heading in a quote is none");
        assert_eq!((of(4, true), of(7, false)), (None, None), "it stays under its larger heading");
        assert_eq!(of(0, true), None, "nothing stands above");
    }
}

//! Folding what stands under a heading. It is a matter of the view: the file knows nothing of it.

use std::ops::Range;

use bolttext_core::{Change, buffer::Lines as _, markdown::Doc};
use gpui_kit::Context;

use super::{Editor, EditorEvent};

/// The headings that are folded, and the lines that are not shown because of them.
#[derive(Default)]
pub struct Folds {
    lines: Vec<usize>,
    /// In their order; one inside of another is not listed.
    hidden: Vec<Range<usize>>,
}

impl Folds {
    /// The hidden lines around this one.
    fn around(&self, line: usize) -> Option<&Range<usize>> {
        let at = self.hidden.partition_point(|r| r.end <= line);
        self.hidden.get(at).filter(|r| r.contains(&line))
    }
}

/// What stands under the heading in this line: up to the next one of the same or a higher level.
pub(super) fn section(doc: &Doc, line: usize, count: usize) -> Option<Range<usize>> {
    let at = doc.headings.binary_search_by_key(&line, |h| h.line).ok()?;
    let level = doc.headings[at].level;
    let end = doc.headings[at + 1..].iter().find(|h| h.level <= level).map_or(count, |h| h.line);
    (line + 1 < end).then_some(line + 1..end)
}

impl Editor {
    /// Hides what stands under the heading in this line, or shows it again.
    pub fn toggle_fold(&mut self, line: usize, cx: &mut Context<Self>) {
        self.begin_turn(line, self.is_folded(line), cx);
        match self.folds.lines.iter().position(|l| *l == line) {
            Some(at) => drop(self.folds.lines.remove(at)),
            None => {
                let Some(section) = self.doc.as_ref().and_then(|d| section(d, line, self.rope().line_count())) else {
                    return;
                };
                self.folds.lines.push(line);
                self.folds.lines.sort_unstable();
                // The caret may not stand where nothing is seen.
                let end = self.end_of(line);
                let head = self.rope().line_of(self.selection.head);
                if section.contains(&head) || section.contains(&self.rope().line_of(self.selection.anchor)) {
                    self.selection = bolttext_core::Selection::caret(end);
                    self.touch_here();
                }
            }
        }
        self.refold();
        // The heading stays where it is, whatever comes under it.
        self.drawn_at = None;
        self.epoch += 1;
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// Folds the section the caret is in, or opens it.
    pub fn fold_here(&mut self, cx: &mut Context<Self>) {
        let line = self.caret_line();
        let heading = self.doc.as_ref().and_then(|d| d.heading_of(line).map(|at| d.headings[at].line));
        if let Some(line) = heading {
            self.toggle_fold(line, cx);
        }
    }

    pub fn fold_all(&mut self, fold: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        self.folds.lines.clear();
        if fold {
            let count = self.rope().line_count();
            let lines = doc.headings.iter().map(|h| h.line).filter(|l| section(&doc, *l, count).is_some());
            self.folds.lines.extend(lines);
        }
        self.refold();
        if let Some(hidden) = self.folds.around(self.caret_line()).cloned() {
            self.selection = bolttext_core::Selection::caret(self.end_of(hidden.start - 1));
            self.touch_here();
        }
        self.drawn_at = None;
        self.epoch += 1;
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// The headings that are folded.
    pub(super) fn folded_lines(&self) -> &[usize] {
        &self.folds.lines
    }

    /// Of the headings in this part of the text just these are folded: they have changed their places.
    pub(super) fn fold_only(&mut self, within: Range<usize>, lines: Vec<usize>) {
        self.folds.lines.retain(|line| !within.contains(line));
        self.folds.lines.extend(lines);
        self.folds.lines.sort_unstable();
        self.folds.lines.dedup();
        self.refold();
        self.epoch += 1;
    }

    pub(super) fn is_folded(&self, line: usize) -> bool {
        self.folds.lines.binary_search(&line).is_ok()
    }

    /// Under a folded heading.
    pub(super) fn is_out_of_sight(&self, line: usize) -> bool {
        !self.folds.hidden.is_empty() && self.live && self.folds.around(line).is_some()
    }

    /// This line or the next one that can be seen; the number of lines if there is none.
    pub(super) fn seen_from(&self, line: usize) -> usize {
        match self.folds.around(line).filter(|_| self.live) {
            Some(hidden) => hidden.end,
            None => line,
        }
    }

    /// This line or the one before it that can be seen.
    pub(super) fn seen_up_to(&self, line: usize) -> usize {
        match self.folds.around(line).filter(|_| self.live) {
            Some(hidden) => hidden.start.saturating_sub(1),
            None => line,
        }
    }

    /// Finds out anew which lines are hidden. Headings that are none any more open by themselves.
    pub(super) fn refold(&mut self) {
        if self.folds.lines.is_empty() && self.folds.hidden.is_empty() {
            return;
        }
        let Some(doc) = self.doc.clone() else { return self.folds = Folds::default() };
        let count = self.rope().line_count();
        let before = std::mem::take(&mut self.folds.hidden);
        self.folds.lines.retain(|line| section(&doc, *line, count).is_some());
        for line in &self.folds.lines {
            let Some(section) = section(&doc, *line, count) else { continue };
            if self.folds.hidden.last().is_none_or(|last| last.end <= section.start) {
                self.folds.hidden.push(section);
            }
        }
        let guess = self.setting.as_ref().map_or(20.0, |s| s.ty.text_line());
        for line in before.into_iter().flat_map(|r| r.start..r.end.min(count)) {
            if self.folds.around(line).is_none() && self.heights.at(line) == 0.0 {
                self.heights.set(line, guess);
            }
        }
        self.flatten_hidden();
    }

    /// Hidden lines take no height, for the scrollbar too.
    pub(super) fn flatten_hidden(&mut self) {
        if self.live {
            for line in self.folds.hidden.iter().cloned().flatten() {
                self.heights.set(line, 0.0);
            }
        }
    }

    /// Lines have come or gone.
    pub(super) fn move_folds(&mut self, change: &Change) {
        if self.folds.lines.is_empty() {
            return;
        }
        // Lines that come right before the first letter push the heading itself down.
        let line = change.line.min(self.rope().line_count() - 1);
        let before = self.rope().line_range(line).start == change.start && change.lines_removed == 0;
        let moves = |line: usize| line > change.line || before && line == change.line;
        for line in self.folds.lines.iter_mut().filter(|l| moves(**l)) {
            *line = (*line + change.lines_inserted).saturating_sub(change.lines_removed).max(change.line);
        }
        self.folds.lines.dedup();
    }

    /// The caret has come to a place that is hidden: it is shown.
    pub(super) fn reveal_caret(&mut self) {
        if self.folds.hidden.is_empty() {
            return;
        }
        let (head, anchor) = (self.rope().line_of(self.selection.head), self.rope().line_of(self.selection.anchor));
        // A selection that goes over the whole of it opens nothing.
        let covers = |hidden: &Range<usize>| !hidden.contains(&anchor);
        let mut opened = false;
        while let Some(hidden) = self.folds.around(head).filter(|h| self.selection.is_empty() || !covers(h)).cloned() {
            let outer = hidden.start - 1;
            self.folds.lines.retain(|line| *line != outer);
            self.refold();
            opened = true;
        }
        if opened {
            self.epoch += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use bolttext_core::markdown::parse;

    use super::*;

    #[test]
    fn a_section_ends_at_the_next_heading_of_its_level() {
        let text = "# a\n\n## b\ntext\n### c\n\n## d\n# e";
        let doc = parse(text);
        let of = |line| section(&doc, line, text.lines().count());
        assert_eq!((of(0), of(2), of(4), of(6), of(7)), (Some(1..7), Some(3..6), Some(5..6), None, None));
        assert_eq!(of(3), None);
    }
}

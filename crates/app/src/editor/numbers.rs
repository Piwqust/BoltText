//! Numbered lists are counted anew when an item comes or goes. Works on the text itself: a large one may not have been
//! parsed again yet.

use gpui_kit::Context;
use letterpin_core::{
    Selection,
    buffer::{Doing, Lines as _},
};

use super::{Editor, blocks::Edits};

/// No list is looked through further than this.
const FAR: usize = 3000;

/// The marker of an item: where it begins, how many digits, the number, the sign after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Marker {
    column: usize,
    digits: usize,
    number: u64,
    sign: u8,
}

/// Where the text of a line begins behind quote signs and spaces.
fn begin(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t', '>']).len()
}

/// The innermost numbered marker a line begins with.
fn marker(text: &str) -> Option<Marker> {
    let mut column = begin(text);
    let mut found = None;
    loop {
        let rest = &text[column..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let sign = *rest.as_bytes().get(digits)?;
        let space = rest.as_bytes().get(digits + 1).is_none_or(|b| *b == b' ' || *b == b'\t');
        if !space {
            return found;
        }
        match digits {
            0 if matches!(sign, b'-' | b'*' | b'+') => found = None,
            1..=9 if matches!(sign, b'.' | b')') => {
                found = Some(Marker { column, digits, number: rest[..digits].parse().ok()?, sign });
            }
            _ => return found,
        }
        column += digits + 1;
        column += begin(&text[column..]);
        if column >= text.len() {
            return found;
        }
    }
}

impl Editor {
    /// The lines of the items of the numbered list a line is in, with their markers.
    fn siblings(&self, line: usize) -> Vec<(usize, Marker)> {
        let count = self.rope().line_count();
        if line >= count {
            return Vec::new();
        }
        // The item the line belongs to.
        let mut seed = None;
        let mut least = usize::MAX;
        for n in (line.saturating_sub(FAR)..=line).rev() {
            let text = self.rope().line_text(n);
            if self.is_empty_line(n) {
                continue;
            }
            if let Some(found) = marker(&text).filter(|m| m.column < least) {
                seed = Some((n, found));
                break;
            }
            least = least.min(begin(&text));
            if least == 0 {
                break;
            }
        }
        let Some((line, seed)) = seed else { return Vec::new() };
        // Some(true): one more item, Some(false): something inside of one, None: the list ends here.
        let look = |n: usize| -> Option<Option<Marker>> {
            let text = self.rope().line_text(n);
            let begin = begin(&text);
            if self.is_empty_line(n) || begin > seed.column {
                return Some(None);
            }
            let same = marker(&text).filter(|m| m.column == seed.column && m.sign == seed.sign);
            same.map(Some)
        };
        let mut items = vec![(line, seed)];
        // The first item may stand behind the marker of another list; then nothing of this one is above it.
        let mut n = line;
        while n > 0 && line - n < FAR && begin(&self.rope().line_text(items[items.len() - 1].0)) == seed.column {
            n -= 1;
            match look(n) {
                Some(Some(marker)) => items.push((n, marker)),
                Some(None) => {}
                None => break,
            }
        }
        items.reverse();
        for n in line + 1..count.min(line + FAR) {
            match look(n) {
                Some(Some(marker)) if begin(&self.rope().line_text(n)) == seed.column => items.push((n, marker)),
                Some(None) => {}
                _ => break,
            }
        }
        items
    }

    /// The number the list around a line begins with.
    pub(super) fn first_number(&self, line: usize) -> Option<u64> {
        self.siblings(line).first().map(|(_, m)| m.number)
    }

    /// Counts the items of a list anew, from `first` or from what stands there. False: there is no such list.
    pub(super) fn renumber(&mut self, line: usize, first: Option<u64>, cx: &mut Context<Self>) -> bool {
        let items = self.siblings(line);
        let Some((_, start)) = items.first() else { return false };
        // A list where every number is the same is meant to be so.
        let same = first.is_none() && items.len() > 1 && items.iter().all(|(_, m)| m.number == start.number);
        let numbers = first.unwrap_or(start.number)..;
        let mut edits = Edits::default();
        for (number, (at, (line, marker))) in numbers.zip(items.iter().enumerate()) {
            if !same && marker.number != number {
                let new = number.to_string();
                let from = self.start_of(*line) + marker.column;
                let end = items.get(at + 1).map_or_else(
                    || (*line + 1..self.rope().line_count()).find(|n| self.is_past(*n, marker.column)),
                    |next| Some(next.0),
                );
                let end = end.unwrap_or(self.rope().line_count());
                let by = new.len() as isize - marker.digits as isize;
                edits.change(from..from + marker.digits, new);
                // What stands in the item stays in it when its marker becomes wider.
                self.shift_from(*line + 1..end, marker.column, by, &mut edits);
            }
        }
        let edits = edits.done();
        if !edits.is_empty() {
            self.edit_lines(edits, cx);
        }
        true
    }

    fn is_past(&self, line: usize, column: usize) -> bool {
        !self.is_empty_line(line) && begin(&self.rope().line_text(line)) <= column
    }

    /// Does something that may bring items or take them away, and counts the lists around it anew. One step to take
    /// back.
    pub(super) fn counting(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Self, &mut Context<Self>)) {
        if !self.is_markdown() {
            return act(self, cx);
        }
        let line = self.lines().start;
        let first = self.first_number(line);
        let version = self.version();
        self.as_one(cx, |this, cx| {
            act(this, cx);
            if this.version() == version {
                return;
            }
            let now = this.lines().start.min(line);
            for n in [now, now + 1, now + 2] {
                let items = this.siblings(n);
                let Some((head, marker)) = items.first() else { continue };
                // Only a list that has lost its first item needs to be told where to begin.
                this.renumber(n, first.filter(|number| *head >= line && *number != marker.number), cx);
                break;
            }
        });
    }

    /// Puts text in place of a part and counts the lists around it anew.
    pub(super) fn replace_counting(
        &mut self,
        range: std::ops::Range<usize>,
        text: &str,
        after: Selection,
        cx: &mut Context<Self>,
    ) {
        self.counting(cx, |this, cx| this.replace(range, text, after, Doing::Other, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_of_numbered_items() {
        let of = |text: &str| marker(text).map(|m| (m.column, m.number, m.sign as char));
        assert_eq!(of("12. a"), Some((0, 12, '.')));
        assert_eq!(of(">  3) a"), Some((3, 3, ')')));
        assert_eq!(of("- 1. a"), Some((2, 1, '.')));
        assert_eq!(of("1."), Some((0, 1, '.')));
        assert_eq!(of("1. - a"), None);
        assert_eq!(of("1.5 kg"), None);
        assert_eq!(of("- a"), None);
        assert_eq!(of("text"), None);
        assert_eq!(of(""), None);
    }
}

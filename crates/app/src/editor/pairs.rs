//! Letters that come in pairs: brackets, quotes, the marks of Markdown.

use gpui_kit::Context;
use letterpin_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{InlineKind, LineKind, Part},
};

use super::{Bring, Editor};
use crate::settings::Settings;

/// Where a letter is typed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    /// Text in which the marks of Markdown mean something.
    Prose,
    /// A file that is no Markdown and no code either.
    Plain,
    Code,
}

const MARKS: &str = "*_~$`";

/// How often a letter stands on both sides of a place.
fn runs(before: &str, after: &str, letter: char) -> (usize, usize) {
    (before.chars().rev().take_while(|c| *c == letter).count(), after.chars().take_while(|c| *c == letter).count())
}

impl Editor {
    fn ground(&self) -> Ground {
        let Some(doc) = self.doc.as_ref() else {
            return if self.language.is_plain() { Ground::Plain } else { Ground::Code };
        };
        let at = self.selection.head;
        let line = self.caret_line();
        // `~~|~~` looks like the beginning of a block of code.
        let tildes = matches!(doc.line(line).kind, LineKind::Code { part: Part::Open, .. })
            && self.rope().line_text(line).trim().chars().all(|c| c == '~');
        let prose = tildes
            || matches!(
                doc.line(line).kind,
                LineKind::Text
                | LineKind::Heading(_)
                | LineKind::Blank
                | LineKind::Table { .. }
                | LineKind::AlertTitle
                // Four stars with the caret in the middle look like one.
                | LineKind::Rule
            );
        let literal = |kind| matches!(kind, InlineKind::Code | InlineKind::Math);
        let inside = doc.inlines(line).iter().any(|i| literal(i.kind) && i.full.start < at && at < i.full.end);
        if prose && !inside { Ground::Prose } else { Ground::Code }
    }

    /// The text of the line on both sides of the selection, as far as it matters: a line may be as long as a book.
    fn sides(&self) -> (String, String) {
        const FAR: usize = 4096;
        let range = self.selection.range();
        let (first, last) = (self.rope().line_of(range.start), self.rope().line_of(range.end));
        let from = self.rope().floor_char_boundary(range.start.saturating_sub(FAR)).max(self.start_of(first));
        let to = self.rope().ceil_char_boundary((range.end + FAR).min(self.rope().len())).min(self.end_of(last));
        (self.text_of(from..range.start), self.text_of(range.end..to))
    }

    /// A letter from the keyboard.
    pub(super) fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.enter_cell();
        // A bar would cut the cell in two, unless a backslash stands before it already.
        let in_cell = text == "|" && !self.row_places(self.caret_line()).is_empty();
        if in_cell && self.sides().0.bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 0 {
            return self.write("\\|", Doing::Typing, cx);
        }
        let mut letters = text.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) if self.pair(letter, cx) => {}
            _ => self.write(text, Doing::Typing, cx),
        }
    }

    /// Writes a letter together with the one that goes with it. False: it stands alone.
    fn pair(&mut self, letter: char, cx: &mut Context<Self>) -> bool {
        let is_mark = MARKS.contains(letter);
        if !is_mark && !"()[]{}\"'«» ".contains(letter) {
            return false;
        }
        let settings = cx.global::<Settings>();
        let (brackets, quotes, marks) = (settings.pair_brackets, settings.pair_quotes, settings.pair_marks);
        let ground = self.ground();
        let (before, after) = self.sides();
        let marks = marks && ground == Ground::Prose;
        if letter == ' ' {
            return marks && self.selection.is_empty() && self.space_in_pair(&before, &after, cx);
        }
        let close = match letter {
            '(' if brackets => ')',
            '[' if brackets => ']',
            '{' if brackets => '}',
            '«' if quotes => '»',
            '"' | '\'' if quotes => letter,
            '`' if ground == Ground::Code && !self.is_markdown() && quotes => letter,
            _ if is_mark && marks => letter,
            ')' | ']' | '}' if brackets => return self.step_over(letter, &after, cx),
            '»' if quotes => return self.step_over(letter, &after, cx),
            _ => return false,
        };
        if !self.selection.is_empty() {
            return self.wrap_in(letter, close, is_mark, cx);
        }
        let at = self.selection.head;
        let (left, right) = runs(&before, &after, letter);
        if close == letter && right > 0 {
            // Behind a word the same letters close what was opened before it.
            let first = before.trim_end_matches(letter).chars().next_back();
            let opens = first.is_none_or(|c| c.is_whitespace() || "([{«\"'>*_~".contains(c));
            let fresh = left == right && opens && matches!(letter, '*' | '_' | '~');
            if !fresh || left >= 3 {
                return self.step_over(letter, &after, cx);
            }
            let alone =
                before.trim_end_matches(letter).trim_matches(|c: char| c == '>' || c.is_whitespace()).is_empty()
                    && after.trim_start_matches(letter).trim().is_empty();
            if left == 2 && letter == '~' && !alone {
                return self.step_over(letter, &after, cx);
            }
            if left == 2 && alone {
                // Three of them in a line are a dividing line, or the beginning of a block of code.
                let rest = after.len() - after.trim_start_matches(letter).len();
                let after = Selection::caret(at + 1);
                self.replace(at..at + rest, &letter.to_string(), after, Doing::Other, cx);
                return true;
            }
            // `*|*` becomes `**|**`.
            self.replace(at..at, &format!("{letter}{letter}"), Selection::caret(at + 1), Doing::Other, cx);
            return true;
        }
        let next = after.chars().next();
        let last = before.chars().next_back();
        let roomy =
            next.is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']' | '}' | ',' | ';' | '.' | ':' | '>' | '»'));
        let after_word = last.is_some_and(|c| c.is_alphanumeric() || c == letter || c == '\\');
        let inside_mark = is_mark && last.is_some_and(|c| c == '\\');
        if !roomy || (close == letter && after_word) || inside_mark {
            return false;
        }
        let after = Selection::caret(at + letter.len_utf8());
        self.replace(at..at, &format!("{letter}{close}"), after, Doing::Other, cx);
        true
    }

    /// The closing letter is there already.
    fn step_over(&mut self, letter: char, after: &str, cx: &mut Context<Self>) -> bool {
        if !self.selection.is_empty() || !after.starts_with(letter) {
            return false;
        }
        self.select(Selection::caret(self.selection.head + letter.len_utf8()), Bring::Near, cx);
        true
    }

    /// A space inside of a fresh `**` shows that a list or a multiplication was meant.
    fn space_in_pair(&mut self, before: &str, after: &str, cx: &mut Context<Self>) -> bool {
        let Some(letter) = after.chars().next().filter(|c| "*_~$".contains(*c)) else { return false };
        if runs(before, after, letter) != (1, 1) {
            return false;
        }
        let at = self.selection.head;
        self.replace(at..at + 1, " ", Selection::caret(at + 1), Doing::Other, cx);
        true
    }

    /// What is selected goes between the two and stays selected.
    fn wrap_in(&mut self, open: char, close: char, is_mark: bool, cx: &mut Context<Self>) -> bool {
        let range = self.selection.range();
        let inside = self.selected_text();
        if is_mark && inside.contains("\n\n") {
            return false;
        }
        let start = range.start + open.len_utf8();
        let after = Selection { anchor: start, head: start + inside.len() };
        self.replace(range, &format!("{open}{inside}{close}"), after, Doing::Other, cx);
        true
    }

    /// Takes both letters of an empty pair away. False: the caret is in none.
    pub(super) fn cut_pair(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.selection.is_empty() {
            return false;
        }
        let (before, after) = self.sides();
        let (Some(open), Some(close)) = (before.chars().next_back(), after.chars().next()) else { return false };
        let settings = cx.global::<Settings>();
        let pair = match (open, close) {
            ('(', ')') | ('[', ']') | ('{', '}') => settings.pair_brackets,
            ('"', '"') | ('\'', '\'') | ('«', '»') => settings.pair_quotes,
            (a, b) if a == b && MARKS.contains(a) => {
                let (left, right) = runs(&before, &after, a);
                (settings.pair_marks || a == '`') && left == right && left <= 3
            }
            _ => false,
        };
        if pair {
            let at = self.selection.head;
            let start = at - open.len_utf8();
            self.replace(start..at + close.len_utf8(), "", Selection::caret(start), Doing::Other, cx);
        }
        pair
    }
}

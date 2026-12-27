//! A piece of a line as it is read, without its marks.

use std::{cmp::Reverse, ops::Range};

use super::{Doc, InlineKind};

impl Doc {
    /// The words of a part of this line. `text` is the line, which begins at `start` in the whole text; `part` is counted
    /// from its beginning.
    pub fn words(&self, line: usize, start: usize, text: &str, part: Range<usize>) -> String {
        let place = |at: usize| at.saturating_sub(start).clamp(part.start, part.end);
        // What is not read, and what is read in its place.
        let mut other: Vec<(Range<usize>, String)> = Vec::new();
        for inline in self.inlines(line) {
            let whole = place(inline.range.start)..place(inline.range.end);
            let instead = match inline.kind {
                InlineKind::Emoji(emoji) => emoji.to_string(),
                InlineKind::Char(letter) => letter.to_string(),
                InlineKind::Break => "\n".to_string(),
                InlineKind::Picture(at) => self.pictures.get(at as usize).map(|p| p.alt.clone()).unwrap_or_default(),
                InlineKind::Footnote(_) => String::new(),
                InlineKind::Html if text.get(whole.clone()).is_some_and(|t| t.starts_with("<!--")) => String::new(),
                InlineKind::Html => continue,
                _ => {
                    let inside = inline.inside();
                    other.push((whole.start..place(inside.start), String::new()));
                    other.push((place(inside.end)..whole.end, String::new()));
                    continue;
                }
            };
            other.push((whole, instead));
        }
        other.retain(|(range, _)| !range.is_empty());
        other.sort_by_key(|(range, _)| (range.start, Reverse(range.end)));
        let mut words = String::new();
        let mut at = part.start;
        for (range, instead) in other {
            // What stands inside of something that is replaced goes with it.
            if range.start < at {
                continue;
            }
            words.push_str(text.get(at..range.start).unwrap_or_default());
            words.push_str(&instead);
            at = range.end;
        }
        words.push_str(text.get(at..part.end).unwrap_or_default());
        words
    }
}

#[cfg(test)]
mod tests {
    use crate::{chance::chance, markdown::parse};

    #[test]
    fn a_line_is_read_without_its_marks() {
        let of = |text: &str| parse(text).words(0, 0, text, 0..text.len());
        assert_eq!(of("**1 200** *a `b`* ~~c~~"), "1 200 a b c");
        assert_eq!(of("[Анна](http://a.b) ![alt](c.png)"), "Анна alt");
        assert_eq!(of(r"\*a\* &copy; :smile: x<br>y"), "*a* © 😄 x\ny");
        assert_eq!(of("***both*** 100<!-- no -->"), "both 100");
        assert_eq!(of("a <img src=\"b\" alt=\"c\"> <kbd>d</kbd>"), "a c d");
        assert_eq!(of("plain"), "plain");
    }

    #[test]
    fn a_part_of_a_line_that_is_not_the_first() {
        let text = "one\n| **a** | b\\|c |";
        let doc = parse(text);
        let line = &text[4..];
        assert_eq!(doc.words(1, 4, line, 1..8), " a ");
        for (from, _) in line.char_indices() {
            for to in (from..=line.len()).filter(|to| line.is_char_boundary(*to)) {
                doc.words(1, 4, line, from..to);
            }
        }
    }

    #[test]
    fn any_part_of_any_line_has_words() {
        const PIECES: [&str; 14] =
            ["**", "*", "`", "[", "](a)", "ж", " ", "<b>", "</b>", "&copy;", ":smile:", "==", "\\", "<!-- a -->"];
        for seed in 1..2000 {
            let mut next = chance(seed);
            let text: String = (0..next(16)).map(|_| PIECES[next(PIECES.len())]).collect();
            let places: Vec<usize> = (0..=text.len()).filter(|at| text.is_char_boundary(*at)).collect();
            let (a, b) = (places[next(places.len())], places[next(places.len())]);
            if !text.is_empty() {
                parse(&text).words(0, 0, &text, a.min(b)..a.max(b));
            }
        }
    }
}

//! A piece of code in a document, with its colours. Whoever writes in it changes a line or two, and only these are parsed
//! again: a hundred kilobytes take a quarter of a second, and a letter may not.

use std::sync::Arc;

use super::{Known, Language, LineSpans, Reader};

pub struct Piece {
    language: Language,
    text: String,
    colours: Arc<Vec<LineSpans>>,
    /// What the parser knew at the beginning of each line.
    known: Vec<Known>,
}

impl Piece {
    pub fn new(language: Language, text: String) -> Self {
        let mut this = Self { language, text: String::new(), colours: Arc::default(), known: Vec::new() };
        this.parse(text, 0, 0);
        this
    }

    pub fn is(&self, language: Language, text: &str) -> bool {
        self.language == language && self.text == text
    }

    pub fn colours(&self) -> Arc<Vec<LineSpans>> {
        self.colours.clone()
    }

    /// How many bytes at the beginning and at the end this text has in common with it. Nothing: they are of two languages.
    pub fn shares(&self, language: Language, text: &str) -> usize {
        if self.language != language {
            return 0;
        }
        let (old, new) = (self.text.as_bytes(), text.as_bytes());
        let most = old.len().min(new.len());
        let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        start + old.iter().rev().zip(new.iter().rev()).take(most - start).take_while(|(a, b)| a == b).count()
    }

    /// The text has become another one.
    pub fn change(&mut self, text: String) {
        let (old, new) = (self.text.as_bytes(), text.as_bytes());
        let most = old.len().min(new.len());
        let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let end = old.iter().rev().zip(new.iter().rev()).take(most - start).take_while(|(a, b)| a == b).count();
        // Whole lines only: the ones where the two begin to differ, and where they end to, have changed.
        let first = memchr::memchr_iter(b'\n', &old[..start]).count();
        let last = memchr::memchr_iter(b'\n', &old[old.len() - end..]).count();
        self.parse(text, first, last);
    }

    /// The first and the last lines are as they were.
    fn parse(&mut self, text: String, first: usize, last: usize) {
        let count = memchr::memchr_iter(b'\n', text.as_bytes()).count() + 1;
        let old = self.known.len();
        // A line counts once, though the two ends may meet in it.
        let last = last.min(count.min(old).saturating_sub(first + 1));
        let mut reader = match self.known.get(first) {
            Some(known) => Reader::new(known),
            None => Reader::new(&Known::at_start(self.language)),
        };
        let from = if self.known.is_empty() { 0 } else { first };
        let (mut known, mut colours) = (Vec::new(), Vec::new());
        let mut kept = 0;
        for (number, line) in text.split('\n').enumerate().skip(from) {
            let left = count - number;
            // Where the old lines begin again and the parser knows what it knew there, the rest is known.
            if left <= last && reader.is_at(&self.known[old - left]) {
                kept = left;
                break;
            }
            known.push(reader.known());
            colours.push(if self.language.is_plain() { LineSpans::default() } else { reader.read(line) });
        }
        self.known.splice(from.min(old)..old - kept, known);
        Arc::make_mut(&mut self.colours).splice(from.min(old)..old - kept, colours);
        self.text = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chance::chance, syntax::colour};

    #[test]
    fn a_change_comes_to_the_same_as_the_whole() {
        let rust = Language::by_word("rust");
        let pieces = ["/*", "*/", "\"", "\n", "\n\n", "a", "fn x() {", "}", "// b", "r#\"", "\"#", " ", "ж"];
        for seed in 1..=20 {
            let mut dice = chance(seed);
            let mut text = "let a = \"b\"; // c\n/* d */ fn e() {}\n".repeat(dice(12));
            let mut piece = Piece::new(rust, text.clone());
            for _ in 0..80 {
                let at = text.floor_char_boundary(dice(text.len() + 1));
                let to = text.ceil_char_boundary((at + if dice(3) == 0 { dice(50) } else { 0 }).min(text.len()));
                text.replace_range(at..to, pieces[dice(pieces.len())]);
                assert!(piece.shares(rust, &text) <= text.len());
                piece.change(text.clone());
                assert!(piece.is(rust, &text));
                assert!(*piece.colours() == colour(rust, &text), "seed {seed}: {text:?}");
            }
        }
    }
}

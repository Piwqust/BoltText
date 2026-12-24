//! Counting what is written.

use ropey::RopeSlice;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Stats {
    pub words: usize,
    pub letters: usize,
    pub lines: usize,
}

impl Stats {
    pub fn of(text: RopeSlice<'_>) -> Self {
        let mut stats = Self { lines: 1, ..Self::default() };
        let mut inside = false;
        for chunk in text.chunks() {
            let bytes = chunk.as_bytes();
            let mut at = 0;
            while at < bytes.len() {
                // Latin and Russian are nearly all there is: they are told apart without being decoded.
                let (kind, length) = match bytes[at] {
                    byte @ 0..=0x7F => (KINDS[byte as usize], 1),
                    0xD0 | 0xD1 => (Kind::Letter, 2),
                    _ => {
                        let letter = chunk[at..].chars().next().unwrap_or(' ');
                        (Kind::of(letter), letter.len_utf8())
                    }
                };
                at += length;
                stats.letters += (kind != Kind::Break) as usize;
                match kind {
                    Kind::Letter => {
                        stats.words += !inside as usize;
                        inside = true;
                    }
                    Kind::Wide => {
                        // Chinese and Japanese are counted by their letters: no spaces part the words.
                        stats.words += 1;
                        inside = false;
                    }
                    Kind::Joint => {}
                    Kind::Other => inside = false,
                    Kind::Break => {
                        stats.lines += 1;
                        inside = false;
                    }
                }
            }
        }
        stats
    }

    /// Minutes to read it, at two hundred words a minute.
    pub fn minutes(&self) -> usize {
        self.words.div_ceil(200)
    }
}

/// What a letter does to the count of words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Letter,
    Wide,
    /// It may stand inside a word.
    Joint,
    Other,
    Break,
}

impl Kind {
    fn of(letter: char) -> Self {
        match letter {
            '\n' => Self::Break,
            _ if is_wide_letter(letter) => Self::Wide,
            _ if letter.is_alphanumeric() => Self::Letter,
            '’' | '\u{300}'..='\u{36F}' => Self::Joint,
            _ => Self::Other,
        }
    }
}

/// The same for the letters of ASCII.
const KINDS: [Kind; 128] = {
    let mut kinds = [Kind::Other; 128];
    let mut at = 0;
    while at < 128 {
        kinds[at as usize] = match at as u8 {
            b'\n' => Kind::Break,
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => Kind::Letter,
            b'\'' | b'-' | b'_' | b'.' | b',' => Kind::Joint,
            _ => Kind::Other,
        };
        at += 1;
    }
    kinds
};

fn is_wide_letter(letter: char) -> bool {
    matches!(letter, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chance::chance;
    use ropey::Rope;

    /// The same, one letter after another and with nothing clever about it.
    fn plainly(text: &str) -> Stats {
        let mut stats = Stats { words: 0, letters: 0, lines: 1 };
        let mut inside = false;
        for letter in text.chars() {
            if letter == '\n' {
                stats.lines += 1;
                inside = false;
                continue;
            }
            stats.letters += 1;
            if is_wide_letter(letter) {
                stats.words += 1;
                inside = false;
            } else if letter.is_alphanumeric() {
                stats.words += !inside as usize;
                inside = true;
            } else if !matches!(letter, '\'' | '’' | '-' | '_' | '.' | ',' | '\u{300}'..='\u{36F}') {
                inside = false;
            }
        }
        stats
    }

    #[test]
    fn the_quick_way_counts_the_same() {
        // Every letter of the two alphabets that are not looked at closely, and what stands near them.
        for code in 0..0x600 {
            let letter = char::from_u32(code).unwrap();
            let text = format!("{letter}a{letter} b{letter}{letter}я");
            assert_eq!(Stats::of(Rope::from_str(&text).slice(..)), plainly(&text), "U+{code:04X}");
        }
        for seed in 1..400 {
            let mut next = chance(seed);
            let letter = |next: &mut dyn FnMut(usize) -> usize| match next(8) {
                0 | 1 => ['a', 'Z', '7', ' ', '\n', '-', '\'', '_', '.', '\r', '\t'][next(11)],
                2 | 3 => char::from_u32(0x400 + next(0x100) as u32).unwrap(),
                4 => ['日', 'か', '😄', '’', '\u{301}', '—', '\u{A0}', '½', 'ß', '\u{10FF85}'][next(10)],
                _ => char::from_u32(next(0x11_0000) as u32).unwrap_or('x'),
            };
            // Longer than one piece of the rope.
            let text: String = (0..next(6000)).map(|_| letter(&mut next)).collect();
            assert_eq!(Stats::of(Rope::from_str(&text).slice(..)), plainly(&text), "seed {seed}");
        }
    }

    #[test]
    fn words_of_several_languages() {
        let count = |text: &str| Stats::of(Rope::from_str(text).slice(..));
        assert_eq!(count("Раз, два — кто-то don't 3.14").words, 5);
        assert_eq!(count("日本語 text").words, 4);
        assert_eq!(count("a\nb\n").lines, 3);
        assert_eq!(count("").words, 0);
    }
}

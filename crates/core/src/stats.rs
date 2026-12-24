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
    use ropey::Rope;

    #[test]
    fn words_of_several_languages() {
        let count = |text: &str| Stats::of(Rope::from_str(text).slice(..));
        assert_eq!(count("Раз, два — кто-то don't 3.14").words, 5);
        assert_eq!(count("日本語 text").words, 4);
        assert_eq!(count("a\nb\n").lines, 3);
        assert_eq!(count("").words, 0);
    }
}

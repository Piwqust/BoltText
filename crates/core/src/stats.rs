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
            for letter in chunk.chars() {
                if letter == '\n' {
                    stats.lines += 1;
                    inside = false;
                    continue;
                }
                stats.letters += 1;
                if is_wide_letter(letter) {
                    // Chinese and Japanese are counted by their letters: no spaces part the words.
                    stats.words += 1;
                    inside = false;
                } else if letter.is_alphanumeric() {
                    stats.words += !inside as usize;
                    inside = true;
                } else if !matches!(letter, '\'' | '’' | '-' | '_' | '.' | ',' | '\u{300}'..='\u{36F}') {
                    inside = false;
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

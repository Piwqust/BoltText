//! The interface speaks English and Russian. A text stands in both languages where it is used.

use std::sync::atomic::{AtomicBool, Ordering};

pub use crate::platform::system_locale;

static RUSSIAN: AtomicBool = AtomicBool::new(false);

pub fn set_russian(on: bool) {
    RUSSIAN.store(on, Ordering::Relaxed);
}

pub fn is_russian() -> bool {
    RUSSIAN.load(Ordering::Relaxed)
}

/// The text in the language of the interface, and in the words of this system.
pub fn t(english: &'static str, russian: &'static str) -> &'static str {
    crate::platform::words::here(if is_russian() { russian } else { english })
}

/// A name inside a sentence: “name” or «name».
pub fn quoted(name: &str) -> String {
    if is_russian() { format!("«{name}»") } else { format!("“{name}”") }
}

/// `count` with the right form of the word: 1 слово, 2 слова, 5 слов.
pub fn count(count: usize, english: [&str; 2], russian: [&str; 3]) -> String {
    let word = if !is_russian() {
        english[(count != 1) as usize]
    } else {
        match (count % 10, count % 100) {
            (1, n) if n != 11 => russian[0],
            (2..=4, n) if !(12..=14).contains(&n) => russian[1],
            _ => russian[2],
        }
    };
    format!("{} {word}", grouped(count))
}

/// 1234567 as 1 234 567, or 1,234,567 in English.
pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mark = if is_russian() { '\u{202F}' } else { ',' };
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) && digits.len() > 4 {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

/// The country of the person's system as a domain: "ru". Old text files are likely in its encoding.
pub fn home() -> Option<String> {
    let locale = system_locale()?;
    let language = locale.split(['-', '_']).next()?.to_lowercase();
    Some(match language.as_str() {
        "uk" => "ua".into(),
        "be" => "by".into(),
        "ja" => "jp".into(),
        "zh" => "cn".into(),
        "ko" => "kr".into(),
        "en" => return None,
        _ => language,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_words_agree() {
        set_russian(true);
        let words = |n| count(n, ["word", "words"], ["слово", "слова", "слов"]);
        assert_eq!(
            [1, 2, 5, 11, 21, 112].map(words),
            ["1 слово", "2 слова", "5 слов", "11 слов", "21 слово", "112 слов"]
        );
        assert_eq!(grouped(1234567), "1\u{202F}234\u{202F}567");
        set_russian(false);
        assert_eq!(words(1200), "1200 words");
    }
}

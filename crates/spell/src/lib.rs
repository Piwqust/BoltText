//! Mistakes in spelling, found with the dictionaries that are on the computer: those of Windows, of macOS, or the
//! Hunspell ones that Linux programs share. Nothing leaves the computer.
//!
//! The speller lives on a thread of its own. Questions go there, answers come back through a callback.

#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod system;

use std::{
    ops::Range,
    sync::mpsc::{Receiver, Sender, channel},
};

enum Question {
    Languages(Vec<String>),
    Check(String, Box<dyn FnOnce(Vec<Range<usize>>) + Send>),
    Suggest(String, Box<dyn FnOnce(Vec<String>) + Send>),
    Learn(String),
    Skip(String),
}

/// A handle on the speller. Dropped, it ends the thread.
#[derive(Clone)]
pub struct Speller(Sender<Question>);

impl Speller {
    /// Wakes the speller for these languages ("ru-RU", "en-US"). Several may stand in one text: a word is judged
    /// by the languages of its letters. None at all: the languages the person has in the system, and English.
    pub fn new(languages: Vec<String>) -> Self {
        let (ask, hear) = channel();
        let _ = std::thread::Builder::new().name("speller".into()).spawn(move || work(languages, hear));
        Self(ask)
    }

    pub fn speak(&self, languages: Vec<String>) {
        let _ = self.0.send(Question::Languages(languages));
    }

    /// The mistakes in a text, as places in bytes, one after another.
    pub fn check(&self, text: String, tell: impl FnOnce(Vec<Range<usize>>) + Send + 'static) {
        let _ = self.0.send(Question::Check(text, Box::new(tell)));
    }

    pub fn suggest(&self, word: String, tell: impl FnOnce(Vec<String>) + Send + 'static) {
        let _ = self.0.send(Question::Suggest(word, Box::new(tell)));
    }

    /// Puts a word into the person's own dictionary, which other programs use too.
    pub fn learn(&self, word: String) {
        let _ = self.0.send(Question::Learn(word));
    }

    /// Forgets about a word until the program ends.
    pub fn skip(&self, word: String) {
        let _ = self.0.send(Question::Skip(word));
    }
}

/// The alphabets that decide which dictionary a word is looked up in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    Latin,
    Cyrillic,
    Other,
}

fn script_of_letter(letter: char) -> Option<Script> {
    match letter {
        'a'..='z' | 'A'..='Z' | '\u{C0}'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}' => Some(Script::Latin),
        '\u{400}'..='\u{52F}' => Some(Script::Cyrillic),
        c if c.is_alphabetic() => Some(Script::Other),
        _ => None,
    }
}

fn script_of_language(tag: &str) -> Script {
    let language = tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase();
    match language.as_str() {
        _ if tag.contains("-Latn") => Script::Latin,
        _ if tag.contains("-Cyrl") => Script::Cyrillic,
        "ru" | "uk" | "be" | "bg" | "mk" | "sr" | "kk" | "ky" | "tg" | "mn" | "tt" | "ba" => Script::Cyrillic,
        "el" | "he" | "ar" | "fa" | "hi" | "bn" | "ta" | "te" | "th" | "ka" | "hy" | "ja" | "zh" | "ko" => {
            Script::Other
        }
        _ => Script::Latin,
    }
}

/// The text with blanks in place of the words that are written in other letters. It stays as long as it was, counted
/// in UTF-16. Words with digits or capitals inside are names of things and no mistakes.
fn only(text: &str, script: Script) -> String {
    let mut out = String::with_capacity(text.len());
    let is_word =
        |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '_' | '.' | '@' | '/' | '\\' | '\u{301}');
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let word = is_word(first);
        let end = rest.find(|c| is_word(c) != word).unwrap_or(rest.len());
        let (piece, tail) = rest.split_at(end);
        if word && !is_plain_word(piece, script) {
            out.extend(piece.encode_utf16().map(|_| ' '));
        } else {
            out.push_str(piece);
        }
        rest = tail;
    }
    out
}

fn is_plain_word(piece: &str, script: Script) -> bool {
    let body = piece.trim_matches(|c: char| !c.is_alphabetic());
    let mut letters = body.chars();
    let first_is_large = letters.next().is_some_and(char::is_uppercase);
    let all_large = body.chars().all(|c| !c.is_lowercase());
    !body.is_empty()
        && !body.contains(|c: char| c.is_ascii_digit() || matches!(c, '_' | '@' | '/' | '\\' | '.'))
        && (all_large || !body.split('-').any(|part| part.chars().skip(1).any(char::is_uppercase)))
        && !(all_large && first_is_large && body.chars().count() <= 5)
        && body.chars().filter_map(script_of_letter).all(|s| s == script)
}

/// From places in UTF-16 to places in bytes.
fn in_bytes(text: &str, mut places: Vec<Range<usize>>) -> Vec<Range<usize>> {
    places.sort_by_key(|p| p.start);
    let mut out = Vec::with_capacity(places.len());
    let mut letters = text.char_indices().map(|(at, c)| (at, c.len_utf16())).chain([(text.len(), 0)]);
    let (mut units, mut now) = (0, letters.next().unwrap_or((0, 0)));
    let mut find = |unit: usize| {
        while units < unit && now.1 > 0 {
            units += now.1;
            now = letters.next().unwrap_or((text.len(), 0));
        }
        now.0
    };
    let mut last = 0;
    for place in places {
        if place.start >= last && place.end > place.start {
            last = place.end;
            let start = find(place.start);
            out.push(start..find(place.end));
        }
    }
    out
}

/// The languages there is a dictionary for. Asks the system: not for the thread of the window.
pub fn languages() -> Vec<String> {
    std::thread::spawn(system::languages).join().unwrap_or_default()
}

/// The languages of the person, by the names the dictionaries have.
fn preferred(have: &[String], mut wanted: Vec<String>) -> Vec<String> {
    // English words stand in texts of every language.
    wanted.push("en-US".into());
    let mut found: Vec<String> = Vec::new();
    for tag in wanted {
        let language = tag.split('-').next().unwrap_or(&tag).to_ascii_lowercase();
        // "ru" is "ru-RU" here, not "ru-MO".
        let usual = format!("{language}-{}", language.to_ascii_uppercase());
        let of = |name: &str| have.iter().find(|h| h.eq_ignore_ascii_case(name));
        let near = || have.iter().find(|h| h.split('-').next() == Some(&*language));
        if let Some(name) = of(&tag).or_else(|| of(&usual)).or_else(near)
            && !found.contains(name)
        {
            found.push(name.clone());
        }
    }
    found
}

/// One language: its letters and its dictionary.
struct Voice(Script, system::Checker);

fn work(languages: Vec<String>, hear: Receiver<Question>) {
    let make = |languages: Vec<String>| -> Vec<Voice> {
        let languages =
            if languages.is_empty() { preferred(&system::languages(), system::preferred()) } else { languages };
        let one = |tag: String| Some(Voice(script_of_language(&tag), system::Checker::new(&tag)?));
        languages.into_iter().filter_map(one).collect()
    };
    let mut voices = make(languages);
    // A dictionary forgets them when it is made anew.
    let mut skipped: Vec<String> = Vec::new();
    while let Ok(question) = hear.recv() {
        match question {
            Question::Languages(languages) => {
                voices = make(languages);
                skipped.iter().for_each(|word| of_word(&mut voices, word).for_each(|checker| checker.skip(word)));
            }
            Question::Check(text, tell) => tell(check(&voices, &text)),
            Question::Suggest(word, tell) => {
                let mut all: Vec<String> = Vec::new();
                for found in of_word(&mut voices, &word).map(|checker| checker.suggest(&word)) {
                    for better in found {
                        if better != word && !all.contains(&better) {
                            all.push(better);
                        }
                    }
                }
                all.truncate(8);
                tell(all);
            }
            Question::Learn(word) => of_word(&mut voices, &word).for_each(|checker| checker.learn(&word)),
            Question::Skip(word) => {
                of_word(&mut voices, &word).for_each(|checker| checker.skip(&word));
                skipped.push(word);
            }
        }
    }
}

/// The dictionaries that are for the letters of this word.
fn of_word<'a>(voices: &'a mut [Voice], word: &str) -> impl Iterator<Item = &'a mut system::Checker> + use<'a> {
    let script = word.chars().find_map(script_of_letter);
    voices.iter_mut().filter(move |voice| Some(voice.0) == script).map(|voice| &mut voice.1)
}

fn check(voices: &[Voice], text: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    for script in [Script::Latin, Script::Cyrillic, Script::Other] {
        let mut of = voices.iter().filter(|voice| voice.0 == script).peekable();
        if of.peek().is_none() || !text.chars().any(|c| script_of_letter(c) == Some(script)) {
            continue;
        }
        let ours = only(text, script);
        // With two languages in the same letters a word is wrong only if both say so.
        let mut wrong: Option<Vec<Range<usize>>> = None;
        for Voice(_, checker) in of {
            let found = checker.mistakes(&ours);
            wrong = Some(match wrong {
                Some(before) => before.into_iter().filter(|p| found.contains(p)).collect(),
                None => found,
            });
        }
        all.extend(wrong.unwrap_or_default());
    }
    in_bytes(text, all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_go_to_the_dictionary_of_their_letters() {
        let text = "Привет, world! Файл main.rs и iPhone, HTTP — 😄 слово";
        let shown = |script| only(text, script);
        assert_eq!(
            shown(Script::Cyrillic).split_whitespace().collect::<Vec<_>>(),
            ["Привет,", "!", "Файл", "и", ",", "—", "😄", "слово"]
        );
        assert_eq!(shown(Script::Latin).split_whitespace().collect::<Vec<_>>(), [",", "world!", ",", "—", "😄"]);
        assert_eq!(only(text, Script::Latin).encode_utf16().count(), text.encode_utf16().count());
    }

    #[test]
    fn places_are_turned_into_bytes() {
        let text = "a😄 яб c";
        assert_eq!(in_bytes(text, vec![4..6, 0..1]), [0..1, 6..10]);
        assert_eq!(&text[6..10], "яб");
        assert_eq!(in_bytes("", vec![]), []);
    }

    #[test]
    fn the_languages_of_the_person_are_found_among_the_dictionaries() {
        let have = ["de-DE", "en-GB", "en-US", "ru-MO", "ru-RU"].map(String::from);
        let of = |wanted: &[&str]| preferred(&have, wanted.iter().map(|w| w.to_string()).collect());
        assert_eq!(of(&["ru", "fr-FR", "en-GB"]), ["ru-RU", "en-GB", "en-US"]);
        assert_eq!(of(&["de-AT"]), ["de-DE", "en-US"]);
        assert_eq!(preferred(&["en", "ru"].map(String::from), vec!["ru-RU".into()]), ["ru", "en"]);
    }

    /// With the dictionaries of this computer, if it has them.
    #[test]
    fn the_system_finds_mistakes() {
        let have = languages();
        let want: Vec<String> =
            ["en-US", "ru-RU"].iter().filter(|l| have.iter().any(|h| h == *l)).map(|l| l.to_string()).collect();
        println!("languages: {}", have.join(" "));
        if !want.iter().any(|l| l == "en-US") {
            return;
        }
        let speller = Speller::new(Vec::new());
        let (tell, hear) = channel();
        speller.check("wrld".into(), move |found| tell.send(found).unwrap());
        assert_eq!(hear.recv().unwrap().first(), Some(&(0..4)), "English is always there");
        speller.speak(want.clone());
        let (tell, hear) = channel();
        let text = "A sentense with wrld and превет, приветт main_loop";
        speller.check(text.into(), move |found| tell.send(found).unwrap());
        let words: Vec<&str> = hear.recv().unwrap().into_iter().map(|r| &text[r]).collect();
        println!("{words:?}");
        let (tell, hear) = channel();
        let other = "Сдесь есть ашибка и слово   праверка  , а           не проверяется. Wrng english word too.\n";
        speller.check(other.into(), move |found| tell.send(found).unwrap());
        println!("{:?}", hear.recv().unwrap().into_iter().map(|r| &other[r]).collect::<Vec<_>>());
        assert!(words.contains(&"sentense") && words.contains(&"wrld") && !words.contains(&"main_loop"));
        let (tell, hear) = channel();
        speller.suggest("sentense".into(), move |found| tell.send(found).unwrap());
        assert!(hear.recv().unwrap().iter().any(|w| w == "sentence"));
        // A word that was let pass stays so when other languages are chosen.
        speller.skip("wrld".into());
        speller.speak(vec!["en-US".into()]);
        let (tell, hear) = channel();
        speller.check("wrld wrlld".into(), move |found| tell.send(found).unwrap());
        assert_eq!(hear.recv().unwrap(), [std::ops::Range { start: 5, end: 10 }]);
    }
}

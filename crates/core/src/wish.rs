//! What somebody means by the words they type into a field of search. They write "bigger letters" and not "Font size",
//! leave a letter out, use another ending, or have the other keyboard on. `search::fuzzy` is for names one knows by heart;
//! this is for things one only knows the purpose of.

/// The two keyboards somebody who writes Russian has, key by key.
const LATIN: &str = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const CYRILLIC: &str = "ёйцукенгшщзхъфывапролджэячсмитьбю";

/// Words that say nothing about what is wanted.
const LITTLE: &[&str] = &[
    "a",
    "an",
    "the",
    "to",
    "of",
    "in",
    "on",
    "for",
    "is",
    "my",
    "i",
    "how",
    "do",
    "make",
    "и",
    "в",
    "во",
    "на",
    "с",
    "со",
    "к",
    "по",
    "как",
    "чтобы",
    "что",
    "у",
    "из",
    "не",
    "мне",
    "я",
    "сделать",
    "чтоб",
    "это",
    "был",
    "была",
    "было",
];

/// How much a word of a text is worth for a word that was asked for.
const SAME: u32 = 100;
const BEGINS: u32 = 88;
const ENDING: u32 = 74;
const INSIDE: u32 = 50;
const MISTYPED: u32 = 42;

pub struct Wish {
    words: Vec<String>,
    /// The same keys on the other keyboard.
    turned: Vec<String>,
}

/// Something that can be wished for: the words of the texts it is described by, each text with its weight up to 100. It is
/// made once, for the wish changes with every letter that is typed.
pub struct Described(Vec<(Vec<String>, u32)>);

impl Described {
    pub fn new(texts: &[(&str, u32)]) -> Self {
        Self(texts.iter().map(|(text, weight)| (words(text).map(|(_, w)| plain(w)).collect(), *weight)).collect())
    }
}

/// As words are compared: small letters, and no difference between е and ё.
fn plain(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).map(|c| if c == 'ё' { 'е' } else { c }).collect()
}

/// The words of a text with the places they begin at.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let part = |c: char| c.is_alphanumeric() || c == '+' || c == '#';
    let mut rest = 0;
    std::iter::from_fn(move || {
        let from = rest + text[rest..].find(part)?;
        let end = text[from..].find(|c| !part(c)).map_or(text.len(), |n| from + n);
        rest = end;
        Some((from, &text[from..end]))
    })
}

/// What the same keys would have written on the other keyboard.
pub fn other_keyboard(text: &str) -> String {
    let turn = |c: char| {
        let place = |keys: &str| keys.chars().position(|k| k == c);
        let to = |keys: &str, n: usize| keys.chars().nth(n);
        place(LATIN).and_then(|n| to(CYRILLIC, n)).or_else(|| place(CYRILLIC).and_then(|n| to(LATIN, n))).unwrap_or(c)
    };
    text.chars().flat_map(char::to_lowercase).map(turn).collect()
}

/// Whether one letter too many, too few, wrong, or two that changed places make the one word into the beginning of the
/// other.
fn is_mistyped(asked: &[char], word: &[char]) -> bool {
    if asked.len() < 4 || word.len() + 1 < asked.len() {
        return false;
    }
    let same = asked.iter().zip(word).take_while(|(a, b)| a == b).count();
    let begins = |rest: &[char], of: &[char]| of.len() >= rest.len() && of[..rest.len()] == *rest;
    let (a, b) = (&asked[same..], &word[same..]);
    if a.is_empty() || b.is_empty() {
        return a.len() <= 1;
    }
    begins(&a[1..], &b[1..])
        || begins(&a[1..], b)
        || begins(a, &b[1..])
        || (a.len() > 1 && b.len() > 1 && a[0] == b[1] && a[1] == b[0] && begins(&a[2..], &b[2..]))
}

/// What `word` is worth for somebody who has typed `asked`.
fn worth(asked: &str, word: &str) -> u32 {
    if asked == word {
        return SAME;
    }
    if word.starts_with(asked) {
        return BEGINS;
    }
    // Nearly all words have nothing to do with it. One that is mistyped begins right or has its first letters turned.
    let first = |text: &str| text.chars().next();
    let near = first(asked) == first(word) || asked.chars().take(2).any(|c| word.chars().take(2).any(|w| w == c));
    if !near && !word.contains(asked) {
        return 0;
    }
    let (a, w): (Vec<char>, Vec<char>) = (asked.chars().collect(), word.chars().collect());
    let same = a.iter().zip(&w).take_while(|(a, b)| a == b).count();
    // "крупнее" and "крупный", "вкладку" and "вкладки": the beginning tells, the ending is grammar.
    let long = same >= 4 && a.len() - same <= 3 && w.len() - same <= 4 && same * 3 >= a.len() * 2;
    // "тему" and "тема": a short word has a short ending.
    let short = same >= 3 && a.len() - same <= 1 && w.len() - same <= 1;
    if long || short {
        return ENDING;
    }
    if a.len() >= 3 && word.contains(asked) {
        return INSIDE;
    }
    if is_mistyped(&a, &w) { MISTYPED } else { 0 }
}

impl Wish {
    pub fn new(query: &str) -> Self {
        let split = |text: &str| {
            let all: Vec<String> = words(text).map(|(_, word)| plain(word)).collect();
            let telling: Vec<String> = all.iter().filter(|w| !LITTLE.contains(&w.as_str())).cloned().collect();
            // Somebody who has typed one little word so far still wants to see something.
            if telling.is_empty() { all } else { telling }
        };
        // The keys with х, ъ, б, ю, ж and э write signs on the other keyboard: turned first, and only then taken apart.
        Self { words: split(query), turned: split(&other_keyboard(query)) }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// How well something fits that is described by these texts, each with its weight up to 100. Nothing: it does not.
    /// The order of the words does not matter. Half of them may mean nothing here, for a much lower rank.
    pub fn rank(&self, texts: &[(&str, u32)]) -> Option<u32> {
        self.rank_among(&Described::new(texts))
    }

    pub fn rank_among(&self, thing: &Described) -> Option<u32> {
        // The other keyboard is asked only when this one makes no sense.
        let turned = || Self::rank_of(&self.turned, &thing.0).map(|rank| rank * 9 / 10);
        Self::rank_of(&self.words, &thing.0).or_else(turned)
    }

    fn rank_of(asked: &[String], texts: &[(Vec<String>, u32)]) -> Option<u32> {
        if asked.is_empty() {
            return None;
        }
        let best = |asked: &String| {
            let each = texts
                .iter()
                .map(|(words, weight)| words.iter().map(|word| worth(asked, word)).max().unwrap_or(0) * weight / 100);
            each.max().unwrap_or(0)
        };
        let found: Vec<u32> = asked.iter().map(best).collect();
        let missing = found.iter().filter(|worth| **worth == 0).count();
        if missing > asked.len() / 2 {
            return None;
        }
        let rank = found.iter().sum::<u32>() / asked.len() as u32;
        Some(if missing > 0 { rank / 3 } else { rank }.max(1))
    }

    /// Takes out what fits so much worse than the best that it is only noise beside it.
    pub fn keep_good<T>(found: &mut Vec<T>, rank: impl Fn(&T) -> u32) {
        let best = found.iter().map(&rank).max().unwrap_or(0);
        found.retain(|one| rank(one) * 5 >= best * 2);
    }

    /// The letters of a text that the words were found by, for showing them: the places in bytes.
    pub fn marks(&self, text: &str) -> Vec<usize> {
        let of = |asked: &[String]| {
            let mut places: Vec<usize> = Vec::new();
            for (from, word) in words(text) {
                let small = plain(word);
                let Some(best) = asked.iter().filter(|a| worth(a, &small) >= INSIDE).max_by_key(|a| worth(a, &small))
                else {
                    continue;
                };
                // Letters are counted, for a small one may take more bytes than its capital.
                let letters: Vec<char> = small.chars().collect();
                let wanted: Vec<char> = best.chars().collect();
                let inside = small.find(best.as_str()).map(|at| small[..at].chars().count());
                let first = inside.unwrap_or(0);
                let count = match inside {
                    Some(_) => wanted.len(),
                    None => wanted.iter().zip(&letters).take_while(|(a, b)| a == b).count(),
                };
                places.extend(word.char_indices().skip(first).take(count).map(|(at, _)| from + at));
            }
            places
        };
        let marks = of(&self.words);
        if marks.is_empty() { of(&self.turned) } else { marks }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(query: &str, text: &str) -> Option<u32> {
        Wish::new(query).rank(&[(text, 100)])
    }

    #[test]
    fn words_are_found_in_any_order_and_with_any_ending() {
        assert_eq!(rank("размер", "Размер"), Some(100));
        assert!(rank("текста размер", "Размер текста").is_some());
        assert!(rank("крупнее", "крупный шрифт").is_some() && rank("вкладку", "Закрыть вкладки").is_some());
        assert!(rank("черный", "Чёрный").is_some());
        assert_eq!(rank("рыба", "Размер текста"), None);
        assert_eq!(rank("", "Размер"), None);
        // The beginning of a word is enough while one is still typing.
        assert!(rank("разм", "Размер") > rank("азмер", "Размер"));
    }

    #[test]
    fn one_wrong_letter_is_forgiven() {
        for query in ["рамер", "размерр", "разнер", "рзамер", "размре"] {
            assert!(rank(query, "Размер").is_some(), "{query}");
        }
        assert!(rank("font sise", "Font size").is_some());
        // Short words would mean everything then.
        assert_eq!(rank("кот", "код"), None);
        assert_eq!(rank("шрам", "Размер"), None);
    }

    #[test]
    fn the_other_keyboard_is_understood() {
        assert_eq!(other_keyboard("nfqvth"), "таймер");
        assert!(rank("hfpvth", "Размер").is_some() && rank("ащте", "Font").is_some());
        assert!(rank(";bhysq", "Жирный").is_some(), "the key with ж writes a sign");
        assert!(rank("hfpvth", "Размер") < rank("размер", "Размер"));
    }

    #[test]
    fn little_words_do_not_count_and_half_of_the_others_may_mean_nothing() {
        assert!(rank("как сделать текст крупнее", "Текст крупнее").is_some());
        assert!(rank("тёмная тема ночью", "Тёмная тема").is_some());
        assert!(rank("тема ночью", "Тема").is_some_and(|half| half * 2 < rank("тему", "Тема").unwrap()));
        assert_eq!(rank("тема", "Ночью"), None);
        assert!(rank("на", "На весь экран").is_some(), "alone it is all there is");
    }

    #[test]
    fn the_weightier_text_comes_first() {
        let wish = Wish::new("тема");
        let (title, about) = (wish.rank(&[("Тема", 100), ("", 40)]), wish.rank(&[("Цвета", 100), ("тема", 40)]));
        assert!(title > about && about.is_some());
    }

    #[test]
    fn what_was_found_is_marked_by_whole_letters() {
        let marked = |query: &str, text: &str| -> String {
            Wish::new(query).marks(text).iter().map(|at| text[*at..].chars().next().unwrap()).collect()
        };
        assert_eq!(marked("текст", "Размер текста"), "текст");
        assert_eq!(marked("крупнее", "Крупный"), "Крупн");
        assert_eq!(marked("hfpvth", "Размер текста"), "Размер");
        assert_eq!(marked("рыба", "Размер"), "");
        assert_eq!(marked("черн", "ЧЁРНЫЙ İx"), "ЧЁРН");
    }
}

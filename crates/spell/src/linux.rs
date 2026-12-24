//! The Hunspell dictionaries that Linux programs share, read by a speller written in Rust. Every distribution has them as
//! packages: `hunspell-ru`, `hunspell-en-us`.

use std::{collections::HashSet, fs, io::Write as _, ops::Range, path::PathBuf};

use spellbook::Dictionary;

pub struct Checker {
    dictionary: Dictionary,
    /// Learned or skipped.
    known: HashSet<String>,
    /// The person's own words, a list that GTK programs use too.
    own: Option<PathBuf>,
}

fn base(variable: &str, usual: &str) -> Option<PathBuf> {
    let given = std::env::var_os(variable).map(PathBuf::from).filter(|folder| folder.is_absolute());
    given.or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(usual)))
}

fn folders() -> Vec<PathBuf> {
    let shared = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut all: Vec<PathBuf> = std::env::var_os("DICPATH").iter().flat_map(std::env::split_paths).collect();
    let mut bases: Vec<PathBuf> = base("XDG_DATA_HOME", ".local/share").into_iter().collect();
    bases.extend(std::env::split_paths(&shared));
    // An AppImage may set the variable to what is inside of it.
    bases.push("/usr/share".into());
    for base in bases {
        all.extend(["hunspell", "myspell", "myspell/dicts"].map(|folder| base.join(folder)));
    }
    all
}

pub fn languages() -> Vec<String> {
    let mut all = Vec::new();
    for file in folders().iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().flatten() {
        let path = file.path();
        // Those for breaking words are called "hyph_ru_RU.dic" and have no rules beside them.
        if path.extension().is_some_and(|e| e == "dic") && path.with_extension("aff").is_file() {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().replace('_', "-");
            if !name.starts_with("hyph-") {
                all.push(name);
            }
        }
    }
    all.sort();
    all.dedup();
    all
}

/// The language of the system: "ru_RU.UTF-8". `LANGUAGE` may name several.
pub fn preferred() -> Vec<String> {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let locale = set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG")).unwrap_or_default();
    let several = set("LANGUAGE").unwrap_or_default();
    let all = std::iter::once(locale.as_str()).chain(several.split(':'));
    all.map(|locale| locale.split(['.', '@']).next().unwrap_or_default().replace('_', "-"))
        .filter(|tag| !matches!(tag.as_str(), "" | "C" | "POSIX"))
        .collect()
}

/// The rules say in which encoding both files are written: `SET KOI8-R`.
fn encoding(rules: &[u8]) -> &'static encoding_rs::Encoding {
    let lines = rules.split(|b| *b == b'\n').take(200);
    let name = lines.filter_map(|line| std::str::from_utf8(line).ok()?.trim().strip_prefix("SET ")).next();
    let name = name.unwrap_or("ISO8859-1").trim().to_lowercase();
    let name = name.strip_prefix("microsoft-").unwrap_or(&name);
    let name = if name.starts_with("tis620") { "tis-620" } else { name };
    encoding_rs::Encoding::for_label(name.as_bytes()).unwrap_or(encoding_rs::UTF_8)
}

/// Without the marks that a dictionary does not have: the accent over a vowel, the curved apostrophe.
fn bare(word: &str) -> String {
    word.chars().filter(|c| *c != '\u{301}').map(|c| if c == '’' { '\'' } else { c }).collect()
}

/// The words of a text, as places in UTF-16. Those joined by a hyphen are one.
fn words(text: &str) -> Vec<(Range<usize>, &str)> {
    let is_word = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '\u{301}');
    let (mut out, mut units, mut rest) = (Vec::new(), 0, text);
    while let Some(first) = rest.chars().next() {
        let word = is_word(first);
        let end = rest.find(|c| is_word(c) != word).unwrap_or(rest.len());
        let (piece, tail) = rest.split_at(end);
        if word {
            let body = piece.trim_matches(['\'', '’', '-']);
            if !body.is_empty() {
                let before = piece.len() - piece.trim_start_matches(['\'', '’', '-']).len();
                let start = units + piece[..before].encode_utf16().count();
                out.push((start..start + body.encode_utf16().count(), body));
            }
        }
        units += piece.encode_utf16().count();
        rest = tail;
    }
    out
}

impl Checker {
    pub fn new(language: &str) -> Option<Self> {
        let name = language.replace('-', "_");
        let read = |folder: PathBuf| {
            let file = |ending: &str| {
                let plain = folder.join(format!("{name}.{ending}"));
                fs::read(plain).or_else(|_| fs::read(folder.join(format!("{language}.{ending}")))).ok()
            };
            Some((file("aff")?, file("dic")?))
        };
        let (rules, words) = folders().into_iter().find_map(read)?;
        let own = base("XDG_CONFIG_HOME", ".config").map(|folder| folder.join("enchant").join(format!("{name}.dic")));
        Self::of(&rules, &words, own)
    }

    fn of(rules: &[u8], words: &[u8], own: Option<PathBuf>) -> Option<Self> {
        let encoding = encoding(rules);
        let (rules, words) = (encoding.decode(rules).0, encoding.decode(words).0);
        let dictionary = match Dictionary::new(&rules, &words) {
            Ok(dictionary) => dictionary,
            Err(error) => {
                eprintln!("This dictionary could not be read: {error}");
                return None;
            }
        };
        let known = own.as_ref().and_then(|own| fs::read_to_string(own).ok()).unwrap_or_default();
        let known = known.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
        Some(Self { dictionary, known: known.map(bare).collect(), own })
    }

    fn is_right(&self, word: &str) -> bool {
        let word = bare(word);
        let fits = |word: &str| self.known.contains(word) || self.dictionary.check(word);
        // Many Russian dictionaries know only "е", and both ways of writing are right.
        fits(&word) || word.contains(['ё', 'Ё']) && fits(&word.replace('ё', "е").replace('Ё', "Е"))
    }

    /// The wrong words of a text, as places in UTF-16.
    pub fn mistakes(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for (place, word) in words(text) {
            if self.is_right(word) {
                continue;
            }
            // "красно-синий" stands in no dictionary, its halves do.
            let mut start = place.start;
            for part in word.split('-') {
                let end = start + part.encode_utf16().count();
                if !part.is_empty() && (!word.contains('-') || !self.is_right(part)) {
                    out.push(start..end);
                }
                start = end + 1;
            }
        }
        out
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.dictionary.suggest(&bare(word), &mut out);
        out
    }

    pub fn learn(&mut self, word: &str) {
        self.skip(word);
        let Some(own) = &self.own else { return };
        let _ = own.parent().map(fs::create_dir_all);
        let whole = fs::read(own).is_ok_and(|text| !text.is_empty() && !text.ends_with(b"\n"));
        let file = fs::File::options().create(true).append(true).open(own);
        let line = format!("{}{}\n", if whole { "\n" } else { "" }, bare(word));
        if let Err(error) = file.and_then(|mut file| file.write_all(line.as_bytes())) {
            eprintln!("The word could not be put into {}: {error}", own.display());
        }
    }

    pub fn skip(&mut self, word: &str) {
        self.known.insert(bare(word));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "SET KOI8-R\nTRY аоеинст\nSFX A Y 1\nSFX A 0 ы .\n";

    fn checker(own: Option<PathBuf>) -> Checker {
        let koi = |text: &str| encoding_rs::KOI8_R.encode(text).0.into_owned();
        Checker::of(&koi(RULES), &koi("5\nслон/A\nкрасно\nсиний\nелка\nкто-то\n"), own).unwrap()
    }

    #[test]
    fn a_dictionary_is_read_in_its_encoding() {
        let checker = checker(None);
        let text = "Слон, слоны и ёлка: красно-синий кто-то… сло\u{301}н 😄 слонн, красно-синяя 'слон'";
        let wide: Vec<u16> = text.encode_utf16().collect();
        let wrong: Vec<String> =
            checker.mistakes(text).into_iter().map(|r| String::from_utf16(&wide[r]).unwrap()).collect();
        assert_eq!(wrong, ["и", "слонн", "синяя"]);
        assert!(checker.suggest("слонн").contains(&"слон".to_string()));
        assert_eq!(encoding(b"# x\r\nSET microsoft-cp1251\r\n").name(), "windows-1251");
        assert_eq!(encoding(b"SFX A Y 1").name(), "windows-1252");
    }

    #[test]
    fn a_learned_word_stays() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("enchant/ru_RU.dic");
        let mut first = checker(Some(own.clone()));
        assert_eq!(first.mistakes("жираф зебра").len(), 2);
        first.learn("жираф");
        first.skip("зебра");
        assert!(first.mistakes("жираф зебра").is_empty());
        // Another program has left out the last line break.
        let mut text = fs::read_to_string(&own).unwrap();
        text.push_str("тигр");
        fs::write(&own, text).unwrap();
        first.learn("лев");
        assert_eq!(fs::read_to_string(&own).unwrap(), "жираф\nтигр\nлев\n");
        assert_eq!(checker(Some(own)).mistakes("жираф зебра тигр лев").len(), 1);
    }
}

//! Finding text in a document and in a folder.

use std::{
    ops::Range,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use ignore::{WalkBuilder, WalkState};
use regex::{Captures, Regex, RegexBuilder};
use ropey::Rope;

use crate::{
    buffer::Lines as _,
    encoding::{Charset, LineEnding},
    file::is_far_away,
    folder::Excluded,
};

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Query {
    pub text: String,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

/// More places than this are not shown.
pub const MOST_FOUND: usize = 100_000;

/// A text up to this length is put together in one piece if a place may reach over several lines.
const LARGEST_WHOLE: usize = 512 << 20;

/// More places in one file of a folder than this are not listed, only counted.
const MOST_IN_FILE: usize = 500;

impl Query {
    pub fn compile(&self) -> Result<Regex, String> {
        let mut pattern = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        if self.word {
            // A sign has no edge of a word beside it: "C++" is to be found too.
            let edge = |letter: Option<char>| {
                let inside = self.regex || letter.is_some_and(|c| c.is_alphanumeric() || c == '_');
                if inside { r"\b" } else { "" }
            };
            let (first, last) = (edge(self.text.chars().next()), edge(self.text.chars().next_back()));
            pattern = format!("{first}(?:{pattern}){last}");
        }
        RegexBuilder::new(&pattern).case_insensitive(!self.case).multi_line(true).build().map_err(|error| {
            // The last line of the message says what is wrong; the rest repeats the pattern.
            error.to_string().lines().last().unwrap_or_default().trim_start_matches("error: ").to_string()
        })
    }

    /// The first `most` places. Raising `stop` ends the search early.
    pub fn find(&self, rope: &Rope, most: usize, stop: &AtomicBool) -> Result<Vec<Range<usize>>, String> {
        let mut found = Vec::new();
        if self.text.is_empty() {
            return Ok(found);
        }
        let regex = self.compile()?;
        let mut look = |start: usize, text: &str| {
            for place in regex.find_iter(text).filter(|m| !m.is_empty()) {
                found.push(start + place.start()..start + place.end());
                if found.len() >= most || found.len() % 1024 == 0 && stop.load(Ordering::Relaxed) {
                    return false;
                }
            }
            !stop.load(Ordering::Relaxed)
        };
        if self.stays_in_lines() || rope.len() > LARGEST_WHOLE {
            blocks(rope, look);
        } else {
            look(0, &rope.text(0..rope.len()));
        }
        Ok(found)
    }

    /// The next place from `from` on that is not `taken`; behind the end it goes on from the beginning. For letters as they
    /// stand in the query, not for an expression.
    pub fn next(&self, rope: &Rope, from: usize, taken: &dyn Fn(&Range<usize>) -> bool) -> Option<Range<usize>> {
        const BLOCK: usize = 1 << 18;
        let regex = self.compile().ok()?;
        let look = |part: Range<usize>| {
            let mut at = part.start;
            while at < part.end {
                let to = rope.ceil_char_boundary((at + BLOCK).min(part.end));
                // One that begins in this block may end in the next.
                let text = rope.text(at..rope.ceil_char_boundary((to + self.text.len()).min(rope.len())));
                let places = regex.find_iter(&text).map(|m| at + m.start()..at + m.end());
                let found =
                    places.take_while(|place| place.start < to).find(|place| !place.is_empty() && !taken(place));
                if found.is_some() {
                    return found;
                }
                at = to;
            }
            None
        };
        look(from..rope.len()).or_else(|| look(0..from.min(rope.len())))
    }

    /// Whether every place is sure to lie in one line. Otherwise one may begin in one block and end in the next, and the
    /// end of a block is not the end of the text that `\z` asks for.
    fn stays_in_lines(&self) -> bool {
        const FURTHER: [&str; 14] =
            ["\\n", "\\r", "\\s", "\\D", "\\W", "\\A", "\\z", "\\x", "\\u", "\\U", "\\p", "\\P", "[^", "(?"];
        !self.text.contains('\n') && !(self.regex && FURTHER.iter().any(|sign| self.text.contains(sign)))
    }

    /// What each of the places becomes. In a regular expression `$1` stands for the first group, `$0` for the whole place,
    /// `\n` for a new line, `\t` for a tab and `\$` for a dollar.
    pub fn replacements(&self, rope: &Rope, places: &[Range<usize>], with: &str) -> Vec<String> {
        // As much as an expression may want to see of what stands around a place.
        const AROUND: usize = 256;
        let regex = if self.regex { self.compile().ok() } else { None };
        let each = |place: &Range<usize>| {
            let Some(regex) = &regex else { return with.to_string() };
            let start = rope.line_range(rope.line_of(place.start)).start.max(place.start.saturating_sub(AROUND));
            let start = rope.floor_char_boundary(start);
            let end = rope.ceil_char_boundary((place.end + AROUND).min(rope.len()));
            let text = rope.text(start..end);
            let mut out = String::new();
            match regex.captures_at(&text, place.start - start) {
                Some(groups) => fill(with, regex, &groups, &mut out),
                // The text is not the one that was searched: better nothing is changed.
                None => out.push_str(&rope.text(place.clone())),
            }
            out
        };
        places.iter().map(each).collect()
    }
}

/// Puts the groups of one place into the replacement. A `$` that names no group is a dollar like any other: "$5" is a
/// price. Of `$12` as many digits count as there are groups, and `$1a` is the first group and an "a".
fn fill(with: &str, regex: &Regex, groups: &Captures<'_>, out: &mut String) {
    const SIGNS: [(&str, &str); 5] = [("$$", "$"), ("\\$", "$"), ("\\n", "\n"), ("\\t", "\t"), ("\\\\", "\\")];
    let group = |name: &str| match name.parse::<usize>() {
        Ok(number) => (number < groups.len()).then(|| groups.get(number)),
        Err(_) => regex.capture_names().flatten().any(|known| known == name).then(|| groups.name(name)),
    };
    // How much of the replacement is the name, and the group.
    let named = |after: &str| {
        if let Some(inside) = after.strip_prefix('{') {
            let end = inside.find('}')?;
            return Some((end + 2, group(&inside[..end])?));
        }
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            return (1..=digits).rev().find_map(|count| Some((count, group(&after[..count])?)));
        }
        let word = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        Some((word, group(&after[..word])?))
    };
    let mut rest = with;
    while let Some(at) = rest.find(['$', '\\']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((sign, meant)) = SIGNS.iter().find(|(sign, _)| rest.starts_with(sign)) {
            out.push_str(meant);
            rest = &rest[sign.len()..];
        } else if rest.starts_with('$')
            && let Some((length, found)) = named(&rest[1..])
        {
            out.push_str(found.map_or("", |m| m.as_str()));
            rest = &rest[1 + length..];
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
}

/// Gives the text in whole lines, about a megabyte at a time.
fn blocks(rope: &Rope, mut each: impl FnMut(usize, &str) -> bool) {
    const BLOCK: usize = 1 << 20;
    let mut text = String::new();
    let mut start = 0;
    for chunk in rope.chunks() {
        if text.len() + chunk.len() >= BLOCK
            && let Some(end) = memchr::memrchr(b'\n', chunk.as_bytes())
        {
            text.push_str(&chunk[..=end]);
            if !each(start, &text) {
                return;
            }
            start += text.len();
            text.clear();
            text.push_str(&chunk[end + 1..]);
        } else {
            text.push_str(chunk);
        }
    }
    each(start, &text);
}

/// The places in one file of a folder.
#[derive(Clone, Debug)]
pub struct FileHits {
    pub path: PathBuf,
    /// The first ones.
    pub hits: Vec<Hit>,
    /// How many there are.
    pub all: usize,
}

#[derive(Clone, Debug)]
pub struct Hit {
    /// Counted from zero.
    pub line: usize,
    /// Where it is in the line, in bytes.
    pub at: Range<usize>,
    /// The line, cut to what fits a list, and where the place is in it.
    pub shown: String,
    pub marked: Range<usize>,
}

/// Where to look: all files of some folders, or fewer.
#[derive(Clone, Debug, Default)]
pub struct Where {
    pub folders: Vec<PathBuf>,
    /// Files whose names begin with a dot too.
    pub hidden: bool,
    /// What `.gitignore` leaves out too.
    pub ignored: bool,
    /// Left out besides, written as in `.gitignore`.
    pub excluded: Vec<String>,
}

impl Where {
    pub(crate) fn walk(&self) -> Option<WalkBuilder> {
        let (first, more) = self.folders.split_first()?;
        let mut walk = WalkBuilder::new(first);
        for folder in more {
            walk.add(folder);
        }
        walk.hidden(!self.hidden);
        walk.ignore(!self.ignored).git_ignore(!self.ignored).git_exclude(!self.ignored).git_global(!self.ignored);
        let excluded: Vec<_> = self.folders.iter().map(|f| (f.clone(), Excluded::new(f, &self.excluded))).collect();
        walk.filter_entry(move |entry| {
            let folder = entry.file_type().is_some_and(|t| t.is_dir());
            let inside = excluded.iter().filter(|(root, _)| entry.path() != root && entry.path().starts_with(root));
            entry.file_name() != ".git" && !inside.into_iter().any(|(_, excluded)| excluded.hides(entry.path(), folder))
        });
        Some(walk)
    }
}

/// Looks through the text files of folders.
pub fn in_folders(
    place: &Where,
    query: &Query,
    most: usize,
    stop: &AtomicBool,
    tell: impl Fn(FileHits) + Sync,
) -> Result<(), String> {
    if query.text.is_empty() {
        return Ok(());
    }
    let regex = query.compile()?;
    let count = AtomicUsize::new(0);
    let Some(mut walk) = place.walk() else { return Ok(()) };
    walk.max_filesize(Some(16 << 20)).build_parallel().run(|| {
        Box::new(|entry| {
            if stop.load(Ordering::Relaxed) || count.load(Ordering::Relaxed) >= most {
                return WalkState::Quit;
            }
            let Ok(entry) = entry else { return WalkState::Continue };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                return WalkState::Continue;
            }
            // Nobody who looks for a word wants a whole cloud downloaded.
            if entry.metadata().is_ok_and(|meta| is_far_away(&meta)) {
                return WalkState::Continue;
            }
            let Ok(bytes) = std::fs::read(entry.path()) else { return WalkState::Continue };
            let Some(text) = decoded(bytes) else { return WalkState::Continue };
            let (mut hits, mut all) = (Vec::new(), 0);
            for (line, text) in text.lines().enumerate() {
                for found in regex.find_iter(text).filter(|m| !m.is_empty()) {
                    all += 1;
                    if hits.len() < MOST_IN_FILE {
                        hits.push(hit(line, text, found.range()));
                    }
                }
                if stop.load(Ordering::Relaxed) {
                    return WalkState::Quit;
                }
            }
            if !hits.is_empty() {
                count.fetch_add(hits.len(), Ordering::Relaxed);
                tell(FileHits { path: entry.into_path(), hits, all });
            }
            WalkState::Continue
        })
    });
    Ok(())
}

/// The bytes of a file as text with plain ends of lines, if they are text.
pub(crate) fn decoded(bytes: Vec<u8>) -> Option<String> {
    if !Charset::is_text(&bytes[..bytes.len().min(8192)]) {
        return None;
    }
    let mut charset = Charset::detect(&bytes, None)?;
    Some(LineEnding::take(charset.decode(bytes).0).0)
}

pub(crate) fn hit(line: usize, text: &str, at: Range<usize>) -> Hit {
    let mut from = text.len() - text.trim_start().len();
    if at.start > from + 40 {
        from = text.floor_char_boundary(at.start - 24);
        // Not from the middle of a word, unless it is a long one.
        from += text[from..at.start].find(char::is_whitespace).unwrap_or(0);
        from += text[from..at.start].len() - text[from..at.start].trim_start().len();
    }
    let from = from.min(at.start);
    let to = text.floor_char_boundary((from + 220).min(text.len())).max(from);
    let shown = text[from..to].to_string();
    let marked = at.start - from..(at.end - from).min(shown.len());
    Hit { line, at, shown, marked }
}

/// The files of folders for the quick list.
pub fn files(place: &Where, most: usize) -> Vec<PathBuf> {
    let Some(walk) = place.walk().map(|walk| walk.build()) else { return Vec::new() };
    let files = walk.flatten().filter(|e| e.file_type().is_some_and(|t| t.is_file()));
    let mut files: Vec<(usize, PathBuf)> = files.map(|e| (e.depth(), e.into_path())).take(most).collect();
    // A disk tells them in an order of its own. Here it is always the same: what lies nearest first, by its name.
    files.sort_by_cached_key(|(depth, path)| {
        let of = |part: Option<&std::ffi::OsStr>| part.map(|part| crate::folder::natural(&part.to_string_lossy()));
        (*depth, of(path.parent().map(|folder| folder.as_os_str())), of(path.file_name()))
    });
    files.into_iter().map(|(_, path)| path).collect()
}

/// How well `query` fits `text`: letters in this order, better in a row and at the beginning of words.
/// Gives the score and the bytes of the letters that fit.
pub fn fuzzy(text: &str, query: &str) -> Option<(i32, Vec<usize>)> {
    let query = letters(query);
    let mut wanted = query.iter().copied().peekable();
    let mut places = Vec::new();
    let (mut score, mut run, mut before) = (0, 0, ' ');
    for (at, letter) in text.char_indices() {
        let Some(want) = wanted.peek() else { break };
        if small(letter) == *want {
            wanted.next();
            places.push(at);
            let starts = !before.is_alphanumeric() || (letter.is_uppercase() && before.is_lowercase());
            run += 1;
            score += 1 + run * 3 + if starts { 8 } else { 0 };
        } else {
            run = 0;
        }
        before = letter;
    }
    if wanted.peek().is_some() {
        return None;
    }
    let first = places.first().copied().unwrap_or(0) as i32;
    Some((score * 8 - first.min(40) - (text.len() as i32 / 8).min(60), places))
}

/// The letters somebody looks for with `fuzzy`, as they are compared.
pub fn letters(query: &str) -> Vec<char> {
    query.chars().filter(|c| !c.is_whitespace()).map(small).collect()
}

/// Nobody types ё where е will do.
fn small(letter: char) -> char {
    if letter.is_ascii() {
        return letter.to_ascii_lowercase();
    }
    match letter.to_lowercase().next() {
        Some('ё') => 'е',
        small => small.unwrap_or(letter),
    }
}

/// Whether `fuzzy` finds these letters in the texts one after another. It costs next to nothing: of twenty thousand names
/// most have nothing to do with what is looked for.
pub fn has_letters(texts: &[&str], letters: &[char]) -> bool {
    let mut wanted = letters.iter();
    let Some(mut want) = wanted.next() else { return true };
    for letter in texts.iter().flat_map(|text| text.chars()) {
        if small(letter) == *want {
            match wanted.next() {
                Some(next) => want = next,
                None => return true,
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quick_look_and_the_exact_one_agree() {
        for (folder, name, query) in
            [("a/b", "Всё сразу.md", "все сразу"), ("a/b", "x.rs", "bx"), ("", "Письмо", "псм"), ("c", "d", "dc")]
        {
            let both = format!("{folder} {name}");
            assert_eq!(has_letters(&[folder, name], &letters(query)), fuzzy(&both, query).is_some(), "{query}");
        }
    }

    static GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn finds_in_every_way() {
        let rope = Rope::from_str("Мир и мир, мирный\nмир");
        let count = |query: Query| query.find(&rope, 100, &GO).unwrap().len();
        let mir = Query { text: "мир".into(), ..Query::default() };
        assert_eq!(count(mir.clone()), 4);
        assert_eq!(count(Query { case: true, ..mir.clone() }), 3);
        assert_eq!(count(Query { word: true, ..mir.clone() }), 3);
        assert_eq!(count(Query { text: "^мир$".into(), regex: true, ..Query::default() }), 1);
        assert!(Query { text: "(".into(), regex: true, ..Query::default() }.find(&rope, 100, &GO).is_err());
    }

    #[test]
    fn places_are_right_in_a_long_text() {
        let text = "строка с искомым словом\n".repeat(120_000);
        let rope = Rope::from_str(&text);
        let found = Query { text: "искомым".into(), ..Query::default() }.find(&rope, MOST_FOUND, &GO).unwrap();
        assert_eq!(found.len(), MOST_FOUND);
        assert_eq!(rope.slice(found[90_000].clone()).to_string(), "искомым");
    }

    #[test]
    fn the_next_place_goes_round_the_end() {
        let query = Query { text: "мир".into(), case: true, ..Query::default() };
        let rope = Rope::from_str("мир, Мир и мир\nмир");
        let mut taken: Vec<Range<usize>> = Vec::new();
        for _ in 0..4 {
            let from = taken.last().map_or(18, |place| place.end);
            if let Some(next) = query.next(&rope, from, &|place| taken.contains(place)) {
                taken.push(next);
            }
        }
        assert_eq!(taken, [18..24, 25..31, 0..6]);
        // On the edge of a block.
        let text = "x".repeat((1 << 18) - 2) + "мир";
        assert_eq!(query.next(&Rope::from_str(&text), 0, &|_| false), Some(text.len() - 6..text.len()));
    }

    #[test]
    fn groups_go_into_the_replacement() {
        let turned = |text: &str, query: Query, with: &str| {
            let rope = Rope::from_str(text);
            query.replacements(&rope, &query.find(&rope, 100, &GO).unwrap(), with)
        };
        let query = |text: &str, regex| Query { text: text.into(), regex, ..Query::default() };
        assert_eq!(turned("a=b\nв=г", query(r"(\w+)=(\w+)", true), "$2=$1"), ["b=a", "г=в"]);
        assert_eq!(turned("a", query("a", false), "$1"), ["$1"]);
        // What stands before a place decides whether it fits.
        assert_eq!(turned("ab b", query(r"\Bb", true), "<$0>"), ["<b>"]);
        let group = |with: &str| turned("ab", query("(a)(?<last>b)", true), with).remove(0);
        for (with, wanted) in [
            ("$1_new", "a_new"),
            ("$2$1x", "bax"),
            ("$12", "a2"),
            ("${2}0", "b0"),
            ("$last!", "b!"),
            ("costs $5, $price or ${no}", "costs $5, $price or ${no}"),
            (r"\$1 $$1 $", "$1 $1 $"),
            (r"$1\n\t$2\\n \d", "a\n\tb\\n \\d"),
            ("${1", "${1"),
            ("ж$1ж", "жaж"),
        ] {
            assert_eq!(group(with), wanted, "{with}");
        }
        assert_eq!(turned("b", query("(a)?b", true), "[$1]"), ["[]"], "a group that is not there is empty");
    }

    #[test]
    fn a_whole_word_may_end_with_a_sign() {
        let count = |text: &str, word: &str| {
            let query = Query { text: word.into(), word: true, ..Query::default() };
            query.find(&Rope::from_str(text), 100, &GO).unwrap().len()
        };
        assert_eq!(count("C++, c++ и abc++", "c++"), 2);
        assert_eq!(count("$x $xy a$x", "$x"), 2);
        assert_eq!(count("мир мирный", "мир"), 1);
        assert_eq!(count("a -- b", "--"), 1);
    }

    #[test]
    fn a_place_may_reach_over_lines_anywhere_in_a_long_text() {
        let text = "one\ntwo\n".repeat(400_000);
        let rope = Rope::from_str(&text);
        let find = |text: &str, regex| {
            Query { text: text.into(), regex, ..Query::default() }.find(&rope, usize::MAX, &GO).unwrap()
        };
        assert_eq!(find(r"one\ntwo", true).len(), 400_000);
        assert_eq!(find("two\none", false).len(), 399_999);
        // Only the end of the text is its end.
        assert_eq!(find(r"\n\z", true), [Range { start: text.len() - 1, end: text.len() }]);
        assert_eq!(find(r"\Aone", true).len(), 1);
        assert_eq!(find("^one$", true).len(), 400_000);
        assert_eq!(find("x*", true).len(), 0, "nothing is not found");
        assert_eq!(Query { text: "one".into(), ..Query::default() }.find(&rope, 7, &GO).unwrap().len(), 7);
        let stopped = AtomicBool::new(true);
        assert!(
            Query { text: "one".into(), ..Query::default() }.find(&rope, usize::MAX, &stopped).unwrap().len() < 100_000
        );
    }

    #[test]
    fn a_hit_is_shown_whatever_stands_around_it() {
        // A hard space is no single byte.
        for space in [" ", "\u{A0}", "\u{3000}", "\t", ""] {
            for before in 0..60 {
                let line = format!("{}{space}слово{space}{}", "ж".repeat(before), "é".repeat(200));
                let at = line.find("слово").unwrap();
                let hit = hit(0, &line, at..at + "слово".len());
                assert_eq!(&hit.shown[hit.marked.clone()], "слово", "{before} {space:?}");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_in_the_cloud_is_not_fetched() {
        use std::{
            io::Write as _,
            os::windows::fs::{MetadataExt as _, OpenOptionsExt as _},
        };
        const OFFLINE: u32 = 0x1000;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("here.txt"), "word").unwrap();
        let far = dir.path().join("far.txt");
        let mut file = std::fs::File::options().write(true).create_new(true).attributes(OFFLINE).open(&far).unwrap();
        file.write_all(b"word").unwrap();
        drop(file);
        assert_ne!(std::fs::metadata(&far).unwrap().file_attributes() & OFFLINE, 0, "the disk takes the mark");
        let found = std::sync::Mutex::new(Vec::new());
        let query = Query { text: "word".into(), ..Query::default() };
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        in_folders(&place, &query, 100, &AtomicBool::new(false), |hits| found.lock().unwrap().push(hits.path)).unwrap();
        assert_eq!(found.into_inner().unwrap(), [dir.path().join("here.txt")]);
        // The list of files still has it.
        assert_eq!(files(&place, 10).len(), 2);
    }

    #[test]
    fn a_line_full_of_places_is_no_burden() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.json"), "1,".repeat(3_000_000)).unwrap();
        let found = std::sync::Mutex::new(0);
        let query = Query { text: ",".into(), ..Query::default() };
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        in_folders(&place, &query, 10_000, &AtomicBool::new(false), |hits| *found.lock().unwrap() += hits.hits.len())
            .unwrap();
        assert_eq!(found.into_inner().unwrap(), MOST_IN_FILE);
    }

    #[test]
    fn a_folder_is_looked_through() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "раз\n  два Нужное\n").unwrap();
        std::fs::write(dir.path().join("b.bin"), [0, 1, 2, 0, 0, 0, 5, 200]).unwrap();
        let found = std::sync::Mutex::new(Vec::new());
        let query = Query { text: "нужное".into(), ..Query::default() };
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        in_folders(&place, &query, 100, &AtomicBool::new(false), |hits| found.lock().unwrap().push(hits)).unwrap();
        let found = found.into_inner().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].hits[0].line, &found[0].hits[0].shown[found[0].hits[0].marked.clone()]), (1, "Нужное"));
    }

    #[test]
    fn files_come_in_the_same_order_every_time() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["глубже/ещё/1.md", "10.md", "глубже/a.md", "2.md", "Б.md", "а.md"] {
            std::fs::create_dir_all(dir.path().join(name).parent().unwrap()).unwrap();
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        let names: Vec<_> = files(&place, 10).iter().map(|f| f.file_name().unwrap().to_owned()).collect();
        assert_eq!(names, ["2.md", "10.md", "а.md", "Б.md", "a.md", "1.md"]);
    }

    #[test]
    fn what_is_left_out_is_not_looked_at() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.md", ".hidden.md", "build/b.md", "notes/c.md"] {
            std::fs::create_dir_all(dir.path().join(name).parent().unwrap()).unwrap();
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        let names = |hidden, excluded: &[&str]| {
            let excluded = excluded.iter().map(|e| e.to_string()).collect();
            let place = Where { folders: vec![dir.path().to_path_buf()], hidden, excluded, ..Where::default() };
            let mut names: Vec<String> =
                files(&place, 10).iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
            names.sort();
            names.join(" ")
        };
        assert_eq!(names(false, &[]), "a.md b.md c.md");
        assert_eq!(names(true, &["build"]), ".hidden.md a.md c.md");
        assert_eq!(names(false, &["*.md"]), "");
    }

    #[test]
    fn the_better_fit_comes_first() {
        let score = |text: &str| fuzzy(text, "wsp").map(|f| f.0);
        assert!(score("src/workspace.rs") > score("src/view_window_scope.rs"));
        assert_eq!(score("main.rs"), None);
    }
}

//! Finding text in a document and in a folder.

use std::{
    ops::Range,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use ignore::{WalkBuilder, WalkState};
use regex::{Regex, RegexBuilder};
use ropey::Rope;

use crate::{
    buffer::Lines as _,
    encoding::{Charset, LineEnding},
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

impl Query {
    pub fn compile(&self) -> Result<Regex, String> {
        let mut pattern = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        if self.word {
            pattern = format!(r"\b(?:{pattern})\b");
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
        blocks(rope, |start, text| {
            found.extend(regex.find_iter(text).filter(|m| !m.is_empty()).map(|m| start + m.start()..start + m.end()));
            found.len() < most && !stop.load(Ordering::Relaxed)
        });
        found.truncate(most);
        Ok(found)
    }

    /// What each of the places becomes. In a regular expression `$1` stands for the first group.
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
                Some(groups) => groups.expand(with, &mut out),
                None => out.push_str(with),
            }
            out
        };
        places.iter().map(each).collect()
    }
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
    pub hits: Vec<Hit>,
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
    fn walk(&self) -> Option<WalkBuilder> {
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
            let Ok(bytes) = std::fs::read(entry.path()) else { return WalkState::Continue };
            if !Charset::is_text(&bytes[..bytes.len().min(8192)]) {
                return WalkState::Continue;
            }
            let Some(charset) = Charset::detect(&bytes, None) else { return WalkState::Continue };
            let (text, _) = LineEnding::take(charset.decode(bytes).0);
            let mut hits = Vec::new();
            for (line, text) in text.lines().enumerate() {
                for found in regex.find_iter(text).filter(|m| !m.is_empty()) {
                    hits.push(hit(line, text, found.range()));
                }
                if hits.len() > 500 {
                    break;
                }
            }
            if !hits.is_empty() {
                count.fetch_add(hits.len(), Ordering::Relaxed);
                tell(FileHits { path: entry.into_path(), hits });
            }
            WalkState::Continue
        })
    });
    Ok(())
}

fn hit(line: usize, text: &str, at: Range<usize>) -> Hit {
    let mut from = text.len() - text.trim_start().len();
    if at.start > from + 40 {
        from = text.floor_char_boundary(at.start - 24);
        // Not from the middle of a word, unless it is a long one.
        from += text[from..at.start].find(char::is_whitespace).map_or(0, |space| space + 1);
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
    walk.flatten().filter(|e| e.file_type().is_some_and(|t| t.is_file())).map(|e| e.into_path()).take(most).collect()
}

/// How well `query` fits `text`: letters in this order, better in a row and at the beginning of words.
/// Gives the score and the bytes of the letters that fit.
pub fn fuzzy(text: &str, query: &str) -> Option<(i32, Vec<usize>)> {
    let mut wanted = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).peekable();
    let mut places = Vec::new();
    let (mut score, mut run, mut before) = (0, 0, ' ');
    for (at, letter) in text.char_indices() {
        let Some(want) = wanted.peek() else { break };
        if letter.to_lowercase().next() == Some(*want) {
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

#[cfg(test)]
mod tests {
    use super::*;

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

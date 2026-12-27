//! Colours for code.
//!
//! The text is worked through in chunks of a few dozen lines. What the parser knew at the beginning of
//! every chunk is kept, so after an edit only the chunk that was touched is parsed again, and the ones
//! after it only for as long as what the parser knows there comes out different from before. Where somebody
//! writes, the same is known of every line: mostly one line is parsed for a letter.

mod language;
mod piece;
mod token;

use std::{
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

use ropey::Rope;
use syntect::parsing::{ParseState, ScopeStack};

pub use language::{Language, warm_up};
pub use piece::Piece;
pub use token::Token;

use crate::buffer::{Change, Lines as _};

/// Lines in a chunk when it is made; edits make it longer or shorter.
const CHUNK: usize = 64;
/// A longer line is left plain: machine-made text of one line would hold everything up.
const LONG_LINE: usize = 6 * 1024;
/// So many chunks before the visible ones are still parsed to know the colours exactly. Further down
/// the parser begins at the visible lines, as if nothing had come before.
const FAR: usize = 4000;
/// How long a piece of background work lasts before its results are shown.
const SLICE: Duration = Duration::from_millis(120);
/// In so many chunks it is known line by line what the parser knew.
const WRITTEN_IN: usize = 16;

/// A part of a line with a colour, in bytes from the beginning of the line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub token: Token,
}

pub type LineSpans = Box<[Span]>;

/// What the parser knows between two lines.
#[derive(Clone, PartialEq)]
struct Known(Arc<(ParseState, ScopeStack)>);

// SAFETY: the only part that is not `Send` by itself is Oniguruma's list of matched places, plain memory
// that belongs to this value alone and is never changed behind a shared reference.
unsafe impl Send for Known {}
unsafe impl Sync for Known {}

#[expect(clippy::arc_with_non_send_sync, reason = "`Known` as a whole is both, see above")]
impl Known {
    fn new(state: ParseState, stack: ScopeStack) -> Self {
        Self(Arc::new((state, stack)))
    }

    fn at_start(language: Language) -> Self {
        let state = ParseState::new(language.reference());
        Self::new(state, ScopeStack::new())
    }
}

/// Parses lines one after another.
struct Reader {
    state: ParseState,
    stack: ScopeStack,
    line: String,
}

impl Reader {
    fn new(known: &Known) -> Self {
        Self { state: known.0.0.clone(), stack: known.0.1.clone(), line: String::new() }
    }

    fn known(&self) -> Known {
        Known::new(self.state.clone(), self.stack.clone())
    }

    /// Whether it knows just this.
    fn is_at(&self, known: &Known) -> bool {
        known.0.0 == self.state && known.0.1 == self.stack
    }

    fn read_line(&mut self, rope: &Rope, line: usize) -> LineSpans {
        // A line of a hundred megabytes is not even fetched.
        if rope.line_range(line).len() > LONG_LINE { Box::default() } else { self.read(&rope.line_text(line)) }
    }

    fn read(&mut self, text: &str) -> LineSpans {
        if text.len() > LONG_LINE {
            return Box::default();
        }
        self.line.clear();
        self.line.push_str(text);
        self.line.push('\n');
        let Ok(steps) = self.state.parse_line(&self.line, language::set()) else { return Box::default() };
        let mut spans: Vec<Span> = Vec::new();
        let mut from = 0;
        let mut token = Token::of(self.stack.as_slice());
        for (at, step) in steps {
            let at = at.min(text.len());
            push(&mut spans, from, at, token);
            from = at;
            if self.stack.apply(&step).is_err() {
                break;
            }
            token = Token::of(self.stack.as_slice());
        }
        push(&mut spans, from, text.len(), token);
        spans.into_boxed_slice()
    }
}

fn push(spans: &mut Vec<Span>, start: usize, end: usize, token: Option<Token>) {
    let Some(token) = token.filter(|_| end > start) else { return };
    match spans.last_mut() {
        Some(last) if last.token == token && last.end as usize == start => last.end = end as u32,
        _ => spans.push(Span { start: start as u32, end: end as u32, token }),
    }
}

/// Colours of a short text that stands alone: a piece of code in a document.
pub fn colour(language: Language, text: &str) -> Vec<LineSpans> {
    if language.is_plain() {
        return text.split('\n').map(|_| Box::default()).collect();
    }
    let mut reader = Reader::new(&Known::at_start(language));
    text.split('\n').map(|line| reader.read(line)).collect()
}

struct Chunk {
    lines: usize,
    /// What the parser knows at its first line, if it has come this far.
    start: Option<Known>,
    /// The text or `start` has changed since it was parsed.
    stale: bool,
    /// Guessed from the chunk alone, without what stands before it.
    rough: bool,
    spans: Option<Vec<LineSpans>>,
    /// What the parser knew at the beginning of each line, where somebody writes; nothing for a line that is new. Otherwise
    /// empty.
    known: Vec<Option<Known>>,
    /// The lines that were written in since then.
    touched: Option<Range<usize>>,
}

impl Chunk {
    fn new(lines: usize) -> Self {
        Self { lines, start: None, stale: true, rough: false, spans: None, known: Vec::new(), touched: None }
    }

    /// Somebody has written in this line and put lines after it, or taken them away.
    fn touch(&mut self, line: usize, removed: usize, inserted: usize) {
        if self.known.len() > line + removed {
            self.known.splice(line + 1..line + 1 + removed, std::iter::repeat_n(None, inserted));
        } else {
            self.known.clear();
        }
        let moved = |at: usize| if at > line + removed { at + inserted - removed } else { line + 1 };
        let new = line..line + inserted + 1;
        self.touched = Some(match self.touched.take() {
            Some(old) => old.start.min(new.start)..moved(old.end).max(new.end),
            None => new,
        });
    }
}

pub struct Highlighter {
    language: Language,
    chunks: Vec<Chunk>,
    /// The first line of every chunk.
    firsts: Vec<usize>,
    /// No chunk before this one is stale.
    clean: usize,
    edits: u64,
}

/// Work for another thread.
pub struct Job {
    language: Language,
    rope: Rope,
    edits: u64,
    /// The visible chunks, if they are too far to be parsed exactly soon: guessed first.
    rough: Vec<(usize, Range<usize>)>,
    /// Parsed one after another from what is known at the first of them.
    known: Option<Known>,
    exact: Vec<(usize, Range<usize>)>,
    visible: Range<usize>,
}

pub struct Done {
    edits: u64,
    rough: Vec<(usize, Vec<LineSpans>)>,
    exact: Vec<Parsed>,
}

struct Parsed {
    chunk: usize,
    spans: Option<Vec<LineSpans>>,
    end: Known,
}

impl Highlighter {
    pub fn new(language: Language, lines: usize) -> Self {
        let mut this = Self { language, chunks: Vec::new(), firsts: Vec::new(), clean: 0, edits: 0 };
        let full = lines / CHUNK;
        this.chunks.extend((0..full).map(|_| Chunk::new(CHUNK)));
        if !lines.is_multiple_of(CHUNK) || lines == 0 {
            this.chunks.push(Chunk::new((lines % CHUNK).max(1)));
        }
        this.chunks[0].start = Some(Known::at_start(language));
        this.count();
        this
    }

    pub fn language(&self) -> Language {
        self.language
    }

    fn count(&mut self) {
        self.firsts.clear();
        let mut line = 0;
        self.firsts.extend(self.chunks.iter().map(|chunk| {
            let first = line;
            line += chunk.lines;
            first
        }));
    }

    fn chunk_of(&self, line: usize) -> usize {
        self.firsts.partition_point(|first| *first <= line) - 1
    }

    fn lines_of(&self, chunk: usize) -> Range<usize> {
        self.firsts[chunk]..self.firsts[chunk] + self.chunks[chunk].lines
    }

    pub fn spans(&self, line: usize) -> &[Span] {
        let chunk = self.chunk_of(line);
        let spans = self.chunks[chunk].spans.as_ref().and_then(|s| s.get(line - self.firsts[chunk]));
        spans.map_or(&[], |s| s)
    }

    pub fn edited(&mut self, change: &Change) {
        if self.language.is_plain() {
            return;
        }
        self.edits += 1;
        let first = self.chunk_of(change.line);
        let last = self.chunk_of(change.line + change.lines_removed);
        let line = change.line - self.firsts[first];
        if last > first {
            self.chunks[first].known.clear();
            // Chunks the edit goes across become one.
            let gone: Vec<Chunk> = self.chunks.drain(first + 1..=last).collect();
            let chunk = &mut self.chunks[first];
            for next in gone {
                chunk.lines += next.lines;
                chunk.spans = match (chunk.spans.take(), next.spans) {
                    (Some(mut spans), Some(more)) => {
                        spans.extend(more);
                        Some(spans)
                    }
                    _ => None,
                };
            }
        }
        let chunk = &mut self.chunks[first];
        chunk.stale = true;
        chunk.touch(line, change.lines_removed, change.lines_inserted);
        chunk.lines = chunk.lines + change.lines_inserted - change.lines_removed;
        if let Some(spans) = &mut chunk.spans
            && change.lines_inserted + change.lines_removed > 0
        {
            // Until it is parsed again the other lines keep their colours.
            let after = line + 1;
            let to = (after + change.lines_removed).min(spans.len());
            spans.splice(after.min(to)..to, (0..change.lines_inserted).map(|_| Box::default()));
        }
        if chunk.lines > CHUNK * 4 {
            let mut rest = chunk.lines - CHUNK;
            chunk.lines = CHUNK;
            chunk.known.clear();
            let mut spans = chunk.spans.as_mut().map(|s| s.split_off(CHUNK.min(s.len())));
            let mut parts = Vec::new();
            while rest > 0 {
                let mut part = Chunk::new(rest.min(CHUNK));
                part.spans = spans.as_mut().map(|s| {
                    let tail = s.split_off(part.lines.min(s.len()));
                    std::mem::replace(s, tail)
                });
                rest -= part.lines;
                parts.push(part);
            }
            self.chunks.splice(first + 1..first + 1, parts);
        }
        self.clean = self.clean.min(first);
        if last > first || change.lines_inserted != change.lines_removed || self.firsts.len() != self.chunks.len() {
            self.count();
        }
    }

    /// Makes the colours of `lines` right and tells whether any were parsed now. What does not fit into
    /// `budget` comes back as work for another thread; until it is done the old colours stay.
    pub fn settle(&mut self, rope: &Rope, lines: Range<usize>, budget: Duration) -> (bool, Option<Job>) {
        if self.language.is_plain() || lines.is_empty() {
            return (false, None);
        }
        let mut parsed = false;
        let until = Instant::now() + budget;
        let visible = self.chunk_of(lines.start)..self.chunk_of(lines.end - 1) + 1;
        self.forget_far(&visible);
        // Above the first stale chunk there may still be visible ones whose colours were forgotten.
        let mut at = self.clean.min(visible.start);
        loop {
            // The next chunk that must be parsed: a stale one, or a visible one without its colours.
            while at < visible.end && !self.chunks[at].stale && (self.chunks[at].spans.is_some() || at < visible.start)
            {
                at += 1;
            }
            if at > self.clean {
                self.clean = self.chunks[self.clean..at].iter().position(|c| c.stale).map_or(at, |i| self.clean + i);
            }
            if at >= visible.end {
                return (parsed, None);
            }
            let Some(known) = self.chunks[at].start.clone() else { break };
            if Instant::now() >= until {
                break;
            }
            if let Some(end) = self.parse_touched(at, rope, &known) {
                if let Some(end) = end {
                    self.hand_on(at + 1, end);
                }
                parsed = true;
                at += 1;
                continue;
            }
            let mut reader = Reader::new(&known);
            // One chunk of very long lines may take many times as long as there is: that is for the other thread too.
            let last = until + budget;
            let written_in = self.chunks[at].touched.is_some();
            let mut lines = Vec::new();
            let read = |line| {
                if written_in {
                    lines.push(Some(reader.known()));
                }
                (Instant::now() < last).then(|| reader.read_line(rope, line))
            };
            let spans: Option<Vec<LineSpans>> = self.lines_of(at).map(read).collect();
            let Some(spans) = spans else { break };
            self.put(Parsed { chunk: at, spans: Some(spans), end: reader.known() });
            if written_in {
                if self.chunks.iter().filter(|chunk| !chunk.known.is_empty()).count() >= WRITTEN_IN {
                    self.chunks.iter_mut().for_each(|chunk| chunk.known = Vec::new());
                }
                self.chunks[at].known = lines;
            }
            parsed = true;
            at += 1;
        }
        (parsed, Some(self.job(rope, at, visible)))
    }

    /// Parses only the lines of a chunk that were written in, and those after them until the parser knows what it knew there
    /// before. `None`: that cannot be done here. Otherwise what it knows at the end, if that may be something else now.
    fn parse_touched(&mut self, at: usize, rope: &Rope, start: &Known) -> Option<Option<Known>> {
        let first = self.firsts[at];
        let chunk = &mut self.chunks[at];
        let touched = chunk.touched.clone()?;
        let spans = chunk.spans.as_mut().filter(|spans| spans.len() == chunk.lines)?;
        if chunk.known.len() != chunk.lines || chunk.known[0].as_ref() != Some(start) {
            return None;
        }
        let mut reader = Reader::new(chunk.known[touched.start].as_ref()?);
        let mut same = false;
        for line in touched.start..chunk.lines {
            if line >= touched.end && chunk.known[line].as_ref().is_some_and(|known| reader.is_at(known)) {
                same = true;
                break;
            }
            chunk.known[line] = Some(reader.known());
            spans[line] = reader.read_line(rope, first + line);
        }
        (chunk.stale, chunk.touched) = (false, None);
        Some((!same).then(|| reader.known()))
    }

    fn job(&self, rope: &Rope, from: usize, visible: Range<usize>) -> Job {
        // The nearest chunk above whose beginning is known.
        let begin = (0..=from).rev().find(|c| self.chunks[*c].start.is_some()).unwrap_or(0);
        let far = visible.start.saturating_sub(begin);
        let part = |c: usize| (c, self.lines_of(c));
        let rough = if far > 6 {
            visible.clone().filter(|c| self.chunks[*c].spans.is_none()).map(part).collect()
        } else {
            Vec::new()
        };
        let exact = if far > FAR { Vec::new() } else { (begin..visible.end).map(part).collect() };
        let known = self.chunks[begin].start.clone();
        Job { language: self.language, rope: rope.clone(), edits: self.edits, rough, known, exact, visible }
    }

    fn put(&mut self, parsed: Parsed) {
        let next = parsed.chunk + 1;
        let chunk = &mut self.chunks[parsed.chunk];
        chunk.stale = false;
        chunk.rough = false;
        // Without new colours the old ones go all the same: they are those of the text before the edit.
        chunk.spans = parsed.spans;
        (chunk.known, chunk.touched) = (Vec::new(), None);
        self.hand_on(next, parsed.end);
    }

    /// What the parser knows where this chunk begins.
    fn hand_on(&mut self, chunk: usize, known: Known) {
        if let Some(chunk) = self.chunks.get_mut(chunk)
            && chunk.start.as_ref() != Some(&known)
        {
            (chunk.start, chunk.stale) = (Some(known), true);
        }
    }

    /// Takes the work of the other thread. False: the text has changed meanwhile and it is of no use.
    pub fn take(&mut self, done: Done) -> bool {
        if done.edits != self.edits {
            return false;
        }
        for (chunk, spans) in done.rough {
            let chunk = &mut self.chunks[chunk];
            if chunk.spans.is_none() {
                (chunk.spans, chunk.rough) = (Some(spans), true);
            }
        }
        for parsed in done.exact {
            self.put(parsed);
        }
        true
    }

    /// Colours are kept for what was on the screen lately, not for the whole of a large file.
    fn forget_far(&mut self, visible: &Range<usize>) {
        const KEEP: usize = 512;
        if self.chunks.len() <= KEEP * 4 {
            return;
        }
        let near = visible.start.saturating_sub(KEEP)..visible.end + KEEP;
        for (at, chunk) in self.chunks.iter_mut().enumerate() {
            if !near.contains(&at) && chunk.spans.is_some() {
                chunk.spans = None;
            }
        }
    }

    /// Whether what `settle` cannot do now will never be exact: the place is too far down.
    pub fn is_rough(&self, line: usize) -> bool {
        self.chunks[self.chunk_of(line)].rough
    }
}

impl Job {
    /// Whether anything is left to do.
    pub fn is_empty(&self) -> bool {
        self.rough.is_empty() && self.exact.is_empty()
    }

    pub fn run(self) -> Done {
        let start = Instant::now();
        let read = |reader: &mut Reader, lines: Range<usize>| -> Vec<LineSpans> {
            lines.map(|line| reader.read_line(&self.rope, line)).collect()
        };
        let mut rough = Vec::new();
        if !self.rough.is_empty() {
            let mut reader = Reader::new(&Known::at_start(self.language));
            for (chunk, lines) in &self.rough {
                rough.push((*chunk, read(&mut reader, lines.clone())));
            }
        }
        let mut exact = Vec::new();
        if let Some(known) = &self.known
            && rough.is_empty()
        {
            let mut reader = Reader::new(known);
            for (chunk, lines) in &self.exact {
                if start.elapsed() > SLICE {
                    break;
                }
                let spans = read(&mut reader, lines.clone());
                let spans = (self.visible.start..self.visible.end + 8).contains(chunk).then_some(spans);
                exact.push(Parsed { chunk: *chunk, spans, end: reader.known() });
            }
        }
        Done { edits: self.edits, rough, exact }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        buffer::{Buffer, Doing, Selection},
        chance::chance,
    };

    #[test]
    fn colours_come_back_after_a_look_far_away() {
        let rope = Rope::from_str(&"let a = 1;\n".repeat(CHUNK * 3000));
        let mut highlighter = Highlighter::new(Language::by_word("rust"), rope.line_count());
        settled(&mut highlighter, &rope, 0..CHUNK * 20);
        settled(&mut highlighter, &rope, CHUNK * 2500..CHUNK * 2501);
        assert!(highlighter.spans(CHUNK * 5).is_empty(), "they are not kept for the whole file");
        settled(&mut highlighter, &rope, CHUNK * 5..CHUNK * 6);
        assert!(!highlighter.spans(CHUNK * 5).is_empty());
    }

    /// Line by line it comes to the same as from the beginning, whatever is written: remarks and texts over many lines too.
    #[test]
    fn colours_where_one_writes_are_those_of_the_whole() {
        let pieces = ["/*", "*/", "\"", "\n", "\n\n\n", "a", "fn x() {", "}", "// b", "r#\"", "\"#", " ", "1"];
        for seed in 1..=12 {
            let mut dice = chance(seed);
            let mut buffer = Buffer::new(Rope::from_str(&"let a = \"b\"; // c\n/* d */ fn e() {}\n".repeat(90)));
            let mut highlighter = Highlighter::new(Language::by_word("rust"), buffer.rope().line_count());
            let mut at = dice(buffer.rope().len());
            for _ in 0..120 {
                if dice(4) == 0 {
                    at = dice(buffer.rope().len());
                }
                at = buffer.rope().floor_char_boundary(at.min(buffer.rope().len()));
                let (caret, piece) = (Selection::caret(at), pieces[dice(pieces.len())]);
                let gone = if dice(3) == 0 { dice(60) } else { 0 };
                let to = buffer.rope().ceil_char_boundary((at + gone).min(buffer.rope().len()));
                highlighter.edited(&buffer.edit(at..to, piece, caret, caret, Doing::Other));
                at += piece.len();
                let lines = buffer.rope().line_count();
                if dice(3) > 0 {
                    let left = highlighter.settle(buffer.rope(), 0..lines, Duration::from_secs(5)).1;
                    assert!(left.is_none());
                    let text = buffer.rope().to_string();
                    let whole = colour(Language::by_word("rust"), &text);
                    let ours: Vec<LineSpans> = (0..lines).map(|line| highlighter.spans(line).into()).collect();
                    assert!(ours == whole, "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn a_log_shows_what_went_wrong() {
        let line = "2026-12-24T02:00:00.390 ERROR worker 7";
        let spans = &colour(Language::by_word("log"), line)[0];
        let of = |word: &str| {
            let at = line.find(word).unwrap() as u32;
            spans.iter().find(|s| (s.start..s.end).contains(&at)).map(|s| s.token)
        };
        assert_eq!(
            [of("2026"), of("ERROR"), of("worker"), of("7")],
            [Some(Token::Punctuation), Some(Token::Removed), None, Some(Token::Number)]
        );
    }

    fn settled(highlighter: &mut Highlighter, rope: &Rope, lines: Range<usize>) {
        while let Some(job) = highlighter.settle(rope, lines.clone(), Duration::ZERO).1 {
            if job.is_empty() {
                break;
            }
            assert!(highlighter.take(job.run()));
        }
    }

    fn all(rope: &Rope, highlighter: &mut Highlighter) -> Vec<Vec<Span>> {
        let lines = rope.line_count();
        settled(highlighter, rope, 0..lines);
        (0..lines).map(|line| highlighter.spans(line).to_vec()).collect()
    }

    #[test]
    fn rust_has_its_colours() {
        let rust = Language::by_word("rust");
        let lines = colour(rust, "// note\nfn main() { let x = \"s\"; }");
        assert_eq!(lines[0][0].token, Token::Comment);
        let tokens: Vec<Token> = lines[1].iter().map(|s| s.token).collect();
        for wanted in [Token::Keyword, Token::Function, Token::String] {
            assert!(tokens.contains(&wanted), "{wanted:?} in {tokens:?}");
        }
    }

    #[test]
    fn after_any_edit_the_colours_are_those_of_the_new_text() {
        let rust = Language::by_word("rust");
        let mut text = String::new();
        for n in 0..400 {
            text.push_str(&format!("fn f{n}() {{ let a = \"{n}\"; }} // {n}\n"));
        }
        let mut buffer = Buffer::new(Rope::from_str(&text));
        let mut highlighter = Highlighter::new(rust, buffer.rope().line_count());
        all(buffer.rope(), &mut highlighter);
        let place = |rope: &Rope, line: usize| rope.line_range(line).start;
        let edits: [(usize, usize, &str); 6] = [
            (100, 0, "/* "),
            (300, 0, "*/"),
            (50, 900, "\n\n\n"),
            (10, 0, &"let y = 1;\n".repeat(300)),
            (0, 2, ""),
            (200, 5000, "\""),
        ];
        for (line, remove, insert) in edits {
            let start = place(buffer.rope(), line);
            let nowhere = Selection::caret(0);
            let change = buffer.edit(start..start + remove, insert, nowhere, nowhere, Doing::Other);
            highlighter.edited(&change);
            let mut fresh = Highlighter::new(rust, buffer.rope().line_count());
            let (now, wanted) = (all(buffer.rope(), &mut highlighter), all(buffer.rope(), &mut fresh));
            assert!(now == wanted, "after the edit on line {line}");
        }
    }

    #[test]
    fn colours_from_before_an_edit_are_not_kept_where_nobody_looked() {
        let rust = Language::by_word("rust");
        let mut buffer = Buffer::new(Rope::from_str(&"let a = 1;\n".repeat(CHUNK * 40)));
        let mut highlighter = Highlighter::new(rust, buffer.rope().line_count());
        all(buffer.rope(), &mut highlighter);
        let nowhere = Selection::caret(0);
        highlighter.edited(&buffer.edit(0..0, "/* ", nowhere, nowhere, Doing::Other));
        // First far down, then in the middle.
        settled(&mut highlighter, buffer.rope(), CHUNK * 35..CHUNK * 36);
        settled(&mut highlighter, buffer.rope(), CHUNK * 10..CHUNK * 11);
        for line in [CHUNK * 35, CHUNK * 10] {
            let tokens: Vec<Token> = highlighter.spans(line).iter().map(|s| s.token).collect();
            assert_eq!(tokens, [Token::Comment], "line {line}");
        }
    }

    #[test]
    fn any_edits_leave_the_colours_of_the_new_text() {
        const PIECES: [(&str, [&str; 8]); 4] = [
            ("rust", ["fn a() {\n", "/*", "*/", "\"", "}\n", "// x\n", "r#\"\n", "let b = 'c';\n"]),
            (
                "html",
                ["<p>a</p>\n", "<script>\n", "</script>\n", "<!--", "-->\n", "<style>", "</style>", "a { b: c }\n"],
            ),
            ("python", ["def a():\n", "\"\"\"", "'", "# x\n", "    return 1\n", "f\"{", "}\"\n", "\n"]),
            ("yaml", ["a: 1\n", "  b: |\n", "    text\n", "- c\n", "'", "\"", "# x\n", "---\n"]),
        ];
        for seed in 1..60 {
            let mut next = chance(seed);
            let (word, pieces) = PIECES[next(PIECES.len())];
            let language = Language::by_word(word);
            let text: String = (0..300 + next(600)).map(|_| pieces[next(pieces.len())]).collect();
            let mut buffer = Buffer::new(Rope::from_str(&text));
            let mut highlighter = Highlighter::new(language, buffer.rope().line_count());
            all(buffer.rope(), &mut highlighter);
            for _ in 0..8 {
                let length = buffer.rope().len();
                let start = next(length + 1);
                let most = [1, 5, 400, 4000][next(4)];
                let end = (start + next(most)).min(length);
                let new: String = (0..[0, 1, 3, 300][next(4)]).map(|_| pieces[next(pieces.len())]).collect();
                let nowhere = Selection::caret(0);
                let change = buffer.edit(start..end, &new, nowhere, nowhere, Doing::Other);
                highlighter.edited(&change);
                let lines = buffer.rope().line_count();
                let look = next(lines);
                settled(&mut highlighter, buffer.rope(), look..(look + 50).min(lines));
            }
            let mut fresh = Highlighter::new(language, buffer.rope().line_count());
            let (now, wanted) = (all(buffer.rope(), &mut highlighter), all(buffer.rope(), &mut fresh));
            let first = now.iter().zip(&wanted).position(|(a, b)| a != b);
            assert!(now.len() == wanted.len() && first.is_none(), "{word}, seed {seed}: line {first:?}");
        }
    }

    #[test]
    fn long_lines_do_not_hold_up_the_window() {
        let rust = Language::by_word("rust");
        let line = format!("{}\n", "let a = foo(1, \"x\"); ".repeat(270));
        assert!(line.len() < LONG_LINE);
        let text = line.repeat(CHUNK);
        colour(rust, &line);
        let start = Instant::now();
        colour(rust, &text);
        let whole = start.elapsed();
        let rope = Rope::from_str(&text);
        let mut highlighter = Highlighter::new(rust, rope.line_count());
        let start = Instant::now();
        let (parsed, job) = highlighter.settle(&rope, 0..CHUNK, whole / 20);
        // Twice the time there was, and the line that was begun just before it was over.
        assert!(start.elapsed() < whole / 3, "{:?} of {whole:?}", start.elapsed());
        assert!(!parsed && job.is_some_and(|job| !job.is_empty()));
        settled(&mut highlighter, &rope, 0..CHUNK);
        assert!(!highlighter.spans(CHUNK - 1).is_empty());
    }

    #[test]
    fn an_edit_that_changes_nothing_further_down_is_parsed_in_its_chunk_only() {
        let rust = Language::by_word("rust");
        let mut buffer = Buffer::new(Rope::from_str(&"let a = 1;\n".repeat(10_000)));
        let mut highlighter = Highlighter::new(rust, buffer.rope().line_count());
        all(buffer.rope(), &mut highlighter);
        let nowhere = Selection::caret(0);
        let change = buffer.edit(0..0, "let b = 2;", nowhere, nowhere, Doing::Other);
        highlighter.edited(&change);
        assert!(highlighter.settle(buffer.rope(), 0..60, Duration::from_secs(1)).1.is_none());
        assert_eq!(highlighter.chunks.iter().filter(|c| c.stale).count(), 0);
    }

    #[test]
    fn a_place_far_down_is_coloured_at_once() {
        let rust = Language::by_word("rust");
        let rope = Rope::from_str(&"let a = 1; // x\n".repeat(400_000));
        let mut highlighter = Highlighter::new(rust, rope.line_count());
        let job = highlighter.settle(&rope, 390_000..390_050, Duration::ZERO).1.unwrap();
        assert!(highlighter.take(job.run()));
        assert!(!highlighter.spans(390_010).is_empty());
        assert!(highlighter.is_rough(390_010));
    }
}

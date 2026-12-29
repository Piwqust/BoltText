//! The text being edited, with undo, and the steps of the caret over it.
//!
//! Places are counted in bytes and always lie between two letters. Lines end with "\n".

use std::{
    borrow::Cow,
    ops::Range,
    time::{Duration, Instant},
};

use ropey::{LineType, Rope};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::encoding::{Charset, LineEnding};

const LF: LineType = LineType::LF;

/// Typing goes back in pieces: a pause this long begins a new one.
const PAUSE: Duration = Duration::from_millis(900);

/// How far to look for the letters that make up one sign on the screen (an emoji may take 60 bytes).
const SIGN: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Selection {
    pub anchor: usize,
    /// Where the caret is.
    pub head: usize,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: at, head: at }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// What one edit did, for those who keep something about every line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Change {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
    /// The line the edit begins on.
    pub line: usize,
    pub lines_removed: usize,
    pub lines_inserted: usize,
}

impl Change {
    /// Where a place in the text is after the edit. One inside what was removed goes to its end.
    pub fn follow(&self, at: usize) -> usize {
        if at <= self.start {
            at
        } else if at >= self.start + self.removed {
            at - self.removed + self.inserted
        } else {
            self.start + self.inserted
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doing {
    Typing,
    Deleting,
    /// Stands alone in the undo history.
    Other,
}

struct Edit {
    start: usize,
    old: String,
    new: String,
}

struct Step {
    id: u64,
    edits: Vec<Edit>,
    before: Selection,
    after: Selection,
    /// The other carets before and after it, if there were several.
    others: [Vec<Selection>; 2],
    /// How the file was written before and after it, if that has changed with the text.
    written: Option<[(Charset, LineEnding); 2]>,
    doing: Doing,
    at: Instant,
}

/// Several carets at once.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Carets {
    /// The one that stays when there is to be only one.
    pub main: Selection,
    pub others: Vec<Selection>,
}

#[derive(Default)]
pub struct Buffer {
    rope: Rope,
    version: u64,
    undo: Vec<Step>,
    redo: Vec<Step>,
    next_id: u64,
    /// The step the file on the disk stands at.
    saved: u64,
    /// The text that stands there, if it is known and not long. It shares its pieces with the one above.
    on_disk: Option<Rope>,
    /// The next edit begins a step of its own.
    sealed: bool,
}

/// How many lines of the two texts are not alike. None: it was not found out in time.
fn lines_apart(old: &Rope, new: &Rope, within: Duration) -> Option<usize> {
    let lines = |rope: &Rope| rope.lines(LF).map(|line| line.to_string()).collect::<Vec<_>>();
    let (old, new) = (lines(old), lines(new));
    let end = Instant::now() + within;
    let steps = similar::capture_diff_slices_deadline(similar::Algorithm::Myers, &old, &new, Some(end));
    let changed = |step: &similar::DiffOp| match step.tag() {
        similar::DiffTag::Equal => 0,
        _ => step.old_range().len().max(step.new_range().len()),
    };
    // Late, and it is only a guess.
    (Instant::now() < end).then(|| steps.iter().map(changed).sum())
}

/// A text whose lines can be compared while somebody waits for it.
fn short(rope: &Rope) -> Option<Rope> {
    const MOST: usize = 1 << 20;
    (rope.len() <= MOST).then(|| rope.clone())
}

impl Buffer {
    pub fn new(rope: Rope) -> Self {
        Self { on_disk: short(&rope), rope, next_id: 1, ..Self::default() }
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Another text in place of this one, of which nothing was edited yet. It is as it stands on the disk.
    pub fn fill(&mut self, rope: Rope) {
        *self = Self { version: self.version + 1, ..Self::new(rope) };
    }

    /// Grows with every change.
    pub fn version(&self) -> u64 {
        self.version
    }

    fn step(&self) -> u64 {
        self.undo.last().map_or(0, |step| step.id)
    }

    pub fn is_changed(&self) -> bool {
        self.saved != self.step()
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.step();
        self.on_disk = short(&self.rope);
        self.sealed = true;
    }

    /// Nothing on the disk is like this text any more.
    pub fn mark_unsaved(&mut self) {
        self.saved = u64::MAX;
        self.on_disk = None;
    }

    /// How many lines are not as they stand in the file. None: nobody knows, or it would take too long to find out.
    pub fn lines_changed(&self) -> Option<usize> {
        lines_apart(self.on_disk.as_ref()?, &short(&self.rope)?, Duration::from_millis(40))
    }

    pub fn seal(&mut self) {
        self.sealed = true;
    }

    fn put(&mut self, start: usize, old_len: usize, new: &str) -> Change {
        let line = self.rope.byte_to_line_idx(start, LF);
        let lines_removed = if old_len == 0 { 0 } else { self.rope.byte_to_line_idx(start + old_len, LF) - line };
        if old_len > 0 {
            self.rope.remove(start..start + old_len);
        }
        if !new.is_empty() {
            self.rope.insert(start, new);
        }
        self.version += 1;
        let lines_inserted = memchr::memchr_iter(b'\n', new.as_bytes()).count();
        Change { start, removed: old_len, inserted: new.len(), line, lines_removed, lines_inserted }
    }

    /// Puts `text` in place of `range`. `before` and `after` come back with undo and redo.
    pub fn edit(
        &mut self,
        range: Range<usize>,
        text: &str,
        before: Selection,
        after: Selection,
        doing: Doing,
    ) -> Change {
        let old = self.rope.slice(range.clone()).to_string();
        let change = self.put(range.start, old.len(), text);
        self.redo.clear();
        let now = Instant::now();
        let sealed = std::mem::take(&mut self.sealed);
        if let Some(last) = self.undo.last_mut()
            && !sealed
            && last.doing == doing
            && last.after == before
            && now.duration_since(last.at) < PAUSE
            && let Some(edit) = last.edits.last_mut()
        {
            let joined = match doing {
                Doing::Typing => {
                    // A word is taken back together with the space after it.
                    let new_word = edit.new.ends_with(char::is_whitespace) && !text.starts_with(char::is_whitespace);
                    let follows = old.is_empty() && range.start == edit.start + edit.new.len() && !new_word;
                    if follows {
                        edit.new.push_str(text);
                    }
                    follows
                }
                Doing::Deleting if text.is_empty() && edit.new.is_empty() => {
                    if range.end == edit.start {
                        edit.old.insert_str(0, &old);
                        edit.start = range.start;
                        true
                    } else if range.start == edit.start {
                        edit.old.push_str(&old);
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if joined {
                last.after = after;
                last.at = now;
                return change;
            }
        }
        self.keep(vec![Edit { start: range.start, old, new: text.into() }], before, after, doing);
        change
    }

    /// Several edits as one step. The ranges go up and do not overlap.
    pub fn edit_many(&mut self, edits: &[(Range<usize>, String)], before: Selection, after: Selection) -> Vec<Change> {
        let mut done = Vec::with_capacity(edits.len());
        let mut kept = Vec::with_capacity(edits.len());
        for (range, text) in edits.iter().rev() {
            let old = self.rope.slice(range.clone()).to_string();
            done.push(self.put(range.start, old.len(), text));
            kept.push(Edit { start: range.start, old, new: text.clone() });
        }
        if !kept.is_empty() {
            self.redo.clear();
            self.keep(kept, before, after, Doing::Other);
        }
        done
    }

    fn keep(&mut self, edits: Vec<Edit>, before: Selection, after: Selection, doing: Doing) {
        let others = Default::default();
        let written = None;
        self.undo.push(Step { id: self.next_id, edits, before, after, others, written, doing, at: Instant::now() });
        self.next_id += 1;
        self.sealed = false;
    }

    /// How many steps can be taken back.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// Makes one step of the last two: what followed from an edit is taken back together with it.
    pub fn join(&mut self) {
        let Some(last) = self.undo.pop() else { return };
        match self.undo.last_mut() {
            Some(step) => {
                let edits = std::mem::take(&mut step.edits).into_iter().chain(last.edits).collect();
                let [before, _] = std::mem::take(&mut step.others);
                let [_, after] = last.others;
                let written = match (step.written, last.written) {
                    (Some([before, _]), Some([_, after])) => Some([before, after]),
                    (first, second) => first.or(second),
                };
                *step = Step { before: step.before, edits, others: [before, after], written, ..last };
            }
            None => self.undo.push(last),
        }
        self.sealed = true;
    }

    /// Makes one step of all that came after the first `steps`: something was done at several carets, one after another.
    pub fn join_from(&mut self, steps: usize, before: Carets, after: Carets) {
        let mut done = self.undo.split_off(steps.min(self.undo.len()));
        let Some(last) = done.pop() else { return };
        let edits = done.into_iter().flat_map(|step| step.edits).chain(last.edits).collect();
        let others = [before.others, after.others];
        self.undo.push(Step { edits, before: before.main, after: after.main, others, ..last });
        self.sealed = true;
    }

    /// With the last step the file is written another way, too: another program has changed it.
    pub fn write_with_step(&mut self, before: (Charset, LineEnding), after: (Charset, LineEnding)) {
        if let Some(step) = self.undo.last_mut() {
            step.written = Some([before, after]);
        }
    }

    /// How the file is to be written now that a step was taken back (`back`), or done again. Nothing: as before.
    pub fn written(&self, back: bool) -> Option<(Charset, LineEnding)> {
        let step = if back { self.redo.last() } else { self.undo.last() };
        step?.written.map(|written| written[!back as usize])
    }

    /// The other carets that belong to the step that was just taken back (`back`), or done again.
    pub fn others(&self, back: bool) -> Vec<Selection> {
        let step = if back { self.redo.last().map(|s| &s.others[0]) } else { self.undo.last().map(|s| &s.others[1]) };
        step.cloned().unwrap_or_default()
    }

    pub fn undo(&mut self) -> Option<(Selection, Vec<Change>)> {
        let step = self.undo.pop()?;
        let changes = step.edits.iter().rev().map(|e| self.put(e.start, e.new.len(), &e.old)).collect();
        let selection = step.before;
        self.redo.push(step);
        self.sealed = true;
        Some((selection, changes))
    }

    pub fn redo(&mut self) -> Option<(Selection, Vec<Change>)> {
        let step = self.redo.pop()?;
        let changes = step.edits.iter().map(|e| self.put(e.start, e.old.len(), &e.new)).collect();
        let selection = step.after;
        self.undo.push(step);
        self.sealed = true;
        Some((selection, changes))
    }

    pub fn has_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn has_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Reading a rope by lines and by the signs people see.
pub trait Lines {
    fn line_count(&self) -> usize;
    /// The bytes of a line without the "\n".
    fn line_range(&self, line: usize) -> Range<usize>;
    fn line_of(&self, at: usize) -> usize;
    fn line_text(&self, line: usize) -> Cow<'_, str>;
    fn text(&self, range: Range<usize>) -> Cow<'_, str>;
    /// The place one sign to the left or to the right.
    fn before(&self, at: usize) -> usize;
    fn after(&self, at: usize) -> usize;
    /// The beginning of the word to the left, and of the next one to the right.
    fn word_before(&self, at: usize) -> usize;
    fn word_after(&self, at: usize) -> usize;
    /// The word, the spaces or the signs around a place.
    fn word_at(&self, at: usize) -> Range<usize>;
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Sign,
    End,
}

fn class(letter: char) -> Class {
    if letter == '\n' {
        Class::End
    } else if letter.is_whitespace() {
        Class::Space
    } else if letter.is_alphanumeric() || letter == '_' || matches!(letter, '\u{300}'..='\u{36F}') {
        Class::Word
    } else {
        Class::Sign
    }
}

impl Lines for Rope {
    fn line_count(&self) -> usize {
        self.len_lines(LF)
    }

    fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.line_to_byte_idx(line, LF);
        let next =
            if line + 1 < self.line_count() { self.line_to_byte_idx(line + 1, LF) } else { return start..self.len() };
        start..next - 1
    }

    fn line_of(&self, at: usize) -> usize {
        self.byte_to_line_idx(at.min(self.len()), LF)
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.text(self.line_range(line))
    }

    fn text(&self, range: Range<usize>) -> Cow<'_, str> {
        if !range.is_empty() {
            let (chunk, start) = self.chunk(range.start);
            if range.end <= start + chunk.len() {
                return Cow::Borrowed(&chunk[range.start - start..range.end - start]);
            }
        }
        Cow::Owned(self.slice(range).to_string())
    }

    fn before(&self, at: usize) -> usize {
        if at == 0 {
            return 0;
        }
        let from = self.floor_char_boundary(at.saturating_sub(SIGN));
        let text = self.text(from..at);
        at - text.graphemes(true).next_back().map_or(1, str::len)
    }

    fn after(&self, at: usize) -> usize {
        if at >= self.len() {
            return self.len();
        }
        let to = self.ceil_char_boundary((at + SIGN).min(self.len()));
        let text = self.text(at..to);
        at + text.graphemes(true).next().map_or(1, str::len)
    }

    fn word_before(&self, at: usize) -> usize {
        let mut letters = self.chars_at(at);
        let end = at;
        let mut at = at;
        let mut inside = None;
        while let Some(letter) = letters.prev() {
            let class = class(letter);
            match inside {
                None if class == Class::Space => {}
                // The end of the line above, or the beginning of this one after its spaces.
                None if class == Class::End => return if at == end { at - 1 } else { at },
                None => inside = Some(class),
                Some(word) if word != class => break,
                Some(_) => {}
            }
            at -= letter.len_utf8();
        }
        at
    }

    fn word_after(&self, at: usize) -> usize {
        let start = at;
        let mut at = at;
        let mut inside = None;
        for letter in self.chars_at(at) {
            let class = class(letter);
            match inside {
                None if class == Class::End => return at + 1,
                None => inside = Some(class),
                Some(_) if class == Class::Space => inside = Some(Class::Space),
                Some(word) if word != class => break,
                Some(_) => {}
            }
            at += letter.len_utf8();
        }
        at.max(start)
    }

    fn word_at(&self, at: usize) -> Range<usize> {
        let line = self.line_range(self.line_of(at));
        if line.is_empty() {
            return line;
        }
        let ahead = (at < line.end).then(|| class(self.char(at)));
        let behind = (at > line.start).then(|| class(self.char(self.floor_char_boundary(at - 1))));
        // Between a word and something else the word is meant.
        let wanted = match (ahead, behind) {
            (Some(Class::Word), _) | (_, Some(Class::Word)) => Class::Word,
            (Some(class), _) | (None, Some(class)) => class,
            (None, None) => return at..at,
        };
        let (mut start, mut end) = (at, at);
        let mut letters = self.chars_at(at);
        while start > line.start
            && let Some(letter) = letters.prev()
            && class(letter) == wanted
        {
            start -= letter.len_utf8();
        }
        for letter in self.chars_at(at) {
            if end >= line.end || class(letter) != wanted {
                break;
            }
            end += letter.len_utf8();
        }
        start..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chance::chance;

    #[test]
    fn joined_steps_go_back_together() {
        let mut buffer = Buffer::new(Rope::from_str("abc"));
        let at = Selection::caret;
        buffer.edit(1..2, "xy", at(1), at(3), Doing::Other);
        buffer.edit_many(&[(0..1, "1".into()), (3..4, "2".into())], at(3), at(4));
        buffer.join();
        assert_eq!((buffer.rope().to_string(), buffer.steps()), ("1xy2".into(), 1));
        assert_eq!(buffer.undo().unwrap().0, at(1));
        assert_eq!(buffer.rope().to_string(), "abc");
        assert_eq!(buffer.redo().unwrap().0, at(4));
        assert_eq!(buffer.rope().to_string(), "1xy2");
    }

    fn typed(buffer: &mut Buffer, text: &str) {
        for letter in text.chars() {
            let at = buffer.undo.last().map_or(0, |s| s.after.head);
            let after = Selection::caret(at + letter.len_utf8());
            buffer.edit(at..at, letter.encode_utf8(&mut [0; 4]), Selection::caret(at), after, Doing::Typing);
        }
    }

    #[test]
    fn typing_goes_back_word_by_word() {
        let mut buffer = Buffer::new(Rope::new());
        typed(&mut buffer, "один два");
        assert_eq!(buffer.rope().to_string(), "один два");
        buffer.undo();
        assert_eq!(buffer.rope().to_string(), "один ");
        buffer.undo();
        assert_eq!(buffer.rope().to_string(), "");
        assert!(!buffer.is_changed());
        buffer.redo();
        buffer.redo();
        assert_eq!(buffer.rope().to_string(), "один два");
    }

    #[test]
    fn lines_that_are_not_as_in_the_file_are_counted() {
        let count = |old: &str, new: &str| {
            lines_apart(&Rope::from_str(old), &Rope::from_str(new), Duration::from_secs(60)).unwrap()
        };
        assert_eq!(count("a\nb\nc\n", "a\nb\nc\n"), 0);
        // Written at the end, taken out, changed far from each other.
        assert_eq!(count("a\nb\n", "a\nb\nc"), 1);
        assert_eq!(count("a\nb\nc\nd\n", "a\nd\n"), 2);
        assert_eq!(count("a\nb\nc\nd\ne\n", "A\nb\nc\nd\nE\n"), 2);

        let mut buffer = Buffer::new(Rope::from_str("a\n"));
        assert!(buffer.on_disk.is_some());
        // Nobody knows what the file has, or the text is too long to wait for.
        buffer.mark_unsaved();
        assert_eq!(buffer.lines_changed(), None);
        buffer.mark_saved();
        assert!(buffer.on_disk.is_some());
        assert!(Buffer::new(Rope::from_str(&"line\n".repeat(400_000))).on_disk.is_none());
    }

    #[test]
    fn the_file_is_unchanged_again_after_going_back_to_what_was_saved() {
        let mut buffer = Buffer::new(Rope::new());
        typed(&mut buffer, "ab");
        buffer.mark_saved();
        assert!(!buffer.is_changed());
        typed(&mut buffer, "c");
        assert!(buffer.is_changed());
        buffer.undo();
        assert_eq!(buffer.rope().to_string(), "ab");
        assert!(!buffer.is_changed());
    }

    #[test]
    fn many_edits_are_one_step() {
        let mut buffer = Buffer::new(Rope::from_str("a-b-c"));
        let edits = [(1..2, "\n".to_string()), (3..4, "==".to_string())];
        let changes = buffer.edit_many(&edits, Selection::caret(0), Selection::caret(0));
        assert_eq!(buffer.rope().to_string(), "a\nb==c");
        assert_eq!(
            changes[1],
            Change { start: 1, removed: 1, inserted: 1, line: 0, lines_removed: 0, lines_inserted: 1 }
        );
        buffer.undo();
        assert_eq!(buffer.rope().to_string(), "a-b-c");
        buffer.redo();
        assert_eq!(buffer.rope().to_string(), "a\nb==c");
    }

    #[test]
    fn what_was_done_at_several_carets_is_one_step() {
        let mut buffer = Buffer::new(Rope::from_str("a b"));
        let at = Selection::caret;
        buffer.edit(0..0, "x", at(0), at(1), Doing::Typing);
        buffer.seal();
        buffer.edit(1..1, "-", at(1), at(2), Doing::Typing);
        buffer.edit(4..4, "-", at(4), at(5), Doing::Typing);
        let (before, after) =
            (Carets { main: at(3), others: vec![at(1)] }, Carets { main: at(5), others: vec![at(2)] });
        buffer.join_from(1, before.clone(), after.clone());
        assert_eq!((buffer.rope().to_string(), buffer.steps()), ("x-a -b".into(), 2));
        assert_eq!(buffer.undo().unwrap().0, before.main);
        assert_eq!((buffer.rope().to_string(), buffer.others(true)), ("xa b".into(), before.others));
        assert_eq!(buffer.redo().unwrap().0, after.main);
        assert_eq!((buffer.rope().to_string(), buffer.others(false)), ("x-a -b".into(), after.others));
        buffer.undo();
        buffer.undo();
        assert_eq!((buffer.rope().to_string(), buffer.others(true)), ("a b".into(), vec![]));
    }

    #[test]
    fn any_edits_go_back_and_come_again() {
        const PIECES: [&str; 10] = ["a", "слово", " ", "\n", "\r\n", "\r", "😄", "e\u{301}", "\n\nabc", "👨‍👩‍👧"];
        for seed in 1..1500 {
            let mut next = chance(seed);
            let first: String = (0..next(30)).map(|_| PIECES[next(PIECES.len())]).collect();
            let mut buffer = Buffer::new(Rope::from_str(&first));
            // The same text, edited in the simplest way.
            let mut plain = first.clone();
            let mut on_disk = first.clone();
            let mut caret = Selection::caret(0);
            let begun = caret;
            for _ in 0..next(60) {
                let places: Vec<usize> = (0..=plain.len()).filter(|at| plain.is_char_boundary(*at)).collect();
                let mut place = |around: usize| {
                    let near = places.partition_point(|at| *at < around);
                    if next(3) == 0 {
                        places[next(places.len())]
                    } else {
                        places[(near + next(4)).min(places.len() - 1)]
                    }
                };
                let (a, b) = (place(caret.head), place(caret.head));
                let range = a.min(b)..a.max(b);
                let mut apply = |change: Change, text: &str| {
                    let old = &plain[change.start..change.start + change.removed];
                    assert_eq!(change.line, plain[..change.start].matches('\n').count());
                    assert_eq!(change.lines_removed, old.matches('\n').count());
                    assert_eq!((change.inserted, change.lines_inserted), (text.len(), text.matches('\n').count()));
                    plain.replace_range(change.start..change.start + change.removed, text);
                };
                match next(12) {
                    0..=4 => {
                        let text = PIECES[next(PIECES.len())];
                        let after = Selection::caret(caret.head + text.len());
                        apply(buffer.edit(caret.head..caret.head, text, caret, after, Doing::Typing), text);
                        caret = after;
                    }
                    5 | 6 => {
                        let after = Selection::caret(range.start);
                        apply(buffer.edit(range, "", caret, after, Doing::Deleting), "");
                        caret = after;
                    }
                    7 => {
                        let text = PIECES[next(PIECES.len())].repeat(next(3));
                        let after = Selection { anchor: range.start, head: range.start + text.len() };
                        apply(buffer.edit(range, &text, caret, after, Doing::Other), &text);
                        caret = after;
                    }
                    8 => {
                        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
                        for pair in places.chunks(5).filter(|pair| pair.len() > 1) {
                            edits.push((pair[0]..pair[next(2)], PIECES[next(PIECES.len())].into()));
                        }
                        let texts: Vec<String> = edits.iter().rev().map(|e| e.1.clone()).collect();
                        let after = Selection::caret(0);
                        let changes = buffer.edit_many(&edits, caret, after);
                        changes.into_iter().zip(&texts).for_each(|(change, text)| apply(change, text));
                        if !edits.is_empty() {
                            caret = after;
                        }
                    }
                    9 => buffer.join(),
                    10 => {
                        buffer.mark_saved();
                        on_disk = plain.clone();
                    }
                    _ => {
                        let went = if next(3) == 0 { buffer.redo() } else { buffer.undo() };
                        if let Some((selection, _)) = went {
                            caret = selection;
                            plain = buffer.rope().to_string();
                        }
                    }
                }
                assert_eq!(buffer.rope().to_string(), plain, "seed {seed}");
                assert!(buffer.is_changed() || plain == on_disk, "seed {seed}: it says that the file is the same");
                assert!(plain.is_char_boundary(caret.head) && plain.is_char_boundary(caret.anchor), "seed {seed}");
            }
            let last = caret;
            let mut steps = 0;
            while let Some((selection, _)) = buffer.undo() {
                caret = selection;
                steps += 1;
            }
            assert_eq!(buffer.rope().to_string(), first, "seed {seed}: all the way back");
            assert!(steps == 0 || caret == begun, "seed {seed}");
            for _ in 0..steps {
                caret = buffer.redo().expect("as many as went back").0;
            }
            assert_eq!(buffer.rope().to_string(), plain, "seed {seed}: and here again");
            assert!(steps == 0 || caret == last, "seed {seed}");
        }
    }

    #[test]
    fn lines_and_signs() {
        let rope = Rope::from_str("one\n\n👨‍👩‍👧é\n");
        assert_eq!(rope.line_count(), 4);
        assert_eq!(rope.line_range(1), 4..4);
        assert_eq!(rope.line_text(2), "👨‍👩‍👧é");
        let family = rope.after(5);
        assert_eq!(family, 5 + "👨‍👩‍👧".len());
        assert_eq!(rope.before(family), 5);
        assert_eq!(rope.after(3), 4);
        assert_eq!(rope.before(4), 3);
    }

    #[test]
    fn steps_over_words() {
        let rope = Rope::from_str("let мир = f(x);\nnext");
        let mut stops = vec![0];
        while *stops.last().unwrap() < rope.len() {
            stops.push(rope.word_after(*stops.last().unwrap()));
        }
        let words: Vec<_> = stops.windows(2).map(|w| rope.text(w[0]..w[1]).into_owned()).collect();
        assert_eq!(words, ["let ", "мир ", "= ", "f", "(", "x", ");", "\n", "next"]);
        assert_eq!(rope.word_before(rope.len()), rope.len() - 4);
        assert_eq!(rope.word_before(4), 0);
        assert_eq!(rope.text(rope.word_at(6)), "мир");
    }

    #[test]
    fn a_place_follows_an_edit() {
        let change = Change { start: 10, removed: 5, inserted: 2, line: 0, lines_removed: 0, lines_inserted: 0 };
        assert_eq!([5, 10, 12, 15, 20].map(|at| change.follow(at)), [5, 10, 12, 12, 17]);
    }
}

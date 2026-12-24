//! What every line of a Markdown text is, and where the marks in it are.
//!
//! The editor shows the source itself, dressed up: it hides the marks, sets headings larger, lays tables
//! out in columns. For that it asks here about one line at a time.

mod blocks;
mod parse;

use std::ops::Range;

pub use blocks::{Block, BlockKind, List, ListKind, offset};

pub(crate) use parse::options as parse_options;
pub use parse::parse;

use ropey::Rope;

use crate::buffer::{Change, Lines as _};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// The line with the opening ``` or ---.
    Open,
    Body,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Head,
    /// `| --- | :-: |`
    Rule,
    /// Counted from zero.
    Body(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineKind {
    Blank,
    Text,
    Heading(u8),
    /// `===` or `---` under a heading.
    Underline(u8),
    Code {
        code: u32,
        part: Part,
    },
    Table {
        table: u32,
        row: Row,
    },
    Rule,
    Html,
    /// YAML at the very beginning.
    Meta(Part),
    Math(Part),
    /// `[!NOTE]`
    AlertTitle,
    /// `[name]: address`, which is not shown in the finished text.
    Define,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

/// The beginning of a list item. Places are counted from the beginning of the line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub marker: (u32, u32),
    pub number: Option<u64>,
    /// `[ ]` or `[x]`: where it is and whether it is done.
    pub task: Option<(u32, bool)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Line {
    pub kind: LineKind,
    pub quote: u8,
    pub alert: Option<Alert>,
    /// How many lists it stands in.
    pub lists: u8,
    pub item: Option<Item>,
    /// Where the quote signs, the indent and the list marker end, from the beginning of the line.
    pub prefix: u32,
    /// Where the text begins: after the `#` of a heading, otherwise the same as `prefix`.
    pub body: u32,
    inlines: (u32, u32),
    /// Edited since the text was parsed.
    touched: bool,
}

impl Line {
    pub(crate) const fn new(kind: LineKind) -> Self {
        Self { kind, quote: 0, alert: None, lists: 0, item: None, prefix: 0, body: 0, inlines: (0, 0), touched: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InlineKind {
    Strong,
    Emphasis,
    Strike,
    Code,
    /// The number of its address in [`Doc::urls`].
    Link(u32),
    Image(u32),
    /// An address in the text without any marks.
    Url(u32),
    Math,
    Html,
    Footnote,
    /// `:smile:` and what it stands for.
    Emoji(&'static str),
    /// `\*`
    Escape,
}

/// A marked piece of one line. Places are counted from the beginning of the text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inline {
    pub kind: InlineKind,
    pub range: Range<usize>,
    /// All of it, if it goes on over several lines.
    pub full: Range<usize>,
    /// How many bytes at its beginning and end are marks.
    pub open: usize,
    pub close: usize,
}

impl Inline {
    pub fn inside(&self) -> Range<usize> {
        let start = (self.range.start + self.open).min(self.range.end);
        start..(self.range.end - self.close.min(self.range.len())).max(start)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Heading {
    pub line: usize,
    pub level: u8,
    pub title: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Table {
    pub lines: Range<usize>,
    pub aligns: Vec<Align>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code {
    pub lines: Range<usize>,
    pub fenced: bool,
    pub closed: bool,
    /// The first word after ```.
    pub language: String,
}

impl Code {
    /// The lines of the code itself.
    pub fn body(&self) -> Range<usize> {
        let start = self.lines.start + self.fenced as usize;
        start..(self.lines.end - (self.fenced && self.closed) as usize).max(start)
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Doc {
    pub lines: Vec<Line>,
    pub inlines: Vec<Inline>,
    pub urls: Vec<String>,
    pub headings: Vec<Heading>,
    pub tables: Vec<Table>,
    pub codes: Vec<Code>,
    /// In the order they begin.
    pub blocks: Vec<Block>,
}

impl Doc {
    pub fn line(&self, line: usize) -> Line {
        self.lines.get(line).copied().unwrap_or(Line::new(LineKind::Text))
    }

    pub fn inlines(&self, line: usize) -> &[Inline] {
        let Some(line) = self.lines.get(line) else { return &[] };
        &self.inlines[line.inlines.0 as usize..line.inlines.1 as usize]
    }

    /// The heading a line stands under.
    pub fn heading_of(&self, line: usize) -> Option<usize> {
        self.headings.partition_point(|h| h.line <= line).checked_sub(1)
    }

    /// Keeps the picture together after some edits until the text is parsed anew: what stands below moves
    /// along, and the lines that were touched keep only what still fits the new text, which is `rope`.
    pub fn shift(&mut self, changes: &[Change], rope: &Rope) {
        changes.iter().for_each(|change| self.move_along(change));
        for number in 0..self.lines.len().min(rope.line_count()) {
            if self.lines[number].touched {
                self.fit(number, rope);
            }
        }
    }

    fn move_along(&mut self, change: &Change) {
        let first = change.line.min(self.lines.len().saturating_sub(1));
        let end = (first + 1 + change.lines_removed).min(self.lines.len());
        let Some(old) = self.lines.get_mut(first) else { return };
        old.touched = true;
        let kind = match old.kind {
            LineKind::Code { code, .. } => LineKind::Code { code, part: Part::Body },
            LineKind::Math(_) => LineKind::Math(Part::Body),
            LineKind::Html => LineKind::Html,
            _ => LineKind::Text,
        };
        let new = Line { quote: old.quote, alert: old.alert, lists: old.lists, touched: true, ..Line::new(kind) };
        self.lines.splice((first + 1).min(end)..end, std::iter::repeat_n(new, change.lines_inserted));
        let (from, to) = (change.start, change.start + change.removed);
        for inline in self.inlines.iter_mut().filter(|i| i.full.end >= from) {
            // An edit in the marks themselves: they may be marks no more.
            let inside = inline.inside();
            let hurt =
                |marks: Range<usize>| from < marks.end && to > marks.start || (marks.start < from && from < marks.end);
            if hurt(inline.range.start..inside.start) || hurt(inside.end..inline.range.end) {
                (inline.open, inline.close) = (0, 0);
            }
            // What is written right before the first mark stands outside.
            let begin = |at: usize| if at >= to { at - change.removed + change.inserted } else { change.follow(at) };
            inline.range = begin(inline.range.start)..change.follow(inline.range.end).max(begin(inline.range.start));
            inline.full = begin(inline.full.start)..change.follow(inline.full.end).max(begin(inline.full.start));
            if inline.open + inline.close > inline.range.len() {
                (inline.open, inline.close) = (0, 0);
            }
        }
        let below = |line: usize| {
            if line > first { (line + change.lines_inserted).saturating_sub(change.lines_removed) } else { line }
        };
        self.headings.iter_mut().for_each(|h| h.line = below(h.line));
        let codes = self.codes.iter_mut().map(|c| &mut c.lines).chain(self.blocks.iter_mut().map(|b| &mut b.lines));
        for lines in self.tables.iter_mut().map(|t| &mut t.lines).chain(codes) {
            *lines = below(lines.start)..below(lines.end).max(below(lines.start));
        }
    }

    /// Takes away from a line that was edited whatever points outside of its text or into a letter.
    fn fit(&mut self, number: usize, rope: &Rope) {
        let range = rope.line_range(number);
        let text = rope.line_text(number);
        let line = &mut self.lines[number];
        let place = |at: u32| text.floor_char_boundary(at as usize) as u32;
        let (prefix, body) = (place(line.prefix), place(line.body));
        if (prefix, body) != (line.prefix, line.body) {
            line.item = None;
        }
        (line.prefix, line.body) = (prefix, body.max(prefix));
        let marker = |i: &Item| {
            let marker = text.get(i.marker.0 as usize..i.marker.1 as usize);
            let task = i.task.is_none_or(|(at, _)| text.get(at as usize..at as usize + 3).is_some());
            i.marker.1 <= prefix && task && marker.is_some_and(|m| m.ends_with(['-', '*', '+', '.', ')']))
        };
        line.item = line.item.filter(marker);
        match line.kind {
            LineKind::Blank if !text.trim().is_empty() => line.kind = LineKind::Text,
            LineKind::Text | LineKind::Heading(_) if text.trim().is_empty() => line.kind = LineKind::Blank,
            _ => {}
        }
        for inline in &mut self.inlines[line.inlines.0 as usize..line.inlines.1 as usize] {
            let start = inline.range.start.clamp(range.start, range.end);
            let cut = start..inline.range.end.clamp(start, range.end);
            if cut != inline.range {
                (inline.range, inline.open, inline.close) = (cut, 0, 0);
            }
        }
    }
}

/// The parts of a table's line between its bars, from the beginning of the line. `\|` is no bar.
pub fn cells(line: &str, prefix: usize) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let end = line.trim_end().len();
    let mut start = prefix.min(end);
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    if bytes.get(start) == Some(&b'|') {
        start += 1;
    }
    let mut cells = Vec::new();
    let mut at = start;
    while at < end {
        match bytes[at] {
            b'\\' => at += 1,
            b'|' => {
                cells.push(start..at);
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    if start < end {
        cells.push(start..end);
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::{Buffer, Doing, Selection};

    fn kinds(text: &str) -> Vec<LineKind> {
        parse(text).lines.iter().map(|l| l.kind).collect()
    }

    /// The marked pieces of a line: what stands inside the marks.
    fn insides(text: &str, line: usize) -> Vec<(InlineKind, String)> {
        let doc = parse(text);
        doc.inlines(line).iter().map(|i| (i.kind, text[i.inside()].to_string())).collect()
    }

    #[test]
    fn lines_are_told_apart() {
        use LineKind::*;
        let text = "# Title\n\ntext\nmore\n\n---\n\nUnder\n=====\n\n```rust\nfn a() {}\n```\n\n    indented\n\n<div>\n\n[a]: http://a.b\n";
        let code = |code, part| Code { code, part };
        assert_eq!(
            kinds(text),
            [
                Heading(1),
                Blank,
                Text,
                Text,
                Blank,
                Rule,
                Blank,
                Heading(1),
                Underline(1),
                Blank,
                code(0, Part::Open),
                code(0, Part::Body),
                code(0, Part::Close),
                Blank,
                code(1, Part::Body),
                Blank,
                Html,
                Blank,
                Define,
                Blank
            ]
        );
        assert_eq!(parse(text).codes[0].body(), 11..12);
        assert_eq!(parse("---\na: 1\n---\n# b").lines[1].kind, Meta(Part::Body));
        assert_eq!(kinds("```\nopen\n"), [code(0, Part::Open), code(0, Part::Body), code(0, Part::Body)]);
    }

    #[test]
    fn marks_inside_a_line() {
        use InlineKind::*;
        let of = |text: &str| insides(text, 0);
        assert_eq!(
            of("a **b** *c* ~~d~~ `e`"),
            [(Strong, "b".into()), (Emphasis, "c".into()), (Strike, "d".into()), (Code, "e".into())]
        );
        assert_eq!(of("***both***"), [(Emphasis, "**both**".into()), (Strong, "both".into())]);
        assert_eq!(
            of("[text *x*](http://a.b) ![alt](c.png)"),
            [(Link(0), "text *x*".into()), (Emphasis, "x".into()), (Image(1), "alt".into())]
        );
        assert_eq!(
            of("see https://a.b/c_d_e?f=(1). <http://x.y>"),
            [(Url(0), "https://a.b/c_d_e?f=(1)".into()), (Link(1), "http://x.y".into())]
        );
        assert_eq!(
            of(r"\* $x^2$ :smile:"),
            [(Escape, "*".into()), (Math, "x^2".into()), (Emoji("😄"), ":smile:".into())]
        );
        assert_eq!(of("``a ` b``"), [(Code, "a ` b".into())]);
    }

    #[test]
    fn a_mark_over_two_lines_is_in_both() {
        let text = "> **one\n> two** x";
        let doc = parse(text);
        let piece = |line: usize| {
            let i = &doc.inlines(line)[0];
            (text[i.range.clone()].to_string(), text[i.inside()].to_string(), i.full.clone())
        };
        assert_eq!(piece(0), ("**one".into(), "one".into(), 2..15));
        assert_eq!(piece(1), ("two**".into(), "two".into(), 2..15));
        assert_eq!((doc.lines[1].quote, doc.lines[1].prefix), (1, 2));
    }

    #[test]
    fn lists_quotes_and_tasks() {
        let text = "- [x] done\n- [ ] open\n  more\n  1. deep\n\n> - in a quote\n> > twice\n";
        let doc = parse(text);
        let line = |n: usize| doc.lines[n];
        assert_eq!(line(0).item, Some(Item { marker: (0, 1), number: None, task: Some((2, true)) }));
        assert_eq!((line(0).prefix, line(0).lists), (6, 1));
        assert_eq!((line(2).prefix, line(2).lists, line(2).item), (2, 1, None));
        assert_eq!((line(3).lists, line(3).item.unwrap().number, line(3).prefix), (2, Some(1), 5));
        assert_eq!((line(5).quote, line(5).lists, line(5).prefix), (1, 1, 4));
        assert_eq!((line(6).quote, line(6).prefix), (2, 4));
    }

    #[test]
    fn code_in_a_list_keeps_its_own_indent() {
        let text = "- a\n\n  ```py\n  if x:\n      y\n  ```\n";
        let doc = parse(text);
        assert_eq!(doc.lines[4].prefix, 2);
        assert_eq!(doc.codes[0].language, "py");
    }

    #[test]
    fn tables() {
        let text = "| a | b |\n|:-:|--:|\n| 1 | x \\| y |\n| 2 |\n\nafter";
        let doc = parse(text);
        assert_eq!(doc.tables[0], Table { lines: 0..4, aligns: vec![Align::Center, Align::Right] });
        assert_eq!(doc.lines[1].kind, LineKind::Table { table: 0, row: Row::Rule });
        assert_eq!(doc.lines[3].kind, LineKind::Table { table: 0, row: Row::Body(1) });
        let line = "| 1 | x \\| y |";
        let cells: Vec<&str> = cells(line, 0).into_iter().map(|c| &line[c]).collect();
        assert_eq!(cells, [" 1 ", " x \\| y "]);
    }

    #[test]
    fn alerts_and_outline() {
        let doc = parse("> [!WARNING]\n> careful\n\n# One `two`\n\n## Three\ntext");
        assert_eq!((doc.lines[0].kind, doc.lines[1].alert), (LineKind::AlertTitle, Some(Alert::Warning)));
        let outline: Vec<_> = doc.headings.iter().map(|h| (h.line, h.level, h.title.as_str())).collect();
        assert_eq!(outline, [(3, 1, "One two"), (5, 2, "Three")]);
        assert_eq!(doc.heading_of(6), Some(1));
        assert_eq!(doc.heading_of(1), None);
    }

    #[test]
    fn nothing_breaks_on_any_beginning_of_a_text() {
        // Every state a text goes through while it is typed.
        let text = "---\nt: 1\n---\n# **Заголовок** `x`\n> - [ ] a ~~b~~ [c](d \"e\")\n>   ```js\n>   1\n>   ```\n\n|a|b|\n|-|-|\n|`1`|2|\n\n$$\nx\n$$\n[^1] ![i](j) :tada: \\_ www.a.ru\n\n[^1]: note\n* * *\n";
        for end in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
            let part = &text[..end];
            check(&parse(part), part);
        }
    }

    /// Every place a line speaks of is in the line and between two letters.
    fn check(doc: &Doc, text: &str) {
        assert_eq!(doc.lines.len(), text.split('\n').count(), "{text:?}");
        let mut start = 0;
        for (n, line) in text.split('\n').enumerate() {
            let info = doc.line(n);
            assert!(info.prefix <= info.body && info.body as usize <= line.len(), "{text:?} line {n}: {info:?}");
            assert!(line.is_char_boundary(info.prefix as usize) && line.is_char_boundary(info.body as usize));
            assert!(info.item.is_none_or(|i| line.get(i.marker.0 as usize..i.marker.1 as usize).is_some()));
            assert!(
                info.item.and_then(|i| i.task).is_none_or(|(at, _)| line.get(at as usize..at as usize + 3).is_some())
            );
            for inline in doc.inlines(n) {
                let inside = inline.inside();
                assert!(
                    text.is_char_boundary(inside.start) && text.is_char_boundary(inside.end),
                    "{text:?}: {inline:?}"
                );
                assert!(start <= inline.range.start && inline.range.end <= start + line.len(), "{text:?}: {inline:?}");
                assert!(text.get(inline.range.clone()).is_some());
            }
            start += line.len() + 1;
        }
    }

    #[test]
    fn a_shifted_text_still_fits_together() {
        let text = "# **я** a\n\n- [ ] **жир** `к` [x](y)\n  - 😄 :tada:\n\n> цитата *два\nряда*\n\n```rust\nкод\n```\n|a|б|\n|-|-|\n|`1`|2|\n";
        let news = ["", "ж", "\n", "\n\nя\n", "**", "😄"];
        let whole = parse(text);
        let places: Vec<usize> = (0..=text.len()).filter(|i| text.is_char_boundary(*i)).collect();
        for (n, from) in places.iter().enumerate() {
            for to in places[n..].iter().take(14) {
                for new in news {
                    let mut buffer = Buffer::new(Rope::from_str(text));
                    let mut doc = whole.clone();
                    let change = buffer.edit(*from..*to, new, Selection::caret(0), Selection::caret(0), Doing::Other);
                    doc.shift(&[change], buffer.rope());
                    check(&doc, &buffer.rope().to_string());
                }
            }
        }
        // Several at once, as when every place that was found is replaced.
        let mut buffer = Buffer::new(Rope::from_str(text));
        let edits: Vec<_> = text.match_indices('\n').map(|(at, _)| (at..at + 1, "\nя\n".to_string())).collect();
        let mut doc = whole;
        let changes = buffer.edit_many(&edits, Selection::caret(0), Selection::caret(0));
        doc.shift(&changes, buffer.rope());
        check(&doc, &buffer.rope().to_string());
    }
}

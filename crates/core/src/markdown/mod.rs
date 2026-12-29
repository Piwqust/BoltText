//! What every line of a Markdown text is, and where the marks in it are.
//!
//! The editor shows the source itself, dressed up: it hides the marks, sets headings larger, lays tables
//! out in columns. For that it asks here about one line at a time.

mod blocks;
mod own;
mod parse;
mod tags;
mod tasks;
mod words;

use std::ops::Range;

pub use blocks::{Block, BlockKind, List, ListKind, offset};

pub(crate) use own::{doubled, formulas, front, undoubled};
pub(crate) use parse::{address_end, options as parse_options};
pub use parse::{parse, parse_with};
pub use tasks::Tasks;

use ropey::Rope;

use crate::buffer::{Change, Lines as _};

/// What is read besides CommonMark and the tables, tasks and strikes of GitHub.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Syntax {
    /// `H~2~O`, `x^2^`
    pub sub_sup: bool,
    /// `==marker==`
    pub highlight: bool,
    pub footnotes: bool,
    pub math: bool,
    pub alerts: bool,
    /// Tags do what they say. Otherwise they are text like any other.
    pub html: bool,
    /// `[[Note]]`, `[[Note|words]]`
    pub wiki: bool,
}

impl Default for Syntax {
    fn default() -> Self {
        Self { sub_sup: false, highlight: true, footnotes: true, math: true, alerts: true, html: true, wiki: true }
    }
}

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
    /// See [`Doc::pages`].
    Html,
    /// YAML, TOML or JSON at the very beginning.
    Meta(Part),
    /// Between two `$$`, and those themselves.
    Math(Part),
    /// `[TOC]`
    Toc,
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
    /// Between `<div align="center">` and `</div>`.
    pub align: Align,
    inlines: (u32, u32),
    /// Edited since the text was parsed.
    touched: bool,
}

impl Line {
    pub(crate) const fn new(kind: LineKind) -> Self {
        Self {
            kind,
            quote: 0,
            alert: None,
            lists: 0,
            item: None,
            prefix: 0,
            body: 0,
            align: Align::Left,
            inlines: (0, 0),
            touched: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InlineKind {
    Strong,
    Emphasis,
    Strike,
    Code,
    /// The number of its address in [`Doc::urls`]. That of `[[Note]]` keeps its brackets, see [`crate::links::call`].
    Link(u32),
    Image(u32),
    /// An address in the text without any marks.
    Url(u32),
    Math,
    /// A comment, or a tag that is not one of ours.
    Html,
    /// `[^name]` in the text: the number of the note in [`Doc::notes`].
    Footnote(u32),
    /// `[^name]:` before the note itself.
    Note(u32),
    /// `^a^` or `<sup>`
    Super,
    Sub,
    /// `==a==` or `<mark>`
    Highlight,
    Underline,
    /// `<kbd>`
    Key,
    Small,
    /// Colours of `<span style="…">`: red, green, blue and how much of it.
    Span {
        ink: Option<[u8; 4]>,
        ground: Option<[u8; 4]>,
    },
    /// Tags that change nothing in the look, such as `<a name="…">`.
    Plain,
    /// `<br>`
    Break,
    /// `<img>`: its number in [`Doc::pictures`].
    Picture(u32),
    /// `&copy;`
    Char(char),
    /// The `##` after the title of a heading.
    Closing,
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// What `<img>` says besides its address.
#[derive(Clone, PartialEq, Debug)]
pub struct Picture {
    /// The number of its address in [`Doc::urls`].
    pub url: u32,
    pub alt: String,
    /// In points; a share of the page is negative, `50%` is -0.5.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub align: Option<Align>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    /// In small letters.
    pub name: String,
    /// In the order the notes are called in the text, from one. Zero: nothing calls it.
    pub number: u32,
    /// The line it is written in.
    pub line: Option<usize>,
}

/// A paragraph of an HTML block.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Paragraph {
    /// Counted from the beginning of the text.
    pub range: Range<usize>,
    pub align: Align,
    /// Of `<h1>`; zero for plain text.
    pub level: u8,
}

/// A block of HTML.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    pub lines: Range<usize>,
    /// All of it can be shown as it is meant. Otherwise it stays as it is written.
    pub known: bool,
    pub comment: bool,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MetaForm {
    Yaml,
    Toml,
    /// Between `;;;`, or an object with its own brackets.
    Json,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Meta {
    pub lines: Range<usize>,
    pub form: MetaForm,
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
        // After an edit there may be less left than the fences alone, until the text is read anew.
        let start = (self.lines.start + self.fenced as usize).min(self.lines.end);
        start..self.lines.end.saturating_sub((self.fenced && self.closed) as usize).max(start)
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
    pub meta: Option<Meta>,
    /// The lines of every formula that is a block, with its `$$`.
    pub maths: Vec<Range<usize>>,
    pub pages: Vec<Page>,
    pub pictures: Vec<Picture>,
    pub notes: Vec<Note>,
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

    /// The marked pieces of several lines together.
    pub fn inlines_of(&self, lines: Range<usize>) -> &[Inline] {
        match self.lines.get(lines.start..lines.end.min(self.lines.len())) {
            Some([]) | None => &[],
            Some(lines) => &self.inlines[lines[0].inlines.0 as usize..lines[lines.len() - 1].inlines.1 as usize],
        }
    }

    /// The number of the formula a line belongs to.
    pub fn math_of(&self, line: usize) -> Option<usize> {
        let at = self.maths.partition_point(|m| m.end <= line);
        self.maths.get(at).filter(|m| m.contains(&line)).map(|_| at)
    }

    /// The number of the HTML block a line belongs to.
    pub fn page_of(&self, line: usize) -> Option<usize> {
        let at = self.pages.partition_point(|p| p.lines.end <= line);
        self.pages.get(at).filter(|p| p.lines.contains(&line)).map(|_| at)
    }

    /// The lines of the block of several lines that a line belongs to: code, a formula, HTML, a table.
    pub fn block_of(&self, line: usize) -> Option<Range<usize>> {
        match self.line(line).kind {
            LineKind::Code { code, .. } => self.codes.get(code as usize).map(|c| c.lines.clone()),
            LineKind::Table { table, .. } => self.tables.get(table as usize).map(|t| t.lines.clone()),
            LineKind::Meta(_) => self.meta.as_ref().map(|m| m.lines.clone()),
            LineKind::Math(_) => self.math_of(line).map(|m| self.maths[m].clone()),
            LineKind::Html => self.page_of(line).map(|p| self.pages[p].lines.clone()),
            _ => None,
        }
        .filter(|lines| lines.contains(&line))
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
        let new = Line {
            quote: old.quote,
            alert: old.alert,
            lists: old.lists,
            align: old.align,
            touched: true,
            // None of their own, and in their place among those of the others.
            inlines: (old.inlines.1, old.inlines.1),
            ..Line::new(kind)
        };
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
        let last = first + change.lines_removed;
        let moved = |line: usize| line - change.lines_removed + change.lines_inserted;
        // A line that is gone became one with what was written.
        let below = |line: usize| match line {
            _ if line > last => moved(line),
            _ if line > first => first + change.lines_inserted,
            _ => line,
        };
        // Between two lines: what was among the lines that are gone is behind what was written.
        let edge = |line: usize| if line > first { moved(line.max(last + 1)) } else { line };
        self.headings.iter_mut().for_each(|h| h.line = below(h.line));
        self.notes.iter_mut().filter_map(|n| n.line.as_mut()).for_each(|line| *line = below(*line));
        for page in &mut self.pages {
            // What is written in a block of HTML shows it as it is written.
            if page.lines.start <= last && first < page.lines.end {
                page.known = false;
                page.paragraphs.clear();
            }
            for part in page.paragraphs.iter_mut().filter(|p| p.range.start >= to) {
                part.range = part.range.start - change.removed + change.inserted
                    ..part.range.end - change.removed + change.inserted;
            }
        }
        let tables = self.tables.iter_mut().map(|t| &mut t.lines);
        let codes = self.codes.iter_mut().map(|c| &mut c.lines);
        let pages = self.pages.iter_mut().map(|p| &mut p.lines);
        let meta = self.meta.iter_mut().map(|m| &mut m.lines);
        let blocks = self.blocks.iter_mut().map(|b| &mut b.lines);
        for lines in tables.chain(codes).chain(pages).chain(meta).chain(blocks).chain(self.maths.iter_mut()) {
            *lines = edge(lines.start)..edge(lines.end);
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
    use crate::{
        buffer::{Buffer, Doing, Selection},
        chance::chance,
    };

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
        assert_eq!(of("&copy; 2026"), [(Char('©'), "&copy;".into())]);
        assert_eq!(of("one\\\ntwo"), [(Plain, "".into())]);
        assert_eq!(of("``a ` b``"), [(Code, "a ` b".into())]);
    }

    #[test]
    fn notes_are_called_by_their_names() {
        use InlineKind::*;
        let of = |text: &str| {
            let doc = parse(text);
            let one = |i: &Inline| match i.kind {
                Link(url) | Image(url) => Some(format!("{} = {}", &text[i.inside()], doc.urls[url as usize])),
                _ => None,
            };
            doc.inlines(0).iter().filter_map(one).collect::<Vec<_>>().join(", ")
        };
        assert_eq!(of("a [[План]] b"), "План = [[План]]");
        assert_eq!(of("[[План#Два слова|вот *он*]]"), "вот *он* = [[План#Два слова]]");
        assert_eq!(of("[[План|]] [[#A]]"), "План = [[План]], #A = [[#A]]", "without words the name is shown");
        assert_eq!(of("![[a b.png|300]] ![[План]]"), "300 = a%20b.png, План = [[План]]");
        assert_eq!(of("| [[План\\|он]] | [[a]] |\n|-|-|"), "он = [[План]], a = [[a]]");
        assert_eq!(of("[[1]](https://a.b) [[2]](c.md \"t\")"), "[1] = https://a.b, [2] = c.md");
        assert_eq!(of("[[Да]](так думаю) [[Нет]](нет)"), "Да = [[Да]], Нет = [[Нет]]");
        assert_eq!(of("`[[a]]` $[[b]]$ \\[[c]] [[]] [[ ]] [[1, 2], [3, 4]]"), "");
        assert_eq!(parse("# [[1]](a.md) и [[Б|в]]").headings[0].title, "[1] и в");
        let without = parse_with("[[a]]", Syntax { wiki: false, ..Syntax::default() });
        assert!(without.inlines(0).is_empty());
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
    fn small_letters_and_markers() {
        use InlineKind::*;
        let all = Syntax { sub_sup: true, ..Syntax::default() };
        let of = |text: &str, syntax| -> Vec<_> {
            let doc = parse_with(text, syntax);
            doc.inlines(0).iter().map(|i| (i.kind, text[i.inside()].to_string())).collect()
        };
        assert_eq!(of("H~2~O x^2^ ~~no~~", all), [(Sub, "2".into()), (Super, "2".into()), (Strike, "no".into())]);
        assert_eq!(of("~a~ [^x][^y] ^b c^", all), [(Sub, "a".into())]);
        assert!(of("H~2~O x^2^", Syntax::default()).is_empty());
        assert_eq!(
            of("==a **b**== c == d == e", all),
            [(Highlight, "a **b**".into()), (Strong, "b".into())],
            "signs with spaces on both sides are no marks"
        );
        assert!(of("==a==", Syntax { highlight: false, ..all }).is_empty());
        assert_eq!(of("**a ==b** c==", all).len(), 1, "not across the end of another piece");
        assert!(of("$x$ <b>y</b>", Syntax { math: false, html: false, ..all }).is_empty());
    }

    #[test]
    fn tags_do_what_they_say() {
        use InlineKind::*;
        assert_eq!(
            insides("<u>a <b>b</b></u> <kbd>Ctrl</kbd><br> <i>open", 0),
            [
                (Underline, "a <b>b</b>".into()),
                (Strong, "b".into()),
                (Key, "Ctrl".into()),
                (Break, "".into()),
                (Html, "<i>".into())
            ]
        );
        let text = "a <img src=\"b.png\" width=\"50%\" align=right> <a href='http://a.b'>c</a>";
        let doc = parse(text);
        let picture = &doc.pictures[0];
        assert_eq!((doc.urls[picture.url as usize].as_str(), picture.width), ("b.png", Some(-0.5)));
        assert_eq!(picture.align, Some(Align::Right));
        assert_eq!((doc.inlines(0)[0].kind, doc.inlines(0)[1].kind), (Picture(0), Link(1)));
    }

    #[test]
    fn blocks_of_html() {
        let text = "<p align=\"center\">\n  <a href=\"x\"><img src=\"a.svg\"></a>\n  <img src=\"b.svg\">\n</p>\n\n<div align=\"right\">\n\nword\n\n</div>\n\n<!-- no\n\nno -->\n\n<video src=\"c\">\n\n<h1>T</h1>\nafter\n";
        let doc = parse(text);
        let page = |line: usize| &doc.pages[doc.page_of(line).unwrap()];
        assert_eq!(page(1).lines, 0..4);
        assert!(page(0).known && !page(0).comment);
        let [one] = &page(0).paragraphs[..] else { panic!("{:?}", page(0)) };
        assert_eq!((one.align, text[one.range.clone()].starts_with("<a"), one.level), (Align::Center, true, 0));
        assert_eq!(doc.inlines_of(0..4).len(), 3);
        assert_eq!((doc.lines[7].align, doc.lines[7].kind), (Align::Right, LineKind::Text));
        assert_eq!(doc.lines[12].align, Align::Left);
        assert!(page(11).comment && page(13).comment && !page(15).known);
        let levels: Vec<_> = page(17).paragraphs.iter().map(|p| (&text[p.range.clone()], p.level)).collect();
        assert_eq!(levels, [("T", 1), ("after", 0)]);
    }

    #[test]
    fn formulas_are_blocks_whatever_is_in_them() {
        let kinds_of = |text: &str| {
            let doc = parse(text);
            (doc.maths.clone(), doc.headings.len(), doc.codes.len())
        };
        let one = |lines: Range<usize>, headings| (Vec::from([lines]), headings, 0);
        assert_eq!(kinds_of("$$\na\n\n- b\n    c\n# d\n$$\nafter\n# e"), one(0..7, 1));
        assert_eq!(kinds_of("a\n$$ x\n= 1 $$\n\n$$y$$\n"), (vec![1..3, 4..5], 0, 0));
        assert_eq!(kinds_of("$$\nnever closed\n\n# e"), (vec![], 1, 0));
        assert_eq!(kinds_of("it costs $$ here\n$$ there\n\n$$ x"), (vec![], 0, 0));
        assert_eq!(kinds_of("```\n$$\na\n$$\n```\n"), (vec![], 0, 1));
        assert_eq!(kinds_of("> $$\n> a\n> $$\n- $$\n  b\n  $$\n"), (vec![0..3, 3..6], 0, 0));
        let doc = parse("> $$\n> a\n> $$\nb $$c$$ d");
        assert_eq!((doc.lines[1].quote, doc.lines[1].prefix), (1, 2));
        assert_eq!(doc.lines[1].kind, LineKind::Math(Part::Body));
        assert_eq!(doc.inlines(3)[0].open, 2);
    }

    #[test]
    fn properties_in_four_forms() {
        let form = |text: &str| parse(text).meta.map(|m| (m.lines, m.form));
        assert_eq!(form("---\na: 1\n\nb: 2\n---\n# t"), Some((0..5, MetaForm::Yaml)));
        assert_eq!(form("+++\na = 1\n+++\n"), Some((0..3, MetaForm::Toml)));
        assert_eq!(form(";;;\n\"a\": 1\n;;;\n"), Some((0..3, MetaForm::Json)));
        assert_eq!(form("{\n\"a\": 1\n}\ntext"), Some((0..3, MetaForm::Json)));
        assert_eq!(form("---\n\n---\n"), Some((0..3, MetaForm::Yaml)));
        assert_eq!(form("---\n\ntext\n\n---\n"), None);
        assert_eq!(form("text\n\n---\na: 1\n---\n"), None);
        assert_eq!(form("{\nx\n}\n"), None);
        assert_eq!(kinds("---\na: 1\n---\ntext")[3], LineKind::Text);
    }

    #[test]
    fn notes_contents_and_closed_headings() {
        let text = "a[^b] c[^A] d[^b]\n\n[TOC]\n\n## T ##\n\n[^a]: one\n[^b]: two\n";
        let doc = parse(text);
        let notes: Vec<_> = doc.notes.iter().map(|n| (n.name.as_str(), n.number, n.line)).collect();
        assert_eq!(notes, [("b", 1, Some(7)), ("a", 2, Some(6))]);
        assert_eq!(doc.inlines(0).len(), 3);
        assert_eq!(doc.inlines(6)[0].kind, InlineKind::Note(1));
        assert_eq!((doc.lines[2].kind, doc.headings[0].title.as_str()), (LineKind::Toc, "T"));
        let closing = &doc.inlines(4)[0];
        assert_eq!((closing.kind, &text[closing.range.clone()]), (InlineKind::Closing, " ##"));
        let off = Syntax { footnotes: false, alerts: false, ..Syntax::default() };
        assert!(parse_with(text, off).notes.is_empty());
        assert_eq!(parse_with("> [!NOTE]\n> a", off).lines[0].kind, LineKind::Text);
    }

    #[test]
    fn a_word_with_a_grid_sign_may_be_a_heading() {
        let doc = parse("#tag\n===\n\n#\tone\n\n#\n\n####### x\n---\n");
        let body: Vec<_> = [0, 3, 5, 7].map(|n| (doc.line(n).kind, doc.line(n).body)).to_vec();
        use LineKind::Heading;
        assert_eq!(body, [(Heading(1), 0), (Heading(1), 2), (Heading(1), 1), (Heading(2), 0)]);
    }

    #[test]
    fn a_heading_over_two_lines_has_a_title_in_one() {
        assert_eq!(parse("a *b*\nc $x\ny$\n===").headings[0].title, "a b c x y");
    }

    #[test]
    fn code_ends_where_its_fence_ends() {
        use LineKind::Code;
        let part = |text: &str, line: usize| match parse(text).line(line).kind {
            Code { part, .. } => Some(part),
            _ => None,
        };
        // A shorter fence inside of a longer one is code.
        assert_eq!(part("````\n```", 1), Some(Part::Body));
        assert_eq!(part("````\n```\n`````", 2), Some(Part::Close));
        assert_eq!(part("~~~\n```\n~~~", 1), Some(Part::Body));
        // The quote ends, and what is not closed in it ends too.
        assert_eq!(part("> ```\n> a\n\ntext", 1), Some(Part::Body));
        assert_eq!(part("> ```\n> a\n\ntext", 2), None);
        assert_eq!(parse("> ```\n> a\n\ntext").codes[0].lines, 0..2);
    }

    #[test]
    fn an_address_ends_where_people_mean_it_to() {
        let of = |text: &str| text[..address_end(text)].to_string();
        for (text, wanted) in [
            ("http://a.b/c_(d), e", "http://a.b/c_(d)"),
            ("http://a.b/c).", "http://a.b/c"),
            ("http://a.b/(c))»", "http://a.b/(c)"),
            ("http://a.b/ж!»|x", "http://a.b/ж"),
            ("www.a.b", "www.a.b"),
            ("", ""),
        ] {
            assert_eq!(of(text), wanted, "{text}");
        }
    }

    #[test]
    fn any_mixture_of_marks_is_read() {
        const PIECES: [&str; 74] = [
            "\n",
            "\n",
            "\n",
            "\n\n",
            " ",
            "    ",
            "\t",
            "> ",
            ">",
            "- ",
            "* ",
            "1. ",
            "10) ",
            "- [ ] ",
            "- [x] ",
            "# ",
            "## ",
            "###",
            "===\n",
            "---\n",
            "+++\n",
            ";;;\n",
            "```",
            "```rust\n",
            "~~~\n",
            "`",
            "``",
            "*",
            "**",
            "***",
            "_",
            "__",
            "~",
            "~~",
            "==",
            "^",
            "$",
            "$$",
            "$$\n",
            "[",
            "]",
            "(",
            ")",
            "![",
            "](",
            "[^я]",
            "[^я]: ",
            "[a]: b\n",
            "[[",
            "]]",
            "![[",
            "]](a.b)",
            "|",
            "|-|-|\n",
            "| a | b |\n",
            "<",
            "<b>",
            "</b>",
            "<div align=\"center\">",
            "</div>",
            "<!--",
            "-->",
            "<img src=\"я\" ",
            "<br/>",
            "&copy;",
            "&",
            "\\",
            "http://a.b/c(d))",
            "www.я.рф.",
            ":smile:",
            "[TOC]\n",
            "> [!NOTE]\n",
            "\r\n",
            "{\n\"a\": 1\n}\n",
        ];
        const WORDS: [&str; 10] =
            ["слово", "word", "😄", "é", "e\u{301}", "👨‍👩‍👧", "שלום", "\u{202E}abc", "日本", "\u{A0}"];
        for seed in 1..6000 {
            let mut next = chance(seed);
            // Few kinds at a time give deeper nests than all of them together.
            let some: Vec<&str> = (0..2 + next(10)).map(|_| PIECES[next(PIECES.len())]).collect();
            let text: String = (0..next(70))
                .map(|_| if next(3) == 0 { WORDS[next(WORDS.len())] } else { some[next(some.len())] })
                .collect();
            let all = Syntax { sub_sup: seed % 3 == 0, html: seed % 5 != 0, math: seed % 7 != 0, ..Syntax::default() };
            let all = Syntax { wiki: seed % 11 != 0, ..all };
            let doc = parse_with(&text, all);
            check(&doc, &text);
            for line in 0..doc.lines.len() {
                let _ = (doc.blocks_at(line), doc.list_at(line), doc.block_of(line));
                doc.lead(line, text.split('\n').nth(line).unwrap_or_default());
            }
            let page = crate::html::piece(&text, &crate::html::Body { numbers: true, ..Default::default() });
            crate::from_html::markdown(&page);
            // An edit before the text is read again.
            let places: Vec<usize> = (0..=text.len()).filter(|at| text.is_char_boundary(*at)).collect();
            let (a, b) = (places[next(places.len())], places[next(places.len())]);
            let new = some[next(some.len())];
            let mut buffer = Buffer::new(Rope::from_str(&text));
            let nowhere = Selection::caret(0);
            let change = buffer.edit(a.min(b)..a.max(b), new, nowhere, nowhere, Doing::Other);
            let mut doc = doc;
            doc.shift(&[change], buffer.rope());
            check(&doc, &buffer.rope().to_string());
        }
    }

    #[test]
    fn blocks_keep_their_order_when_many_lines_go() {
        let text = "$$\na\n$$\nb\n\n$$\nc\nd\n$$\ne\n\n$$\nf\n$$\n# g\n";
        let after = |cut: Range<usize>, new: &str| {
            let mut buffer = Buffer::new(Rope::from_str(text));
            let mut doc = parse(text);
            let nowhere = Selection::caret(0);
            let change = buffer.edit(cut, new, nowhere, nowhere, Doing::Other);
            doc.shift(&[change], buffer.rope());
            check(&doc, &buffer.rope().to_string());
            (doc.maths, doc.headings[0].line)
        };
        let place = |of: &str| text.find(of).unwrap();
        // From the first formula into the second, and into the last.
        assert_eq!(after(place("a")..place("d"), ""), (vec![0..2, 2..3, 5..8], 8));
        assert_eq!(after(place("a")..place("f"), ""), (vec![0..2, 2..2, 2..3], 3));
        assert_eq!(after(place("a")..place("d"), "x\ny"), (vec![0..3, 3..4, 6..9], 9));
        // The heading is gone, and what stood for it is in the text.
        assert_eq!(after(place("a")..text.len() - 1, "").1, 1);
    }

    /// Texts made to take long.
    #[test]
    fn nothing_takes_forever() {
        let many = |piece: &str, count: usize| piece.repeat(count);
        let texts: [(&str, &dyn Fn(usize) -> String); 31] = [
            ("[", &|n| many("[", n)),
            ("[a](", &|n| many("[a](", n)),
            ("![[", &|n| many("![[", n)),
            ("[[a|b]]", &|n| many("[[a|b]] ", n / 4)),
            ("[[a]](b.c)", &|n| many("[[a]](b.c)", n / 4)),
            ("]](", &|n| many("]](", n)),
            ("[[a]](", &|n| many("[[a]](", n)),
            ("*a ", &|n| many("*a ", n)),
            ("*a\n nested", &|n| many("*a\n", n) + &many("*", n)),
            ("**a **", &|n| many("**a _b ", n)),
            ("`", &|n| (1..n / 40).map(|n| "`".repeat(n % 200) + " ").collect()),
            ("> in one line", &|n| many(">", n / 20)),
            ("> in lines", &|n| many("> > > a\n", n / 4)),
            ("- - -", &|n| many("- ", n / 20) + "a"),
            ("- a", &|n| many("- a\n  - b\n", n / 4)),
            ("deep list", &|n| (0..n / 200).map(|n| " ".repeat(n * 2) + "- a\n").collect()),
            ("table", &|n| String::from("|a|b|\n|-|-|\n") + &many("|a|b|\n", n / 4)),
            ("wide table", &|n| many("|a", n / 4) + "|\n" + &many("|-", n / 4) + "|\n" + &many("|b", n / 4) + "|\n"),
            ("<", &|n| many("<", n)),
            ("<a b=x", &|n| String::from("<div>\n") + &many("<a b=x", n / 4)),
            ("<b> </i>", &|n| many("<b>a", n / 4) + &many("</i>", n / 4)),
            ("<div>", &|n| many("<div>a</p>", n / 4)),
            ("<!--", &|n| many("<!-- ", n)),
            ("$", &|n| many("$a ", n)),
            ("$$", &|n| many("$$ a\n", n)),
            ("http://)", &|n| String::from("http://a.b/") + &many(")", n)),
            ("http://", &|n| many("http://a.b ", n / 4)),
            (":a", &|n| many(":a", n)),
            ("==a", &|n| many("==a ", n)),
            ("notes", &|n| (0..n / 8).map(|n| format!("[^{n}]\n\n[^{n}]: a\n\n")).collect()),
            ("&", &|n| many("&a", n)),
        ];
        let syntax = Syntax { sub_sup: true, ..Syntax::default() };
        let body = crate::html::Body::default();
        let mut slow = Vec::new();
        for (name, text) in texts {
            let time = |count: usize| {
                let text = text(count);
                let least = |work: &dyn Fn()| {
                    (0..2)
                        .map(|_| {
                            let start = std::time::Instant::now();
                            work();
                            start.elapsed().as_secs_f64() * 1000.0
                        })
                        .fold(f64::MAX, f64::min)
                };
                let read = least(&|| drop(parse_with(&text, syntax)));
                (read, least(&|| drop(crate::html::piece(&text, &body))))
            };
            let measured = |count: usize| {
                let (small, large) = (time(count), time(count * 4));
                println!(
                    "{name:12} read {:8.1} {:8.1} ms, as HTML {:8.1} {:8.1} ms",
                    small.0, large.0, small.1, large.1
                );
                [("read", small.0, large.0), ("html", small.1, large.1)]
            };
            // Four times the text: under nine times the time, unless it is nothing at all.
            let grows = |(_, small, large): &(&str, f64, f64)| *large > 60.0 && *large > small * 9.0;
            let is_long = |(_, _, large): &(&str, f64, f64)| *large > 1500.0;
            let look = || measured(8_000).into_iter().filter(|one| grows(one) || is_long(one)).collect::<Vec<_>>();
            // The computer may have been busy with something else. What is slow is slow every time.
            let mut found = look();
            for _ in 0..3 {
                if !found.is_empty() {
                    found = look();
                }
            }
            // On a Mac of GitHub so much memory comes in another way, and that costs ten times as much, every time. But only
            // once: what really grows faster than the text goes on doing so.
            if !found.is_empty() && !found.iter().any(is_long) {
                found = measured(32_000).into_iter().filter(grows).collect();
            }
            slow.extend(
                found
                    .into_iter()
                    .map(|(what, small, large)| format!("{name}, {what}: {small:.0} ms, then {large:.0} ms")),
            );
        }
        assert!(slow.is_empty(), "{slow:#?}");
    }

    #[test]
    fn nothing_breaks_on_any_beginning_of_a_text() {
        // Every state a text goes through while it is typed.
        let more = "<div align=\"center\">\n<h1>Ж <img src=\"я\" width=\"5\"></h1>\n</div>\n\nа <u>б</u> ==в **г**== &copy;<br>\n\n> $$ я\n> - 1 $$\n\n$$\n\nя\n$$\n## Ж ##\n<!-- ж -->\n<span style=\"color:#f00\">я</span>\n\n[TOC]\n\nа[^я]\n\n[^я]: я^2^\n";
        for end in (0..=more.len()).filter(|i| more.is_char_boundary(*i)) {
            for syntax in [Syntax::default(), Syntax { sub_sup: true, math: false, ..Syntax::default() }] {
                check(&parse_with(&more[..end], syntax), &more[..end]);
            }
        }
        for form in ["+++\nя = 1\n\n+++\nт\n", ";;;\n\"я\": 1\n;;;\n# т\n", "{\n\"я\": 1\n}\nт\n"] {
            for end in (0..=form.len()).filter(|i| form.is_char_boundary(*i)) {
                check(&parse(&form[..end]), &form[..end]);
            }
        }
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
            // Those of any lines together are one piece.
            let _ = (doc.inlines_of(0..n + 1), doc.inlines_of(n..doc.lines.len()));
        }
        // Blocks follow one another and are in the text; every line of a formula or of HTML knows its block.
        let count = doc.lines.len();
        let pages: Vec<_> = doc.pages.iter().map(|p| p.lines.clone()).collect();
        for blocks in [&doc.maths, &pages] {
            assert!(blocks.iter().all(|b| b.start <= b.end && b.end <= count), "{text:?}: {blocks:?}");
            assert!(blocks.windows(2).all(|b| b[0].end <= b[1].start), "{text:?}: {blocks:?}");
        }
        for page in &doc.pages {
            for part in &page.paragraphs {
                assert!(text.get(part.range.clone()).is_some_and(|t| !t.trim().is_empty()), "{text:?}: {page:?}");
            }
        }
        for note in &doc.notes {
            assert!(note.line.is_none_or(|line| line < count.max(1)), "{text:?}: {note:?}");
        }
        for inline in &doc.inlines {
            if let InlineKind::Picture(at) = inline.kind {
                assert!(doc.urls.get(doc.pictures[at as usize].url as usize).is_some());
            }
        }
    }

    #[test]
    fn a_shifted_text_still_fits_together() {
        let text = "# **я** a\n\n- [ ] **жир** `к` [x](y)\n  - 😄 :tada:\n\n> цитата *два\nряда*\n\n```rust\nкод\n```\n|a|б|\n|-|-|\n|`1`|2|\n$$\nя\n$$\n\n<p>ж <b>я</b>\n<img src=\"я\"></p>\n\n[^я]: ==ж== [^я]\n";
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

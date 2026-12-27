//! Bold, underlined, coloured: formats inside of a line, put on and taken off.
//!
//! What Markdown has signs for is written with them, the rest as HTML tags, as MarkText does.

use std::{cell::RefCell, ops::Range};

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{self, Alert, BlockKind, Doc, Inline, InlineKind, LineKind, ListKind, Row},
};
use gpui_kit::Context;

use super::{
    Editor,
    blocks::Edits,
    pictures::{bracketed, parenthesed},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Strong,
    Emphasis,
    Strike,
    Code,
    Math,
    Underline,
    Superscript,
    Subscript,
    Highlight,
}

impl Format {
    fn marks(self) -> (&'static str, &'static str) {
        match self {
            Self::Strong => ("**", "**"),
            Self::Emphasis => ("*", "*"),
            Self::Strike => ("~~", "~~"),
            Self::Code => ("`", "`"),
            Self::Math => ("$", "$"),
            Self::Underline => ("<u>", "</u>"),
            Self::Superscript => ("<sup>", "</sup>"),
            Self::Subscript => ("<sub>", "</sub>"),
            Self::Highlight => ("<mark>", "</mark>"),
        }
    }

    fn of_tag(name: &str) -> Option<Self> {
        Some(match name {
            "b" | "strong" => Self::Strong,
            "i" | "em" => Self::Emphasis,
            "s" | "del" | "strike" => Self::Strike,
            "code" => Self::Code,
            "u" | "ins" => Self::Underline,
            "sup" => Self::Superscript,
            "sub" => Self::Subscript,
            "mark" => Self::Highlight,
            _ => return None,
        })
    }
}

/// The two colours a text can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paint {
    Ink,
    Ground,
}

impl Paint {
    fn property(self) -> &'static str {
        match self {
            Self::Ink => "color",
            Self::Ground => "background-color",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum What {
    Is(Format),
    /// `<span style="…">`
    Span,
    Link,
    /// It cannot be cut: a picture, an address, an emoji.
    Whole,
}

/// A dressed piece of the text. Places are counted from the beginning of the text.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Dress {
    what: What,
    full: Range<usize>,
    inner: Range<usize>,
}

impl Dress {
    fn covers(&self, piece: &Range<usize>) -> bool {
        self.full.start <= piece.start && piece.end <= self.full.end
    }

    fn meets(&self, piece: &Range<usize>) -> bool {
        self.inner.start < piece.end && piece.start < self.inner.end
    }
}

/// An HTML tag in a line.
struct Tag<'a> {
    name: &'a str,
    closes: bool,
    range: Range<usize>,
}

/// The tags of a line, without those that stand alone.
fn tags(text: &str) -> Vec<Tag<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find('<').map(|at| from + at) {
        from = at + 1;
        let closes = text[from..].starts_with('/');
        let name = from + closes as usize;
        let length = text[name..].bytes().take_while(u8::is_ascii_alphanumeric).count();
        let Some(end) = text[name..].find('>').map(|end| name + end + 1) else { break };
        let rest = &text[name + length..end - 1];
        let good =
            length > 0 && !rest.contains('<') && !rest.ends_with('/') && (rest.is_empty() || rest.starts_with(' '));
        if good {
            found.push(Tag { name: &text[name..name + length], closes, range: at..end });
            from = end;
        }
    }
    found
}

/// One property of the style of a tag.
fn style_of<'a>(tag: &'a str, property: &str) -> Option<&'a str> {
    let style = tag.split_once("style=\"")?.1.split('"').next()?;
    style
        .split(';')
        .filter_map(|part| part.split_once(':'))
        .find(|(name, _)| name.trim() == property)
        .map(|p| p.1.trim())
}

/// A span with both of its colours, or nothing if it has none.
fn span(ink: Option<&str>, ground: Option<&str>) -> Option<String> {
    let parts: Vec<String> = [(Paint::Ink, ink), (Paint::Ground, ground)]
        .into_iter()
        .filter_map(|(paint, value)| value.map(|value| format!("{}: {value}", paint.property())))
        .collect();
    (!parts.is_empty()).then(|| format!("<span style=\"{}\">", parts.join("; ")))
}

/// What the text at the caret is, for the marks in the menus.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FormatState {
    pub formats: Vec<Format>,
    pub link: bool,
    pub image: bool,
    /// The colours as they are written.
    pub ink: Option<String>,
    pub ground: Option<String>,
    /// 0: none.
    pub heading: u8,
    pub list: Option<ListKind>,
    pub loose: bool,
    pub quote: bool,
    pub alert: Option<Alert>,
    pub code: bool,
    pub math: bool,
    pub html: bool,
    pub table: bool,
    pub rule: bool,
    pub front_matter: bool,
    /// Plain text and nothing around it.
    pub plain: bool,
}

impl FormatState {
    pub fn has(&self, format: Format) -> bool {
        self.formats.contains(&format)
    }

    /// Whether a command of the menus "Paragraph" and "Format" is in force here; `None`: it has no such mark.
    pub fn is_on(&self, command: &str) -> Option<bool> {
        let (group, name) = command.split_once('.')?;
        Some(match (group, name) {
            ("format", "strong") => self.has(Format::Strong),
            ("format", "emphasis") => self.has(Format::Emphasis),
            ("format", "underline") => self.has(Format::Underline),
            ("format", "superscript") => self.has(Format::Superscript),
            ("format", "subscript") => self.has(Format::Subscript),
            ("format", "highlight") => self.has(Format::Highlight),
            ("format", "code") => self.has(Format::Code),
            ("format", "math") => self.has(Format::Math),
            ("format", "strike") => self.has(Format::Strike),
            ("format", "link") => self.link,
            ("format", "image") => self.image,
            ("paragraph", "table") => self.table,
            ("paragraph", "code") => self.code,
            ("paragraph", "quote") => self.quote,
            ("paragraph", "note") => self.alert == Some(Alert::Note),
            ("paragraph", "tip") => self.alert == Some(Alert::Tip),
            ("paragraph", "important") => self.alert == Some(Alert::Important),
            ("paragraph", "warning") => self.alert == Some(Alert::Warning),
            ("paragraph", "caution") => self.alert == Some(Alert::Caution),
            ("paragraph", "math") => self.math,
            ("paragraph", "html") => self.html,
            ("paragraph", "ordered-list") => self.list == Some(ListKind::Number),
            ("paragraph", "bullet-list") => self.list == Some(ListKind::Bullet),
            ("paragraph", "task-list") => self.list == Some(ListKind::Task),
            ("paragraph", "loose-list") => self.loose,
            ("paragraph", "plain") => self.plain,
            ("paragraph", "rule") => self.rule,
            ("paragraph", "front-matter") => self.front_matter,
            ("paragraph", _) => {
                let level: u8 = name.strip_prefix("heading-")?.parse().ok()?;
                self.heading == level
            }
            _ => return None,
        })
    }
}

/// The last answer, and the text and the selection it was about.
#[derive(Default)]
pub(super) struct StateCache(RefCell<Option<(u64, u64, Selection, FormatState)>>);

impl Editor {
    /// The marked pieces of a line. In a large text that is still being parsed the line is read by itself.
    fn inlines_of(&self, line: usize) -> Vec<Inline> {
        let Some(doc) = &self.doc else { return Vec::new() };
        if self.parsing.is_none() {
            return doc.inlines(line).to_vec();
        }
        let start = self.start_of(line) + doc.line(line).body as usize;
        let text = self.rope().text(start..self.end_of(line).max(start)).into_owned();
        let mut inlines = markdown::parse(&text).inlines(0).to_vec();
        for inline in &mut inlines {
            for range in [&mut inline.range, &mut inline.full] {
                *range = range.start + start..range.end + start;
            }
        }
        inlines
    }

    fn dresses(&self, line: usize) -> Vec<Dress> {
        let mut all = Vec::new();
        let mut code = Vec::new();
        for i in self.inlines_of(line) {
            let what = match i.kind {
                InlineKind::Strong => What::Is(Format::Strong),
                InlineKind::Emphasis => What::Is(Format::Emphasis),
                InlineKind::Strike => What::Is(Format::Strike),
                InlineKind::Code => What::Is(Format::Code),
                InlineKind::Math => What::Is(Format::Math),
                InlineKind::Link(_) if i.open > 0 => What::Link,
                InlineKind::Html => continue,
                _ => What::Whole,
            };
            // Of a piece that goes on over several lines this line may have one of the marks only.
            let marks = i.open.max(i.close);
            let (open, close) = if i.range == i.full { (i.open, i.close) } else { (marks, marks) };
            let inner = i.full.start + open..(i.full.end - close.min(i.full.len())).max(i.full.start + open);
            if matches!(what, What::Is(Format::Code | Format::Math)) {
                code.push(i.full.clone());
            }
            let inner = if what == What::Whole { i.full.clone() } else { inner };
            all.push(Dress { what, full: i.full, inner });
        }
        let start = self.start_of(line);
        let text = self.text_at(line);
        let mut open: Vec<Tag> = Vec::new();
        for tag in tags(&text) {
            if code.iter().any(|c| c.contains(&(start + tag.range.start))) {
                continue;
            }
            if !tag.closes {
                open.push(tag);
                continue;
            }
            let Some(at) = open.iter().rposition(|o| o.name.eq_ignore_ascii_case(tag.name)) else { continue };
            let first = open.swap_remove(at);
            open.truncate(at);
            let name = tag.name.to_ascii_lowercase();
            let what = if name == "span" { What::Span } else { Format::of_tag(&name).map_or(What::Whole, What::Is) };
            all.push(Dress {
                what,
                full: start + first.range.start..start + tag.range.end,
                inner: start + first.range.end..start + tag.range.start,
            });
        }
        // `==marker==`, which is read but not written.
        let mut from = 0;
        while let Some(at) = text[from..].find("==").map(|at| from + at) {
            let Some(end) = text[at + 2..].find("==").map(|end| at + 2 + end) else { break };
            let inside = &text[at + 2..end];
            from = end + 2;
            let good = !inside.is_empty() && inside.trim() == inside && !inside.contains('=');
            if good && !code.iter().any(|c| c.contains(&(start + at))) {
                all.push(Dress {
                    what: What::Is(Format::Highlight),
                    full: start + at..start + end + 2,
                    inner: start + at + 2..start + end,
                });
            }
        }
        all
    }

    /// The parts of the selection that can be dressed: line by line, cell by cell, without the spaces at their ends.
    fn pieces(&self, doc: &Doc) -> Vec<(usize, Range<usize>)> {
        const MOST: usize = 5000;
        let selected = self.selection.range();
        let mut pieces = Vec::new();
        for n in self.lines().take(MOST) {
            let line = doc.line(n);
            let places = match line.kind {
                LineKind::Text | LineKind::Heading(_) => {
                    Vec::from_iter(Some(self.start_of(n) + line.body as usize..self.end_of(n)))
                }
                LineKind::Table { row: Row::Head | Row::Body(_), .. } => self.cells_of(doc, n),
                _ => continue,
            };
            for place in places {
                let range = place.start.max(selected.start)..place.end.min(selected.end);
                if range.start >= range.end {
                    continue;
                }
                let text = self.rope().text(range.clone());
                let from = range.start + text.len() - text.trim_start().len();
                let to = range.start + text.trim_end().len();
                if from < to {
                    pieces.push((n, from..to));
                }
            }
        }
        pieces
    }

    /// The word under the caret, or the whole of what cannot be cut there.
    fn word_here(&self, dresses: &[Dress]) -> Option<Range<usize>> {
        let at = self.selection.head;
        if let Some(whole) = dresses.iter().find(|d| d.what == What::Whole && d.full.start < at && at < d.full.end) {
            return Some(whole.full.clone());
        }
        let word = self.rope().word_at(at);
        let is_word = |range: &Range<usize>| self.rope().text(range.clone()).chars().any(char::is_alphanumeric);
        // Right behind a word is still at the word.
        let before = self.rope().word_at(self.rope().before(at));
        [word, before].into_iter().find(|w| w.start <= at && at <= w.end && is_word(w))
    }

    /// Whether the selection may be dressed at all: not in code, not in the marks of a block.
    fn is_prose(&self, doc: &Doc) -> bool {
        self.lines().any(|n| {
            matches!(
                doc.line(n).kind,
                LineKind::Text
                    | LineKind::Heading(_)
                    | LineKind::Blank
                    | LineKind::Table { row: Row::Head | Row::Body(_), .. }
            )
        })
    }

    /// Whether there is something in the selection that a format could go on.
    pub(super) fn can_dress(&self) -> bool {
        self.doc.as_ref().is_some_and(|doc| self.is_prose(doc) && !self.pieces(doc).is_empty())
    }

    pub(super) fn toggle_format(&mut self, format: Format, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone().filter(|doc| self.is_prose(doc)) else { return };
        let (open, close) = format.marks();
        let at = self.selection.head;
        if !self.selection.is_empty() {
            let pieces = self.pieces(&doc);
            let on = |(line, piece): &(usize, Range<usize>)| {
                self.dresses(*line).iter().any(|d| d.what == What::Is(format) && d.covers(piece))
            };
            let all = !pieces.is_empty() && pieces.iter().all(on);
            let mut edits = Edits::default();
            for (line, piece) in &pieces {
                let dresses = self.dresses(*line);
                if all {
                    for d in dresses.iter().filter(|d| d.what == What::Is(format) && d.covers(piece)) {
                        self.undress_piece(d, piece, &mut edits);
                    }
                } else if !on(&(*line, piece.clone())) {
                    self.dress(format, piece.clone(), &dresses, &mut edits);
                }
            }
            return self.put_on(edits, cx);
        }
        let dresses = self.dresses(self.caret_line());
        let around = dresses.iter().filter(|d| d.what == What::Is(format) && d.full.start <= at && at <= d.full.end);
        if let Some(d) = around.min_by_key(|d| d.full.len()) {
            let mut edits = Edits::default();
            edits.cut(d.full.start..d.inner.start);
            edits.cut(d.inner.end..d.full.end);
            return self.put_on(edits, cx);
        }
        // An empty pair goes as it came.
        let before = self.rope().text(self.start_of(self.caret_line())..at).into_owned();
        let after = self.rope().text(at..self.end_of(self.caret_line())).into_owned();
        let sign = open.chars().next().unwrap_or(' ');
        let run = |text: &mut dyn Iterator<Item = char>| text.take_while(|c| *c == sign).count();
        let (left, right) = (run(&mut before.chars().rev()), run(&mut after.chars()));
        // `***|***` is bold and italic at once.
        let own = left == right && (left == open.len() || sign == '*' && left == 3);
        if own || open.starts_with('<') && before.ends_with(open) && after.starts_with(close) {
            let start = at - open.len();
            return self.replace(start..at + close.len(), "", Selection::caret(start), Doing::Other, cx);
        }
        let Some(word) =
            self.word_here(&dresses).filter(|_| !matches!(doc.line(self.caret_line()).kind, LineKind::Blank))
        else {
            let after = Selection::caret(at + open.len());
            return self.replace(at..at, &format!("{open}{close}"), after, Doing::Other, cx);
        };
        let mut edits = Edits::default();
        self.dress(format, word, &dresses, &mut edits);
        self.put_on(edits, cx);
    }

    /// Takes a format off a part of what has it; what is left on both sides keeps it.
    fn undress_piece(&self, dress: &Dress, piece: &Range<usize>, edits: &mut Edits) {
        let marks = |range: Range<usize>| self.rope().text(range).into_owned();
        let open = marks(dress.full.start..dress.inner.start);
        let close = marks(dress.inner.end..dress.full.end);
        let start = piece.start.clamp(dress.inner.start, dress.inner.end);
        let end = piece.end.clamp(start, dress.inner.end);
        let left = marks(dress.inner.start..start);
        if left.trim().is_empty() {
            edits.cut(dress.full.start..dress.inner.start);
        } else {
            edits.put(dress.inner.start + left.trim_end().len(), close.clone());
        }
        let right = marks(end..dress.inner.end);
        if right.trim().is_empty() {
            edits.cut(dress.inner.end..dress.full.end);
        } else {
            edits.put(end + right.len() - right.trim_start().len(), open);
        }
    }

    /// Puts a format on a piece of a line, over the parts of it that have it already.
    fn dress(&self, format: Format, piece: Range<usize>, dresses: &[Dress], edits: &mut Edits) {
        let (mut open, mut close) = format.marks();
        let mut piece = piece;
        for d in dresses.iter().filter(|d| d.what == What::Is(format)) {
            if d.full.start <= piece.end && piece.start <= d.full.end {
                piece = piece.start.min(d.full.start)..piece.end.max(d.full.end);
                edits.cut(d.full.start..d.inner.start);
                edits.cut(d.inner.end..d.full.end);
            }
        }
        if format == Format::Code {
            // In code the marks of other formats would be letters like any other.
            let inside = |d: &&Dress| {
                let mark =
                    matches!(d.what, What::Is(f) if f != Format::Code && f != Format::Math) || d.what == What::Span;
                mark && piece.start <= d.full.start && d.full.end <= piece.end
            };
            for d in dresses.iter().filter(inside) {
                edits.cut(d.full.start..d.inner.start);
                edits.cut(d.inner.end..d.full.end);
            }
        }
        let literal = matches!(format, Format::Code | Format::Math);
        let others: Vec<&Dress> = dresses.iter().filter(|d| d.what != What::Is(format)).collect();
        for part in self.uncrossed(piece, &others, literal) {
            if format == Format::Code && self.rope().text(part.clone()).contains('`') {
                (open, close) = ("`` ", " ``");
            }
            edits.put(part.start, open);
            edits.put(part.end, close);
        }
    }

    /// Cuts a piece up so that nothing it is dressed in crosses what is there already. `literal`: it is not cut but
    /// made larger.
    fn uncrossed(&self, piece: Range<usize>, others: &[&Dress], literal: bool) -> Vec<Range<usize>> {
        let mut piece = piece;
        for _ in 0..4 {
            for d in others {
                let whole = literal || matches!(d.what, What::Whole | What::Is(Format::Code | Format::Math));
                let apart = d.full.end <= piece.start || piece.end <= d.full.start;
                let around = d.inner.start <= piece.start && piece.end <= d.inner.end;
                let within = piece.start <= d.full.start && d.full.end <= piece.end;
                if apart || within || (around && (literal || !whole)) {
                    continue;
                }
                if whole {
                    piece = piece.start.min(d.full.start)..piece.end.max(d.full.end);
                    continue;
                }
                // An end that stands in the marks goes to one side of them.
                if d.full.start <= piece.start && piece.start < d.inner.start {
                    piece.start = if piece.end >= d.full.end { d.full.start } else { d.inner.start };
                }
                if d.inner.end < piece.end && piece.end <= d.full.end {
                    piece.end = if piece.start <= d.full.start { d.full.end } else { d.inner.end };
                }
                if d.inner.end <= piece.start && piece.start < d.full.end {
                    piece.start = d.full.end;
                }
                if d.full.start < piece.end && piece.end <= d.inner.start {
                    piece.end = d.full.start;
                }
            }
        }
        let mut parts = vec![piece];
        for d in others.iter().filter(|_| !literal) {
            parts = parts
                .into_iter()
                .flat_map(|p| {
                    if p.start > d.full.start && p.start < d.inner.end && p.end > d.full.end {
                        vec![p.start..d.inner.end, d.full.end..p.end]
                    } else if p.start < d.full.start && p.end > d.inner.start && p.end < d.full.end {
                        vec![p.start..d.full.start, d.inner.start..p.end]
                    } else {
                        vec![p]
                    }
                })
                .collect();
        }
        let trimmed = parts.into_iter().filter(|p| p.start < p.end).map(|p| {
            let text = self.rope().text(p.clone());
            let start = p.start + text.len() - text.trim_start().len();
            start..(p.start + text.trim_end().len()).max(start)
        });
        trimmed.filter(|p| !p.is_empty()).collect()
    }

    /// Makes the edits; the same letters stay selected, without the marks around them.
    fn put_on(&mut self, edits: Edits, cx: &mut Context<Self>) {
        let edits = edits.done();
        let range = self.selection.range();
        let follow = |at: usize, first: bool| {
            let mut moved = at as isize;
            for (range, text) in &edits {
                let passed = range.end < at || range.end == at && (range.start < at || first);
                if passed {
                    moved += text.len() as isize - range.len() as isize;
                } else if range.start < at {
                    moved -= (at - range.start) as isize;
                }
            }
            moved as usize
        };
        let after = if range.is_empty() {
            // The caret stays inside: before a word it goes behind the first mark, else before the last one.
            let opens = edits.iter().find(|(range, text)| range.is_empty() && !text.is_empty());
            Selection::caret(follow(range.start, opens.is_some_and(|(r, _)| r.start == range.start)))
        } else {
            let (start, end) = (follow(range.start, true), follow(range.end, false));
            if self.selection.anchor <= self.selection.head {
                Selection { anchor: start, head: end.max(start) }
            } else {
                Selection { anchor: end.max(start), head: start }
            }
        };
        self.replace_many(&edits, after, cx);
    }

    /// Takes every format off what is selected, or everything the caret stands in.
    pub(super) fn clear_format(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let caret = self.selection.is_empty();
        self.as_one(cx, |this, cx| {
            // One layer after the other, from the inside: what is left is read anew each time.
            for _ in 0..64 {
                let at = this.selection.head;
                let doc = this.doc.clone().unwrap_or_else(|| doc.clone());
                let pieces = if caret { vec![(this.caret_line(), at..at)] } else { this.pieces(&doc) };
                let next = pieces.into_iter().find_map(|(line, piece)| {
                    let mut dresses = this.dresses(line);
                    dresses.retain(|d| d.what != What::Whole);
                    dresses.retain(|d| if caret { d.covers(&piece) } else { d.meets(&piece) });
                    dresses.sort_by_key(|d| d.full.len());
                    dresses.into_iter().next().map(|d| (d, piece))
                });
                let Some((dress, piece)) = next else { return };
                let mut edits = Edits::default();
                let cuttable = !caret && !matches!(dress.what, What::Link | What::Is(Format::Code | Format::Math));
                let piece = if cuttable { piece } else { dress.inner.clone() };
                let was = this.version();
                this.undress_piece(&dress, &piece, &mut edits);
                this.put_on(edits, cx);
                if this.version() == was {
                    return;
                }
            }
        });
    }

    /// All of a dressed piece, if its whole inside is meant: the marks would stay behind around nothing.
    pub(super) fn undressed(&self, range: Range<usize>) -> Range<usize> {
        if !self.is_live() || range.is_empty() || self.rope().line_of(range.start) != self.rope().line_of(range.end) {
            return range;
        }
        let dresses = self.dresses(self.rope().line_of(range.start));
        let mut range = range;
        while let Some(d) = dresses.iter().find(|d| d.inner == range && d.full != range && d.what != What::Link) {
            range = d.full.clone();
        }
        range
    }

    /// The lines of the table if several of its cells are selected and nothing outside of it.
    fn table_of_cells(&self, doc: &Doc) -> Option<Range<usize>> {
        let lines = self.lines();
        let LineKind::Table { table, .. } = doc.line(lines.start).kind else { return None };
        let whole = doc.tables.get(table as usize)?.lines.clone();
        let selected = self.selection.range();
        let in_one = self.cells_of(doc, lines.start).iter().any(|c| c.start <= selected.start && selected.end <= c.end);
        (!selected.is_empty() && !in_one && lines.end <= whole.end).then_some(whole)
    }

    /// What is written over several cells takes the words out of all of them and goes into the first: the bars between
    /// them stay. False: no cells are selected.
    pub(super) fn write_over_cells(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live()) else { return false };
        if self.table_of_cells(&doc).is_none() {
            return false;
        }
        let start = self.selection.range().start;
        let cells = self.cells_of(&doc, self.lines().start);
        let Some(cell) = cells.iter().find(|c| start <= c.end).or(cells.last()) else { return false };
        let at = start.clamp(self.cell_start(cell), self.cell_end(cell).max(self.cell_start(cell)));
        let mut edits = Edits::default();
        self.pieces(&doc).into_iter().for_each(|(_, piece)| edits.cut(piece));
        self.as_one(cx, |this, cx| {
            this.edit_lines(edits.done(), cx);
            this.selection = Selection::caret(at);
            this.replace(at..at, text, Selection::caret(at + text.len()), Doing::Other, cx);
        });
        true
    }

    /// Delete with several cells selected empties them; when they are empty already, their rows go.
    pub(super) fn empty_cells(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live()) else { return false };
        let lines = self.lines();
        let Some(whole) = self.table_of_cells(&doc) else { return false };
        let pieces = self.pieces(&doc);
        if !pieces.is_empty() {
            let mut edits = Edits::default();
            pieces.into_iter().for_each(|(_, piece)| edits.cut(piece));
            self.edit_lines(edits.done(), cx);
            return true;
        }
        if lines.start <= whole.start + 1 {
            // Without its head it is no table any more.
            self.delete_lines(whole, cx);
        } else {
            let range = self.end_of(lines.start - 1)..self.end_of(lines.end - 1);
            let is_rule = |n: usize| matches!(doc.line(n).kind, LineKind::Table { row: Row::Rule, .. });
            let above = if is_rule(lines.start - 1) { lines.start - 2 } else { lines.start - 1 };
            let at = self.cells_of(&doc, above).first().map_or(range.start, |cell| self.cell_end(cell));
            self.replace(range, "", Selection::caret(at), Doing::Other, cx);
        }
        true
    }

    // ---- colours -------------------------------------------------------------------------------

    /// Colours what is selected or the word under the caret; the same colour again, or none, takes it off.
    pub(super) fn set_colour(&mut self, paint: Paint, value: Option<&str>, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone().filter(|doc| self.is_prose(doc)) else { return };
        let caret = self.selection.is_empty();
        let pieces = if caret {
            let line = self.caret_line();
            let dresses = self.dresses(line);
            let at = self.selection.head;
            let around = dresses.iter().filter(|d| d.what == What::Span && d.full.start <= at && at <= d.full.end);
            let around = around.min_by_key(|d| d.full.len()).map(|d| d.inner.clone());
            around.or_else(|| self.word_here(&dresses)).map(|w| (line, w)).into_iter().collect()
        } else {
            self.pieces(&doc)
        };
        let now = self.colours(&pieces);
        let same = |old: &Option<String>| value.is_some() && old.as_deref() == value;
        let value = value.filter(|_| !match paint {
            Paint::Ink => same(&now.0),
            Paint::Ground => same(&now.1),
        });
        let mut edits = Edits::default();
        for (line, piece) in pieces {
            let dresses = self.dresses(line);
            let tag = |d: &Dress| self.rope().text(d.full.start..d.inner.start).into_owned();
            let with = |tag: &str| {
                let (ink, ground) = (style_of(tag, "color"), style_of(tag, "background-color"));
                match paint {
                    Paint::Ink => span(value, ground),
                    Paint::Ground => span(ink, value),
                }
            };
            let without = |tag: &str| match paint {
                Paint::Ink => span(None, style_of(tag, "background-color")),
                Paint::Ground => span(style_of(tag, "color"), None),
            };
            let spans: Vec<&Dress> = dresses.iter().filter(|d| d.what == What::Span).collect();
            let mut new = with("");
            let mut done = false;
            for d in &spans {
                let old = tag(d);
                if d.inner == piece || d.full == piece {
                    // The same letters: only their colour is another one.
                    match with(&old) {
                        Some(new) => edits.change(d.full.start..d.inner.start, new),
                        None => {
                            edits.cut(d.full.start..d.inner.start);
                            edits.cut(d.inner.end..d.full.end);
                        }
                    }
                    done = true;
                } else if d.covers(&piece) {
                    if style_of(&old, paint.property()).is_some() {
                        self.undress_piece(d, &piece, &mut edits);
                        new = with(&old);
                    }
                } else if piece.start <= d.full.start && d.full.end <= piece.end {
                    match without(&old) {
                        Some(rest) => edits.change(d.full.start..d.inner.start, rest),
                        None => {
                            edits.cut(d.full.start..d.inner.start);
                            edits.cut(d.inner.end..d.full.end);
                        }
                    }
                }
            }
            let Some(new) = new.filter(|_| !done) else { continue };
            let others: Vec<&Dress> = dresses.iter().filter(|d| d.what != What::Span).collect();
            for part in self.uncrossed(piece, &others, false) {
                edits.put(part.start, new.clone());
                edits.put(part.end, "</span>");
            }
        }
        self.put_on(edits, cx);
    }

    /// The colours the first of these pieces has.
    fn colours(&self, pieces: &[(usize, Range<usize>)]) -> (Option<String>, Option<String>) {
        let Some((line, piece)) = pieces.first() else { return (None, None) };
        let mut spans: Vec<Dress> =
            self.dresses(*line).into_iter().filter(|d| d.what == What::Span && d.covers(piece)).collect();
        spans.sort_by_key(|d| d.full.len());
        let value = |property: &str| {
            spans
                .iter()
                .find_map(|d| style_of(&self.rope().text(d.full.start..d.inner.start), property).map(String::from))
        };
        (value("color"), value("background-color"))
    }

    // ---- links ---------------------------------------------------------------------------------

    pub(super) fn insert_link(&mut self, cx: &mut Context<Self>) {
        if self.doc.as_ref().is_none_or(|doc| !self.is_prose(doc)) {
            return;
        }
        let range = self.selection.range();
        let line = self.caret_line();
        let link = self.dresses(line).into_iter().find(|d| d.what == What::Link && d.covers(&range));
        if let Some(link) = link {
            return self.unlink(link.full, link.inner, cx);
        }
        let text = self.selected_text();
        if text.contains('\n') {
            return;
        }
        let start = range.start;
        if text.starts_with("https://") || text.starts_with("http://") {
            let link = format!("[]({})", parenthesed(&text));
            return self.replace(range, &link, Selection::caret(start + 1), Doing::Other, cx);
        }
        let link = format!("[{}]()", bracketed(&text));
        // The caret goes where something is missing: the name or the address.
        let caret = if text.is_empty() { start + 1 } else { start + link.len() - 1 };
        self.replace(range, &link, Selection::caret(caret), Doing::Other, cx);
        self.suggest(cx);
    }

    /// Leaves only the text of a link.
    pub(super) fn unlink(&mut self, full: Range<usize>, inner: Range<usize>, cx: &mut Context<Self>) {
        let mut edits = Edits::default();
        edits.cut(full.start..inner.start);
        edits.cut(inner.end..full.end);
        self.put_on(edits, cx);
    }

    /// The link around a place: all of it, its text, and its address as it is written.
    pub(super) fn link_at(&self, at: usize) -> Option<(Range<usize>, Range<usize>, Range<usize>)> {
        let line = self.rope().line_of(at);
        let dresses = self.dresses(line);
        let link = dresses.into_iter().find(|d| d.what == What::Link && d.full.start <= at && at <= d.full.end)?;
        let close = self.rope().text(link.inner.end..link.full.end).into_owned();
        let address = match close.strip_prefix("](") {
            Some(rest) => {
                let rest = rest.strip_suffix(')').unwrap_or(rest);
                // A title may stand after the address.
                let end = rest.find(" \"").or_else(|| rest.find(" '")).unwrap_or(rest.len());
                link.inner.end + 2..link.inner.end + 2 + end
            }
            // `[[note|words]]`: the name is the address.
            None => match self.rope().text(link.full.start..link.inner.start).strip_prefix("[[") {
                Some(name) if name.ends_with('|') => {
                    link.full.start + 2..link.full.start + 2 + name.trim_end_matches(['|', '\\']).len()
                }
                _ => link.inner.clone(),
            },
        };
        Some((link.full, link.inner, address))
    }

    /// Whether an address may be laid under the selected text: not over code, links or pictures.
    pub(super) fn can_be_link(&self) -> bool {
        let range = self.selection.range();
        self.doc.as_ref().is_some_and(|doc| self.is_prose(doc))
            && !self.selection.is_empty()
            && !self.selected_text().contains('\n')
            && !self.dresses(self.rope().line_of(range.start)).iter().any(|d| {
                let hard = matches!(d.what, What::Whole | What::Link | What::Is(Format::Code | Format::Math));
                hard && d.full.start < range.end && range.start < d.full.end
            })
    }

    // ---- what is here --------------------------------------------------------------------------

    /// Which formats and which block are at the caret. Cheap: the answer is kept until the text or the selection is
    /// another one.
    pub fn format_state(&self) -> FormatState {
        let key = (self.version(), self.epoch, self.selection);
        if let Some((version, epoch, selection, state)) = &*self.state.0.borrow()
            && (*version, *epoch, *selection) == key
        {
            return state.clone();
        }
        let state = self.find_state();
        *self.state.0.borrow_mut() = Some((key.0, key.1, key.2, state.clone()));
        state
    }

    fn find_state(&self) -> FormatState {
        const MOST: usize = 40;
        let mut state = FormatState::default();
        let Some(doc) = self.doc.as_ref() else { return state };
        let line = self.lines().start;
        let blocks = doc.blocks_at(line);
        for block in &blocks {
            match block.kind {
                BlockKind::Heading(level) => state.heading = level,
                BlockKind::Quote => (state.quote, state.alert) = (true, None),
                BlockKind::Alert(alert) => (state.quote, state.alert) = (false, Some(alert)),
                BlockKind::Code(_) => state.code = true,
                BlockKind::Math => state.math = true,
                BlockKind::Html => state.html = true,
                BlockKind::Table(_) => state.table = true,
                BlockKind::Rule => state.rule = true,
                BlockKind::Meta => state.front_matter = true,
                _ => {}
            }
        }
        if blocks.iter().any(|b| matches!(b.kind, BlockKind::List(_)))
            && let Some(list) = doc.list_at(line)
        {
            (state.list, state.loose) = (Some(list.kind), list.is_loose());
        }
        state.plain = blocks.iter().all(|b| matches!(b.kind, BlockKind::Paragraph | BlockKind::Define));
        let range = self.selection.range();
        let pieces = if range.is_empty() { vec![(line, range)] } else { self.pieces(doc) };
        if pieces.len() > MOST {
            return state;
        }
        for (at, (line, piece)) in pieces.iter().enumerate() {
            let dresses = self.dresses(*line);
            let here: Vec<Format> = dresses
                .iter()
                .filter(|d| d.covers(piece))
                .filter_map(|d| if let What::Is(format) = d.what { Some(format) } else { None })
                .collect();
            if at == 0 {
                state.formats = here;
                state.link = dresses.iter().any(|d| d.what == What::Link && d.covers(piece));
                let picture = |i: &Inline| {
                    matches!(i.kind, InlineKind::Image(_)) && i.full.start <= piece.start && piece.end <= i.full.end
                };
                state.image = self.inlines_of(*line).iter().any(picture);
            } else {
                state.formats.retain(|f| here.contains(f));
            }
        }
        (state.ink, state.ground) = self.colours(&pieces);
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_of_a_line() {
        let of = |text: &str| {
            tags(text).iter().map(|t| format!("{}{}", if t.closes { "/" } else { "" }, t.name)).collect::<Vec<_>>()
        };
        assert_eq!(of("a <u>b</u> <span style=\"color: red\">c</span>"), ["u", "/u", "span", "/span"]);
        assert_eq!(of("1 < 2 > 1 <br/> <a.b> </"), [""; 0]);
        assert_eq!(of("<u><b"), ["u"]);
    }

    #[test]
    fn styles_are_read_and_written() {
        let tag = span(Some("#d64545"), Some("#ffee0040")).unwrap();
        assert_eq!(tag, "<span style=\"color: #d64545; background-color: #ffee0040\">");
        assert_eq!((style_of(&tag, "color"), style_of(&tag, "background-color")), (Some("#d64545"), Some("#ffee0040")));
        assert_eq!(style_of("<span>", "color"), None);
        assert_eq!(span(None, None), None);
    }
}

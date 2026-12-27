use std::{borrow::Cow, collections::HashMap, ops::Range, path::Path};

use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use super::{
    Alert, Align, Code, Doc, Heading, Inline, InlineKind, Item, Line, LineKind, Note, Page, Paragraph, Part, Picture,
    Row, Syntax, Table, blocks,
    own::{self, part_of},
    tags::{self, Tag as Html},
};
use crate::{kinds::FileKind, links};

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_WIKILINKS
}

fn options_of(syntax: Syntax) -> Options {
    let mut options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    options.set(Options::ENABLE_WIKILINKS, syntax.wiki);
    options.set(Options::ENABLE_FOOTNOTES, syntax.footnotes);
    options.set(Options::ENABLE_MATH, syntax.math);
    options.set(Options::ENABLE_GFM, syntax.alerts);
    options
}

/// So many marks may stand in one another. Nobody writes more, and a text made to have thousands of them would take all
/// memory: each is cut up into the lines it goes over.
const DEEPEST: usize = 32;

/// A marked piece that is still open while its content is read.
struct Open {
    /// Its number among the inlines. None: it stands too deep.
    inline: Option<usize>,
    /// Where the last thing inside ended.
    content: usize,
}

/// A tag that waits for its other half.
struct Half {
    name: String,
    kind: InlineKind,
    range: Range<usize>,
}

/// A tag around whole paragraphs, maybe with Markdown in them.
struct Around {
    name: String,
    align: Option<Align>,
    level: u8,
    line: usize,
}

struct Reader<'a> {
    syntax: Syntax,
    /// The text with our own blocks covered up.
    text: &'a str,
    /// The first byte of every line.
    starts: Vec<usize>,
    doc: Doc,
    open: Vec<Open>,
    /// Text without marks that has come so far in one piece.
    run: Range<usize>,
    links: usize,
    lists: usize,
    /// The number of each note by its name, and how many are called so far.
    notes: HashMap<String, usize>,
    called: u32,
    /// How far the lines of the innermost item are indented, for each line.
    indents: Vec<u16>,
    title: Option<String>,
    /// The first `==` of a pair, and how many pieces were open there.
    marker: Option<(usize, usize)>,
    halves: Vec<Half>,
    around: Vec<Around>,
    nest: blocks::Nest,
}

pub fn parse(text: &str) -> Doc {
    parse_with(text, Syntax::default())
}

pub fn parse_with(text: &str, syntax: Syntax) -> Doc {
    let starts = own::starts_of(text);
    let count = starts.len();
    let own = own::find(text, &starts, syntax);
    let covered = if syntax.wiki { own::doubled(&own.covered) } else { Cow::Borrowed(&*own.covered) };
    let text: &str = &covered;
    let mut reader = Reader {
        syntax,
        text,
        starts,
        doc: Doc { meta: own.meta, maths: own.maths, ..Doc::default() },
        open: Vec::new(),
        run: 0..0,
        links: 0,
        lists: 0,
        notes: HashMap::new(),
        called: 0,
        indents: vec![0; count],
        title: None,
        marker: None,
        halves: Vec::new(),
        around: Vec::new(),
        nest: blocks::Nest::default(),
    };
    reader.doc.lines = (0..count)
        .map(|n| Line::new(if reader.line(n).trim().is_empty() { LineKind::Blank } else { LineKind::Define }))
        .collect();
    for (event, range) in Parser::new_ext(text, options_of(syntax)).into_offset_iter() {
        reader.event(event, range);
    }
    reader.finish()
}

impl<'a> Reader<'a> {
    fn line(&self, n: usize) -> &'a str {
        let end = self.starts.get(n + 1).map_or(self.text.len(), |next| next - 1);
        &self.text[self.starts[n]..end]
    }

    fn line_of(&self, at: usize) -> usize {
        self.starts.partition_point(|start| *start <= at) - 1
    }

    /// The lines of a block, without the empty ones after it.
    fn lines(&self, range: &Range<usize>) -> Range<usize> {
        let end = range.start + self.text[range.clone()].trim_end().len();
        let first = self.line_of(range.start);
        first..self.line_of(end.max(range.start)) + 1
    }

    fn set(&mut self, lines: Range<usize>, mut change: impl FnMut(usize, &mut Line)) {
        let end = lines.end.min(self.doc.lines.len());
        let start = lines.start.min(end);
        for (n, line) in self.doc.lines[start..end].iter_mut().enumerate() {
            change(start + n, line);
        }
    }

    fn is_text(&mut self, range: &Range<usize>) {
        let line = self.line_of(range.start);
        if self.doc.lines[line].kind == LineKind::Define {
            self.doc.lines[line].kind = LineKind::Text;
        }
    }

    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        if let Some(title) = &mut self.title {
            match &event {
                Event::Text(text) | Event::Code(text) | Event::InlineMath(text) => {
                    title.push_str(&text.replace('\n', " "))
                }
                Event::SoftBreak | Event::HardBreak => title.push(' '),
                _ => {}
            }
        }
        if let Event::Text(text) = &event {
            let source = &self.text[range.clone()];
            if source.len() > 2 && source.starts_with('&') && source.ends_with(';') && **text != *source {
                self.flush();
                let mut letters = text.chars();
                match (letters.next(), letters.next()) {
                    (Some(letter), None) => self.mark(InlineKind::Char(letter), range, 0, 0),
                    _ => self.seen(&range),
                }
                return;
            }
            // The parser cuts text at every sign that could have been a mark.
            if self.run.end == range.start && !self.run.is_empty() {
                self.run.end = range.end;
            } else {
                self.flush();
                self.run = range.clone();
            }
            self.seen(&range);
            return;
        }
        self.flush();
        if let Some(kind) = blocks::begins(&event, &self.doc) {
            let lines = self.lines(&range);
            self.nest.begin(kind, lines, &mut self.doc);
        } else if blocks::ends(&event) {
            self.nest.end();
        }
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Code(_) => {
                let ticks = self.text[range.clone()].bytes().take_while(|b| *b == b'`').count();
                // `` ` `` has spaces that belong to the marks.
                let inside = &self.text[range.start + ticks..(range.end - ticks).max(range.start + ticks)];
                let padded =
                    inside.len() > 2 && inside.starts_with(' ') && inside.ends_with(' ') && !inside.trim().is_empty();
                self.mark(InlineKind::Code, range, ticks + padded as usize, ticks + padded as usize);
            }
            Event::InlineMath(_) => self.mark(InlineKind::Math, range, 1, 1),
            // Those that stand by themselves were found before.
            Event::DisplayMath(_) => self.mark(InlineKind::Math, range, 2, 2),
            Event::InlineHtml(_) => {
                self.seen(&range);
                if !self.syntax.html {
                    return;
                }
                match tags::tags(&self.text[range.clone()]).into_iter().next() {
                    Some(mut tag) if tag.range.len() == range.len() => {
                        tag.range = range;
                        self.tag(tag);
                    }
                    _ => self.mark(InlineKind::Html, range, 0, 0),
                }
            }
            Event::Html(_) => self.set(self.lines(&range), |_, line| {
                if line.kind == LineKind::Define {
                    line.kind = LineKind::Html
                }
            }),
            Event::FootnoteReference(name) => {
                let note = self.note(&name);
                if self.doc.notes[note].number == 0 {
                    self.called += 1;
                    self.doc.notes[note].number = self.called;
                }
                self.mark(InlineKind::Footnote(note as u32), range, 0, 0);
            }
            Event::Rule => self.set(self.lines(&range), |_, line| line.kind = LineKind::Rule),
            Event::TaskListMarker(done) => {
                let line = self.line_of(range.start);
                let at = (range.start - self.starts[line]) as u32;
                let after = &self.line(line)[at as usize + 3..];
                let space = after.len() - after.trim_start_matches([' ', '\t']).len();
                let info = &mut self.doc.lines[line];
                if let Some(item) = &mut info.item {
                    item.task = Some((at, done));
                    info.prefix = at + 3 + space.min(1) as u32;
                }
            }
            // A backslash at the end of a line says what the end of the line says already.
            Event::HardBreak if self.text[range.start..].starts_with('\\') => {
                self.mark(InlineKind::Plain, range.start..range.start + 1, 1, 0);
            }
            Event::SoftBreak | Event::HardBreak | Event::Text(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        if !matches!(tag, Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }) {
            self.unpaired();
        }
        match tag {
            Tag::Paragraph => self.set(self.lines(&range), |_, line| line.kind = LineKind::Text),
            Tag::Heading { level, .. } => {
                let (lines, level) = (self.lines(&range), level as u8);
                let first = lines.start;
                let under = !self.text[range.start..].starts_with('#');
                let last = lines.end - 1;
                self.set(lines, |n, line| {
                    line.kind = if under && n == last && n > first {
                        LineKind::Underline(level)
                    } else {
                        LineKind::Heading(level)
                    };
                });
                self.doc.headings.push(Heading { line: first, level, title: String::new() });
                self.title = Some(String::new());
            }
            Tag::BlockQuote(kind) => {
                let alert = kind.map(|kind| match kind {
                    BlockQuoteKind::Note => Alert::Note,
                    BlockQuoteKind::Tip => Alert::Tip,
                    BlockQuoteKind::Important => Alert::Important,
                    BlockQuoteKind::Warning => Alert::Warning,
                    BlockQuoteKind::Caution => Alert::Caution,
                });
                let lines = self.lines(&range);
                let first = lines.start;
                self.set(lines, |n, line| {
                    line.quote = line.quote.saturating_add(1);
                    line.alert = alert.or(line.alert);
                    if alert.is_some() && n == first {
                        line.kind = LineKind::AlertTitle;
                    }
                });
            }
            Tag::CodeBlock(kind) => {
                let lines = self.lines(&range);
                let code = self.doc.codes.len() as u32;
                let (fenced, language) = match &kind {
                    CodeBlockKind::Fenced(info) => {
                        (true, info.split([' ', ',', '{']).next().unwrap_or_default().to_string())
                    }
                    CodeBlockKind::Indented => (false, String::new()),
                };
                let mut lines = lines;
                let last = self.line(lines.end - 1).trim_start_matches([' ', '\t', '>']).trim_end();
                let opening = &self.text.as_bytes()[range.start..];
                let sign = opening.first().copied().unwrap_or(b'`');
                // A shorter row of the same signs is a line of the code.
                let length = opening.iter().take_while(|b| **b == sign).count();
                let closed =
                    fenced && lines.len() > 1 && last.len() >= length.max(3) && last.bytes().all(|b| b == sign);
                // An unfinished block goes to the end of the text, with the empty lines there.
                if fenced && !closed && self.text[range.end..].trim_start().is_empty() {
                    lines.end = self.line_of(range.end) + 1;
                }
                let (first, end) = (lines.start, lines.end - 1);
                self.set(lines.clone(), |n, line| {
                    let part = match n {
                        _ if fenced && n == first => Part::Open,
                        _ if closed && n == end => Part::Close,
                        _ => Part::Body,
                    };
                    line.kind = LineKind::Code { code, part };
                });
                self.doc.codes.push(Code { lines, fenced, closed, language });
            }
            Tag::HtmlBlock => {
                let lines = self.lines(&range);
                self.set(lines.clone(), |_, line| line.kind = LineKind::Html);
                self.page(lines);
            }
            Tag::List(_) => self.lists += 1,
            Tag::Item => self.item(range),
            Tag::Table(aligns) => {
                let table = self.doc.tables.len() as u32;
                let lines = self.lines(&range);
                let first = lines.start;
                self.set(lines.clone(), |n, line| {
                    let row = match n - first {
                        0 => Row::Head,
                        1 => Row::Rule,
                        n => Row::Body(n as u32 - 2),
                    };
                    line.kind = LineKind::Table { table, row };
                });
                let aligns = aligns.iter().map(|a| match a {
                    Alignment::Center => Align::Center,
                    Alignment::Right => Align::Right,
                    Alignment::Left | Alignment::None => Align::Left,
                });
                self.doc.tables.push(Table { lines, aligns: aligns.collect() });
            }
            Tag::FootnoteDefinition(name) => {
                let note = self.note(&name);
                let line = self.line_of(range.start);
                self.doc.notes[note].line.get_or_insert(line);
                self.set(self.lines(&range), |_, line| {
                    if line.kind == LineKind::Define {
                        line.kind = LineKind::Text
                    }
                });
                if let Some(end) = self.text[range.clone()].find("]:") {
                    self.mark(InlineKind::Note(note as u32), range.start..range.start + end + 2, 0, 0);
                }
            }
            Tag::Strong => self.begin(InlineKind::Strong, range, 2),
            Tag::Emphasis => self.begin(InlineKind::Emphasis, range, 1),
            Tag::Strikethrough => {
                let marks = self.text[range.clone()].bytes().take_while(|b| *b == b'~').count();
                let small = marks == 1 && self.syntax.sub_sup;
                self.begin(if small { InlineKind::Sub } else { InlineKind::Strike }, range, marks);
            }
            Tag::Link { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. } => {
                self.call(&dest_url, has_pothole, range, 2)
            }
            Tag::Image { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. } => {
                self.call(&dest_url, has_pothole, range, 3)
            }
            Tag::Link { link_type, dest_url, .. } => {
                self.links += 1;
                let url = self.url(match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.to_string(),
                });
                self.begin(InlineKind::Link(url), range, 1);
            }
            Tag::Image { dest_url, .. } => {
                self.links += 1;
                let url = self.url(dest_url.to_string());
                self.begin(InlineKind::Image(url), range, 2);
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::Paragraph | TagEnd::TableCell | TagEnd::Item => self.unpaired(),
            TagEnd::Heading(_) => {
                self.unpaired();
                if let (Some(title), Some(heading)) = (self.title.take(), self.doc.headings.last_mut()) {
                    heading.title = own::undoubled(&title).into_owned();
                }
            }
            TagEnd::List(_) => self.lists -= 1,
            TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => {
                self.links -= matches!(tag, TagEnd::Link | TagEnd::Image) as usize;
                let Some(open) = self.open.pop() else { return };
                if let Some(inline) = open.inline.map(|at| &mut self.doc.inlines[at]) {
                    inline.close = match inline.kind {
                        _ if inline.close > 0 => inline.close,
                        InlineKind::Link(_) | InlineKind::Image(_) => {
                            let start = inline.range.start + inline.open.min(inline.range.len());
                            inline.range.end - open.content.clamp(start, inline.range.end)
                        }
                        _ => inline.open,
                    };
                }
                self.seen(&range);
            }
            _ => {}
        }
    }

    /// `[[Note]]` or `[[Note|words]]`, and with a `!` before it a picture. `marks`: what stands before the name.
    fn call(&mut self, name: &str, has_words: bool, range: Range<usize>, marks: usize) {
        self.links += 1;
        if !links::is_call(name) {
            // `[[1, 2], [3, 4]]`: it stays what it is.
            self.is_text(&range);
            return self.open.push(Open { inline: None, content: range.start });
        }
        let words = marks + name.len() + 1;
        let has_words = has_words && range.len() > words + 2;
        // `[[Note|]]` has nothing to show but the name.
        let close = if has_words || range.len() < words + 2 { 2 } else { 3 };
        let is_picture = marks > 2 && FileKind::of(Path::new(name)) == FileKind::Image;
        let address = links::called(name);
        let kind = if is_picture {
            InlineKind::Image(self.url(links::address_of(&address)))
        } else {
            InlineKind::Link(self.url(address))
        };
        self.begin(kind, range, if has_words { words } else { marks });
        if let Some(inline) = self.open.last().and_then(|open| open.inline) {
            self.doc.inlines[inline].close = close;
        }
    }

    fn item(&mut self, range: Range<usize>) {
        let lists = self.lists.min(255) as u8;
        let lines = self.lines(&range);
        let first = lines.start;
        let from = range.start - self.starts[first];
        let line = self.line(first);
        let rest = &line[from..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let marker = (if digits > 0 { digits + 1 } else { 1 }).min(rest.len());
        let spaces = rest[marker..].len() - rest[marker..].trim_start_matches([' ', '\t']).len();
        let spaces = if spaces > 4 { 1 } else { spaces };
        let item =
            Item { marker: (from as u32, (from + marker) as u32), number: rest[..digits].parse().ok(), task: None };
        let quotes = quote_signs(line, self.doc.lines[first].quote);
        let indent = (from + marker + spaces.max(1)).saturating_sub(quotes) as u16;
        for n in lines.clone() {
            self.indents[n] = indent;
        }
        self.set(lines, |n, line| {
            line.lists = lists;
            if n == first {
                line.item = Some(item);
                line.prefix = (from + marker + spaces) as u32;
                if line.kind == LineKind::Define {
                    line.kind = LineKind::Text;
                }
            }
        });
    }

    fn note(&mut self, name: &str) -> usize {
        let notes = &mut self.doc.notes;
        *self.notes.entry(name.to_lowercase()).or_insert_with_key(|name| {
            notes.push(Note { name: name.clone(), number: 0, line: None });
            notes.len() - 1
        })
    }

    /// A tag in the middle of a text.
    fn tag(&mut self, tag: Html) {
        let (range, whole) = (tag.range.clone(), tag.range.len());
        if tag.name == "br" {
            self.mark(InlineKind::Break, range, whole, 0);
        } else if tag.name == "img" {
            let url = self.url(tag.get("src").unwrap_or_default().to_string());
            self.doc.pictures.push(Picture {
                url,
                alt: tag.get("alt").unwrap_or_default().to_string(),
                width: tag.length("width"),
                height: tag.length("height"),
                align: tag.align(),
            });
            self.mark(InlineKind::Picture(self.doc.pictures.len() as u32 - 1), range, 0, 0);
        } else if let Some(kind) = tag.kind() {
            if !tag.close && self.halves.len() >= DEEPEST {
                return self.mark(InlineKind::Html, range, 0, 0);
            }
            if !tag.close {
                let kind = match tag.get("href").filter(|_| tag.name == "a") {
                    Some(address) => InlineKind::Link(self.url(address.to_string())),
                    None => kind,
                };
                return self.halves.push(Half { name: tag.name, kind, range });
            }
            match self.halves.iter().rposition(|h| h.name == tag.name) {
                Some(at) => {
                    let Half { kind, range: open, .. } = self.halves.remove(at);
                    self.mark(kind, open.start..range.end, open.len(), whole);
                }
                None => self.mark(InlineKind::Html, range, 0, 0),
            }
        } else if tag.is_known() {
            self.mark(InlineKind::Plain, range, whole, 0);
        } else {
            self.mark(InlineKind::Html, range, 0, 0);
        }
    }

    /// At the end of a paragraph nothing comes any more for what waits for its other half.
    fn unpaired(&mut self) {
        self.marker = None;
        for half in std::mem::take(&mut self.halves) {
            self.doc.inlines.push(Inline {
                kind: InlineKind::Html,
                full: half.range.clone(),
                range: half.range,
                open: 0,
                close: 0,
            });
        }
    }

    /// A block of HTML: what is written in it, paragraph after paragraph.
    fn page(&mut self, lines: Range<usize>) {
        let from = self.starts[lines.start];
        let to = self.starts[lines.end - 1] + self.line(lines.end - 1).len();
        let text = &self.text[from..to];
        let mut tags = tags::tags(text);
        for tag in &mut tags {
            tag.range = tag.range.start + from..tag.range.end + from;
        }
        let quoted = self.doc.lines[lines.start].quote > 0;
        let comment = matches!(&tags[..], [one] if one.name.is_empty());
        // A sign `<` that begins no tag: half of one is written, or something we do not know.
        let mut ends = tags.iter().peekable();
        let whole = memchr::memchr_iter(b'<', text.as_bytes()).all(|at| {
            while ends.next_if(|t| t.range.end <= at + from).is_some() {}
            ends.peek().is_some_and(|t| t.range.contains(&(at + from)))
        });
        let known =
            self.syntax.html && !quoted && !comment && whole && tags.iter().all(|t| t.name.is_empty() || t.is_known());
        let mut paragraphs = Vec::new();
        if self.syntax.html && !quoted {
            let mut start = from;
            let mut end_here = |this: &Self, start: usize, end: usize| {
                let words = &this.text[start..end];
                if words.trim().is_empty() {
                    return;
                }
                let start = start + words.len() - words.trim_start().len();
                let range = start..end - (words.len() - words.trim_end().len());
                let align = this.around.iter().rev().find_map(|a| a.align).unwrap_or_default();
                let level = this.around.iter().rev().map(|a| a.level).find(|l| *l > 0).unwrap_or(0);
                paragraphs.push(Paragraph { range, align, level });
            };
            for tag in tags {
                if !tag.is_block() {
                    match (known, tag.name.is_empty()) {
                        (true, false) => self.tag(tag),
                        (true, true) => self.mark(InlineKind::Plain, tag.range.clone(), tag.range.len(), 0),
                        _ => {}
                    }
                    continue;
                }
                end_here(self, start, tag.range.start);
                start = tag.range.end;
                let line = self.line_of(tag.range.start);
                if !tag.close {
                    let (align, level) = (tag.align(), tag.level().unwrap_or(0));
                    if self.around.len() >= DEEPEST {
                        // Old pages never close their `<p>`.
                        self.around.remove(0);
                    }
                    self.around.push(Around { name: tag.name, align, level, line });
                } else if let Some(at) = self.around.iter().rposition(|a| a.name == tag.name) {
                    let closed = self.around.split_off(at);
                    closed.into_iter().rev().for_each(|a| self.close_around(a, line));
                }
            }
            end_here(self, start, to);
            if known {
                self.unpaired();
                self.letters(from..to);
            }
        }
        if !known {
            paragraphs.clear();
        }
        self.doc.pages.push(Page { lines, known, comment, paragraphs });
    }

    /// The lines between two tags stand where the first of them says.
    fn close_around(&mut self, around: Around, end: usize) {
        let Some(align) = around.align else { return };
        self.set(around.line + 1..end, |_, line| {
            if line.align == Align::Left {
                line.align = align;
            }
        });
    }

    /// `&nbsp;` and its like in a block of HTML, which the parser leaves alone.
    fn letters(&mut self, range: Range<usize>) {
        const LETTERS: [(&str, char); 14] = [
            ("nbsp", '\u{A0}'),
            ("amp", '&'),
            ("lt", '<'),
            ("gt", '>'),
            ("quot", '"'),
            ("copy", '©'),
            ("reg", '®'),
            ("middot", '·'),
            ("bull", '•'),
            ("mdash", '—'),
            ("ndash", '–'),
            ("laquo", '«'),
            ("raquo", '»'),
            ("hellip", '…'),
        ];
        for at in memchr::memchr_iter(b'&', self.text[range.clone()].as_bytes()) {
            let start = range.start + at;
            let rest = &self.text[start + 1..range.end];
            let found = LETTERS.iter().find(|(name, _)| rest.strip_prefix(name).is_some_and(|r| r.starts_with(';')));
            if let Some((name, letter)) = found {
                let range = start..start + name.len() + 2;
                let kind = InlineKind::Char(*letter);
                self.doc.inlines.push(Inline { kind, full: range.clone(), range, open: 0, close: 0 });
            }
        }
    }

    fn url(&mut self, url: String) -> u32 {
        self.doc.urls.push(url);
        self.doc.urls.len() as u32 - 1
    }

    /// Something ended here: the marks after it belong to whatever is open around it.
    fn seen(&mut self, range: &Range<usize>) {
        if let Some(open) = self.open.last_mut() {
            open.content = open.content.max(range.end);
        }
        self.is_text(range);
    }

    fn begin(&mut self, kind: InlineKind, range: Range<usize>, open: usize) {
        self.is_text(&range);
        let inline = (self.open.len() < DEEPEST).then_some(self.doc.inlines.len());
        self.open.push(Open { inline, content: range.start + open.min(range.len()) });
        if inline.is_none() {
            return;
        }
        self.doc.inlines.push(Inline { kind, full: range.clone(), range, open, close: 0 });
    }

    fn mark(&mut self, kind: InlineKind, range: Range<usize>, open: usize, close: usize) {
        self.seen(&range);
        self.doc.inlines.push(Inline { kind, full: range.clone(), range, open, close });
    }

    /// Looks for what the parser does not: addresses, `:names:` of emoji, escaped signs.
    fn flush(&mut self) {
        let run = std::mem::take(&mut self.run);
        if run.is_empty()
            || !matches!(
                self.doc.lines[self.line_of(run.start)].kind,
                LineKind::Text | LineKind::Heading(_) | LineKind::Table { .. }
            )
        {
            return;
        }
        if self.syntax.highlight {
            self.markers(&run);
        }
        if self.syntax.sub_sup {
            self.small(&run);
        }
        let text = &self.text[run.clone()];
        if run.start > 0
            && self.text.as_bytes()[run.start - 1] == b'\\'
            && text.starts_with(|c: char| c.is_ascii_punctuation())
        {
            let range = run.start - 1..run.start + 1;
            self.doc.inlines.push(Inline { kind: InlineKind::Escape, full: range.clone(), range, open: 1, close: 0 });
        }
        for at in memchr::memchr2_iter(b':', b'w', text.as_bytes()) {
            let here = run.start + at;
            if text.as_bytes()[at] == b':' && text[at..].starts_with("://") {
                let scheme = ["https", "http", "ftp"].into_iter().find(|s| text[..at].ends_with(s));
                if let Some(scheme) = scheme {
                    self.address(here - scheme.len(), &run, "");
                }
            } else if text[at..].starts_with("www.")
                && !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '/' || c == '.')
            {
                self.address(here, &run, "https://");
            } else if text.as_bytes()[at] == b':' {
                let name = text[at + 1..].split(':').next().unwrap_or_default();
                let closed = text.as_bytes()[at + 1..].get(name.len()) == Some(&b':');
                let fits = closed
                    && (1..40).contains(&name.len())
                    && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b));
                if fits && let Some(emoji) = emojis::get_by_shortcode(name) {
                    let range = here..here + name.len() + 2;
                    let taken = self.doc.inlines.last().is_some_and(|i| {
                        i.range.end > range.start && matches!(i.kind, InlineKind::Url(_) | InlineKind::Emoji(_))
                    });
                    if !taken {
                        let kind = InlineKind::Emoji(emoji.as_str());
                        self.doc.inlines.push(Inline { kind, full: range.clone(), range, open: 0, close: 0 });
                    }
                }
            }
        }
    }

    /// `x^2^` and `H~2~O`. The parser only knows them between spaces.
    fn small(&mut self, run: &Range<usize>) {
        let text = &self.text[run.clone()];
        let mut from = 0;
        while let Some(at) = memchr::memchr2(b'^', b'~', &text.as_bytes()[from..]).map(|at| from + at) {
            let sign = text.as_bytes()[at];
            from = at + 1;
            let Some(length) = memchr::memchr(sign, &text.as_bytes()[from..]) else { continue };
            let inside = &text[from..from + length];
            let double = length == 0 || text.as_bytes().get(from + length + 1) == Some(&sign);
            if double || inside.contains(|c: char| c.is_whitespace() || matches!(c, '[' | ']')) {
                from += double as usize * (length + 1);
                continue;
            }
            let range = run.start + at..run.start + from + length + 1;
            from += length + 1;
            self.mark(if sign == b'^' { InlineKind::Super } else { InlineKind::Sub }, range, 1, 1);
        }
    }

    /// `==marker==`: the two signs stand close to the words between them.
    fn markers(&mut self, run: &Range<usize>) {
        let bytes = self.text.as_bytes();
        let mut from = run.start;
        while let Some(at) = memchr::memmem::find(&bytes[from..run.end], b"==").map(|at| from + at) {
            let end = at + bytes[at..run.end].iter().take_while(|b| **b == b'=').count();
            from = end;
            if end - at != 2 {
                continue;
            }
            let space = |b: Option<&u8>| b.is_none_or(u8::is_ascii_whitespace);
            let depth = self.open.len();
            match self.marker {
                Some((start, deep)) if deep == depth && !space(bytes.get(at - 1)) && at > start + 2 => {
                    self.marker = None;
                    self.mark(InlineKind::Highlight, start..end, 2, 2);
                }
                _ if !space(bytes.get(end)) => self.marker = Some((at, depth)),
                _ => {}
            }
        }
    }

    fn address(&mut self, start: usize, run: &Range<usize>, scheme: &str) {
        let taken =
            self.doc.inlines.last().is_some_and(|i| matches!(i.kind, InlineKind::Url(_)) && i.range.end > start);
        if self.links > 0 || taken || start < run.start {
            return;
        }
        let text = &self.text[start..run.end];
        let end = address_end(text);
        if end > "https://".len() {
            let url = self.url(format!("{scheme}{}", &text[..end]));
            let range = start..start + end;
            self.doc.inlines.push(Inline { kind: InlineKind::Url(url), full: range.clone(), range, open: 0, close: 0 });
        }
    }

    fn finish(mut self) -> Doc {
        self.flush();
        self.unpaired();
        let count = self.doc.lines.len();
        std::mem::take(&mut self.around).into_iter().rev().for_each(|a| self.close_around(a, count));
        let (meta, maths) = (self.doc.meta.clone(), self.doc.maths.clone());
        if let Some(meta) = meta {
            self.set(meta.lines.clone(), |n, line| *line = Line::new(LineKind::Meta(part_of(n, &meta.lines))));
        }
        for lines in maths {
            self.set(lines.clone(), |n, line| line.kind = LineKind::Math(part_of(n, &lines)));
        }
        let covered = |kind| matches!(kind, LineKind::Meta(_) | LineKind::Math(_));
        self.doc.headings.retain(|h| !covered(self.doc.lines[h.line].kind));
        for n in 0..count {
            let text = self.line(n);
            let mut line = self.doc.lines[n];
            if line.kind == LineKind::Text && text.trim().eq_ignore_ascii_case("[toc]") {
                line.kind = LineKind::Toc;
            }
            if line.item.is_none() {
                let quotes = quote_signs(text, line.quote);
                let rest = &text[quotes..];
                let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
                let own = matches!(
                    line.kind,
                    LineKind::Code { .. } | LineKind::Math(Part::Body) | LineKind::Meta(_) | LineKind::Html
                );
                let indented =
                    matches!(line.kind, LineKind::Code { code, .. } if !self.doc.codes[code as usize].fenced);
                let most = if own { self.indents[n] as usize + if indented { 4 } else { 0 } } else { usize::MAX };
                line.prefix = (quotes + spaces.min(most)) as u32;
            }
            line.prefix = line.prefix.min(text.len() as u32);
            line.body = line.prefix;
            if line.kind == LineKind::Define && text[line.prefix as usize..].trim().is_empty() {
                // An empty line of a quote.
                line.kind = LineKind::Blank;
            }
            // "#tag" over a line of `===` is a heading too, and the `#` belongs to the word.
            if let LineKind::Heading(_) = line.kind
                && let rest = &text[line.prefix as usize..]
                && let marks = rest.bytes().take_while(|b| *b == b'#').count()
                && (1..=6).contains(&marks)
                && rest[marks..].chars().next().is_none_or(char::is_whitespace)
            {
                let spaces = rest[marks..].len() - rest[marks..].trim_start_matches([' ', '\t']).len();
                line.body += (marks + spaces) as u32;
                // `## Title ##`
                let start = self.starts[n] + line.body as usize;
                let title = rest[marks + spaces..].trim_end();
                let words = title.trim_end_matches('#');
                if words.len() < title.len() && (words.is_empty() || words.ends_with([' ', '\t'])) {
                    let from = start + words.trim_end().len();
                    let range = from..start + title.len();
                    let open = range.len();
                    self.doc.inlines.push(Inline {
                        kind: InlineKind::Closing,
                        full: range.clone(),
                        range,
                        open,
                        close: 0,
                    });
                }
            }
            self.doc.lines[n] = line;
        }
        blocks::trim(&mut self.doc);
        self.sort();
        self.doc
    }

    /// Gives every line its own marked pieces; one that goes on over several lines is cut up.
    fn sort(&mut self) {
        let mut pieces: Vec<(usize, Inline)> = Vec::with_capacity(self.doc.inlines.len());
        for inline in std::mem::take(&mut self.doc.inlines) {
            let (first, last) = (
                self.line_of(inline.range.start),
                self.line_of(inline.range.end.saturating_sub(1).max(inline.range.start)),
            );
            if first == last {
                pieces.push((first, inline));
                continue;
            }
            for n in first..=last {
                let line = &self.doc.lines[n];
                let (start, end) = (self.starts[n], self.starts[n] + self.line(n).len());
                let from = if n == first { inline.range.start } else { start + line.body as usize };
                let to = if n == last { inline.range.end } else { end };
                // Marks may themselves go over a line end: `[text](\naddress)`.
                let inside = inline.inside();
                let open = inside.start.clamp(from, to.max(from)) - from;
                let close = to.max(from) - inside.end.clamp(from, to.max(from));
                if from < to {
                    pieces.push((n, Inline { range: from..to, open, close, ..inline.clone() }));
                }
            }
        }
        // The outer ones first.
        pieces.sort_by_key(|(line, i)| (*line, i.range.start, std::cmp::Reverse(i.range.end)));
        let mut at = 0;
        for n in 0..self.doc.lines.len() {
            let count = pieces[at..].iter().take_while(|(line, _)| *line == n).count();
            self.doc.lines[n].inlines = (at as u32, (at + count) as u32);
            at += count;
        }
        self.doc.inlines = pieces.into_iter().map(|(_, inline)| inline).collect();
    }
}

/// How much of a text that begins with an address is the address: up to a space, without the signs that end a sentence and
/// without a `)` that was opened before it.
pub(crate) fn address_end(text: &str) -> usize {
    let ends = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '|');
    let mut end = text.find(ends).unwrap_or(text.len());
    let count = |sign: u8| text.as_bytes()[..end].iter().filter(|b| **b == sign).count();
    let (open, mut shut) = (count(b'('), count(b')'));
    while let Some(last) = text[..end].chars().next_back() {
        if last == ')' && shut > open {
            shut -= 1;
        } else if !".,;:!?'*_~»]".contains(last) {
            break;
        }
        end -= last.len_utf8();
    }
    end
}

/// Where the first `count` signs `>` of a line end, with a space after each.
fn quote_signs(line: &str, count: u8) -> usize {
    let bytes = line.as_bytes();
    let mut end = 0;
    for _ in 0..count {
        let spaces = bytes[end..].iter().take_while(|b| **b == b' ').count();
        if bytes.get(end + spaces) != Some(&b'>') {
            break;
        }
        end += spaces + 1;
        end += (bytes.get(end) == Some(&b' ')) as usize;
    }
    end
}

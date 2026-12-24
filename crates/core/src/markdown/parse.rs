use std::ops::Range;

use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use super::{Alert, Align, Code, Doc, Heading, Inline, InlineKind, Item, Line, LineKind, Part, Row, Table, blocks};

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_MATH
        | Options::ENABLE_GFM
        | Options::ENABLE_WIKILINKS
}

/// A marked piece that is still open while its content is read.
struct Open {
    /// Its number among the inlines.
    inline: usize,
    /// Where the last thing inside ended.
    content: usize,
}

struct Reader<'a> {
    text: &'a str,
    /// The first byte of every line.
    starts: Vec<usize>,
    doc: Doc,
    open: Vec<Open>,
    /// Text without marks that has come so far in one piece.
    run: Range<usize>,
    links: usize,
    lists: u8,
    /// How far the lines of the innermost item are indented, for each line.
    indents: Vec<u16>,
    title: Option<String>,
    nest: blocks::Nest,
}

pub fn parse(text: &str) -> Doc {
    let mut starts = vec![0];
    starts.extend(memchr::memchr_iter(b'\n', text.as_bytes()).map(|at| at + 1));
    let count = starts.len();
    let mut reader = Reader {
        text,
        starts,
        doc: Doc::default(),
        open: Vec::new(),
        run: 0..0,
        links: 0,
        lists: 0,
        indents: vec![0; count],
        title: None,
        nest: blocks::Nest::default(),
    };
    reader.doc.lines = (0..count)
        .map(|n| Line::new(if reader.line(n).trim().is_empty() { LineKind::Blank } else { LineKind::Define }))
        .collect();
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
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
        if let Some(title) = &mut self.title
            && let Event::Text(text) | Event::Code(text) | Event::InlineMath(text) = &event
        {
            title.push_str(text);
        }
        if let Event::Text(_) = event {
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
            Event::DisplayMath(_) => {
                let lines = self.lines(&range);
                let alone = self.line(lines.start).trim_start().starts_with("$$")
                    && self.line(lines.end - 1).trim_end().ends_with("$$");
                if alone && lines.len() > 1 {
                    let last = lines.end - 1;
                    let first = lines.start;
                    self.set(lines, |n, line| {
                        line.kind = LineKind::Math(if n == first {
                            Part::Open
                        } else if n == last {
                            Part::Close
                        } else {
                            Part::Body
                        });
                    });
                } else {
                    self.mark(InlineKind::Math, range, 2, 2);
                }
            }
            Event::InlineHtml(_) => self.mark(InlineKind::Html, range, 0, 0),
            Event::Html(_) => self.set(self.lines(&range), |_, line| {
                if line.kind == LineKind::Define {
                    line.kind = LineKind::Html
                }
            }),
            Event::FootnoteReference(_) => self.mark(InlineKind::Footnote, range, 0, 0),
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
            Event::SoftBreak | Event::HardBreak | Event::Text(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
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
                // An unfinished block goes to the end of the text, with the empty lines there.
                let mut lines = lines;
                let last = self.line(lines.end - 1).trim_start_matches([' ', '\t', '>']);
                let sign = self.text[range.start..].chars().next().unwrap_or('`');
                let closed = fenced
                    && lines.len() > 1
                    && last.starts_with([sign; 3].iter().collect::<String>().as_str())
                    && last.trim_end().chars().all(|c| c == sign);
                if fenced && !closed {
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
            Tag::HtmlBlock => self.set(self.lines(&range), |_, line| line.kind = LineKind::Html),
            Tag::MetadataBlock(_) => {
                let lines = self.lines(&range);
                let (first, last) = (lines.start, lines.end - 1);
                self.set(lines, |n, line| {
                    line.kind = LineKind::Meta(if n == first {
                        Part::Open
                    } else if n == last {
                        Part::Close
                    } else {
                        Part::Body
                    });
                });
            }
            Tag::List(_) => self.lists = self.lists.saturating_add(1),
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
            Tag::FootnoteDefinition(_) => {
                self.set(self.lines(&range), |_, line| {
                    if line.kind == LineKind::Define {
                        line.kind = LineKind::Text
                    }
                });
                if let Some(end) = self.text[range.clone()].find("]:") {
                    self.mark(InlineKind::Footnote, range.start..range.start + end + 2, 0, 0);
                }
            }
            Tag::Strong => self.begin(InlineKind::Strong, range, 2),
            Tag::Emphasis => self.begin(InlineKind::Emphasis, range, 1),
            Tag::Strikethrough => {
                let marks = self.text[range.clone()].bytes().take_while(|b| *b == b'~').count();
                self.begin(InlineKind::Strike, range, marks);
            }
            Tag::Link { link_type, dest_url, .. } => {
                self.links += 1;
                let url = self.url(match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.to_string(),
                });
                let marks = if matches!(link_type, LinkType::WikiLink { .. }) { 2 } else { 1 };
                self.begin(InlineKind::Link(url), range, marks);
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
            TagEnd::Heading(_) => {
                if let (Some(title), Some(heading)) = (self.title.take(), self.doc.headings.last_mut()) {
                    heading.title = title;
                }
            }
            TagEnd::List(_) => self.lists -= 1,
            TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => {
                let Some(open) = self.open.pop() else { return };
                let inline = &mut self.doc.inlines[open.inline];
                inline.close = match inline.kind {
                    InlineKind::Link(_) | InlineKind::Image(_) => {
                        self.links -= 1;
                        inline.range.end
                            - open
                                .content
                                .clamp(inline.range.start + inline.open.min(inline.range.len()), inline.range.end)
                    }
                    _ => inline.open,
                };
                self.seen(&range);
            }
            _ => {}
        }
    }

    fn item(&mut self, range: Range<usize>) {
        let lists = self.lists;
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
        self.open.push(Open { inline: self.doc.inlines.len(), content: range.start + open.min(range.len()) });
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

    fn address(&mut self, start: usize, run: &Range<usize>, scheme: &str) {
        let taken =
            self.doc.inlines.last().is_some_and(|i| matches!(i.kind, InlineKind::Url(_)) && i.range.end > start);
        if self.links > 0 || taken || start < run.start {
            return;
        }
        let text = &self.text[start..run.end];
        let mut end =
            text.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '|')).unwrap_or(text.len());
        loop {
            let word = &text[..end];
            let shut = word.ends_with(')') && word.matches(')').count() > word.matches('(').count();
            match word.chars().next_back() {
                Some(last)
                    if shut
                        || matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~' | '»' | ']') =>
                {
                    end -= last.len_utf8()
                }
                _ => break,
            }
        }
        if end > "https://".len() {
            let url = self.url(format!("{scheme}{}", &text[..end]));
            let range = start..start + end;
            self.doc.inlines.push(Inline { kind: InlineKind::Url(url), full: range.clone(), range, open: 0, close: 0 });
        }
    }

    fn finish(mut self) -> Doc {
        self.flush();
        for n in 0..self.doc.lines.len() {
            let text = self.line(n);
            let mut line = self.doc.lines[n];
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
            if let LineKind::Heading(_) = line.kind
                && let rest = &text[line.prefix as usize..]
                && rest.starts_with('#')
            {
                let marks = rest.bytes().take_while(|b| *b == b'#').count();
                let spaces = rest[marks..].len() - rest[marks..].trim_start_matches([' ', '\t']).len();
                line.body += (marks + spaces) as u32;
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
        pieces.sort_by_key(|(line, _)| *line);
        let mut at = 0;
        for n in 0..self.doc.lines.len() {
            let count = pieces[at..].iter().take_while(|(line, _)| *line == n).count();
            self.doc.lines[n].inlines = (at as u32, (at + count) as u32);
            at += count;
        }
        self.doc.inlines = pieces.into_iter().map(|(_, inline)| inline).collect();
    }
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

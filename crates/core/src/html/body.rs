//! The text of a document as HTML. What the parser of Markdown does not know (marker, emoji, bare addresses, the
//! table of contents, numbers of headings) is put in between its events, and the rest is written by its own writer.

use std::{
    collections::HashMap,
    fmt::Write as _,
    ops::Range,
    path::{Path, PathBuf},
};

use base64::Engine as _;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd, html};

use super::{Body, Marks, Purpose, anchor, code, escape, math::Math};
use crate::{markdown::parse_options, syntax::Language};

/// A picture larger than this stays a file of its own.
const LARGEST_PICTURE: u64 = 40 << 20;

pub struct Made {
    pub html: String,
    /// The fonts of the formulas as a style sheet.
    pub fonts: String,
}

pub fn make(text: &str, body: &Body) -> Made {
    let mut writer = Writer {
        body,
        out: vec![Vec::with_capacity(text.len() / 16)],
        math: Math::default(),
        headings: Vec::new(),
        heading: 0,
        notes: HashMap::new(),
        order: Vec::new(),
        code: None,
        meta: None,
        links: 0,
        images: 0,
    };
    let (front, text) = other_front_matter(text);
    if let (Some((language, inside)), true) = (front, body.front_matter) {
        writer.raw(front_matter(language, inside, body));
    }
    let events = pair_marks(read(text, body), &body.marks, &mut Vec::new());
    writer.headings = headings(&events, body.numbers);
    for (event, range) in events {
        writer.event(event, &text[range]);
    }
    let mut html = writer.finish();
    if body.purpose == Purpose::Paste {
        // What is written in the text itself has no such signs any more.
        html = html.replace("<table>", "<table border=\"1\" cellpadding=\"6\" style=\"border-collapse: collapse\">");
    }
    Made { html, fonts: writer.math.style() }
}

/// The text as Pandoc reads it: `==marker==` is `[marker]{.mark}` there. Front matter it does not know goes, and so does
/// the line `[TOC]`; whether there was one is told.
pub fn for_pandoc(text: &str, marks: &Marks) -> (String, bool) {
    let text = other_front_matter(text).1;
    let text = match text.strip_prefix("+++\n").and_then(|rest| Some(&rest[rest.find("\n+++")? + 4..])) {
        Some(rest) => rest,
        None => text,
    };
    let body = Body { marks: Marks { sub_sup: false, ..*marks }, ..Body::default() };
    let mut places = Vec::new();
    pair_marks(read(text, &body), &body.marks, &mut places);
    let mut edits: Vec<(usize, &str)> = places.iter().flat_map(|(a, b)| [(*a, "["), (*b, "]{.mark}")]).collect();
    // An entity before a sign moves it in the source.
    edits.retain(|(at, _)| text[..].get(*at..*at + 2) == Some("=="));
    if edits.len() != places.len() * 2 {
        edits.clear();
    }
    edits.sort_unstable();
    let (mut out, mut done) = (String::with_capacity(text.len() + edits.len() * 8), 0);
    for (at, with) in edits {
        out.push_str(&text[done..at]);
        out.push_str(with);
        done = at + 2;
    }
    out.push_str(&text[done..]);
    let is_toc = |line: &str| line.trim().eq_ignore_ascii_case("[toc]");
    let toc = out.lines().any(is_toc);
    if toc {
        out = out.lines().filter(|line| !is_toc(line)).collect::<Vec<_>>().join("\n");
    }
    (out, toc)
}

fn options(body: &Body) -> Options {
    let mut options = parse_options() | Options::ENABLE_PLUSES_DELIMITED_METADATA_BLOCKS;
    options.set(Options::ENABLE_FOOTNOTES, body.marks.footnotes);
    options.set(Options::ENABLE_MATH, body.marks.math);
    options.set(Options::ENABLE_GFM, body.marks.alerts);
    options.set(Options::ENABLE_SUPERSCRIPT, body.marks.sub_sup);
    options.set(Options::ENABLE_SUBSCRIPT, body.marks.sub_sup);
    options
}

type Piece<'a> = (Event<'a>, Range<usize>);

/// The events, with text that stands in one piece in the source in one piece.
fn read<'a>(text: &'a str, body: &Body) -> Vec<Piece<'a>> {
    let mut events: Vec<Piece<'a>> = Vec::new();
    for (event, range) in Parser::new_ext(text, options(body)).into_offset_iter() {
        if let Event::Text(escaped) = &event
            && range.start > 0
            && text.as_bytes()[range.start - 1] == b'\\'
            && escaped.starts_with(|c: char| c.is_ascii_punctuation())
        {
            // The sign after a `\` stands alone, so that nothing is made of it.
            events.push((Event::Text(escaped[..1].to_string().into()), range.start..range.start));
            if escaped.len() > 1 {
                events.push((Event::Text(escaped[1..].to_string().into()), range.start + 1..range.end));
            }
        } else if let (Event::Text(more), Some((Event::Text(before), last))) = (&event, events.last_mut())
            && last.end == range.start
        {
            let mut whole = before.to_string();
            whole.push_str(more);
            *before = whole.into();
            last.end = range.end;
        } else {
            events.push((event, range));
        }
    }
    events
}

/// A mark the parser does not know, or not in the middle of a word: the sign and the tag it becomes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Own {
    Marker,
    Sup,
    Sub,
}

impl Own {
    fn sign(self) -> &'static str {
        match self {
            Self::Marker => "==",
            Self::Sup => "^",
            Self::Sub => "~",
        }
    }

    fn tags(self) -> (&'static str, &'static str) {
        match self {
            Self::Marker => ("<mark>", "</mark>"),
            Self::Sup => ("<sup>", "</sup>"),
            Self::Sub => ("<sub>", "</sub>"),
        }
    }
}

const OWN: [Own; 3] = [Own::Marker, Own::Sup, Own::Sub];

/// Pairs `==marker==`, `x^2^` and `H~2~O`. Both signs must stand in the same piece of the text; other marks may stand
/// between them.
fn pair_marks<'a>(events: Vec<Piece<'a>>, marks: &Marks, places: &mut Vec<(usize, usize)>) -> Vec<Piece<'a>> {
    let wanted: Vec<Own> =
        OWN.into_iter().filter(|own| if *own == Own::Marker { marks.highlight } else { marks.sub_sup }).collect();
    let has = |text: &str| wanted.iter().any(|own| text.contains(own.sign()));
    if !events.iter().any(|(e, _)| matches!(e, Event::Text(t) if has(t))) {
        return events;
    }
    struct Sign {
        own: Own,
        at: usize,
        /// Counted from the beginning of the source, if nothing in the piece is written differently there.
        source: usize,
        inside: usize,
        opens: bool,
        closes: bool,
    }
    let mut out: Vec<Piece<'a>> = Vec::with_capacity(events.len());
    let mut signs: Vec<Sign> = Vec::new();
    let (mut around, mut next) = (vec![0], 1);
    let mut in_code = false;
    for (event, range) in events {
        match &event {
            Event::Start(tag) => {
                in_code = matches!(tag, Tag::CodeBlock(_) | Tag::MetadataBlock(_));
                around.push(next);
                next += 1;
            }
            Event::End(_) => {
                in_code = false;
                around.pop();
            }
            Event::Text(text) if !in_code && has(text) => {
                let mut put = |part: &str| {
                    if !part.is_empty() {
                        out.push((Event::Text(part.to_string().into()), range.clone()));
                    }
                    out.len()
                };
                let (mut done, mut from) = (0, 0);
                while let Some((at, own)) = wanted
                    .iter()
                    .filter_map(|own| Some((from + text[from..].find(own.sign())?, *own)))
                    .min_by_key(|f| f.0)
                {
                    let sign = own.sign().as_bytes()[0];
                    let count = text[at..].bytes().take_while(|b| *b == sign).count();
                    from = at + count;
                    if count != own.sign().len() {
                        continue;
                    }
                    let (before, after) = (text[..at].chars().next_back(), text[from..].chars().next());
                    put(&text[done..at]);
                    let place = put(own.sign()) - 1;
                    done = from;
                    signs.push(Sign {
                        own,
                        at: place,
                        source: range.start + at,
                        inside: around.last().copied().unwrap_or_default(),
                        opens: after.is_none_or(|c| !c.is_whitespace()),
                        closes: before.is_none_or(|c| !c.is_whitespace()),
                    });
                }
                put(&text[done..]);
                continue;
            }
            _ => {}
        }
        out.push((event, range));
    }
    let mut open: [Option<usize>; OWN.len()] = [None; OWN.len()];
    for n in 0..signs.len() {
        let Sign { own, at, source, inside, opens, closes } = signs[n];
        let slot = &mut open[own as usize];
        let fits = |first: &Sign| {
            // What stands above or below the line is one word.
            let one_word = |(event, _): &Piece<'_>| match event {
                Event::Text(text) => !text.contains(char::is_whitespace),
                event => !matches!(event, Event::SoftBreak | Event::HardBreak),
            };
            first.inside == inside
                && at > first.at + 1
                && (own == Own::Marker || out[first.at..at].iter().all(one_word))
        };
        match *slot {
            Some(first) if closes && fits(&signs[first]) => {
                let (start, end) = own.tags();
                if own == Own::Marker {
                    places.push((signs[first].source, source));
                }
                out[signs[first].at].0 = Event::InlineHtml(start.into());
                out[at].0 = Event::InlineHtml(end.into());
                *slot = None;
            }
            _ if opens => *slot = Some(n),
            _ => {}
        }
    }
    out
}

fn is_own_tag(html: &str) -> bool {
    OWN.iter().any(|own| own.tags().0 == html || own.tags().1 == html)
}

struct Heading {
    level: usize,
    title: String,
    /// Its name in addresses, and its number if headings have any.
    name: String,
    number: String,
}

fn headings(events: &[Piece<'_>], numbers: bool) -> Vec<Heading> {
    let mut all: Vec<Heading> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut counts = [0usize; 6];
    let mut open: Option<(usize, String)> = None;
    for (event, _) in events {
        match event {
            Event::Start(Tag::Heading { level, .. }) => open = Some((*level as usize, String::new())),
            Event::Text(text) | Event::Code(text) | Event::InlineMath(text) => {
                if let Some((_, title)) = &mut open {
                    title.push_str(text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, title)) = &mut open {
                    title.push(' ');
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                let Some((level, title)) = open.take() else { continue };
                let name = anchor(&title);
                let again = seen.entry(name.clone()).or_default();
                let own = if *again == 0 { name.clone() } else { format!("{name}-{again}") };
                *again += 1;
                let mut number = String::new();
                if numbers && level > 1 {
                    counts[level - 1] += 1;
                    counts[level..].fill(0);
                    let parts: Vec<String> = counts[1..level].iter().map(|n| (*n).max(1).to_string()).collect();
                    number = parts.join(".") + if level == 2 { "." } else { "" };
                }
                all.push(Heading { level, title: with_emoji(&title), name: own, number });
            }
            _ => {}
        }
    }
    all
}

struct Writer<'a, 'b> {
    body: &'b Body,
    /// The page, and above it the footnote that is being read.
    out: Vec<Vec<Event<'a>>>,
    math: Math,
    headings: Vec<Heading>,
    /// So many headings have been written.
    heading: usize,
    /// The text of each footnote by its name.
    notes: HashMap<String, Vec<Event<'a>>>,
    /// Footnotes in the order they are spoken of, and how often.
    order: Vec<(String, usize)>,
    code: Option<(String, String)>,
    meta: Option<String>,
    links: usize,
    images: usize,
}

impl<'a> Writer<'a, '_> {
    fn put(&mut self, event: Event<'a>) {
        if let Some(out) = self.out.last_mut() {
            out.push(event);
        }
    }

    fn raw(&mut self, html: String) {
        self.put(Event::Html(html.into()));
    }

    fn inline(&mut self, html: String) {
        self.put(Event::InlineHtml(html.into()));
    }

    fn event(&mut self, event: Event<'a>, source: &'a str) {
        if let Some(meta) = &mut self.meta {
            match event {
                Event::Text(text) => meta.push_str(&text),
                Event::End(TagEnd::MetadataBlock(_)) => {
                    let text = self.meta.take().unwrap_or_default();
                    if self.body.front_matter {
                        let language = if source.starts_with('+') { "toml" } else { "yaml" };
                        self.raw(front_matter(language, &text, self.body));
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some((_, text)) = &mut self.code {
            match event {
                Event::Text(more) => text.push_str(&more),
                Event::End(TagEnd::CodeBlock) => self.end_code(),
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag, source),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text),
            Event::InlineMath(tex) => self.formula(&tex, false),
            Event::DisplayMath(tex) => self.formula(&tex, true),
            Event::FootnoteReference(name) => {
                let at = self.order.iter().position(|(n, _)| **n == *name).unwrap_or_else(|| {
                    self.order.push((name.to_string(), 0));
                    self.order.len() - 1
                });
                self.order[at].1 += 1;
                let (n, times) = (at + 1, self.order[at].1);
                self.inline(format!(
                    "<sup class=\"note\"><a href=\"#note-{n}\" id=\"{}\">{n}</a></sup>",
                    back_name(n, times)
                ));
            }
            Event::SoftBreak if self.body.breaks => self.put(Event::HardBreak),
            Event::Html(html) if self.body.marks.html => {
                let html = self.own_html(&html);
                self.raw(html);
            }
            Event::InlineHtml(html) if is_own_tag(&html) => {
                self.put(Event::InlineHtml(html));
            }
            Event::InlineHtml(html) if self.body.marks.html => {
                let html = self.own_html(&html);
                self.inline(html);
            }
            Event::Html(html) | Event::InlineHtml(html) => self.put(Event::Text(html)),
            Event::TaskListMarker(done) if self.body.purpose == Purpose::Paste => {
                self.put(Event::Text(if done { "☑ " } else { "☐ " }.into()));
            }
            other => self.put(other),
        }
    }

    fn start(&mut self, tag: Tag<'a>, source: &str) {
        match tag {
            Tag::CodeBlock(kind) => {
                let word = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split([' ', ',', '{']).next().unwrap_or_default().trim().to_string()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((word, String::new()));
            }
            Tag::MetadataBlock(_) => self.meta = Some(String::new()),
            Tag::Heading { level, .. } => {
                let Some(heading) = self.headings.get(self.heading) else { return };
                let mut html = format!("<{level} id=\"");
                escape(&heading.name, &mut html);
                html.push_str("\">");
                if !heading.number.is_empty() {
                    let _ = write!(html, "<span class=\"number\">{}</span> ", heading.number);
                }
                self.heading += 1;
                self.raw(html);
            }
            Tag::HtmlBlock if !self.body.marks.html => self.put(Event::Start(Tag::Paragraph)),
            Tag::Paragraph if self.body.contents.is_some() && source.trim().eq_ignore_ascii_case("[toc]") => {
                self.put(Event::Start(Tag::HtmlBlock));
            }
            Tag::BlockQuote(Some(kind)) => {
                let (n, class) = match kind {
                    BlockQuoteKind::Note => (0, "info"),
                    BlockQuoteKind::Tip => (1, "tip"),
                    BlockQuoteKind::Important => (2, "important"),
                    BlockQuoteKind::Warning => (3, "warning"),
                    BlockQuoteKind::Caution => (4, "caution"),
                };
                let mut html = format!("<blockquote class=\"alert {class}\">\n<p class=\"title\"><strong>");
                escape(&self.body.alerts[n], &mut html);
                html.push_str("</strong></p>\n");
                self.raw(html);
            }
            Tag::FootnoteDefinition(name) => {
                self.out.push(vec![Event::Text(name.into_string().into())]);
            }
            Tag::Link { link_type, dest_url, title, id } => {
                self.links += 1;
                let dest_url = if matches!(link_type, LinkType::Email) {
                    dest_url
                } else {
                    whole_address(&dest_url, self.body.folder.as_deref()).map_or(dest_url, Into::into)
                };
                self.put(Event::Start(Tag::Link { link_type, dest_url, title, id }));
            }
            Tag::Image { link_type, dest_url, title, id } => {
                self.images += 1;
                let dest_url = self.picture(&dest_url).map_or(dest_url, Into::into);
                self.put(Event::Start(Tag::Image { link_type, dest_url, title, id }));
            }
            other => self.put(Event::Start(other)),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(level) => self.raw(format!("</{level}>\n")),
            TagEnd::Paragraph
                if matches!(self.out.last().and_then(|o| o.last()), Some(Event::Start(Tag::HtmlBlock))) =>
            {
                let html = self.table_of_contents();
                self.raw(html);
                self.put(Event::End(TagEnd::HtmlBlock));
            }
            TagEnd::HtmlBlock if !self.body.marks.html => self.put(Event::End(TagEnd::Paragraph)),
            TagEnd::FootnoteDefinition => {
                let mut inside = if self.out.len() > 1 { self.out.pop().unwrap_or_default() } else { return };
                if let Event::Text(name) = inside.remove(0) {
                    self.notes.insert(name.to_string(), inside);
                }
            }
            other => {
                match other {
                    TagEnd::Link => self.links -= 1,
                    TagEnd::Image => self.images -= 1,
                    _ => {}
                }
                self.put(Event::End(other));
            }
        }
    }

    /// Looks for emoji and bare addresses.
    fn text(&mut self, text: &str) {
        // The line `[TOC]` itself.
        if matches!(self.out.last().and_then(|o| o.last()), Some(Event::Start(Tag::HtmlBlock)))
            && text.trim().eq_ignore_ascii_case("[toc]")
        {
            return;
        }
        if self.links > 0 || self.images > 0 {
            return self.put(Event::Text(with_emoji(text).into()));
        }
        let mut done = 0;
        for (range, address) in addresses(text) {
            if range.start > done {
                self.put(Event::Text(with_emoji(&text[done..range.start]).into()));
            }
            let mut html = String::from("<a href=\"");
            escape(&address, &mut html);
            html.push_str("\">");
            escape(&text[range.clone()], &mut html);
            html.push_str("</a>");
            self.inline(html);
            done = range.end;
        }
        if done < text.len() {
            self.put(Event::Text(with_emoji(&text[done..]).into()));
        }
    }

    fn formula(&mut self, tex: &str, display: bool) {
        let mut html = String::new();
        match (self.body.purpose, display) {
            (Purpose::Page, true) => {
                html.push_str("<span class=\"formula\">");
                self.math.draw(tex, true, &mut html);
                html.push_str("</span>");
            }
            (Purpose::Page, false) => self.math.draw(tex, false, &mut html),
            (Purpose::Paste, _) => {
                let mark = if display { "$$" } else { "$" };
                escape(&format!("{mark}{}{mark}", tex.trim()), &mut html);
            }
            (Purpose::Source, _) => {
                let (class, open, close) = if display { ("display", "\\[", "\\]") } else { ("inline", "\\(", "\\)") };
                let _ = write!(html, "<span class=\"math {class}\">{open}");
                escape(tex.trim(), &mut html);
                let _ = write!(html, "{close}</span>");
            }
        }
        self.inline(html);
    }

    fn end_code(&mut self) {
        let Some((word, text)) = self.code.take() else { return };
        let (marks, purpose) = (self.body.marks, self.body.purpose);
        if marks.math && purpose == Purpose::Page && word.eq_ignore_ascii_case("math") {
            let mut html = String::from("<p><span class=\"formula\">");
            self.math.draw(&text, true, &mut html);
            html.push_str("</span></p>\n");
            return self.raw(html);
        }
        if marks.diagrams
            && purpose == Purpose::Page
            && let Some(kind) = folio_diagrams::Kind::of(&word)
            && let Ok(drawing) = folio_diagrams::draw(kind, &text, &diagram_style())
        {
            return self.raw(format!("<figure class=\"diagram\">{}</figure>\n", drawing.svg));
        }
        self.raw(code::block(Language::by_word(&word), &word, text.trim_end_matches('\n'), purpose));
    }

    fn table_of_contents(&self) -> String {
        let Some(contents) = &self.body.contents else { return String::new() };
        let least = if contents.first_level { 1 } else { 2 };
        let shown: Vec<&Heading> = self.headings.iter().filter(|h| h.level >= least).collect();
        let mut out = String::from("<nav class=\"contents\">\n");
        if !contents.title.trim().is_empty() {
            out.push_str("<p class=\"title\">");
            escape(contents.title.trim(), &mut out);
            out.push_str("</p>\n");
        }
        // The levels the lists that are open stand for.
        let mut open: Vec<usize> = Vec::new();
        for heading in shown {
            while open.last().is_some_and(|level| *level > heading.level) && open.len() > 1 {
                open.pop();
                out.push_str("</li>\n</ul>\n");
            }
            if open.last().is_some_and(|level| *level >= heading.level) {
                out.push_str("</li>\n");
                *open.last_mut().expect("there is one") = heading.level;
            } else {
                open.push(heading.level);
                out.push_str("<ul>\n");
            }
            out.push_str("<li><a href=\"#");
            escape(&heading.name, &mut out);
            out.push_str("\">");
            if !heading.number.is_empty() {
                let _ = write!(out, "{} ", heading.number);
            }
            escape(&heading.title, &mut out);
            out.push_str("</a>");
        }
        for _ in open {
            out.push_str("</li>\n</ul>\n");
        }
        out.push_str("</nav>\n");
        out
    }

    fn finish(&mut self) -> String {
        while self.out.len() > 1 {
            self.end(TagEnd::FootnoteDefinition);
        }
        let mut page = String::new();
        html::push_html(&mut page, self.out.pop().unwrap_or_default().into_iter());
        // A note nobody speaks of is not thrown away either.
        let mut left: Vec<String> =
            self.notes.keys().filter(|n| !self.order.iter().any(|o| o.0 == **n)).cloned().collect();
        left.sort();
        self.order.extend(left.into_iter().map(|name| (name, 0)));
        if self.notes.is_empty() {
            return page;
        }
        page.push_str("<section class=\"notes\">\n<ol>\n");
        for (at, (name, times)) in std::mem::take(&mut self.order).into_iter().enumerate() {
            let n = at + 1;
            let mut note = String::new();
            html::push_html(&mut note, self.notes.remove(&name).unwrap_or_default().into_iter());
            let mut back = String::new();
            for time in 1..=times {
                let _ = write!(back, " <a class=\"back\" href=\"#{}\">↩</a>", back_name(n, time));
            }
            // Behind the last words, not under them.
            let note = note.trim_end();
            let note = match note.strip_suffix("</p>") {
                Some(open) => format!("{open}{back}</p>"),
                None => format!("{note}{back}"),
            };
            let _ = writeln!(page, "<li id=\"note-{n}\">{note}</li>");
        }
        page.push_str("</ol>\n</section>\n");
        page
    }

    // ---- addresses -----------------------------------------------------------------------------

    fn picture(&self, address: &str) -> Option<String> {
        let folder = self.body.folder.as_deref()?;
        let path = local(address, folder)?;
        if self.body.pictures_inside
            && let Some(inside) = inside(&path)
        {
            return Some(inside);
        }
        whole_address(address, Some(folder))
    }

    /// The person's own HTML, with its pictures found.
    fn own_html(&self, html: &str) -> String {
        let lower = html.to_ascii_lowercase();
        if self.body.folder.is_none() || !lower.contains("src=") {
            return html.to_string();
        }
        let (mut out, mut done, mut at) = (String::new(), 0, 0);
        while let Some(found) = lower[at..].find("src=") {
            let from = at + found + 4;
            at = from;
            let Some(quote) = html[from..].chars().next().filter(|c| matches!(c, '"' | '\'')) else { continue };
            let Some(length) = html[from + 1..].find(quote) else { break };
            let range = from + 1..from + 1 + length;
            if let Some(address) = self.picture(&html[range.clone()].replace("&amp;", "&")) {
                out.push_str(&html[done..range.start]);
                escape(&address, &mut out);
                done = range.end;
            }
            at = range.end;
        }
        out.push_str(&html[done..]);
        out
    }
}

fn back_name(note: usize, time: usize) -> String {
    if time == 1 { format!("note-back-{note}") } else { format!("note-back-{note}-{time}") }
}

/// Diagrams are always drawn dark on light: they lie on a sheet of their own.
fn diagram_style() -> folio_diagrams::Style {
    folio_diagrams::Style {
        dark: false,
        paper: [0xFF, 0xFF, 0xFF],
        panel: [0xF4, 0xF6, 0xF8],
        ink: [0x1F, 0x23, 0x28],
        soft: [0x59, 0x63, 0x6E],
        line: [0xB9, 0xC1, 0xCA],
        accent: [0x2B, 0x69, 0xDB],
        font: "Segoe UI".into(),
        font_size: 14.0,
    }
}

fn front_matter(language: &str, text: &str, body: &Body) -> String {
    let made = code::block(Language::by_word(language), language, text.trim_matches('\n'), body.purpose);
    if body.purpose == Purpose::Page { made.replacen("<pre>", "<pre class=\"front\">", 1) } else { made }
}

/// JSON at the beginning, between `;;;` or as a whole object. The parser of Markdown knows the other two kinds.
fn other_front_matter(text: &str) -> (Option<(&'static str, &str)>, &str) {
    if let Some(rest) = text.strip_prefix(";;;\n")
        && let Some(end) = rest.find("\n;;;")
        && rest[end + 4..].starts_with(['\n', '\r']) | rest[end + 4..].is_empty()
    {
        return (Some(("json", &rest[..end])), &rest[end + 4..]);
    }
    if text.starts_with("{\n")
        && let Some(end) = text.find("\n}")
        && text[end + 2..].starts_with('\n') | text[end + 2..].is_empty()
    {
        return (Some(("json", &text[..end + 2])), &text[end + 2..]);
    }
    (None, text)
}

/// `:smile:` as what it stands for.
fn with_emoji(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(':') {
        let name = rest[at + 1..].split(':').next().unwrap_or_default();
        let closed = rest.as_bytes().get(at + 1 + name.len()) == Some(&b':');
        let fits = closed
            && (1..40).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b));
        match emojis::get_by_shortcode(name).filter(|_| fits) {
            Some(emoji) => {
                out.push_str(&rest[..at]);
                out.push_str(emoji.as_str());
                rest = &rest[at + name.len() + 2..];
            }
            None => {
                out.push_str(&rest[..=at]);
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Bare addresses in a text: where they stand and where they lead.
fn addresses(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found: Vec<(Range<usize>, String)> = Vec::new();
    for begin in ["https://", "http://", "ftp://", "www."] {
        let mut from = 0;
        while let Some(at) = text[from..].find(begin).map(|at| from + at) {
            from = at + begin.len();
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | '-' | '_')) {
                continue;
            }
            let long = text[at..].find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'));
            let mut end = at + long.unwrap_or(text.len() - at);
            loop {
                let word = &text[at..end];
                let shut = word.ends_with(')') && word.matches(')').count() > word.matches('(').count();
                match word.chars().next_back() {
                    Some(last) if shut || ".,;:!?'*_~»]".contains(last) => end -= last.len_utf8(),
                    _ => break,
                }
            }
            if end <= at + begin.len() {
                continue;
            }
            let address = format!("{}{}", if begin == "www." { "https://" } else { "" }, &text[at..end]);
            found.push((at..end, address));
            from = end;
        }
    }
    found.sort_by_key(|(range, _)| range.start);
    found.dedup_by(|next, before| next.0.start < before.0.end);
    found
}

/// The file on this computer an address speaks of.
fn local(address: &str, folder: &Path) -> Option<PathBuf> {
    if address.is_empty() || address.starts_with('#') || address.starts_with("//") {
        return None;
    }
    if let Some(rest) = address.strip_prefix("file:///") {
        return Some(PathBuf::from(plain(rest)));
    }
    // One letter before the colon is a drive, more are https, mailto, data.
    if let Some((scheme, _)) = address.split_once(':')
        && scheme.len() > 1
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    {
        return None;
    }
    let path = plain(address);
    let whole = folder.join(&path);
    if whole.exists() {
        return Some(whole);
    }
    // `a.png?raw=true`
    Some(folder.join(path.split(['?', '#']).next().unwrap_or_default()))
}

/// `a%20b` as `a b`.
fn plain(address: &str) -> String {
    let bytes = address.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| address.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| address.to_string())
}

/// `pictures/a.png` as `file:///C:/texts/pictures/a.png`.
fn whole_address(address: &str, folder: Option<&Path>) -> Option<String> {
    let path = local(address, folder?)?;
    let tail = address.split_once('#').map(|(_, heading)| heading).filter(|_| !path.exists());
    let mut out = file_address(&path);
    if let Some(tail) = tail {
        out.push('#');
        out.push_str(tail);
    }
    Some(out)
}

/// The address of a file as a browser reads it.
pub fn file_address(path: &Path) -> String {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => drop(clean.pop()),
            std::path::Component::CurDir => {}
            other => clean.push(other),
        }
    }
    let text = clean.to_string_lossy().replace('\\', "/");
    let (mut out, text) = match text.strip_prefix("//") {
        Some(share) => (String::from("file://"), share.to_string()),
        None => (String::from("file:///"), text.trim_start_matches('/').to_string()),
    };
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/:!$&'()*+,;=@".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// A picture as an address that holds the picture itself.
fn inside(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    let kind = match extension.as_str() {
        "png" | "gif" | "webp" | "bmp" | "avif" => extension.as_str(),
        "jpg" | "jpeg" | "jfif" => "jpeg",
        "svg" => "svg+xml",
        "ico" => "x-icon",
        _ => return None,
    };
    if std::fs::metadata(path).ok()?.len() > LARGEST_PICTURE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

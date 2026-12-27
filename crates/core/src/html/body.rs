//! The text of a document as HTML. What the parser of Markdown does not know (marker, emoji, bare addresses, the
//! table of contents, numbers of headings) is put in between its events, and the rest is written by its own writer.

use std::{
    borrow::Cow,
    collections::HashMap,
    fmt::Write as _,
    ops::Range,
    path::{Path, PathBuf},
};

use base64::Engine as _;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, html};

use super::{Anchors, Body, Marks, Purpose, clean, code, escape, is_script, math::Math};
use crate::{
    file::is_far,
    kinds::FileKind,
    links,
    markdown::{MetaForm, address_end, doubled, formulas, front, parse_options, undoubled},
    syntax::Language,
};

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
        called: HashMap::new(),
        code: None,
        links: Vec::new(),
        images: 0,
        embeds: Vec::new(),
        has_own_html: false,
    };
    // Only the very beginning has properties: a text between two rules further down is text.
    let mut text = text;
    if let Some((form, inside, rest)) = front(text) {
        if body.front_matter {
            writer.raw(front_matter(form, inside, body));
        }
        text = rest;
    }
    let events = pair_marks(read(text, body), &body.marks, &mut Vec::new());
    writer.headings = headings(&events, body.numbers);
    for (event, range) in events {
        writer.event(event, &text[range]);
    }
    let mut html = writer.finish();
    // A page of ours forbids whatever is in it to run; elsewhere nobody does. But no rule of a page keeps the browser from
    // being sent away.
    let guarded = body.purpose == Purpose::Page;
    if writer.has_own_html && (!guarded || clean::leads_away(&html)) {
        html = clean::clean(&html, guarded);
    }
    if body.purpose == Purpose::Paste {
        // What is written in the text itself has no such signs any more.
        html = html.replace("<table>", "<table border=\"1\" cellpadding=\"6\" style=\"border-collapse: collapse\">");
    }
    Made { html, fonts: writer.math.style() }
}

/// The text as Pandoc reads it: `==marker==` is `[marker]{.mark}` there. Front matter it does not know goes, and so does
/// the line `[TOC]`; whether there was one is told.
pub fn for_pandoc(text: &str, marks: &Marks) -> (String, bool) {
    let (properties, text) = match front(text) {
        Some((MetaForm::Yaml, _, rest)) => text.split_at(text.len() - rest.len()),
        Some((_, _, rest)) => ("", rest),
        None => ("", text),
    };
    let body = Body { marks: Marks { sub_sup: false, ..*marks }, ..Body::default() };
    let mut places = Vec::new();
    let events = read(text, &body);
    let calls: Vec<_> = events.iter().flat_map(|(event, range)| plain_link(event, range)).collect();
    pair_marks(events, &body.marks, &mut places);
    let of_mark = |at: usize, with: &str| (at..at + 2, with.to_string());
    let mut edits: Vec<(Range<usize>, String)> =
        places.iter().flat_map(|(a, b)| [of_mark(*a, "["), of_mark(*b, "]{.mark}")]).collect();
    // An entity before a sign moves it in the source.
    edits.retain(|(at, _)| text.get(at.clone()) == Some("=="));
    if edits.len() != places.len() * 2 {
        edits.clear();
    }
    edits.extend(calls);
    edits.sort_unstable_by_key(|(at, _)| at.start);
    let mut out = String::with_capacity(properties.len() + text.len() + edits.len() * 8);
    out.push_str(properties);
    let mut done = 0;
    for (at, with) in edits.into_iter() {
        if at.start >= done {
            out.push_str(&text[done..at.start]);
            out.push_str(&with);
            done = at.end;
        }
    }
    out.push_str(&text[done..]);
    let is_toc = |line: &str| line.trim().eq_ignore_ascii_case("[toc]");
    let toc = out.lines().any(is_toc);
    if toc {
        out = out.lines().filter(|line| !is_toc(line)).collect::<Vec<_>>().join("\n");
    }
    (out, toc)
}

/// What makes `[words](Note.md)` out of `[[Note|words]]` that begins here: other text for its beginning and for its end.
fn plain_link(event: &Event<'_>, range: &Range<usize>) -> Vec<(Range<usize>, String)> {
    let (name, has_words, marks) = match event {
        Event::Start(Tag::Link { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. }) => {
            (dest_url, *has_pothole, 2)
        }
        Event::Start(Tag::Image { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. }) => {
            (dest_url, *has_pothole, 3)
        }
        _ => return Vec::new(),
    };
    if !links::is_call(name) {
        return Vec::new();
    }
    let words = range.start + marks + name.len() + 1;
    let (from, to) = match has_words {
        true if words + 2 < range.end => (words, range.end - 2),
        true => (range.start + marks, range.end - 3),
        false => (range.start + marks, range.end - 2),
    };
    let open = if marks > 2 && is_picture(name) { "![" } else { "[" };
    let close = format!("]({})", links::address_of(&links::called(name)));
    vec![(range.start..from, open.into()), (to..range.end, close)]
}

fn is_picture(name: &str) -> bool {
    FileKind::of(Path::new(name)) == FileKind::Image
}

fn options(body: &Body) -> Options {
    let mut options = parse_options();
    options.set(Options::ENABLE_FOOTNOTES, body.marks.footnotes);
    options.set(Options::ENABLE_MATH, body.marks.math);
    options.set(Options::ENABLE_GFM, body.marks.alerts);
    options.set(Options::ENABLE_WIKILINKS, body.marks.wiki);
    options.set(Options::ENABLE_SUPERSCRIPT, body.marks.sub_sup);
    options.set(Options::ENABLE_SUBSCRIPT, body.marks.sub_sup);
    options
}

type Piece<'a> = (Event<'a>, Range<usize>);

/// What the parser says. Formulas that take whole lines are kept from it, as in the editor: for it an empty line or a line
/// that begins with a minus would be the end of one.
fn parse<'a>(text: &'a str, body: &Body) -> Vec<Piece<'a>> {
    let (formulas, covered) = if body.marks.math { formulas(text) } else { (Vec::new(), Cow::Borrowed(text)) };
    let twice = match doubled(&covered) {
        Cow::Owned(twice) if body.marks.wiki => Some(twice),
        _ => None,
    };
    let is_twice = twice.is_some();
    match twice.map_or(covered, Cow::Owned) {
        Cow::Borrowed(text) => Parser::new_ext(text, options(body)).into_offset_iter().collect(),
        Cow::Owned(covered) => {
            let events = Parser::new_ext(&covered, options(body)).into_offset_iter();
            let events = events.map(|(event, range)| (if is_twice { with_brackets(event) } else { event }, range));
            uncover(events.map(|(event, range)| (event.into_static(), range)), text, &formulas)
        }
    }
}

/// The brackets that were covered up are letters again.
fn with_brackets(event: Event<'_>) -> Event<'_> {
    let back = |text: CowStr<'_>| undoubled(&text).into_owned().into();
    match event {
        Event::Text(text) => Event::Text(back(text)),
        Event::Code(text) => Event::Code(back(text)),
        Event::Html(text) => Event::Html(back(text)),
        Event::InlineHtml(text) => Event::InlineHtml(back(text)),
        Event::InlineMath(text) => Event::InlineMath(back(text)),
        event => event,
    }
}

/// Puts the formulas back in the places where they were covered up.
fn uncover<'a>(
    events: impl Iterator<Item = Piece<'a>>,
    text: &'a str,
    formulas: &[(Range<usize>, String)],
) -> Vec<Piece<'a>> {
    let mut out: Vec<Piece<'a>> = Vec::new();
    // The formula we are at, and whether it is written already.
    let (mut now, mut written) = (0, false);
    // Code and HTML have no formulas: there the text is as it was.
    let mut plain = false;
    // The end of a paragraph, which may be only an empty line in a formula.
    let mut ended: Option<Piece<'a>> = None;
    for (event, range) in events {
        let is_tag = matches!(event, Event::Start(_) | Event::End(_));
        while !is_tag && formulas.get(now).is_some_and(|(place, _)| place.end <= range.start) {
            (now, written) = (now + 1, false);
        }
        let Some((place, tex)) = formulas.get(now) else {
            out.extend(ended.take());
            out.push((event, range));
            continue;
        };
        match ended.take() {
            Some(_) if matches!(event, Event::Start(Tag::Paragraph)) && range.start < place.end => continue,
            end => out.extend(end),
        }
        let covered = range.start < place.end && range.end > place.start;
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock) => plain = true,
            Event::End(TagEnd::CodeBlock | TagEnd::HtmlBlock) => plain = false,
            Event::End(TagEnd::Paragraph) if written && range.end < place.end => {
                ended = Some((event, range));
                continue;
            }
            Event::Text(_) if covered && plain => {
                out.push((Event::Text(text[range.clone()].into()), range));
                continue;
            }
            Event::Html(_) if covered && plain => {
                out.push((Event::Html(text[range.clone()].into()), range));
                continue;
            }
            _ if covered && !is_tag => {
                if !written {
                    out.push((Event::DisplayMath(tex.clone().into()), place.clone()));
                    written = true;
                }
                continue;
            }
            _ => {}
        }
        out.push((event, range));
    }
    out.extend(ended);
    out
}

/// The events, with text that stands in one piece in the source in one piece.
fn read<'a>(text: &'a str, body: &Body) -> Vec<Piece<'a>> {
    let mut events: Vec<Piece<'a>> = Vec::new();
    // The text that has come so far in one piece.
    let mut run: Option<(Cow<'a, str>, Range<usize>)> = None;
    let whole = |(text, range): (Cow<'a, str>, Range<usize>)| (Event::Text(text.into()), range);
    for (event, range) in parse(text, body) {
        let Event::Text(part) = event else {
            events.extend(run.take().map(whole));
            events.push((event, range));
            continue;
        };
        if range.start > 0
            && text.as_bytes()[range.start - 1] == b'\\'
            && part.starts_with(|c: char| c.is_ascii_punctuation())
        {
            // The sign after a `\` stands alone, so that nothing is made of it.
            events.extend(run.take().map(whole));
            events.push((Event::Text(part[..1].to_string().into()), range.start..range.start));
            if part.len() > 1 {
                run = Some((part[1..].to_string().into(), range.start + 1..range.end));
            }
        } else if let Some((before, last)) = &mut run
            && last.end == range.start
        {
            before.to_mut().push_str(&part);
            last.end = range.end;
        } else {
            events.extend(run.replace((part.into(), range)).map(whole));
        }
    }
    events.extend(run.map(whole));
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
                in_code = matches!(tag, Tag::CodeBlock(_));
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
    let mut names = Anchors::default();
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
                let name = names.name(&title);
                let mut number = String::new();
                if numbers && level > 1 {
                    counts[level - 1] += 1;
                    counts[level..].fill(0);
                    let parts: Vec<String> = counts[1..level].iter().map(|n| (*n).max(1).to_string()).collect();
                    number = parts.join(".") + if level == 2 { "." } else { "" };
                }
                all.push(Heading { level, title: with_emoji(&title), name, number });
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
    /// Where each of them stands there.
    called: HashMap<String, usize>,
    code: Option<(String, String)>,
    /// The links that are open. Of those that are not written as links: what stands at their end instead.
    links: Vec<Option<&'static str>>,
    images: usize,
    /// The images that are open: whether each is a link, as `![[Note]]` is.
    embeds: Vec<bool>,
    /// Tags of the person's own are among the rest.
    has_own_html: bool,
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
                let order = &mut self.order;
                let at = *self.called.entry(name.to_string()).or_insert_with(|| {
                    order.push((name.to_string(), 0));
                    order.len() - 1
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
                self.has_own_html = true;
                let html = self.own_html(&html);
                self.raw(html);
            }
            Event::InlineHtml(html) if is_own_tag(&html) => {
                self.put(Event::InlineHtml(html));
            }
            Event::InlineHtml(html) if self.body.marks.html => {
                self.has_own_html = true;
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
            Tag::Link { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. } => {
                self.call(&dest_url, has_pothole);
            }
            Tag::Image { link_type: LinkType::WikiLink { has_pothole }, dest_url, .. } if !is_picture(&dest_url) => {
                self.embeds.push(true);
                self.call(&dest_url, has_pothole);
            }
            Tag::Link { link_type, dest_url, title, id } => {
                // `[a](javascript:…)`: only its words stay.
                self.links.push(is_script(&dest_url).then_some(""));
                if self.links.last() != Some(&None) {
                    return;
                }
                let dest_url = if matches!(link_type, LinkType::Email) {
                    dest_url
                } else {
                    whole_address(&dest_url, self.body.folder.as_deref()).map_or(dest_url, Into::into)
                };
                self.put(Event::Start(Tag::Link { link_type, dest_url, title, id }));
            }
            Tag::Image { link_type, dest_url, title, id } => {
                self.images += 1;
                self.embeds.push(false);
                let is_call = matches!(link_type, LinkType::WikiLink { .. });
                let dest_url = if is_call { links::address_of(&links::called(&dest_url)).into() } else { dest_url };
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
                    // Of two notes with one name the first is meant, as with addresses.
                    self.notes.entry(name.to_string()).or_insert(inside);
                }
            }
            TagEnd::Link => match self.links.pop().flatten() {
                Some("") => {}
                Some(close) => self.put(Event::Text(close.into())),
                None => self.put(Event::End(tag)),
            },
            TagEnd::Image if self.embeds.pop() == Some(true) => self.end(TagEnd::Link),
            TagEnd::Image => {
                self.images -= 1;
                self.put(Event::End(tag));
            }
            other => self.put(Event::End(other)),
        }
    }

    /// `[[Note]]` or `[[Note|words]]`: a link to the file of the note, which is taken to lie beside the text.
    fn call(&mut self, name: &str, has_words: bool) {
        if !links::is_call(name) {
            self.links.push(Some("]]"));
            let open = if has_words { format!("[[{name}|") } else { "[[".into() };
            return self.put(Event::Text(open.into()));
        }
        self.links.push(None);
        let address = links::address_of(&links::called(name));
        let dest_url = whole_address(&address, self.body.folder.as_deref()).unwrap_or(address).into();
        let link = Tag::Link { link_type: LinkType::Inline, dest_url, title: "".into(), id: "".into() };
        self.put(Event::Start(link));
    }

    /// Looks for emoji and bare addresses.
    fn text(&mut self, text: &str) {
        // The line `[TOC]` itself.
        if matches!(self.out.last().and_then(|o| o.last()), Some(Event::Start(Tag::HtmlBlock)))
            && text.trim().eq_ignore_ascii_case("[toc]")
        {
            return;
        }
        if !self.links.is_empty() || self.images > 0 {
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
            && let Some(kind) = bolttext_diagrams::Kind::of(&word)
            && let Ok(drawing) = bolttext_diagrams::draw(kind, &text, &diagram_style())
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
        let mut left: Vec<String> = self.notes.keys().filter(|n| !self.called.contains_key(*n)).cloned().collect();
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
fn diagram_style() -> bolttext_diagrams::Style {
    bolttext_diagrams::Style {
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

fn front_matter(form: MetaForm, text: &str, body: &Body) -> String {
    let language = match form {
        MetaForm::Yaml => "yaml",
        MetaForm::Toml => "toml",
        MetaForm::Json => "json",
    };
    let made = code::block(Language::by_word(language), language, text.trim_matches('\n'), body.purpose);
    if body.purpose == Purpose::Page { made.replacen("<pre>", "<pre class=\"front\">", 1) } else { made }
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
            let end = at + address_end(&text[at..]);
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

/// The file on this computer an address speaks of, or on the one where the text lies.
fn local(address: &str, folder: &Path) -> Option<PathBuf> {
    if address.is_empty() || address.starts_with('#') || address.starts_with("//") {
        return None;
    }
    // `file:///C:/a.png` on Windows, `file:///home/a.png` elsewhere, where the slash belongs to the path.
    if let Some(rest) = address.strip_prefix(if cfg!(windows) { "file:///" } else { "file://" })
        && (cfg!(windows) || rest.starts_with('/'))
    {
        return Some(PathBuf::from(plain(rest))).filter(|path| !is_far(path, Some(folder)));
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
    // The question whether it exists would go to the other computer already.
    if is_far(&whole, Some(folder)) {
        return None;
    }
    if whole.exists() {
        return Some(whole);
    }
    // `a.png?raw=true`
    Some(folder.join(path.split(['?', '#']).next().unwrap_or_default()))
}

/// `a%20b` as `a b`. An address that is no text then stays as it is.
pub fn plain(address: &str) -> String {
    let bytes = address.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| address.get(at + 1..at + 3))
            .flatten()
            // A number may have a "+" before it, a code may not.
            .filter(|hex| !hex.starts_with('+'))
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
    let text = clean.to_string_lossy();
    // Elsewhere a backslash is a letter of the name like any other.
    let text = if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() };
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Nothing is asked here that would leave this computer: only which path comes out.
    #[test]
    fn files_on_other_computers_are_no_files_of_ours() {
        let dir = tempfile::tempdir().unwrap();
        let of = |address: &str| local(address, dir.path());
        for far in [
            "//nas/a/b.png",
            r"\\nas\a\b.png",
            "%5C%5Cnas%5Ca%5Cb.png",
            "%2F%2Fnas/a/b.png",
            "file://nas/a/b.png",
            "file://///nas/a/b.png",
            "file:///%5C%5Cnas/a/b.png",
            r"\\?\UNC\nas\a\b.png",
        ] {
            assert_eq!(of(far), None, "{far}");
        }
        assert_eq!(of("a/b.png?raw=true"), Some(dir.path().join("a/b.png")));
        assert_eq!(of("file:///C:/a%20b.png"), Some("C:/a b.png".into()));
        assert_eq!(of("file:////nas/a/b.png"), Some("/nas/a/b.png".into()), "a folder of this disk");
    }
}

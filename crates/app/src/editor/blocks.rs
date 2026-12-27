//! Commands on whole blocks: what a paragraph becomes, what stands beside it, what is taken away.
//!
//! A command given twice takes itself back, and nothing that was written is ever lost.

use std::{collections::HashSet, ops::Range, sync::Arc};

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Alert, Block, BlockKind, Doc, LineKind, List, ListKind, Part, offset},
};
use gpui_kit::Context;

use super::Editor;
use crate::settings::Settings;

/// Small edits of one step while they are gathered.
#[derive(Default)]
pub(super) struct Edits {
    all: Vec<(Range<usize>, String)>,
    /// Empty lines that part two blocks. They come before anything else that is put there.
    gaps: Vec<(Range<usize>, String)>,
    /// Lines that have got such a line before them already.
    parted: HashSet<usize>,
}

impl Edits {
    pub fn put(&mut self, at: usize, text: impl Into<String>) {
        self.change(at..at, text);
    }

    pub fn cut(&mut self, range: Range<usize>) {
        self.change(range, "");
    }

    pub fn change(&mut self, range: Range<usize>, text: impl Into<String>) {
        let text = text.into();
        if !range.is_empty() || !text.is_empty() {
            self.all.push((range, text));
        }
    }

    pub fn done(mut self) -> Vec<(Range<usize>, String)> {
        // What is put somewhere stands before what is taken away from there.
        self.gaps.append(&mut self.all);
        self.gaps.sort_by_key(|(range, _)| (range.start, range.end));
        self.gaps
    }
}

/// What a comment on a line's margin is written as.
pub(super) fn alert_sign(alert: Alert) -> &'static str {
    match alert {
        Alert::Note => "[!NOTE]",
        Alert::Tip => "[!TIP]",
        Alert::Important => "[!IMPORTANT]",
        Alert::Warning => "[!WARNING]",
        Alert::Caution => "[!CAUTION]",
    }
}

/// Where the sign `>` of the `depth`-th quote stands in a line, with the space after it.
fn quote_sign(text: &str, depth: usize) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let (mut at, mut seen) = (0, 0);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b' ' | b'\t' => at += 1,
            b'>' => {
                seen += 1;
                if seen == depth {
                    return Some(at..at + 1 + (bytes.get(at + 1) == Some(&b' ')) as usize);
                }
                at += 1;
            }
            b'-' | b'*' | b'+' if bytes.get(at + 1) == Some(&b' ') => at += 1,
            b'0'..=b'9' => {
                at += bytes[at..].iter().take_while(|b| b.is_ascii_digit()).count();
                if !matches!(bytes.get(at), Some(b'.' | b')')) {
                    return None;
                }
                at += 1;
            }
            _ => return None,
        }
    }
    None
}

impl Editor {
    pub(super) fn start_of(&self, line: usize) -> usize {
        self.rope().line_range(line).start
    }

    /// Where the text of a line ends, before its line end.
    pub(super) fn end_of(&self, line: usize) -> usize {
        self.off_line_end(self.rope().line_range(line).end)
    }

    pub(super) fn text_of(&self, range: Range<usize>) -> String {
        self.rope().text(range).into_owned()
    }

    pub(super) fn text_at(&self, line: usize) -> String {
        self.rope().line_text(line).into_owned()
    }

    /// Nothing is written in the line, or there is no such line.
    pub(super) fn is_empty_line(&self, line: usize) -> bool {
        line >= self.rope().line_count()
            || self.rope().line_text(line).trim_matches(|c: char| c == '>' || c.is_whitespace()).is_empty()
    }

    /// Several edits as one step to take back.
    pub(super) fn as_one(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Self, &mut Context<Self>)) {
        self.buffer.seal();
        let before = self.buffer.steps();
        act(self, cx);
        while self.buffer.steps() > before + 1 {
            self.buffer.join();
        }
    }

    /// The outermost blocks the selection touches, as lines; an empty line alone is a block too.
    pub(super) fn outer_lines(&self, doc: &Doc) -> Range<usize> {
        let lines = self.lines();
        let first = doc.outer(lines.start).map_or(lines.start, |b| b.lines.start);
        let last = doc.outer(lines.end - 1).map_or(lines.end, |b| b.lines.end);
        first..last.max(first + 1).min(self.rope().line_count())
    }

    /// An empty line before a line, if there is none yet: otherwise the two would run into one paragraph.
    fn part(&self, doc: &Doc, line: usize, edits: &mut Edits) {
        if line == 0 || line >= self.rope().line_count() || self.is_empty_line(line - 1) || self.is_empty_line(line) {
            return;
        }
        if edits.parted.insert(line) {
            let lead = doc.lead(line, &self.rope().line_text(line));
            // Before an item stands only what the whole list stands in.
            let lead = match doc.line(line).item {
                Some(item) => &lead[..item.marker.0 as usize],
                None => &lead,
            };
            let start = self.start_of(line);
            edits.gaps.push((start..start, format!("{}\n", lead.trim_end())));
        }
    }

    // ---- headings ------------------------------------------------------------------------------

    /// Makes a line a heading of a level, or plain text for 0.
    fn head(&self, doc: &Doc, line: usize, level: usize, edits: &mut Edits) {
        let (info, start) = (doc.line(line), self.start_of(line));
        let signs = if level == 0 { String::new() } else { format!("{} ", "#".repeat(level)) };
        edits.change(start + info.prefix as usize..start + info.body as usize, signs);
        // The kind with a line under it: that line goes, and what it had above it becomes one line.
        if matches!(info.kind, LineKind::Heading(_)) && info.prefix == info.body {
            let mut next = line + 1;
            while matches!(doc.line(next).kind, LineKind::Heading(_)) && doc.line(next).prefix == doc.line(next).body {
                if level > 0 {
                    edits.change(self.end_of(next - 1)..self.start_of(next) + doc.line(next).prefix as usize, " ");
                }
                next += 1;
            }
            if matches!(doc.line(next).kind, LineKind::Underline(_)) {
                edits.cut(self.end_of(next - 1)..self.end_of(next));
            }
        }
    }

    /// The lines of the selection that are headings or could be.
    fn heads(&self, doc: &Doc) -> Vec<usize> {
        let lines = self.lines();
        let alone = lines.len() == 1;
        let mut heads: Vec<usize> = lines
            .map(|n| match doc.line(n).kind {
                // The first line speaks for a heading that has several.
                LineKind::Heading(_) | LineKind::Underline(_) => doc.inner(n).map_or(n, |b| b.lines.start),
                _ => n,
            })
            .filter(|n| match doc.line(*n).kind {
                LineKind::Text | LineKind::Heading(_) => true,
                LineKind::Blank => alone,
                _ => false,
            })
            .collect();
        heads.dedup();
        heads
    }

    pub(super) fn set_heading(&mut self, level: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let heads = self.heads(&doc);
        let is_same = |n: &usize| doc.line(*n).kind == LineKind::Heading(level as u8);
        let level = if heads.iter().all(is_same) { 0 } else { level };
        let mut edits = Edits::default();
        heads.iter().for_each(|n| self.head(&doc, *n, level, &mut edits));
        self.edit_lines(edits.done(), cx);
    }

    /// One level up or down: a paragraph stands below the sixth.
    pub(super) fn shift_heading(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let mut edits = Edits::default();
        let heads = self.heads(&doc);
        let several = heads.len() > 1;
        for n in heads {
            let level = match (doc.line(n).kind, up) {
                (LineKind::Heading(1), true) => continue,
                (LineKind::Heading(level), true) => level as usize - 1,
                (LineKind::Heading(6), false) => 0,
                (LineKind::Heading(level), false) => level as usize + 1,
                (_, true) if !several => 6,
                _ => continue,
            };
            self.head(&doc, n, level, &mut edits);
        }
        self.edit_lines(edits.done(), cx);
    }

    /// A plain paragraph out of whatever the caret stands in: first the block itself, then what is around it.
    pub(super) fn make_plain(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let heads: Vec<usize> =
            self.heads(&doc).into_iter().filter(|n| matches!(doc.line(*n).kind, LineKind::Heading(_))).collect();
        let mut edits = Edits::default();
        if !heads.is_empty() {
            heads.iter().for_each(|n| self.head(&doc, *n, 0, &mut edits));
            return self.edit_lines(edits.done(), cx);
        }
        let line = self.lines().start;
        let blocks = doc.blocks_at(line);
        let Some(last) = blocks.last() else { return };
        match last.kind {
            BlockKind::Code(_) | BlockKind::Math | BlockKind::Html | BlockKind::Rule | BlockKind::Meta => {
                return self.unfence(&doc, last, cx);
            }
            BlockKind::Table(_) => return,
            _ => {}
        }
        match blocks.iter().rfind(|b| b.kind.holds() && !matches!(b.kind, BlockKind::List(_) | BlockKind::Note)) {
            Some(item) if item.kind == BlockKind::Item => {
                let Some(list) = doc.list_at(line) else { return };
                let last = self.lines().end - 1;
                let first = list.item_at(line).unwrap_or(0);
                let end = list.item_at(last).unwrap_or(first).max(first) + 1;
                self.unlist(&doc, &list, first..end, &mut edits);
                self.edit_lines(edits.done(), cx);
            }
            Some(quote) => self.unquote(&doc, &quote.clone(), &blocks, cx),
            None => {}
        }
    }

    // ---- quotes --------------------------------------------------------------------------------

    /// Puts what is selected into a quote, or an alert, or takes it out again.
    pub(super) fn toggle_quote(&mut self, alert: Option<Alert>, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines = self.lines();
        let blocks = doc.blocks_at(lines.start);
        let around = blocks
            .iter()
            .rfind(|b| matches!(b.kind, BlockKind::Quote | BlockKind::Alert(_)) && b.lines.contains(&(lines.end - 1)));
        let mut edits = Edits::default();
        let Some(quote) = around else {
            let lines = self.outer_lines(&doc);
            for n in lines.clone() {
                let sign = if self.is_empty_line(n) && lines.len() > 1 { ">" } else { "> " };
                let title = alert.filter(|_| n == lines.start).map(|a| format!("> {}\n", alert_sign(a)));
                edits.put(self.start_of(n), title.unwrap_or_default() + sign);
            }
            self.part(&doc, lines.start, &mut edits);
            self.part(&doc, lines.end, &mut edits);
            return self.edit_lines(edits.done(), cx);
        };
        let first = quote.lines.start;
        let (start, text) = (self.start_of(first), self.text_at(first));
        match (quote.kind, alert) {
            (BlockKind::Quote, None) => return self.unquote(&doc, &quote.clone(), &blocks, cx),
            (BlockKind::Alert(old), Some(new)) if old == new => {
                return self.unquote(&doc, &quote.clone(), &blocks, cx);
            }
            (BlockKind::Alert(_), Some(new)) => {
                let Some(from) = text.find("[!") else { return };
                let to = text[from..].find(']').map_or(text.len(), |at| from + at + 1);
                edits.change(start + from..start + to, alert_sign(new));
            }
            (BlockKind::Alert(_), None) => {
                if quote.lines.len() > 1 {
                    edits.cut(start..self.start_of(first + 1));
                } else {
                    edits.cut(start + text.find("[!").unwrap_or(text.len())..start + text.len());
                }
            }
            (_, Some(new)) => {
                let depth = depth_of(&blocks, quote);
                let Some(sign) = quote_sign(&text, depth) else { return };
                let signs: String = text[..sign.end].chars().map(|c| if c == '>' { '>' } else { ' ' }).collect();
                edits.put(start + sign.end, format!("{}\n{signs}", alert_sign(new)));
            }
            _ => return,
        }
        self.edit_lines(edits.done(), cx);
    }

    /// Takes the signs of a quote away, and the title of an alert.
    fn unquote(&mut self, doc: &Doc, quote: &Block, blocks: &[Block], cx: &mut Context<Self>) {
        let depth = depth_of(blocks, quote);
        let mut edits = Edits::default();
        let mut lines = quote.lines.clone();
        if matches!(quote.kind, BlockKind::Alert(_)) {
            if lines.len() > 1 {
                edits.cut(self.start_of(lines.start)..self.start_of(lines.start + 1));
                lines.start += 1;
            } else {
                edits.cut(self.start_of(lines.start)..self.end_of(lines.start));
                return self.edit_lines(edits.done(), cx);
            }
        }
        for n in lines.clone() {
            if let Some(sign) = quote_sign(&self.rope().line_text(n), depth) {
                let start = self.start_of(n);
                edits.cut(start + sign.start..start + sign.end);
            }
        }
        if quote.lines.start > 0 && !self.is_empty_line(quote.lines.start - 1) {
            edits.put(self.start_of(lines.start), "\n");
        }
        self.part(doc, quote.lines.end, &mut edits);
        self.edit_lines(edits.done(), cx);
    }

    // ---- lists ---------------------------------------------------------------------------------

    /// The marker of an item with the space after it.
    pub(super) fn marker(&self, kind: ListKind, number: usize, cx: &Context<Self>) -> String {
        let settings = cx.global::<Settings>();
        let bullet = settings.bullet.chars().next().filter(|c| "-*+".contains(*c)).unwrap_or('-');
        match kind {
            ListKind::Bullet => format!("{bullet} "),
            ListKind::Task => format!("{bullet} [ ] "),
            ListKind::Number => format!("{number}{} ", if settings.number_mark == ")" { ')' } else { '.' }),
        }
    }

    /// Moves lines to the right or to the left from a column on, inside of what they stand in.
    pub(super) fn shift_from(&self, lines: Range<usize>, column: usize, by: isize, edits: &mut Edits) {
        for n in lines {
            let text = self.rope().line_text(n);
            let inside = text.get(..column).is_some_and(|t| t.chars().all(|c| c == '>' || c.is_whitespace()));
            if !inside || text[column..].trim().is_empty() {
                continue;
            }
            let at = self.start_of(n) + column;
            let is_tab = text[column..].starts_with('\t');
            if by > 0 && !is_tab {
                edits.put(at, " ".repeat(by as usize));
            } else if by < 0 {
                let spaces = text[column..].bytes().take(by.unsigned_abs()).take_while(|b| *b == b' ').count();
                edits.cut(at..at + if is_tab { 1 } else { spaces });
            }
        }
    }

    pub(super) fn toggle_list(&mut self, kind: ListKind, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let selected = self.lines();
        let mut lists: Vec<List> = Vec::new();
        let mut units: Vec<Range<usize>> = Vec::new();
        for n in selected.clone() {
            if selected.len() > 1 && self.is_empty_line(n) {
                continue;
            }
            if let Some(list) = doc.list_at(n) {
                if !lists.contains(&list) {
                    lists.push(list);
                }
                continue;
            }
            // A line of text is an item, any other block is one as a whole.
            let block = doc.inner(n).filter(|b| !matches!(b.kind, BlockKind::Paragraph | BlockKind::Define));
            let unit = block.map_or(n..n + 1, |b| b.lines);
            if units.last().is_none_or(|last| last.end <= unit.start) {
                units.push(unit);
            }
        }
        let mut edits = Edits::default();
        if units.is_empty() && lists.iter().all(|l| l.kind == kind) {
            lists.iter().for_each(|list| self.unlist(&doc, list, 0..list.items.len(), &mut edits));
        } else {
            lists.iter().filter(|l| l.kind != kind).for_each(|list| self.relist(&doc, list, kind, &mut edits, cx));
            self.enlist(&doc, &units, kind, &mut edits, cx);
        }
        let first = selected.start;
        self.as_one(cx, |this, cx| {
            this.edit_lines(edits.done(), cx);
            if kind == ListKind::Number {
                // It may go on with a list above.
                this.renumber(first, None, cx);
            }
        });
    }

    /// Gives a whole list other markers.
    fn relist(&self, doc: &Doc, list: &List, kind: ListKind, edits: &mut Edits, cx: &Context<Self>) {
        for (at, lines) in list.items.iter().enumerate() {
            let info = doc.line(lines.start);
            let Some(item) = info.item else { continue };
            let (start, column) = (self.start_of(lines.start), item.marker.0 as usize);
            let marker = self.marker(kind, at + 1, cx);
            let old = offset(&self.rope().line_text(lines.start), item.marker);
            let new = marker.find(' ').unwrap_or(1) + 1;
            edits.change(start + column..start + (info.prefix as usize).max(column), marker);
            self.shift_from(lines.start + 1..lines.end, column, new as isize - old as isize, edits);
        }
    }

    /// Takes the markers of some items away: each becomes a paragraph of its own.
    fn unlist(&self, doc: &Doc, list: &List, items: Range<usize>, edits: &mut Edits) {
        for lines in &list.items[items.clone()] {
            let info = doc.line(lines.start);
            let Some(item) = info.item else { continue };
            let (start, column) = (self.start_of(lines.start), item.marker.0 as usize);
            let old = offset(&self.rope().line_text(lines.start), item.marker);
            edits.cut(start + column..start + (info.prefix as usize).max(column));
            self.shift_from(lines.start + 1..lines.end, column, -(old as isize), edits);
            self.part(doc, lines.start, edits);
        }
        let end = list.items.get(items.end).map_or(list.lines.end, |i| i.start);
        self.part(doc, end, edits);
    }

    /// Makes an item of every one of these blocks.
    fn enlist(&self, doc: &Doc, units: &[Range<usize>], kind: ListKind, edits: &mut Edits, cx: &Context<Self>) {
        let loose = cx.global::<Settings>().loose_lists;
        for (at, lines) in units.iter().enumerate() {
            let info = doc.line(lines.start);
            let (start, column) = (self.start_of(lines.start), info.prefix as usize);
            let marker = self.marker(kind, at + 1, cx);
            let width = marker.find(' ').unwrap_or(1) + 1;
            if lines.len() > 1 && matches!(info.kind, LineKind::Heading(_)) {
                // Only the text of a heading becomes an item; a line under it would mean something else there.
                self.head(doc, lines.start, 0, edits);
                edits.put(start + column, marker);
            } else {
                edits.change(start + column..start + info.body as usize, marker);
            }
            self.shift_from(lines.start + 1..lines.end, column, width as isize, edits);
            let follows = at > 0 && self.lines_between(&units[at - 1], lines);
            if !follows {
                if doc.line(lines.start.saturating_sub(1)).lists == 0 {
                    self.part(doc, lines.start, edits);
                }
            } else if loose {
                self.part(doc, lines.start, edits);
            } else if units[at - 1].end < lines.start {
                edits.cut(self.end_of(units[at - 1].end - 1)..self.end_of(lines.start - 1));
            }
            let more = units.get(at + 1).is_some_and(|next| self.lines_between(lines, next));
            if !more && doc.line(lines.end).item.is_none() {
                self.part(doc, lines.end, edits);
            }
        }
    }

    /// Nothing but empty lines stands between two blocks.
    fn lines_between(&self, a: &Range<usize>, b: &Range<usize>) -> bool {
        (a.end..b.start).all(|n| self.is_empty_line(n))
    }

    /// Empty lines between the items of a list, or none.
    pub(super) fn toggle_loose(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let Some(list) = doc.list_at(self.lines().start) else { return };
        let mut edits = Edits::default();
        let loose = list.is_loose();
        for pair in list.items.windows(2) {
            if loose && pair[0].end < pair[1].start {
                edits.cut(self.end_of(pair[0].end - 1)..self.end_of(pair[1].start - 1));
            } else if !loose {
                self.part(&doc, pair[1].start, &mut edits);
            }
        }
        self.edit_lines(edits.done(), cx);
    }

    // ---- code, formulas, HTML ------------------------------------------------------------------

    /// Takes the first and the last line of a block with marks of its own away; the text in it stays.
    pub(super) fn unfence(&mut self, doc: &Doc, block: &Block, cx: &mut Context<Self>) {
        let mut edits = Edits::default();
        let lines = block.lines.clone();
        let (first, last) = (lines.start, lines.end - 1);
        let (open, close) = match block.kind {
            BlockKind::Code(code) => {
                let code = &doc.codes[code as usize];
                (code.fenced, code.fenced && code.closed && last > first)
            }
            BlockKind::Html => {
                let (from, to) = (self.text_at(first), self.text_at(last));
                let own = from.trim().trim_start_matches('>').trim() == "<div>" && to.trim_end().ends_with("</div>");
                (own, own)
            }
            BlockKind::Rule => {
                let start = self.start_of(first);
                edits.cut(start + doc.line(first).prefix as usize..self.end_of(first));
                return self.edit_lines(edits.done(), cx);
            }
            _ => (true, matches!(doc.line(last).kind, LineKind::Math(Part::Close) | LineKind::Meta(Part::Close))),
        };
        if !open && !matches!(block.kind, BlockKind::Code(_)) {
            return;
        }
        if !open {
            // Code that is only indented.
            for n in lines.clone() {
                let start = self.start_of(n);
                let text = self.text_at(n);
                let before = text[..doc.line(n).prefix as usize].trim_end_matches(' ').len();
                edits.cut(start + before..start + doc.line(n).prefix as usize);
            }
        } else {
            let from = self.start_of(first) + self.own_prefix(doc, first);
            let body = first + 1..if close { last } else { lines.end };
            if body.is_empty() {
                edits.cut(from..self.end_of(last));
            } else {
                edits.cut(from..self.start_of(body.start) + self.own_prefix(doc, body.start));
                if close {
                    edits.cut(self.end_of(last - 1)..self.end_of(last));
                }
            }
        }
        if !self.is_empty_line(first) && first > 0 && doc.line(first).item.is_none() && !self.is_empty_line(first - 1) {
            let lead = doc.lead(first, &self.text_at(first));
            edits.put(self.start_of(first), format!("{}\n", lead.trim_end()));
        }
        self.part(doc, lines.end, &mut edits);
        self.edit_lines(edits.done(), cx);
    }

    /// Where a line begins inside of what it stands in. For a line of code that is before its own indent.
    fn own_prefix(&self, doc: &Doc, line: usize) -> usize {
        (doc.line(line).prefix as usize).min(self.rope().line_range(line).len())
    }

    pub(super) fn make_code_block(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines = self.lines();
        if let Some(block) = doc.inner(lines.start).filter(|b| matches!(b.kind, BlockKind::Code(_))) {
            return self.unfence(&doc, &block, cx);
        }
        // The language is typed right away.
        self.wrap(&doc, "```", "```", |start, _| start + 3, cx);
    }

    /// Puts the selected blocks, or the one with the caret, between two lines. `caret` gets the beginnings of the first
    /// line and of the text after it.
    fn wrap(
        &mut self,
        doc: &Doc,
        open: &str,
        close: &str,
        caret: impl Fn(usize, usize) -> usize,
        cx: &mut Context<Self>,
    ) {
        let selected = self.lines();
        let one = match doc.inner(selected.start) {
            Some(block) if selected.end <= block.lines.end => {
                Some(if self.selection.is_empty() { block.lines } else { selected.clone() })
            }
            None if selected.len() == 1 => Some(selected.clone()),
            _ => None,
        };
        // Several blocks go in with all their marks; one stays inside of its list or quote.
        let inside = one.is_some();
        let lines = one.unwrap_or_else(|| self.outer_lines(doc));
        let text = self.text_at(lines.start);
        let prefix = if inside { doc.line(lines.start).prefix as usize } else { 0 };
        let lead = if inside { doc.lead(lines.start, &text) } else { String::new() };
        let range = self.start_of(lines.start) + prefix..self.end_of(lines.end - 1);
        let inner = self.rope().text(range.clone()).into_owned();
        // More ticks than there are inside.
        let ticks = inner.lines().map(|l| l.trim_start().bytes().take_while(|b| *b == b'`').count()).max().unwrap_or(0);
        let more = if open.starts_with('`') && ticks > 2 { "`".repeat(ticks - 2) } else { String::new() };
        let new = format!("{open}{more}\n{lead}{inner}\n{lead}{close}{more}");
        let at = caret(range.start, range.start + open.len() + more.len() + 1 + lead.len());
        self.replace(range, &new, Selection::caret(at + more.len()), Doing::Other, cx);
    }

    /// A block between two marks on lines of their own, such as `$$`.
    fn toggle_fenced(&mut self, kind: BlockKind, open: &str, close: &str, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        if let Some(block) = doc.inner(self.lines().start).filter(|b| b.kind == kind) {
            return self.unfence(&doc, &block, cx);
        }
        if kind == BlockKind::Math
            && let Some(lines) = self.empty_formula(self.caret_line())
        {
            let start = self.start_of(lines.start) + doc.line(lines.start).prefix as usize;
            let range = start..self.end_of(lines.end - 1);
            return self.replace(range, "", Selection::caret(start), Doing::Other, cx);
        }
        if self.selection.is_empty() {
            self.put_block(&format!("{open}\n\n{close}"), open.len() + 1, cx);
        } else {
            self.wrap(&doc, open, close, |_, text| text, cx);
        }
    }

    pub(super) fn toggle_math(&mut self, cx: &mut Context<Self>) {
        self.toggle_fenced(BlockKind::Math, "$$", "$$", cx);
    }

    pub(super) fn toggle_html(&mut self, cx: &mut Context<Self>) {
        self.toggle_fenced(BlockKind::Html, "<div>", "</div>", cx);
    }

    /// Puts a new block into the empty line of the caret, or below the block it stands in. `caret` is counted from the
    /// beginning of `text`.
    pub(super) fn put_block(&mut self, text: &str, caret: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let line = self.lines().end - 1;
        let here = self.text_at(line);
        let prefix = (doc.line(line).prefix as usize).min(here.len());
        let blocks = doc.blocks_at(line);
        let leaf = blocks.last().filter(|b| !b.kind.holds());
        let fits = here[prefix..].trim().is_empty()
            && leaf.is_none_or(|b| matches!(b.kind, BlockKind::Paragraph | BlockKind::Define));
        if fits {
            return self.put_over(&doc, line..line + 1, text, caret, cx);
        }
        let last = leaf.map_or(line, |b| b.lines.end - 1);
        let first = leaf.map_or(line, |b| b.lines.start);
        let lead = doc.lead(first, &self.text_at(first));
        let end = self.end_of(last);
        self.put_apart(end..end, &format!("\n{}\n{lead}", lead.trim_end()), &lead, text, caret, cx);
    }

    /// Puts a block in place of whole lines, into the quote or the item they stand in.
    pub(super) fn put_over(
        &mut self,
        doc: &Doc,
        lines: Range<usize>,
        text: &str,
        caret: usize,
        cx: &mut Context<Self>,
    ) {
        let line = lines.start;
        let here = self.text_at(line);
        let lead = doc.lead(line, &here);
        let own = doc.line(line).item.is_some();
        let tight = !own && line > 0 && !self.is_empty_line(line - 1);
        let before = match (own, tight) {
            (true, _) => String::new(),
            (_, true) => format!("{}\n{lead}", lead.trim_end()),
            _ => lead.clone(),
        };
        // The marker of an item stays where it is.
        let from = if own { (doc.line(line).prefix as usize).min(here.len()) } else { 0 };
        self.put_apart(self.start_of(line) + from..self.end_of(lines.end - 1), &before, &lead, text, caret, cx);
    }

    /// Puts a block in place of a part, with `before` in front of it, `lead` at each of its lines and an empty line after it.
    fn put_apart(
        &mut self,
        range: Range<usize>,
        before: &str,
        lead: &str,
        text: &str,
        caret: usize,
        cx: &mut Context<Self>,
    ) {
        let next = self.rope().line_of(range.end) + 1;
        let after = if self.is_empty_line(next) { String::new() } else { format!("\n{}", lead.trim_end()) };
        let place = |at: usize| at + text[..at].matches('\n').count() * lead.len();
        let at = range.start + before.len() + place(caret);
        let new = format!("{before}{}{after}", text.replace('\n', &format!("\n{lead}")));
        self.replace(range, &new, Selection::caret(at), Doing::Other, cx);
    }

    pub(super) fn insert_rule(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        match doc.inner(self.caret_line()).filter(|b| b.kind == BlockKind::Rule) {
            Some(block) => self.unfence(&doc, &block, cx),
            // One goes on writing below it.
            None => self.put_block("---\n\n", 5, cx),
        }
    }

    // ---- front matter --------------------------------------------------------------------------

    /// The lines of the properties at the very beginning, whatever they are written in.
    pub(super) fn front_matter(&self) -> Option<Range<usize>> {
        let doc = self.doc.as_ref()?;
        if let Some(block) = doc.inner(0).filter(|b| b.kind == BlockKind::Meta) {
            return Some(block.lines);
        }
        let first = self.rope().line_text(0);
        let close = match first.trim_end() {
            "+++" => "+++",
            ";;;" => ";;;",
            "{" => "}",
            _ => return None,
        };
        (1..self.rope().line_count().min(400)).find(|n| self.rope().line_text(*n).trim_end() == close).map(|n| 0..n + 1)
    }

    pub(super) fn toggle_front_matter(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        if let Some(lines) = self.front_matter() {
            if lines.contains(&self.caret_line()) {
                let block = doc.inner(0).filter(|b| b.kind == BlockKind::Meta);
                return if let Some(block) = block {
                    self.unfence(&doc, &block, cx)
                };
            }
            // There is one already, and there can be no second.
            return self.go_to(1, 0, cx);
        }
        let open = match cx.global::<Settings>().front_matter.as_str() {
            mark @ ("+++" | ";;;" | "{") => mark.to_string(),
            _ => "---".into(),
        };
        let close = if open == "{" { "}" } else { &open };
        let end = if self.is_empty_line(0) { "\n" } else { "\n\n" };
        let new = format!("{open}\n\n{close}{end}");
        self.replace(0..0, &new, Selection::caret(open.len() + 1), Doing::Other, cx);
    }

    // ---- beside and away -----------------------------------------------------------------------

    pub(super) fn duplicate_block(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines = self.outer_lines(&doc);
        if self.front_matter().is_some_and(|meta| meta.contains(&lines.start)) {
            return;
        }
        let (start, end) = (self.start_of(lines.start), self.end_of(lines.end - 1));
        let mut copy = self.rope().text(start..end).into_owned();
        // Two lists of one kind would grow into one: the copy gets the other sign.
        let same = doc.outer(lines.start).filter(|b| matches!(b.kind, BlockKind::List(_)) && b.lines == lines);
        if let Some(list) = same.and_then(|_| self.outer_list(&doc, lines.start)) {
            for item in &list.items {
                let Some(marker) = doc.line(item.start).item.map(|i| i.marker) else { continue };
                let at = self.start_of(item.start) - start + marker.1 as usize - 1;
                let other = match &copy[at..at + 1] {
                    "-" => "*",
                    "*" | "+" => "-",
                    "." => ")",
                    _ => ".",
                };
                copy.replace_range(at..at + 1, other);
            }
        }
        let by = end - start + 2;
        let after = Selection {
            anchor: self.selection.anchor.clamp(start, end) + by,
            head: self.selection.head.clamp(start, end) + by,
        };
        let more = if self.is_empty_line(lines.end) { "" } else { "\n" };
        self.replace(end..end, &format!("\n\n{copy}{more}"), after, Doing::Other, cx);
    }

    fn outer_list(&self, doc: &Doc, line: usize) -> Option<List> {
        let mut list = doc.list_at(line)?;
        while let Some(around) = doc.list_around(&list) {
            list = around;
        }
        Some(list)
    }

    pub(super) fn new_paragraph(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines = self.outer_lines(&doc);
        let end = self.end_of(lines.end - 1);
        let blank = lines.len() == 1 && self.is_empty_line(lines.start);
        let lead = if blank { "\n" } else { "\n\n" };
        let more = if self.is_empty_line(lines.end) { "" } else { "\n" };
        let after = Selection::caret(end + lead.len());
        self.replace(end..end, &format!("{lead}{more}"), after, Doing::Other, cx);
    }

    /// A new paragraph before or after the one with the caret, in the same item or quote.
    pub(super) fn paragraph_beside(&mut self, before: bool, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let line = self.caret_line();
        let lines = doc.inner(line).map_or(line..line + 1, |b| b.lines);
        let first = self.text_at(lines.start);
        let lead = doc.lead(lines.start, &first);
        let gap = format!("\n{}\n{lead}", lead.trim_end());
        if before {
            let at = self.start_of(lines.start) + doc.line(lines.start).prefix as usize;
            return self.replace(at..at, &gap, Selection::caret(at), Doing::Other, cx);
        }
        let at = self.end_of(lines.end - 1);
        let more = if self.is_empty_line(lines.end) { String::new() } else { format!("\n{}", lead.trim_end()) };
        self.replace(at..at, &format!("{gap}{more}"), Selection::caret(at + gap.len()), Doing::Other, cx);
    }

    pub(super) fn delete_block(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines = self.outer_lines(&doc);
        self.delete_lines(lines, cx);
    }

    /// Takes whole blocks away together with the empty lines after them.
    pub(super) fn delete_lines(&mut self, lines: Range<usize>, cx: &mut Context<Self>) {
        let count = self.rope().line_count();
        let next = (lines.end..count).find(|n| !self.is_empty_line(*n));
        let (range, caret) = match next {
            Some(next) => {
                let start = self.start_of(lines.start);
                (start..self.start_of(next), start)
            }
            None => {
                let before = (0..lines.start).rfind(|n| !self.is_empty_line(*n)).map_or(0, |n| self.end_of(n));
                (before..self.end_of(lines.end - 1), before)
            }
        };
        self.replace(range, "", Selection::caret(caret), Doing::Other, cx);
    }

    /// Moves whole blocks so that they stand before the line `to`.
    pub(super) fn move_block(&mut self, lines: Range<usize>, to: usize, cx: &mut Context<Self>) {
        if (lines.start..=lines.end).contains(&to) {
            return;
        }
        let count = self.rope().line_count();
        let text = self.rope().text(self.start_of(lines.start)..self.end_of(lines.end - 1)).into_owned();
        let next = (lines.end..count).find(|n| !self.is_empty_line(*n));
        let cut = match next {
            Some(next) => self.start_of(lines.start)..self.start_of(next),
            None => {
                let before = (0..lines.start).rfind(|n| !self.is_empty_line(*n)).map_or(0, |n| self.end_of(n));
                before..self.end_of(lines.end - 1)
            }
        };
        // Between two blocks there is one empty line, however many there were.
        let (at, new, inside) = if to < count && !self.is_empty_line(to) {
            let part = if to == 0 || self.is_empty_line(to - 1) { "" } else { "\n" };
            (self.start_of(to), format!("{part}{text}\n\n"), part.len())
        } else {
            let last = (0..to.min(count)).rfind(|n| !self.is_empty_line(*n));
            (last.map_or(0, |n| self.end_of(n)), format!("\n\n{text}"), 2)
        };
        if cut.contains(&at) && at != cut.start {
            return;
        }
        let start = if at <= cut.start { at } else { at - cut.len() } + inside;
        let caret = self.selection.head.clamp(self.start_of(lines.start), self.end_of(lines.end - 1));
        let after = Selection::caret(start + caret - self.start_of(lines.start));
        let mut edits = Edits::default();
        edits.cut(cut);
        edits.put(at, new);
        self.replace_many(&edits.done(), after, cx);
    }

    /// The text of the blocks around the selection as it is written.
    pub(super) fn block_text(&self) -> String {
        let Some(doc) = self.doc.clone() else { return self.selected_text() };
        let lines = self.outer_lines(&doc);
        self.rope().text(self.start_of(lines.start)..self.end_of(lines.end - 1)).into_owned()
    }

    /// Ticks a task or takes the tick away. With `link_tasks` its parts go along, and the task it is a part of is done when
    /// all its parts are.
    pub fn toggle_task(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let Some((_, done)) = doc.line(line).item.and_then(|i| i.task) else { return };
        let mut set = vec![(line, !done)];
        if cx.global::<Settings>().link_tasks {
            self.linked_tasks(&doc, line, !done, &mut set);
        }
        let mut edits = Edits::default();
        self.ticked.clear();
        for (line, done) in set {
            let Some((at, was)) = doc.line(line).item.and_then(|i| i.task) else { continue };
            if was != done {
                self.ticked.push((line, std::time::Instant::now()));
                let at = self.start_of(line) + at as usize + 1;
                edits.change(at..at + 1, if done { "x" } else { " " });
            }
        }
        self.replace_many(&edits.done(), self.selection, cx);
        self.bring = None;
    }

    fn linked_tasks(&self, doc: &Arc<Doc>, line: usize, done: bool, set: &mut Vec<(usize, bool)>) {
        let task = |n: usize| doc.line(n).item.and_then(|i| i.task);
        let Some(list) = doc.list_at(line) else { return };
        let Some(item) = list.item_at(line).map(|at| list.items[at].clone()) else { return };
        set.extend((item.start + 1..item.end).filter(|n| task(*n).is_some()).map(|n| (n, done)));
        let mut list = list;
        while let Some(around) = doc.list_around(&list) {
            let Some(parent) = around.item_at(list.lines.start).map(|at| around.items[at].clone()) else { return };
            if task(parent.start).is_none() {
                return;
            }
            // The parts of a task are the tasks one step deeper.
            let depth = doc.line(parent.start).lists + 1;
            let state = |n: usize| set.iter().find(|s| s.0 == n).map_or(task(n).is_some_and(|t| t.1), |s| s.1);
            let mut all = (parent.start + 1..parent.end).filter(|n| task(*n).is_some() && doc.line(*n).lists == depth);
            let all_done = all.all(state);
            set.push((parent.start, all_done));
            list = around;
        }
    }
}

/// How many quotes there are down to this one.
fn depth_of(blocks: &[Block], quote: &Block) -> usize {
    let quotes = blocks.iter().filter(|b| matches!(b.kind, BlockKind::Quote | BlockKind::Alert(_)));
    quotes.take_while(|b| b.lines != quote.lines || b.kind != quote.kind).count() + 1
}

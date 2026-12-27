//! Enter, Tab, Backspace and Delete in a Markdown text: one writes paragraphs, items and cells and does not think of
//! their marks.

use std::ops::Range;

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Block, BlockKind, Doc, InlineKind, LineKind, List, ListKind, Part, Row, cells, offset},
};
use gpui_kit::Context;

use super::{Bring, Editor, blocks::Edits};
use crate::settings::Settings;

/// Tags that stand around whole blocks: a line with nothing but one of them gets its closing tag.
const BLOCK_TAGS: &str = "address article aside blockquote center details dialog div dl fieldset figure footer form \
                          header main nav ol p pre section summary table ul";

/// The name of the tag if the line is one opening tag of a block and nothing else.
fn block_tag(text: &str) -> Option<&str> {
    let inside = text.trim().strip_prefix('<')?.strip_suffix('>')?;
    let name = &inside[..inside.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(inside.len())];
    let known = BLOCK_TAGS.split_whitespace().any(|t| t.eq_ignore_ascii_case(name));
    (known && !inside.contains(['<', '>']) && !inside.ends_with('/')).then_some(name)
}

impl Editor {
    // ---- Enter ---------------------------------------------------------------------------------

    /// Enter in a Markdown text. False: it is a line break like any other.
    pub(super) fn enter(&mut self, cx: &mut Context<Self>) -> bool {
        // Whoever still holds it while the text changes has it copied, and that of a book is large: it is let go before.
        let Some(doc) = self.doc.clone() else { return false };
        let at = self.selection.head;
        let number = self.rope().line_of(at);
        let (line, start) = (doc.line(number), self.start_of(number));
        let text = self.text_at(number);
        let here = at - start;
        match line.kind {
            LineKind::Table { .. } => return self.enter_in_table(&doc, number, cx),
            LineKind::Code { code, part } => return self.enter_in_code(&doc, number, code as usize, part, cx),
            LineKind::Math(Part::Close) if at == self.end_of(number) => {
                self.new_block_below(&doc, number, cx);
                return true;
            }
            LineKind::Math(_) | LineKind::Meta(_) => {
                let lead = text.get(..(line.prefix as usize).min(here)).unwrap_or_default().to_string();
                self.write(&format!("\n{lead}"), Doing::Other, cx);
                return true;
            }
            _ => {}
        }
        let prefix = line.prefix as usize;
        if here < prefix {
            return false;
        }
        if text[here..].trim().is_empty() && self.finish_block(&doc, number, &text, cx) {
            return true;
        }
        if line.kind == LineKind::Html {
            return false;
        }
        if text[prefix..].trim().is_empty() {
            return self.enter_on_nothing(&doc, number, cx);
        }
        // A space at the place where the text is cut would stand at the beginning of a line.
        let rest = text[here..].len() - text[here..].trim_start_matches(' ').len();
        let cut = at..at + rest;
        let lead = doc.lead(number, &text);
        let gap = format!("\n{}\n{lead}", lead.trim_end());
        if let LineKind::Heading(_) = line.kind {
            let body = line.body as usize;
            if text[body..].trim().is_empty() {
                // An empty heading is given up.
                let from = start + prefix;
                self.replace(from..start + text.len(), "", Selection::caret(from), Doing::Other, cx);
            } else if here <= body {
                self.replace(start + prefix..start + prefix, &gap, Selection::caret(at + gap.len()), Doing::Other, cx);
            } else if matches!(doc.line(number + 1).kind, LineKind::Underline(_)) && at == self.end_of(number) {
                let end = self.end_of(number + 1);
                self.replace(end..end, &gap, Selection::caret(end + gap.len()), Doing::Other, cx);
            } else {
                drop(doc);
                self.replace(cut, &gap, Selection::caret(at + gap.len()), Doing::Other, cx);
            }
            return true;
        }
        if line.kind == LineKind::AlertTitle {
            self.write(&format!("\n{lead}"), Doing::Other, cx);
            return true;
        }
        let first_of_item = doc.list_at(number).and_then(|list| {
            let item = list.item_at(number)?;
            let leaf = doc.inner(number)?;
            let mine = list.items[item].start == leaf.lines.start && list.items[item].contains(&number);
            mine.then_some((list, item))
        });
        if let Some((list, item)) = first_of_item {
            let new = self.next_item(&doc, &list, item, cx);
            drop(doc);
            self.replace_counting(cut, &new, Selection::caret(at + new.len()), cx);
            return true;
        }
        if !self.is_live() {
            // In the source a line break is a line break; only the marks at the beginning go on.
            if lead.trim().is_empty() && line.lists == 0 {
                return false;
            }
            drop(doc);
            self.write(&format!("\n{lead}"), Doing::Other, cx);
            return true;
        }
        drop(doc);
        self.replace(cut, &gap, Selection::caret(at + gap.len()), Doing::Other, cx);
        true
    }

    /// What Enter puts between an item and the one after it, with the marker of that.
    fn next_item(&self, doc: &Doc, list: &List, item: usize, cx: &Context<Self>) -> String {
        let first = list.items[item].start;
        let text = self.text_at(first);
        let Some(info) = doc.line(first).item else { return "\n".into() };
        let own = &text[info.marker.0 as usize..info.marker.1 as usize];
        let sign = own.trim_start_matches(|c: char| c.is_ascii_digit());
        let marker = match info.number {
            Some(number) => {
                let same = list.items.len() > 1
                    && list.items.iter().all(|i| doc.line(i.start).item.and_then(|i| i.number) == Some(number));
                format!("{}{sign}", if same { number } else { number + 1 })
            }
            None => own.to_string(),
        };
        let lead = doc.lead(first, &text);
        let before = &lead[..info.marker.0 as usize];
        let loose = if list.items.len() > 1 { list.is_loose() } else { cx.global::<Settings>().loose_lists };
        let gap = if loose { format!("\n{}", before.trim_end()) } else { String::new() };
        format!("{gap}\n{before}{marker} {}", if info.task.is_some() { "[ ] " } else { "" })
    }

    /// Enter in an empty paragraph, item or line of a quote: one step out of what it stands in.
    fn enter_on_nothing(&mut self, doc: &Doc, number: usize, cx: &mut Context<Self>) -> bool {
        let line = doc.line(number);
        let text = self.text_at(number);
        let above = (0..number).rfind(|n| !self.is_empty_line(*n));
        if line.item.is_some() {
            let Some(list) = doc.list_at(number) else { return false };
            let item = list.item_at(number).unwrap_or(0);
            if doc.list_around(&list).is_some() {
                self.move_items(false, cx);
            } else {
                self.leave_list(doc, &list, item, cx);
            }
            return true;
        }
        // An empty paragraph inside of an item: a new item.
        if let Some((list, item)) = self.item_of_empty(doc, number) {
            let end = above.map_or(0, |n| self.end_of(n));
            let new = self.next_item(doc, &list, item, cx);
            self.replace_counting(end..self.end_of(number), &new, Selection::caret(end + new.len()), cx);
            return true;
        }
        let Some(sign) = text.rfind('>').filter(|_| line.quote > 0) else { return false };
        // The quote ends here, or falls into two.
        let lead = text[..sign].to_string();
        let gap = format!("\n{}\n{lead}", lead.trim_end());
        let quoted = |n: usize| self.rope().line_text(n).trim_start().starts_with('>');
        let from = match above.filter(|n| quoted(*n)) {
            Some(n) => self.end_of(n),
            None => {
                let start = self.start_of(number);
                self.replace(start + sign..self.end_of(number), "", Selection::caret(start + sign), Doing::Other, cx);
                return true;
            }
        };
        let mut last = number;
        while last + 1 < self.rope().line_count() && self.is_empty_line(last + 1) && quoted(last + 1) {
            last += 1;
        }
        let more = if self.is_empty_line(last + 1) { String::new() } else { format!("\n{}", lead.trim_end()) };
        let after = Selection::caret(from + gap.len());
        self.replace(from..self.end_of(last), &format!("{gap}{more}"), after, Doing::Other, cx);
        true
    }

    /// The item an empty line with its indent belongs to. The parser does not count it in.
    fn item_of_empty(&self, doc: &Doc, number: usize) -> Option<(List, usize)> {
        let width = self.rope().line_range(number).len();
        let above = (number.saturating_sub(4)..number).rfind(|n| !self.is_empty_line(*n))?;
        let mut list = doc.list_at(above)?;
        loop {
            let item = list.item_at(above)?;
            let first = list.items[item].start;
            let marker = doc.line(first).item?.marker;
            if marker.0 as usize + offset(&self.rope().line_text(first), marker) == width {
                return Some((list, item));
            }
            list = doc.list_around(&list)?;
        }
    }

    /// An empty item of a list becomes an empty paragraph after it, or between its two halves.
    fn leave_list(&mut self, doc: &Doc, list: &List, item: usize, cx: &mut Context<Self>) {
        let lines = list.items[item].clone();
        let Some(info) = doc.line(lines.start).item else { return };
        if lines.len() > 1 {
            // Something else stands in it.
            return self.make_plain(cx);
        }
        let lead = doc.lead(lines.start, &self.text_at(lines.start));
        let lead = &lead[..info.marker.0 as usize];
        let blank = lead.trim_end();
        let own = self.start_of(lines.start)..self.end_of(lines.start);
        let (range, before) = if item == 0 {
            let marker = own.start + info.marker.0 as usize;
            (marker..own.end, String::new())
        } else {
            (self.end_of(list.items[item - 1].end - 1)..own.end, format!("\n{blank}\n{lead}"))
        };
        let more = if self.is_empty_line(lines.end) { String::new() } else { format!("\n{blank}") };
        let after = Selection::caret(range.start + before.len());
        self.replace(range, &format!("{before}{more}"), after, Doing::Other, cx);
    }

    /// Completes a block whose first line has just been written: `$$`, ```` ``` ````, `|a|b|`, `<div>`.
    fn finish_block(&mut self, doc: &Doc, number: usize, text: &str, cx: &mut Context<Self>) -> bool {
        let settings = cx.global::<Settings>();
        let (math, html) = (settings.math, settings.html);
        let line = doc.line(number);
        let written = text[line.prefix as usize..].trim();
        let alone = doc.inner(number).is_none_or(|b| b.lines.len() == 1);
        let lead = doc.lead(number, text);
        let end = self.end_of(number);
        let (new, caret) = match line.kind {
            LineKind::Text if written == "$$" && math => (format!("\n{lead}\n{lead}$$"), 1 + lead.len()),
            LineKind::Text if alone && written.len() > 2 && written.starts_with('|') && written.ends_with('|') => {
                let columns = cells(text, line.prefix as usize).len();
                let below = !self.is_empty_line(number + 1) && doc.line(number + 1).kind == LineKind::Text;
                if below
                    || columns == 0
                    || columns == 1 && !written[1..written.len() - 1].contains(char::is_alphanumeric)
                {
                    return false;
                }
                let rule = format!("\n{lead}|{}", " --- |".repeat(columns));
                let row = format!("\n{lead}|{}", "  |".repeat(columns));
                let caret = rule.len() + 1 + lead.len() + 2;
                (rule + &row, caret)
            }
            LineKind::Html if alone && html => {
                let Some(name) = block_tag(written) else { return false };
                (format!("\n{lead}\n{lead}</{name}>"), 1 + lead.len())
            }
            _ => return false,
        };
        self.replace(end..end, &new, Selection::caret(end + caret), Doing::Other, cx);
        true
    }

    fn enter_in_code(&mut self, doc: &Doc, number: usize, code: usize, part: Part, cx: &mut Context<Self>) -> bool {
        let info = &doc.codes[code];
        let at = self.selection.head;
        let text = self.text_at(number);
        let here = at - self.start_of(number);
        let lead = doc.lead(number, &text);
        match part {
            Part::Open if text[here..].trim().is_empty() => {
                let fence: String =
                    text[doc.line(number).prefix as usize..].chars().take_while(|c| matches!(c, '`' | '~')).collect();
                // A fence that closes has nothing after its signs: what looks like one with a word belongs to
                // another block, and this one was never closed.
                let other = info.body().any(|n| {
                    let text = self.rope().line_text(n);
                    text.trim_start()
                        .strip_prefix(&fence)
                        .is_some_and(|t| !t.trim_matches(['`', '~']).trim().is_empty())
                });
                if !info.closed || other {
                    let end = self.end_of(number);
                    let caret = end + 1 + lead.len();
                    let new = format!("\n{lead}\n{lead}{fence}");
                    self.replace(end..end, &new, Selection::caret(caret), Doing::Other, cx);
                } else if info.body().is_empty() {
                    self.write(&format!("\n{lead}"), Doing::Other, cx);
                } else {
                    let first = info.body().start;
                    let at = self.start_of(first) + (doc.line(first).prefix as usize);
                    self.select(Selection::caret(at.min(self.end_of(first))), Bring::Near, cx);
                }
            }
            Part::Close if at == self.end_of(number) => self.new_block_below(doc, number, cx),
            Part::Body if here >= doc.line(number).prefix as usize => {
                let prefix = doc.line(number).prefix as usize;
                let lead = &text[..prefix];
                let own: String = text[prefix..here].chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
                let (open, next) = (text[prefix..here].trim_end().chars().next_back(), text[here..].chars().next());
                let shut = matches!(
                    (open, next),
                    (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')')) | (Some('>'), Some('<'))
                );
                let deeper = shut || matches!(open, Some('{' | '[' | '('));
                let inside = format!("\n{lead}{own}{}", if deeper { self.indent.as_str() } else { "" });
                let all = if shut { format!("{inside}\n{lead}{own}") } else { inside.clone() };
                self.replace(at..at, &all, Selection::caret(at + inside.len()), Doing::Other, cx);
            }
            _ => return false,
        }
        true
    }

    /// An empty paragraph right below the block a line belongs to, in the same quote or item.
    pub(super) fn new_block_below(&mut self, doc: &Doc, number: usize, cx: &mut Context<Self>) {
        let lines = doc.inner(number).map_or(number..number + 1, |b| b.lines);
        let lead = doc.lead(lines.start, &self.text_at(lines.start));
        let end = self.end_of(lines.end - 1);
        let gap = format!("\n{}\n{lead}", lead.trim_end());
        let more = if self.is_empty_line(lines.end) { String::new() } else { format!("\n{}", lead.trim_end()) };
        self.replace(end..end, &format!("{gap}{more}"), Selection::caret(end + gap.len()), Doing::Other, cx);
    }

    /// Shift+Enter: a line break inside of the paragraph. False: like Enter.
    pub(super) fn soft_enter(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live()) else { return false };
        let number = self.caret_line();
        let line = doc.line(number);
        match line.kind {
            LineKind::Heading(_) | LineKind::Table { .. } => self.write("<br/>", Doing::Other, cx),
            LineKind::Code { .. } | LineKind::Math(_) => {
                self.selection = Selection::caret(self.selection.head);
                self.new_block_below(&doc, number, cx);
            }
            LineKind::Text | LineKind::AlertTitle => {
                let lead = doc.lead(number, &self.text_at(number));
                self.write(&format!("\n{lead}"), Doing::Other, cx);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn insert_table(&mut self, rows: usize, columns: usize, cx: &mut Context<Self>) {
        let row = |cell: &str| format!("|{}", cell.repeat(columns));
        let mut table = vec![row("     |"), row(" --- |")];
        table.extend(std::iter::repeat_n(row("     |"), rows.saturating_sub(1)));
        self.put_block(&table.join("\n"), 2, cx);
    }

    // ---- tables --------------------------------------------------------------------------------

    /// The first cell of the next row, or the block below the table.
    fn enter_in_table(&mut self, doc: &Doc, number: usize, cx: &mut Context<Self>) -> bool {
        let LineKind::Table { table, .. } = doc.line(number).kind else { return false };
        let lines = doc.tables[table as usize].lines.clone();
        let next =
            (number + 1..lines.end).find(|n| !matches!(doc.line(*n).kind, LineKind::Table { row: Row::Rule, .. }));
        if let Some(next) = next {
            if let Some(cell) = self.cells_of(doc, next).first().cloned() {
                self.select(Selection::caret(self.cell_end(&cell)), Bring::Near, cx);
            }
            return true;
        }
        match (lines.end..self.rope().line_count()).find(|n| !self.is_empty_line(*n)) {
            Some(below) => {
                let at = self.start_of(below) + doc.line(below).body as usize;
                self.select(Selection::caret(at.min(self.end_of(below))), Bring::Near, cx);
            }
            None => self.new_block_below(doc, number, cx),
        }
        true
    }

    /// Where the cells of a row are in the whole text.
    pub(super) fn cells_of(&self, doc: &Doc, number: usize) -> Vec<Range<usize>> {
        let start = self.start_of(number);
        let text = self.rope().line_text(number);
        let inside = cells(&text, doc.line(number).prefix as usize);
        inside.into_iter().map(|c| start + c.start..start + c.end).collect()
    }

    /// Where the text of a cell ends.
    pub(super) fn cell_end(&self, cell: &Range<usize>) -> usize {
        let text = self.rope().text(cell.clone());
        if text.trim().is_empty() { (cell.start + 1).min(cell.end) } else { cell.start + text.trim_end().len() }
    }

    /// Where the text of a cell begins.
    pub(super) fn cell_start(&self, cell: &Range<usize>) -> usize {
        let text = self.rope().text(cell.clone());
        if text.trim().is_empty() {
            (cell.start + 1).min(cell.end)
        } else {
            cell.start + text.len() - text.trim_start().len()
        }
    }

    /// The cell with the caret.
    pub(super) fn cell_here(&self, doc: &Doc) -> Option<Range<usize>> {
        let number = self.caret_line();
        if !matches!(doc.line(number).kind, LineKind::Table { .. }) {
            return None;
        }
        let at = self.selection.head;
        self.cells_of(doc, number).into_iter().find(|c| c.start <= at && at <= c.end)
    }

    /// Where the words of every cell of a row begin and end, for the cells that are shown. Nothing if the line is no row of a
    /// table that is shown as one.
    pub(super) fn row_places(&self, number: usize) -> Vec<Range<usize>> {
        let Some(doc) = self.doc.as_ref().filter(|_| self.is_live()) else { return Vec::new() };
        let LineKind::Table { table, row: Row::Head | Row::Body(_) } = doc.line(number).kind else { return Vec::new() };
        let count = doc.tables.get(table as usize).map_or(0, |t| t.aligns.len());
        self.cells_of(doc, number).iter().take(count).map(|c| self.cell_start(c)..self.cell_end(c)).collect()
    }

    /// The place in a cell that is meant by one among the bars and spaces of a table: the next one in the direction the
    /// caret goes, maybe in another line. Any other place is left as it is.
    pub(super) fn to_cell(&self, at: usize, forward: bool) -> usize {
        let number = self.rope().line_of(at);
        let places = self.row_places(number);
        let (Some(first), Some(last)) = (places.first(), places.last()) else { return at };
        if places.iter().any(|p| p.start <= at && at <= p.end) {
            return at;
        }
        let near = if forward {
            places.iter().map(|p| p.start).find(|start| at < *start)
        } else {
            places.iter().rev().map(|p| p.end).find(|end| *end < at)
        };
        let line = self.rope().line_range(number);
        match near {
            Some(near) => near,
            None if forward && line.end < self.rope().len() => line.end + 1,
            None if forward => last.end,
            None if line.start > 0 => line.start - 1,
            None => first.start,
        }
    }

    /// What is written beside a table, before its first bar or behind its last one, would be a cell nobody sees: it
    /// goes into the nearest one.
    pub(super) fn enter_cell(&mut self) {
        let at = self.selection.head;
        let line = self.caret_line();
        if !self.selection.is_empty()
            || !matches!(self.doc.as_ref().map(|d| d.line(line).kind), Some(LineKind::Table { .. }))
        {
            return;
        }
        let places = self.row_places(line);
        let (Some(first), Some(last)) = (places.first(), places.last()) else { return };
        let cells = self.doc.as_ref().map(|doc| self.cells_of(doc, line)).unwrap_or_default();
        if !cells.iter().take(places.len()).any(|c| c.start <= at && at <= c.end) {
            self.selection = Selection::caret(if at < first.start { first.start } else { last.end });
        }
    }

    /// An empty row below the one with the caret; below the head that is the first row. `above`: before it, but nothing
    /// stands before the head.
    pub(super) fn new_row(&mut self, above: bool, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone() else { return false };
        let number = self.caret_line();
        let LineKind::Table { table, row } = doc.line(number).kind else { return false };
        let columns = doc.tables[table as usize].aligns.len();
        let after = match row {
            Row::Body(_) if above => number.saturating_sub(1),
            _ if above => return false,
            Row::Head => (number + 1).min(self.rope().line_count() - 1),
            _ => number,
        };
        let lead = doc.lead(number, &self.text_at(number));
        let end = self.end_of(after);
        let caret = end + 1 + lead.len() + 2;
        let new = format!("\n{lead}|{}", "   |".repeat(columns));
        self.replace(end..end, &new, Selection::caret(caret), Doing::Other, cx);
        true
    }

    /// Tab in a table goes to the next cell and selects what is in it; after the last one it adds a row.
    pub(super) fn next_cell(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live()) else { return false };
        let mut number = self.caret_line();
        let LineKind::Table { table, .. } = doc.line(number).kind else { return false };
        let lines = doc.tables[table as usize].lines.clone();
        let here = self.selection.head;
        loop {
            let is_rule = matches!(doc.line(number).kind, LineKind::Table { row: Row::Rule, .. });
            let places = if is_rule { Vec::new() } else { self.cells_of(&doc, number) };
            let next =
                if forward { places.iter().find(|c| c.start > here) } else { places.iter().rfind(|c| c.end < here) };
            if let Some(cell) = next.cloned() {
                let (from, to) = (self.cell_start(&cell), self.cell_end(&cell));
                self.select(Selection { anchor: from.min(to), head: to }, Bring::Near, cx);
                return true;
            }
            match if forward { number + 1 } else { number.wrapping_sub(1) } {
                n if lines.contains(&n) => number = n,
                _ if forward => {
                    self.selection = Selection::caret(self.end_of(lines.end - 1));
                    return self.new_row(false, cx);
                }
                _ => return true,
            }
        }
    }

    // ---- Tab -----------------------------------------------------------------------------------

    /// Behind the mark the caret stands right in front of: `**bold|**`, `[text|](address)`.
    pub(super) fn jump_out(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.as_ref().filter(|_| self.selection.is_empty()) else { return false };
        let at = self.selection.head;
        let line = self.caret_line();
        let to = doc.inlines(line).iter().rev().find_map(|i| {
            let inside = i.inside();
            let marks = inside.end..i.range.end;
            if i.close == 0 || i.range.end != i.full.end {
                return None;
            }
            match i.kind {
                InlineKind::Link(_) | InlineKind::Image(_) => {
                    let close = self.rope().text(marks.clone());
                    if at == marks.start && close.starts_with("](") {
                        Some(marks.start + 2)
                    } else if at == marks.start && close == "]]" {
                        Some(marks.end)
                    } else {
                        (at + 1 == marks.end && at > marks.start).then_some(marks.end)
                    }
                }
                _ => (at == marks.start).then_some(marks.end),
            }
        });
        match to {
            Some(to) => {
                self.select(Selection::caret(to), Bring::Near, cx);
                true
            }
            None => false,
        }
    }

    /// Moves the selected items of a list one step deeper or out. False: this is no list.
    pub(super) fn move_items(&mut self, deeper: bool, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone() else { return false };
        let lines = self.lines();
        let Some(list) = doc.list_at(lines.start) else { return false };
        let Some(first) = list.item_at(lines.start) else { return false };
        let last = list.item_at(lines.end - 1).unwrap_or(first).max(first);
        let Some(own) = doc.line(list.items[first].start).item.map(|i| i.marker) else { return false };
        let column = own.0 as usize;
        let moved = list.items[first].start..list.items[last].end;
        let mut edits = Edits::default();
        let numbered = list.kind == ListKind::Number || doc.line(moved.start).item.is_some_and(|i| i.number.is_some());
        if deeper {
            // It becomes a part of the item above, and the first one has none.
            let Some(above) = first.checked_sub(1).map(|n| list.items[n].start) else { return true };
            let Some(marker) = doc.line(above).item.map(|i| i.marker) else { return true };
            let by = offset(&self.rope().line_text(above), marker) as isize;
            self.shift_from(moved.clone(), column, by, &mut edits);
            self.as_one(cx, |this, cx| {
                this.edit_lines(edits.done(), cx);
                if numbered {
                    let alone = this.first_number(moved.start) == doc.line(moved.start).item.and_then(|i| i.number);
                    this.renumber(moved.start, alone.then_some(1), cx);
                }
                this.renumber(above, None, cx);
            });
            return true;
        }
        let Some(parent) = doc.list_around(&list) else { return true };
        let Some(above) = parent.item_at(moved.start).map(|n| parent.items[n].start) else { return true };
        let Some(marker) = doc.line(above).item.map(|i| i.marker) else { return true };
        // The items get the marker of the list they come into.
        let text = self.text_at(above);
        let sign = text[marker.0 as usize..marker.1 as usize].to_string();
        for lines in &list.items[first..=last] {
            let Some(item) = doc.line(lines.start).item else { continue };
            let start = self.start_of(lines.start);
            let old = offset(&self.rope().line_text(lines.start), item.marker);
            edits.change(start + marker.0 as usize..start + item.marker.1 as usize, sign.clone());
            let by = (marker.0 as usize + sign.len() + 1) as isize - (item.marker.0 as usize + old) as isize;
            self.shift_from(lines.start + 1..lines.end, marker.0 as usize, by, &mut edits);
        }
        // Those after it stand under it now.
        let rest = moved.end..list.lines.end;
        let by = (marker.0 as usize + sign.len() + 1) as isize - column as isize;
        self.shift_from(rest.clone(), marker.0 as usize, by, &mut edits);
        self.as_one(cx, |this, cx| {
            this.edit_lines(edits.done(), cx);
            this.renumber(moved.start, None, cx);
            if !rest.is_empty() {
                this.renumber(rest.start, Some(1), cx);
            }
        });
        true
    }

    // ---- Backspace and Delete ------------------------------------------------------------------

    /// Backspace at the beginning of a block takes its marks away first, then joins it to what stands above.
    pub(super) fn undress(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live() && self.selection.is_empty()) else { return false };
        let at = self.selection.head;
        let number = self.rope().line_of(at);
        let (line, start) = (doc.line(number), self.start_of(number));
        let here = at - start;
        let (prefix, body) = (line.prefix as usize, line.body as usize);
        let text = self.text_at(number);
        if let Some(image) =
            doc.inlines(number).iter().find(|i| matches!(i.kind, InlineKind::Image(_)) && i.full.end == at)
        {
            // The first press shows what the second one takes away.
            self.select(Selection { anchor: image.full.start, head: image.full.end }, Bring::Near, cx);
            return true;
        }
        match line.kind {
            LineKind::Table { .. } => return self.back_in_table(&doc, number, cx),
            LineKind::Code { part: Part::Body, .. } | LineKind::Math(Part::Body) if here == prefix => {
                let Some(block) = doc.inner(number) else { return false };
                let first = match block.kind {
                    BlockKind::Code(code) => doc.codes[code as usize].body().start,
                    _ => block.lines.start + 1,
                };
                if number == first {
                    self.unfence(&doc, &block, cx);
                } else {
                    self.cut_to(self.end_of(number - 1)..at, cx);
                }
                return true;
            }
            LineKind::Code { .. } | LineKind::Math(_) | LineKind::Meta(_) | LineKind::Html | LineKind::Rule => {
                return false;
            }
            _ => {}
        }
        if body > prefix && here == body {
            self.cut_to(start + prefix..at, cx);
            return true;
        }
        let note = text.starts_with("[^").then(|| text.find("]:")).flatten().map(|n| n + 2);
        if let Some(end) = note.filter(|end| here == end + text[*end..].len() - text[*end..].trim_start().len()) {
            let _ = end;
            self.cut_to(start..at, cx);
            return true;
        }
        if here != prefix {
            return false;
        }
        if line.item.is_some() {
            return self.back_from_item(&doc, number, cx);
        }
        let blocks = doc.blocks_at(number);
        let leaf = blocks.last().filter(|b| !b.kind.holds()).map_or(number, |b| b.lines.start);
        let quote = blocks.iter().rfind(|b| matches!(b.kind, BlockKind::Quote | BlockKind::Alert(_)));
        if let Some(quote) = quote.filter(|_| leaf == number) {
            if matches!(quote.kind, BlockKind::Alert(_)) && number == quote.lines.start + 1 {
                self.toggle_quote(None, cx);
                return true;
            }
            if number == quote.lines.start {
                return self.back_from_quote(&doc, quote, &blocks, cx);
            }
        }
        if number == 0 {
            return here > 0;
        }
        if let Some(lines) = self.empty_formula(number) {
            self.cut_to(self.start_of(lines.start) + prefix..self.end_of(lines.end - 1), cx);
            return true;
        }
        if leaf < number {
            self.cut_to(self.end_of(number - 1)..at, cx);
            return true;
        }
        let gap = (0..number).rev().take_while(|n| self.is_empty_line(*n)).count();
        if gap >= 2 || gap == number {
            // One empty paragraph after the other.
            self.cut_to(self.end_of(number - 1)..at, cx);
            return true;
        }
        let above = number - gap - 1;
        let empty = text[prefix..].trim().is_empty();
        match doc.line(above).kind {
            LineKind::Rule => {
                let from = self.start_of(above);
                self.cut_to(from..start, cx);
            }
            LineKind::Code { .. }
            | LineKind::Math(_)
            | LineKind::Meta(_)
            | LineKind::Html
            | LineKind::Table { .. }
            | LineKind::Underline(_) => {
                let to = self.last_place(&doc, above);
                if empty {
                    let range = self.end_of(above)..self.end_of(number);
                    self.replace(range, "", Selection::caret(to), Doing::Other, cx);
                } else {
                    self.select(Selection::caret(to), Bring::Near, cx);
                }
            }
            _ => self.cut_to(self.end_of(above)..at, cx),
        }
        true
    }

    /// The lines of a formula nobody has written yet. For the parser that is no formula.
    pub(super) fn empty_formula(&self, number: usize) -> Option<Range<usize>> {
        let is_mark = |n: usize| self.rope().line_text(n).trim_matches(|c: char| c == '>' || c.is_whitespace()) == "$$";
        let inside = number > 0 && number + 1 < self.rope().line_count() && self.is_empty_line(number);
        (inside && is_mark(number - 1) && is_mark(number + 1)).then(|| number - 1..number + 2)
    }

    /// The last place in the block that ends with this line where one would go on writing.
    fn last_place(&self, doc: &Doc, line: usize) -> usize {
        let place = match doc.line(line).kind {
            LineKind::Code { code, .. } => {
                let body = doc.codes[code as usize].body();
                if body.is_empty() { self.end_of(line) } else { self.end_of(body.end - 1) }
            }
            LineKind::Math(Part::Close) | LineKind::Meta(Part::Close) => self.end_of(line.saturating_sub(1)),
            LineKind::Table { .. } => {
                self.cells_of(doc, line).last().map_or(self.end_of(line), |cell| self.cell_end(cell))
            }
            LineKind::Underline(_) => self.end_of(line.saturating_sub(1)),
            _ => self.end_of(line),
        };
        // Code that nobody has closed goes on below it.
        place.min(self.end_of(line))
    }

    fn cut_to(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let after = Selection::caret(range.start);
        if range.len() > 1 {
            self.replace_counting(range, "", after, cx)
        } else {
            self.replace(range, "", after, Doing::Other, cx)
        }
    }

    /// The first item leaves its list; any other becomes a paragraph of the item above.
    fn back_from_item(&mut self, doc: &Doc, number: usize, cx: &mut Context<Self>) -> bool {
        let Some(list) = doc.list_at(number) else { return false };
        let (Some(at), Some(item)) = (list.item_at(number), doc.line(number).item) else { return false };
        if at == 0 {
            self.make_plain(cx);
            return true;
        }
        let above = list.items[at - 1].start;
        let Some(marker) = doc.line(above).item.map(|i| i.marker) else { return false };
        let width = offset(&self.rope().line_text(above), marker);
        let own = offset(&self.rope().line_text(number), item.marker);
        let lines = list.items[at].clone();
        let (start, column) = (self.start_of(number), item.marker.0 as usize);
        let mut edits = Edits::default();
        let lead = doc.lead(number, &self.text_at(number))[..column].to_string();
        if list.items[at - 1].end == lines.start {
            edits.put(start, format!("{}\n", lead.trim_end()));
        }
        edits.change(start + column..start + doc.line(number).prefix as usize, " ".repeat(width));
        self.shift_from(lines.start + 1..lines.end, column, width as isize - own as isize, &mut edits);
        self.counting(cx, |this, cx| this.edit_lines(edits.done(), cx));
        true
    }

    /// The first paragraph of a quote leaves it.
    fn back_from_quote(&mut self, doc: &Doc, quote: &Block, blocks: &[Block], cx: &mut Context<Self>) -> bool {
        let first = blocks.last().map_or(quote.lines.start..quote.lines.start + 1, |b| b.lines.clone());
        let mut edits = Edits::default();
        for n in first.clone() {
            let text = self.text_at(n);
            let prefix = doc.line(n).prefix as usize;
            let Some(sign) = text[..prefix.min(text.len())].rfind('>') else { continue };
            let start = self.start_of(n);
            edits.cut(start + sign..start + prefix);
        }
        self.edit_lines(edits.done(), cx);
        true
    }

    /// From the beginning of a cell to the end of the one before; an empty table goes away.
    fn back_in_table(&mut self, doc: &Doc, number: usize, cx: &mut Context<Self>) -> bool {
        let Some(cell) = self.cell_here(doc) else { return false };
        if self.selection.head > self.cell_start(&cell) {
            return false;
        }
        let LineKind::Table { table, .. } = doc.line(number).kind else { return false };
        let lines = doc.tables[table as usize].lines.clone();
        let rows = lines.clone().filter(|n| !matches!(doc.line(*n).kind, LineKind::Table { row: Row::Rule, .. }));
        let places: Vec<Range<usize>> = rows.flat_map(|n| self.cells_of(doc, n)).collect();
        if places.iter().all(|c| self.rope().text(c.clone()).trim().is_empty()) {
            let start = self.start_of(lines.start) + doc.line(lines.start).prefix as usize;
            self.replace(start..self.end_of(lines.end - 1), "", Selection::caret(start), Doing::Other, cx);
        } else if let Some(before) = places.iter().rfind(|c| c.end < cell.start) {
            self.select(Selection::caret(self.cell_end(before)), Bring::Near, cx);
        }
        true
    }

    /// Delete at the end of a paragraph brings the next one up; code and tables stay as they are.
    pub(super) fn join_next(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone().filter(|_| self.is_live() && self.selection.is_empty()) else { return false };
        let at = self.selection.head;
        let number = self.rope().line_of(at);
        let line = doc.line(number);
        if let LineKind::Table { .. } = line.kind {
            // The bar after a cell is not to be lost.
            return self.cell_here(&doc).is_none_or(|cell| self.rope().text(at..cell.end.max(at)).trim().is_empty());
        }
        if at != self.end_of(number) || number + 1 >= self.rope().line_count() {
            return false;
        }
        let next = doc.line(number + 1);
        let inside = self.start_of(number + 1) + next.prefix as usize;
        match (line.kind, next.kind) {
            (LineKind::Code { part: Part::Body, .. }, LineKind::Code { part: Part::Body, .. })
            | (LineKind::Math(Part::Body), LineKind::Math(Part::Body)) => {
                self.cut_to_here(at..inside, cx);
                return true;
            }
            (LineKind::Code { .. } | LineKind::Math(_) | LineKind::Meta(_), _) => return true,
            (LineKind::Html | LineKind::Rule | LineKind::Define | LineKind::AlertTitle, _) => return false,
            (_, LineKind::Underline(_)) => return true,
            _ => {}
        }
        let Some(below) = (number + 1..self.rope().line_count()).find(|n| !self.is_empty_line(*n)) else {
            return false;
        };
        let info = doc.line(below);
        let start = self.start_of(below);
        if self.is_empty_line(number) {
            self.cut_to_here(at..start + if line.quote > 0 { info.prefix as usize } else { 0 }, cx);
            return true;
        }
        match info.kind {
            LineKind::Text | LineKind::Heading(_) => self.cut_to_here(at..start + info.body as usize, cx),
            LineKind::Rule => self.cut_to_here(at..self.end_of(below), cx),
            _ => {}
        }
        true
    }

    fn cut_to_here(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let after = Selection::caret(range.start);
        self.replace_counting(range, "", after, cx);
    }

    // ---- selecting -----------------------------------------------------------------------------

    /// What Ctrl+A takes next: the cell, the table, the block, then everything.
    pub(super) fn wider(&self) -> Range<usize> {
        let all = 0..self.rope().len();
        let Some(doc) = self.doc.clone().filter(|_| self.is_live()) else { return all };
        let now = self.selection.range();
        let is_more = |range: &Range<usize>| {
            !range.is_empty() && range.start <= now.start && now.end <= range.end && range.len() > now.len()
        };
        let mut steps = Vec::new();
        let number = self.caret_line();
        if let Some(cell) = self.cell_here(&doc) {
            steps.push(self.cell_start(&cell)..self.cell_end(&cell));
        }
        if let Some(block) = doc.inner(number) {
            let lines = match block.kind {
                BlockKind::Code(code) => doc.codes[code as usize].body(),
                BlockKind::Math | BlockKind::Meta if block.lines.len() > 2 => {
                    block.lines.start + 1..block.lines.end - 1
                }
                _ => block.lines,
            };
            if !lines.is_empty() {
                let body = doc.line(lines.start).body as usize;
                steps.push(self.start_of(lines.start) + body..self.end_of(lines.end - 1));
            }
        }
        steps.into_iter().find(is_more).unwrap_or(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_that_hold_blocks() {
        assert_eq!(block_tag("<div>"), Some("div"));
        assert_eq!(block_tag(" <section class=\"a\"> "), Some("section"));
        for other in ["<br>", "<div/>", "</div>", "<div>a", "<span>", "text", "<div></div>"] {
            assert_eq!(block_tag(other), None, "{other}");
        }
    }
}

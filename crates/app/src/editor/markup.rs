//! Writing Markdown without thinking of its marks.

use std::ops::Range;

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{InlineKind, LineKind, Part, Row, cells},
};
use gpui_kit::Context;

use super::{Bring, Editor};

impl Editor {
    /// Makes the selection or the word under the caret bold, slanted and so on, or takes that back.
    pub(super) fn toggle_mark(&mut self, mark: &str, cx: &mut Context<Self>) {
        let mut range = self.selection.range();
        let same = |kind: InlineKind| {
            matches!(
                (mark, kind),
                ("**", InlineKind::Strong)
                    | ("*", InlineKind::Emphasis)
                    | ("~~", InlineKind::Strike)
                    | ("`", InlineKind::Code)
            )
        };
        let line = self.rope().line_of(range.start);
        let around = self.doc.as_ref().and_then(|doc| {
            let inside = |i: &&folio_core::markdown::Inline| {
                same(i.kind) && i.full.start <= range.start && range.end <= i.full.end
            };
            doc.inlines(line).iter().rfind(inside).cloned()
        });
        if let Some(inline) = around {
            let (start, end) = (inline.full.start, inline.full.end);
            let edits = vec![
                (start..start + inline.open.max(mark.len()), String::new()),
                (end - inline.close.max(mark.len())..end, String::new()),
            ];
            return self.edit_lines(edits, cx);
        }
        let empty = range.is_empty();
        if empty {
            let word = self.rope().word_at(range.start);
            if self.rope().text(word.clone()).chars().any(char::is_alphanumeric) {
                range = word;
            }
        }
        // Spaces at the ends stay outside: `** a**` is not bold.
        let text = self.rope().text(range.clone()).into_owned();
        let range =
            range.start + text.len() - text.trim_start().len()..(range.start + text.trim_end().len()).max(range.start);
        let range = range.start.min(range.end)..range.end;
        let text = self.rope().text(range.clone()).into_owned();
        let start = range.start + mark.len();
        let after = if empty && !text.is_empty() {
            Selection::caret(self.selection.head + mark.len())
        } else {
            Selection { anchor: start, head: start + text.len() }
        };
        self.replace(range, &format!("{mark}{text}{mark}"), after, Doing::Other, cx);
    }

    pub(super) fn insert_link(&mut self, cx: &mut Context<Self>) {
        let text = self.selected_text();
        let start = self.selection.range().start;
        let link = format!("[{text}]()");
        // The caret goes where something is missing: the name or the address.
        let caret = if text.is_empty() { start + 1 } else { start + link.len() - 1 };
        self.replace(self.selection.range(), &link, Selection::caret(caret), Doing::Other, cx);
    }

    pub(super) fn set_heading(&mut self, level: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let edits = self
            .lines()
            .filter(|n| matches!(doc.line(*n).kind, LineKind::Text | LineKind::Heading(_) | LineKind::Blank))
            .map(|n| {
                let (start, line) = (self.rope().line_range(n).start, doc.line(n));
                let old = start + line.prefix as usize..start + line.body as usize;
                let same = old.len() == level + 1 && level > 0;
                (old, if level == 0 || same { String::new() } else { format!("{} ", "#".repeat(level)) })
            })
            .collect();
        self.edit_lines(edits, cx);
    }

    /// Makes items of a list out of the selected lines, or plain lines again if all of them are such items.
    pub(super) fn toggle_list(&mut self, marker: &str, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let lines: Vec<usize> =
            self.lines().filter(|n| self.lines().len() == 1 || doc.line(*n).kind != LineKind::Blank).collect();
        let (task, numbered) = (marker.contains('['), marker.starts_with('1'));
        let is_same =
            |n: &usize| doc.line(*n).item.is_some_and(|i| i.task.is_some() == task && i.number.is_some() == numbered);
        let all = lines.iter().all(is_same);
        let mut number = 0;
        let edits = lines
            .iter()
            .map(|n| {
                let (start, line) = (self.rope().line_range(*n).start, doc.line(*n));
                number += 1;
                let old = match line.item {
                    Some(item) => start + item.marker.0 as usize..start + line.prefix as usize,
                    None => start + line.prefix as usize..start + line.body as usize,
                };
                let new = if all {
                    String::new()
                } else if numbered {
                    format!("{number}. ")
                } else {
                    marker.to_string()
                };
                (old, new)
            })
            .collect();
        self.edit_lines(edits, cx);
    }

    pub(super) fn toggle_quote(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let all = self.lines().all(|n| doc.line(n).quote > 0);
        let edits = self
            .lines()
            .map(|n| {
                let start = self.rope().line_range(n).start;
                let text = self.rope().line_text(n);
                let sign =
                    text.find('>').filter(|_| all).map_or(0, |at| at + 1 + text[at + 1..].starts_with(' ') as usize);
                (start..start + sign, if all { String::new() } else { "> ".into() })
            })
            .collect();
        self.edit_lines(edits, cx);
    }

    pub(super) fn make_code_block(&mut self, cx: &mut Context<Self>) {
        let lines = self.lines();
        let range = self.rope().line_range(lines.start).start..self.rope().line_range(lines.end - 1).end;
        let text = self.rope().text(range.clone()).into_owned();
        // The language is typed right away.
        let after = Selection::caret(range.start + 3);
        self.replace(range, &format!("```\n{text}\n```"), after, Doing::Other, cx);
    }

    /// Puts a block on lines of its own, with an empty line before it.
    pub(super) fn insert_block(&mut self, block: &str, caret: usize, cx: &mut Context<Self>) {
        let line = self.caret_line();
        let range = self.rope().line_range(line);
        let blank = self.rope().line_text(line).trim().is_empty();
        let above = line > 0 && !self.rope().line_text(line - 1).trim().is_empty();
        let start = if blank { range.start } else { range.end };
        let lead = if !blank {
            "\n\n"
        } else if above {
            "\n"
        } else {
            ""
        };
        let after = Selection::caret(start + lead.len() + caret);
        self.replace(start..range.end, &format!("{lead}{block}"), after, Doing::Other, cx);
    }

    pub(super) fn insert_table(&mut self, cx: &mut Context<Self>) {
        self.insert_block("|   |   |   |\n| --- | --- | --- |\n|   |   |   |\n|   |   |   |\n", 2, cx);
    }

    pub fn toggle_task(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some((at, done)) = self.doc.as_ref().and_then(|d| d.line(line).item).and_then(|i| i.task) else { return };
        let at = self.rope().line_range(line).start + at as usize + 1;
        self.replace(at..at + 1, if done { " " } else { "x" }, self.selection, Doing::Other, cx);
        self.bring = None;
    }

    /// Backspace right after a list marker, a quote sign or the signs of a heading takes them away first.
    pub(super) fn unwrap_line(&mut self, at: usize, cx: &mut Context<Self>) -> bool {
        if !self.is_live() {
            return false;
        }
        let Some(doc) = self.doc.clone() else { return false };
        let number = self.rope().line_of(at);
        let (line, start) = (doc.line(number), self.rope().line_range(number).start);
        let here = at - start;
        let from = if line.body > line.prefix && here == line.body as usize {
            line.prefix as usize
        } else if let Some(item) = line.item.filter(|_| here == line.prefix as usize) {
            item.marker.0 as usize
        } else if line.quote > 0 && here == line.prefix as usize && here > 0 {
            let text = self.rope().line_text(number);
            text[..here].rfind('>').unwrap_or(here)
        } else {
            return false;
        };
        if from >= here {
            return false;
        }
        self.replace(start + from..at, "", Selection::caret(start + from), Doing::Other, cx);
        true
    }

    /// Enter inside a list goes on with the next item, inside a quote with the quote, inside a table with the
    /// next row. On an empty item it ends the list.
    pub(super) fn continue_block(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone() else { return false };
        let at = self.selection.head;
        let number = self.rope().line_of(at);
        let (line, range) = (doc.line(number), self.rope().line_range(number));
        let text = self.rope().line_text(number).into_owned();
        let here = at - range.start;
        if let LineKind::Table { table, row } = line.kind {
            let columns = doc.tables[table as usize].aligns.len();
            let after_rule =
                if row == Row::Head && number + 1 < self.rope().line_count() { number + 1 } else { number };
            let end = self.rope().line_range(after_rule).end;
            let new = format!("\n{}|{}", &text[..line.prefix as usize], "   |".repeat(columns));
            let caret = end + 1 + line.prefix as usize + 2;
            self.replace(end..end, &new, Selection::caret(caret), Doing::Other, cx);
            return true;
        }
        if matches!(
            line.kind,
            LineKind::Code { part: Part::Body | Part::Open, .. } | LineKind::Meta(_) | LineKind::Math(_)
        ) {
            return false;
        }
        let prefix = line.prefix as usize;
        if here < prefix || (line.item.is_none() && line.quote == 0) {
            return false;
        }
        if text[prefix..].trim().is_empty() {
            // Nothing was written: the list or the quote is over.
            let from = match line.item {
                Some(item) if item.marker.0 > 0 && line.lists > 1 => {
                    self.shift_lines(false, cx);
                    return true;
                }
                Some(item) => item.marker.0 as usize,
                None => text[..prefix].rfind('>').unwrap_or(0),
            };
            self.replace(range.start + from..range.end, "", Selection::caret(range.start + from), Doing::Other, cx);
            return true;
        }
        let new = match line.item {
            Some(item) => {
                let marker = &text[item.marker.0 as usize..item.marker.1 as usize];
                let next = match item.number {
                    Some(n) => format!("{}{}", n + 1, marker.trim_start_matches(|c: char| c.is_ascii_digit())),
                    None => marker.to_string(),
                };
                let task = if item.task.is_some() { "[ ] " } else { "" };
                format!("\n{}{next} {task}", &text[..item.marker.0 as usize])
            }
            None => format!("\n{}", &text[..prefix]),
        };
        self.write(&new, Doing::Other, cx);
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
            let line = doc.line(number);
            let start = self.rope().line_range(number).start;
            let text = self.rope().line_text(number).into_owned();
            let is_rule = matches!(line.kind, LineKind::Table { row: Row::Rule, .. });
            let places: Vec<Range<usize>> =
                cells(&text, line.prefix as usize).into_iter().map(|c| start + c.start..start + c.end).collect();
            let next = if is_rule {
                None
            } else if forward {
                places.iter().find(|c| c.start > here)
            } else {
                places.iter().rfind(|c| c.end < here)
            };
            if let Some(cell) = next.cloned() {
                let inside = self.rope().text(cell.clone()).into_owned();
                let from = cell.start + inside.len() - inside.trim_start().len();
                let to = cell.start + inside.trim_end().len();
                let selection = if from < to {
                    Selection { anchor: from, head: to }
                } else {
                    Selection::caret((cell.start + 1).min(cell.end))
                };
                self.select(selection, Bring::Near, cx);
                return true;
            }
            match if forward { number + 1 } else { number.wrapping_sub(1) } {
                n if lines.contains(&n) => number = n,
                _ if forward => {
                    self.selection = Selection::caret(self.rope().line_range(lines.end - 1).end);
                    return self.continue_block(cx);
                }
                _ => return true,
            }
        }
    }
}

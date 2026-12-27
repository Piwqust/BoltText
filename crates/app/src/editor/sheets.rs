//! Tables that come from a spreadsheet or out of plain text, and go back as CSV.

use std::ops::Range;

use bolttext_core::{
    buffer::Lines as _,
    columns::{self, Rows},
    markdown::{Doc, LineKind},
};
use gpui_kit::{ClipboardItem, Context};

use super::{
    Editor, EditorEvent,
    clipboard::for_others,
    tables::{Grid, end_of_cell},
};
use crate::i18n::t;

impl Editor {
    /// Pastes a piece of a spreadsheet: over the cells of a table from the one with the caret on, or as a new table into an
    /// empty paragraph. False: the text is no such piece, or there is no place for it here.
    pub(super) fn paste_columns(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc.clone() else { return false };
        let selected = self.lines();
        if let Some(table) = self.table_lines(&doc, selected.start) {
            if !self.is_live() || selected.end > table.end {
                return false;
            }
            // Cells of one column have no tabs between them: that they are cells only the clipboard knows.
            let told = || Self::is_from_table().then(|| columns::rows(text, '\t')).filter(|rows| rows.len() > 1);
            return columns::from_sheet(text).or_else(told).is_some_and(|new| self.fill_cells(&doc, table, &new, cx));
        }
        let Some(lines) = self.vacant_lines(&doc) else { return false };
        columns::from_sheet(text).is_some_and(|rows| self.put_table(&doc, lines, rows, cx))
    }

    /// Pastes Markdown that is one table and nothing else into an empty paragraph, inside of the quote or the item it is in.
    pub(super) fn paste_table(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        // Empty lines were put before it to part it from the marks of the paragraph.
        let text = text.trim_matches('\n');
        let Some(doc) = self.doc.clone().filter(|_| text.lines().all(|line| line.starts_with("| "))) else {
            return false;
        };
        let Some(lines) = self.vacant_lines(&doc) else { return false };
        self.put_over(&doc, lines, text, text.trim_end_matches([' ', '|']).len(), cx);
        true
    }

    /// The lines of the selection if nothing else is written in them: an empty paragraph, or some that are selected as a
    /// whole.
    fn vacant_lines(&self, doc: &Doc) -> Option<Range<usize>> {
        let (lines, selected) = (self.lines(), self.selection.range());
        let first = doc.line(lines.start);
        let begin = self.start_of(lines.start) + first.prefix as usize;
        let end = self.end_of(lines.end - 1);
        let is_free = |from: usize, to: usize| from >= to || self.rope().text(from..to).trim().is_empty();
        let kind = matches!(first.kind, LineKind::Blank | LineKind::Text | LineKind::Heading(_));
        let is_task = first.item.is_some_and(|item| item.task.is_some());
        (kind && !is_task && is_free(begin, selected.start) && is_free(selected.end, end)).then_some(lines)
    }

    /// Writes a new table in place of these lines. False: these are not the cells of a table.
    fn put_table(&mut self, doc: &Doc, lines: Range<usize>, mut rows: Rows, cx: &mut Context<Self>) -> bool {
        columns::trim(&mut rows);
        let (height, width) = (rows.len(), rows.first().map_or(0, Vec::len));
        if height < 2 || width < 2 {
            return false;
        }
        let written = Grid::of(&rows).write();
        let (line, end) = end_of_cell(&written, height - 1, width - 1);
        let before: usize = written[..line].iter().map(|l| l.len() + 1).sum();
        self.put_over(doc, lines, &written.join("\n"), before + end, cx);
        true
    }

    /// Makes a table of the selected lines, or of the paragraph with the caret: their columns are parted by tabs, semicolons
    /// or commas.
    pub(super) fn table_from_text(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let mut lines = self.lines();
        if self.selection.is_empty()
            && let Some(block) = doc.inner(lines.start)
        {
            lines = block.lines;
        }
        let is_text = |n: usize| match doc.line(n).kind {
            LineKind::Text => n == lines.start || doc.line(n).item.is_none(),
            kind => kind == LineKind::Blank,
        };
        let text = lines.clone().map(|n| {
            let text = self.text_at(n);
            text.get(doc.line(n).prefix as usize..).unwrap_or_default().trim_end().to_string()
        });
        let rows = lines.clone().all(is_text).then(|| columns::split(&text.collect::<Vec<_>>().join("\n"))).flatten();
        if !rows.is_some_and(|rows| self.put_table(&doc, lines, rows, cx)) {
            cx.emit(EditorEvent::Say(
                t(
                    "Select at least two lines with tabs, semicolons or commas between the columns.",
                    "Выделите хотя бы две строки, где столбцы разделены табуляцией, точкой с запятой или запятой.",
                )
                .into(),
            ));
        }
    }

    /// Copies the table with the caret as CSV: its words, without the marks of Markdown.
    pub(super) fn copy_table(&mut self, cx: &mut Context<Self>) {
        let table = self.doc.clone().and_then(|doc| Some((self.table_lines(&doc, self.lines().start)?, doc)));
        let Some((lines, doc)) = table else {
            let said = t("Put the cursor into a table first.", "Сначала поставьте курсор в таблицу.");
            return cx.emit(EditorEvent::Say(said.into()));
        };
        let mut rows = self.table_words(&doc, lines);
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        rows.iter_mut().for_each(|row| row.resize(width, String::new()));
        cx.write_to_clipboard(ClipboardItem::new_string(for_others(columns::csv(&rows))));
    }
}

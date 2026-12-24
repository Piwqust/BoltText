//! A table taken apart and put together again: rows and columns come, go and change places, and the source stays neat.

use std::ops::Range;

use gpui_kit::Context;
use letterpin_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Doc, LineKind, Row, cells},
};

use super::Editor;

/// How the text of a column stands. `Unset` is no word about it at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Stand {
    #[default]
    Unset,
    Left,
    Center,
    Right,
}

impl Stand {
    fn read(rule: &str) -> Self {
        let rule = rule.trim();
        match (rule.starts_with(':'), rule.ends_with(':') && rule.len() > 1) {
            (true, true) => Self::Center,
            (false, true) => Self::Right,
            (true, false) => Self::Left,
            _ => Self::Unset,
        }
    }

    fn write(self, width: usize) -> String {
        match self {
            Self::Unset => "-".repeat(width),
            Self::Left => format!(":{}", "-".repeat(width - 1)),
            Self::Right => format!("{}:", "-".repeat(width - 1)),
            Self::Center => format!(":{}:", "-".repeat(width - 2)),
        }
    }
}

/// The text of a table: its head is row 0.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Grid {
    pub rows: Vec<Vec<String>>,
    pub stands: Vec<Stand>,
}

/// Text as it can stand in a cell: a cell has no lines, and a bar would end it.
pub(super) fn for_cell(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut escaped = false;
    for letter in text.trim_end_matches('\n').chars() {
        match letter {
            '\n' => out.push_str("<br/>"),
            '|' if !escaped => out.push_str("\\|"),
            _ => out.push(letter),
        }
        escaped = letter == '\\' && !escaped;
    }
    out
}

/// How many letters wide a text is; letters of the far East and emoji take two places.
fn width(text: &str) -> usize {
    text.chars()
        .map(|c| match c as u32 {
            0x300..=0x36F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
            0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F => 2,
            0xFF00..=0xFF60 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD => 2,
            _ => 1,
        })
        .sum()
}

impl Grid {
    pub fn columns(&self) -> usize {
        self.stands.len()
    }

    /// The lines of the table with its columns under each other.
    pub fn write(&self) -> Vec<String> {
        let widths: Vec<usize> =
            (0..self.columns()).map(|c| self.rows.iter().map(|row| width(&row[c])).max().unwrap_or(0).max(3)).collect();
        let line = |parts: Vec<String>| format!("| {} |", parts.join(" | "));
        let row = |row: &Vec<String>| {
            let cell = |(c, text): (usize, &String)| {
                let room = widths[c] - width(text);
                let before = match self.stands[c] {
                    Stand::Right => room,
                    Stand::Center => room / 2,
                    _ => 0,
                };
                format!("{}{text}{}", " ".repeat(before), " ".repeat(room - before))
            };
            line(row.iter().enumerate().map(cell).collect())
        };
        let mut lines: Vec<String> = self.rows.iter().map(row).collect();
        let rule = line(self.stands.iter().zip(&widths).map(|(stand, width)| stand.write(*width)).collect());
        lines.insert(1.min(lines.len()), rule);
        lines
    }

    fn move_row(&mut self, from: usize, to: usize) {
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
    }

    fn move_column(&mut self, from: usize, to: usize) {
        for row in &mut self.rows {
            let cell = row.remove(from);
            row.insert(to, cell);
        }
        let stand = self.stands.remove(from);
        self.stands.insert(to, stand);
    }
}

/// What may be done to a table with the mouse. Rows are counted from the head on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Change {
    Stand(usize, Stand),
    /// Before the row or the column of this number.
    NewRow(usize),
    NewColumn(usize),
    DeleteRow(usize),
    DeleteColumn(usize),
    /// From where to where, counted without the one that moves.
    MoveRow(usize, usize),
    MoveColumn(usize, usize),
}

impl Editor {
    /// The lines of the table a line belongs to.
    pub(super) fn table_lines(&self, doc: &Doc, line: usize) -> Option<Range<usize>> {
        let LineKind::Table { table, .. } = doc.line(line).kind else { return None };
        let lines = doc.tables.get(table as usize)?.lines.clone();
        (lines.end <= self.rope().line_count()).then_some(lines)
    }

    pub(super) fn grid(&self, doc: &Doc, lines: Range<usize>) -> Option<Grid> {
        let read = |n: usize| -> Vec<String> {
            let text = self.text_at(n);
            let inside = cells(&text, doc.line(n).prefix as usize);
            inside.into_iter().map(|c| text[c].trim().to_string()).collect()
        };
        let is_rule = |n: &usize| matches!(doc.line(*n).kind, LineKind::Table { row: Row::Rule, .. });
        let rule = read(lines.clone().find(is_rule)?);
        let mut stands: Vec<Stand> = rule.iter().map(|r| Stand::read(r)).collect();
        let mut rows: Vec<Vec<String>> = lines.filter(|n| !is_rule(n)).map(read).collect();
        // What stands in a row behind the last column is not shown, but somebody has written it: the table grows by it.
        let used = |row: &Vec<String>| row.iter().rposition(|cell| !cell.is_empty()).map_or(0, |last| last + 1);
        let columns = rows.iter().map(used).max().unwrap_or(0).max(stands.len());
        stands.resize(columns, Stand::Unset);
        rows.iter_mut().for_each(|row| row.resize(columns, String::new()));
        Some(Grid { rows, stands })
    }

    /// The row and the column of the caret in the table with these lines.
    fn place_in(&self, doc: &Doc, lines: &Range<usize>) -> Option<(usize, usize)> {
        let line = self.caret_line();
        if !lines.contains(&line) || line == lines.start + 1 {
            return None;
        }
        let at = self.selection.head;
        let column = self.cells_of(doc, line).iter().rposition(|c| c.start <= at).unwrap_or(0);
        Some((line - lines.start - (line > lines.start) as usize, column))
    }

    /// Changes the table that has this line and writes it anew, with its columns under each other.
    pub(super) fn change_table(&mut self, line: usize, change: Change, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let Some(lines) = self.table_lines(&doc, line) else { return };
        let Some(mut grid) = self.grid(&doc, lines.clone()) else { return };
        let (rows, columns) = (grid.rows.len(), grid.columns());
        let mut place = self.place_in(&doc, &lines).unwrap_or((0, 0));
        let follow = |at: usize, from: usize, to: usize| {
            if at == from {
                to
            } else {
                let without = at - (at > from) as usize;
                without + (without >= to) as usize
            }
        };
        match change {
            Change::Stand(column, stand) if column < columns => {
                grid.stands[column] = if grid.stands[column] == stand { Stand::Unset } else { stand };
            }
            Change::NewRow(at) if at <= rows => {
                grid.rows.insert(at, vec![String::new(); columns]);
                place.0 = at;
            }
            Change::NewColumn(at) if at <= columns => {
                grid.rows.iter_mut().for_each(|row| row.insert(at, String::new()));
                grid.stands.insert(at, Stand::Unset);
                place.1 = at;
            }
            Change::DeleteRow(at) if at < rows => {
                grid.rows.remove(at);
                place.0 = place.0.saturating_sub((place.0 > at) as usize);
            }
            Change::DeleteColumn(at) if at < columns => {
                grid.rows.iter_mut().for_each(|row| drop(row.remove(at)));
                grid.stands.remove(at);
                place.1 = place.1.saturating_sub((place.1 > at) as usize);
            }
            Change::MoveRow(from, to) if from < rows && to < rows && from != to => {
                grid.move_row(from, to);
                place.0 = follow(place.0, from, to);
            }
            Change::MoveColumn(from, to) if from < columns && to < columns && from != to => {
                grid.move_column(from, to);
                place.1 = follow(place.1, from, to);
            }
            _ => return,
        }
        let prefix = doc.line(lines.start).prefix as usize;
        let start = self.start_of(lines.start) + prefix;
        let range = start..self.end_of(lines.end - 1);
        if grid.rows.is_empty() || grid.columns() == 0 {
            // Without its last row or column there is no table.
            return self.replace(range, "", Selection::caret(start), Doing::Other, cx);
        }
        let lead = doc.lead(lines.start, &self.text_at(lines.start));
        let written = grid.write();
        let (row, column) = (place.0.min(grid.rows.len() - 1), place.1.min(grid.columns() - 1));
        let line = row + (row > 0) as usize;
        let before: usize = written[..line].iter().map(|l| l.len() + 1 + lead.len()).sum();
        let cell = cells(&written[line], 0).get(column).cloned().unwrap_or(0..0);
        let text = &written[line][cell.clone()];
        let end = if text.trim().is_empty() { cell.start + 1 } else { cell.start + text.trim_end().len() };
        let after = Selection::caret(start + before + end);
        self.replace(range, &written.join(&format!("\n{lead}")), after, Doing::Other, cx);
        self.bring = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&[&str]], stands: &[Stand]) -> Grid {
        Grid { rows: rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect(), stands: stands.to_vec() }
    }

    #[test]
    fn columns_stand_under_each_other() {
        let table = grid(&[&["a", "длинно", "x"], &["日本", "", "yy"]], &[Stand::Unset, Stand::Center, Stand::Right]);
        assert_eq!(table.write(), ["| a    | длинно |   x |", "| ---- | :----: | --: |", "| 日本 |        |  yy |"]);
    }

    #[test]
    fn text_is_made_fit_for_a_cell() {
        assert_eq!(for_cell("a | b\nc\n"), "a \\| b<br/>c");
        assert_eq!(for_cell("a \\| b"), "a \\| b");
        assert_eq!(for_cell("a \\\\| b"), "a \\\\\\| b");
    }

    #[test]
    fn rules_are_read_and_written() {
        for (text, stand) in [
            ("---", Stand::Unset),
            (" :-- ", Stand::Left),
            (":-:", Stand::Center),
            ("--:", Stand::Right),
            ("-", Stand::Unset),
        ] {
            assert_eq!(Stand::read(text), stand);
            assert_eq!(Stand::read(&stand.write(3)), stand);
        }
    }
}

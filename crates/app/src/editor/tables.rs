//! A table taken apart and put together again: rows and columns come, go and change places, and the source stays neat.

use std::ops::Range;

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Doc, LineKind, Row, cells},
    order::order,
};
use gpui_kit::Context;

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

/// Where the words of a cell end in the lines that `Grid::write` has made: the number of the line, and the place in it.
pub(super) fn end_of_cell(written: &[String], row: usize, column: usize) -> (usize, usize) {
    let line = row + (row > 0) as usize;
    let cell = cells(&written[line], 0).get(column).cloned().unwrap_or(0..0);
    let text = &written[line][cell.clone()];
    (line, if text.trim().is_empty() { cell.start + 1 } else { cell.start + text.trim_end().len() })
}

impl Grid {
    /// A table of cells that come from elsewhere, all rows equally long.
    pub fn of(rows: &[Vec<String>]) -> Self {
        let rows: Vec<Vec<String>> =
            rows.iter().map(|row| row.iter().map(|cell| for_cell(cell.trim())).collect()).collect();
        Self { stands: vec![Stand::Unset; rows.first().map_or(0, Vec::len)], rows }
    }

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

    /// So many rows and columns at least.
    fn grow(&mut self, rows: usize, columns: usize) {
        if columns > self.columns() {
            self.stands.resize(columns, Stand::Unset);
            self.rows.iter_mut().for_each(|row| row.resize(columns, String::new()));
        }
        if rows > self.rows.len() {
            self.rows.resize(rows, vec![String::new(); self.stands.len()]);
        }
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
    /// The rows under the head by what stands in this column. `true`: the largest first.
    Sort(usize, bool),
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
        let rule = read(lines.clone().find(|n| is_rule(doc, *n))?);
        let mut stands: Vec<Stand> = rule.iter().map(|r| Stand::read(r)).collect();
        let mut rows: Vec<Vec<String>> = lines.filter(|n| !is_rule(doc, *n)).map(read).collect();
        // What stands in a row behind the last column is not shown, but somebody has written it: the table grows by it.
        let used = |row: &Vec<String>| row.iter().rposition(|cell| !cell.is_empty()).map_or(0, |last| last + 1);
        let columns = rows.iter().map(used).max().unwrap_or(0).max(stands.len());
        stands.resize(columns, Stand::Unset);
        rows.iter_mut().for_each(|row| row.resize(columns, String::new()));
        Some(Grid { rows, stands })
    }

    /// What is read in the cells of the table with these lines, without the marks of Markdown. The head is row 0.
    pub(super) fn table_words(&self, doc: &Doc, lines: Range<usize>) -> Vec<Vec<String>> {
        let row = |n: usize| {
            let (start, text) = (self.start_of(n), self.text_at(n));
            let inside = cells(&text, doc.line(n).prefix as usize);
            // In code a bar keeps its backslash.
            let words = |cell| doc.words(n, start, &text, cell).trim().replace("\\|", "|");
            inside.into_iter().map(words).collect()
        };
        lines.filter(|n| !is_rule(doc, *n)).map(row).collect()
    }

    /// The row and the column of a place in the table with these lines.
    fn place_in(&self, doc: &Doc, lines: &Range<usize>, at: usize) -> Option<(usize, usize)> {
        let line = self.rope().line_of(at);
        if !lines.contains(&line) || line == lines.start + 1 {
            return None;
        }
        let column = self.cells_of(doc, line).iter().rposition(|c| c.start <= at).unwrap_or(0);
        Some((line - lines.start - (line > lines.start) as usize, column))
    }

    /// Changes the table that has this line and writes it anew, with its columns under each other.
    pub(super) fn change_table(&mut self, line: usize, change: Change, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let Some(lines) = self.table_lines(&doc, line) else { return };
        let Some(mut grid) = self.grid(&doc, lines.clone()) else { return };
        let (rows, columns) = (grid.rows.len(), grid.columns());
        let mut place = self.place_in(&doc, &lines, self.selection.head);
        let (row, column) = place.unwrap_or((0, 0));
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
                place = Some((at, column));
            }
            Change::NewColumn(at) if at <= columns => {
                grid.rows.iter_mut().for_each(|row| row.insert(at, String::new()));
                grid.stands.insert(at, Stand::Unset);
                place = Some((row, at));
            }
            Change::DeleteRow(at) if at < rows => {
                grid.rows.remove(at);
                place = place.map(|_| (row - (row > at) as usize, column));
            }
            Change::DeleteColumn(at) if at < columns => {
                grid.rows.iter_mut().for_each(|row| drop(row.remove(at)));
                grid.stands.remove(at);
                place = place.map(|_| (row, column - (column > at) as usize));
            }
            Change::MoveRow(from, to) if from < rows && to < rows && from != to => {
                grid.move_row(from, to);
                place = place.map(|_| (follow(row, from, to), column));
            }
            Change::MoveColumn(from, to) if from < columns && to < columns && from != to => {
                grid.move_column(from, to);
                place = place.map(|_| (row, follow(column, from, to)));
            }
            Change::Sort(by, down) if by < columns => {
                let cell = |mut row: Vec<String>| if by < row.len() { row.swap_remove(by) } else { String::new() };
                let words = self.table_words(&doc, lines.clone()).into_iter().skip(1);
                let order = order(&words.map(cell).collect::<Vec<_>>(), down);
                if order.is_sorted() {
                    return;
                }
                let mut old: Vec<_> = grid.rows.drain(1..).collect();
                grid.rows.extend(order.iter().map(|n| std::mem::take(&mut old[*n])));
                // The caret goes with its row.
                let now = order.iter().position(|n| n + 1 == row).map_or(0, |at| at + 1);
                place = place.map(|_| (now, column));
            }
            _ => return,
        }
        self.write_table(&doc, lines, &grid, place, cx);
    }

    /// Puts rows of cells over those of the table with these lines, from the cell where the selection begins to the right and
    /// down. The table grows if it has to. False: there is no such cell.
    pub(super) fn fill_cells(
        &mut self,
        doc: &Doc,
        lines: Range<usize>,
        new: &[Vec<String>],
        cx: &mut Context<Self>,
    ) -> bool {
        let from = self.place_in(doc, &lines, self.selection.range().start);
        let (Some((row, column)), Some(mut grid)) = (from, self.grid(doc, lines.clone())) else { return false };
        let mut last = (row, column);
        for (down, cells) in new.iter().enumerate() {
            for (right, text) in cells.iter().enumerate() {
                let (row, column, text) = (row + down, column + right, for_cell(text.trim()));
                // Nothing needs no room of its own.
                if !text.is_empty() {
                    grid.grow(row + 1, column + 1);
                }
                if let Some(cell) = grid.rows.get_mut(row).and_then(|row| row.get_mut(column)) {
                    *cell = text;
                    last = (row, column);
                }
            }
        }
        self.write_table(doc, lines, &grid, Some(last), cx);
        true
    }

    /// Writes a table anew in place of the lines it had. The caret goes into the cell of this row and column; without one it
    /// stays where it is in the text.
    fn write_table(
        &mut self,
        doc: &Doc,
        lines: Range<usize>,
        grid: &Grid,
        place: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
        let prefix = doc.line(lines.start).prefix as usize;
        let start = self.start_of(lines.start) + prefix;
        let range = start..self.end_of(lines.end - 1);
        if grid.rows.is_empty() || grid.columns() == 0 {
            // Without its last row or column there is no table.
            return self.replace(range, "", Selection::caret(start), Doing::Other, cx);
        }
        let lead = doc.lead(lines.start, &self.text_at(lines.start));
        let written = grid.write();
        let new = written.join(&format!("\n{lead}"));
        let Selection { anchor, head } = self.selection;
        let after = match place.or(range.contains(&head).then_some((0, 0))) {
            Some((row, column)) => {
                let (line, end) = end_of_cell(&written, row.min(grid.rows.len() - 1), column.min(grid.columns() - 1));
                let before: usize = written[..line].iter().map(|l| l.len() + 1 + lead.len()).sum();
                Selection::caret(start + before + end)
            }
            None => {
                let follow = |at: usize| if at >= range.end { at - range.len() + new.len() } else { at.min(start) };
                Selection { anchor: follow(anchor), head: follow(head) }
            }
        };
        self.replace(range, &new, after, Doing::Other, cx);
        self.bring = None;
    }
}

/// `| --- | :-: |`
fn is_rule(doc: &Doc, line: usize) -> bool {
    matches!(doc.line(line).kind, LineKind::Table { row: Row::Rule, .. })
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
    fn a_table_grows_and_knows_its_cells() {
        let mut table = Grid::of(&[vec![" a ".into(), "b|c".into()], vec!["1\n2".into(), String::new()]]);
        assert_eq!(table.write(), ["| a       | b\\|c |", "| ------- | ---- |", "| 1<br/>2 |      |"]);
        table.grow(3, 3);
        assert_eq!((table.rows.len(), table.columns(), table.rows[2].len()), (3, 3, 3));
        let written = table.write();
        let before = |row, column| {
            let (line, end) = end_of_cell(&written, row, column);
            written[line][..end].to_string()
        };
        assert!(before(0, 0).ends_with(" a") && before(0, 1).ends_with("b\\|c"), "{written:?}");
        assert!(before(1, 0).ends_with("1<br/>2") && before(2, 2).ends_with("| "), "{written:?}");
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

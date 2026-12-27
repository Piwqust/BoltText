//! Text in columns: what a spreadsheet puts on the clipboard, and CSV.

/// The rows of cells of a table.
pub type Rows = Vec<Vec<String>>;

/// The cells of a text whose columns are parted by a sign. A cell in quotes may hold that sign, line breaks, and quotes
/// that are doubled.
pub fn rows(text: &str, sign: char) -> Rows {
    let mut rows = vec![Vec::new()];
    let mut rest = text.strip_suffix('\n').unwrap_or(text);
    loop {
        let (cell, after) = match quoted(rest, sign) {
            Some(found) => found,
            None => {
                let end = rest.find([sign, '\n']).unwrap_or(rest.len());
                (rest[..end].to_string(), &rest[end..])
            }
        };
        if let Some(row) = rows.last_mut() {
            row.push(cell);
        }
        let mut letters = after.chars();
        match letters.next() {
            None => return rows,
            Some('\n') => rows.push(Vec::new()),
            Some(_) => {}
        }
        rest = letters.as_str();
    }
}

/// The cell in quotes a text begins with, and what comes after it. Quotes that do not stand around a whole cell are
/// letters like any other.
fn quoted(text: &str, sign: char) -> Option<(String, &str)> {
    let mut rest = text.trim_start_matches(' ').strip_prefix('"')?;
    let mut cell = String::new();
    loop {
        let end = rest.find('"')?;
        cell.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix('"') {
            Some(more) => {
                cell.push('"');
                rest = more;
            }
            None => break,
        }
    }
    if !(rest.is_empty() || rest.starts_with([sign, '\n'])) {
        return None;
    }
    // A spreadsheet puts quotes only where they are needed. Others belong to the text of the cell.
    let needed = sign != '\t' || cell.contains([sign, '\n', '"']);
    needed.then_some((cell, rest))
}

/// The cells if this is a piece of a spreadsheet and nothing else: every row has tabs, and as many as the others. Code that
/// is moved in with tabs has nothing in its first column.
pub fn from_sheet(text: &str) -> Option<Rows> {
    let first = text.split('\n').next().unwrap_or_default();
    if !first.contains(['\t', '"']) {
        return None;
    }
    let rows = rows(text, '\t');
    let width = rows[0].len();
    let even = width > 1 && rows.iter().all(|row| row.len() == width);
    (even && rows.iter().any(|row| !row[0].trim().is_empty())).then_some(rows)
}

/// The cells of a text that is meant to be a table: parted by tabs, semicolons or commas, whichever makes the rows equal.
/// Empty lines do not count, and short rows are filled up.
pub fn split(text: &str) -> Option<Rows> {
    let read = |sign: char| {
        let mut rows = rows(text, sign);
        rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
        let parted = rows.iter().filter(|row| row.len() > 1).count();
        let even = rows.windows(2).all(|pair| pair[0].len() == pair[1].len());
        (parted > 0).then_some((even, parted, rows))
    };
    let mut found: Vec<_> = ['\t', ';', ','].into_iter().filter_map(read).collect();
    // The first of the best ones: a comma may stand inside of a number.
    found.sort_by_key(|(even, parted, _)| std::cmp::Reverse((*even, *parted)));
    let mut rows = found.into_iter().next()?.2;
    let width = rows.iter().map(Vec::len).max()?;
    rows.iter_mut().for_each(|row| row.resize(width, String::new()));
    Some(rows)
}

/// Takes away what is empty at the right and at the bottom: spreadsheets are generous there.
pub fn trim(rows: &mut Rows) {
    let used = |row: &Vec<String>| row.iter().rposition(|cell| !cell.trim().is_empty()).map_or(0, |last| last + 1);
    let width = rows.iter().map(used).max().unwrap_or(0);
    rows.truncate(rows.iter().rposition(|row| used(row) > 0).map_or(0, |last| last + 1));
    rows.iter_mut().for_each(|row| row.truncate(width));
}

/// As CSV, the way every program reads it.
pub fn csv(rows: &[Vec<String>]) -> String {
    let cell = |cell: &String| {
        let bare = !cell.contains([',', '"', '\n', '\r']) && cell.trim() == cell;
        if bare { cell.clone() } else { format!("\"{}\"", cell.replace('"', "\"\"")) }
    };
    rows.iter().map(|row| row.iter().map(cell).collect::<Vec<_>>().join(",") + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chance::chance;

    /// Cells with `|` between them, rows with `/`.
    fn shown(rows: Option<Rows>) -> String {
        let rows = rows.unwrap_or_default();
        rows.iter().map(|row| row.join("|")).collect::<Vec<_>>().join("/")
    }

    #[test]
    fn a_piece_of_a_spreadsheet() {
        let of = |text: &str| shown(from_sheet(text));
        assert_eq!(of("Имя\tЦена\nЧай\t1 200,50\n"), "Имя|Цена/Чай|1 200,50");
        assert_eq!(of("a\t\nb\t"), "a|/b|");
        assert_eq!(of("a\tb"), "a|b");
        // A cell with a line break or a tab stands in quotes, and its own quotes are doubled.
        assert_eq!(of("\"a\nb\"\tc\nd\t\"say \"\"x\"\"\"\n"), "a\nb|c/d|say \"x\"");
        // Quotes that are a part of the text.
        assert_eq!(of("\"a\"\tb\n\"c\" d\t5\"\n"), "\"a\"|b/\"c\" d|5\"");
        assert_eq!(of("\"open\ta\nb\tc"), "\"open|a/b|c");
    }

    #[test]
    fn other_texts_are_no_spreadsheet() {
        for text in [
            "",
            "\n",
            "word",
            "one, two\nthree, four",
            "a;b\nc;d",
            "\tif a:\n\t\tb",
            "\ta\n\tb",
            "a\tb\nc",
            "a\nb\tc",
            "a\tb\n\nc\td",
        ] {
            assert_eq!(from_sheet(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_sign_between_the_cells_is_found() {
        let of = |text: &str| shown(split(text));
        assert_eq!(of("name,price\nTea,5\n\nMilk,3\n"), "name|price/Tea|5/Milk|3");
        assert_eq!(of("имя;цена\nчай;1,5\nмолоко;0,9"), "имя|цена/чай|1,5/молоко|0,9");
        assert_eq!(of("a, \"b, c\"\nd, e"), "a|b, c/d| e");
        assert_eq!(of("a\tb,c\nd\te"), "a|b,c/d|e");
        // Rows of different lengths, if it cannot be helped.
        assert_eq!(of("a,b,c\nd\ne,f"), "a|b|c/d||/e|f|");
        assert_eq!(split("no sign\nat all"), None);
        assert_eq!(split(""), None);
    }

    #[test]
    fn nothing_empty_is_left_at_the_edges() {
        let mut rows = vec![vec!["a".to_string(), " ".into(), "".into()], vec!["".into(), "b".into(), "".into()]];
        rows.push(vec![String::new(); 3]);
        trim(&mut rows);
        assert_eq!(shown(Some(rows)), "a| /|b");
        let mut empty = vec![vec![String::new(); 2]; 2];
        trim(&mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn what_is_written_is_read_again() {
        const PIECES: [&str; 9] = ["a", "ж", ",", "\"", "\n", " ", ";", "\t", "5"];
        for seed in 1..2000 {
            let mut next = chance(seed);
            let (height, width) = (1 + next(4), 2 + next(3));
            let mut cell = || (0..next(5)).map(|_| PIECES[next(PIECES.len())]).collect::<String>();
            let table: Rows = (0..height).map(|_| (0..width).map(|_| cell()).collect()).collect();
            assert_eq!(rows(&csv(&table), ','), table, "seed {seed}");
        }
        assert_eq!(csv(&[vec!["a, b".into(), "c \"d\"".into(), "e".into()]]), "\"a, b\",\"c \"\"d\"\"\",e\n");
    }
}

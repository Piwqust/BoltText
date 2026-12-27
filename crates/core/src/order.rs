//! The order of the cells of a column: numbers by their size, dates by their day, everything else by letters.
//!
//! A cell alone does not always say what it is: `1,200` is twelve hundred in one column and a little more than one in
//! another. So the whole column is looked at first.

use std::cmp::Ordering;

/// Signs of money and of shares: they may stand at a number without changing what it is.
const SIGNS: &str = "$€£¥₽₴₸₹₩₺₾₼¢%‰°";

/// The numbers of the cells in their new order. Cells that are alike keep the order they had, and empty ones come last
/// whichever way it goes. `down`: the largest first.
pub fn order(cells: &[String], down: bool) -> Vec<usize> {
    let keys = keys(cells);
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by(|a, b| match (&keys[*a], &keys[*b]) {
        (Some(a), Some(b)) if down => b.compare(a),
        (Some(a), Some(b)) => a.compare(b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    });
    order
}

/// What a cell is put in order by. In a column with several kinds they follow each other like this.
#[derive(PartialEq, Debug)]
enum Key {
    Number(f64),
    /// Year, month, day, hour, minute, second.
    Date([u32; 6]),
    /// The second one tells `ё` from `е` where nothing else does.
    Text(Vec<Part>, String),
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Part {
    Number(u64),
    Letters(String),
}

impl Key {
    fn compare(&self, other: &Self) -> Ordering {
        let kind = |key: &Self| match key {
            Self::Number(_) => 0,
            Self::Date(_) => 1,
            Self::Text(..) => 2,
        };
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Date(a), Self::Date(b)) => a.cmp(b),
            (Self::Text(a, whole), Self::Text(b, other)) => a.cmp(b).then_with(|| whole.cmp(other)),
            _ => kind(self).cmp(&kind(other)),
        }
    }
}

/// `None` for an empty cell, or one with nothing but a dash in it.
fn keys(cells: &[String]) -> Vec<Option<Key>> {
    let written: Vec<Option<Written>> = cells.iter().map(|cell| Written::read(cell)).collect();
    // `5 kg` is a number as long as everything in the column is in kilograms.
    let mut units = written.iter().flatten().filter(|w| !w.unit.is_empty()).map(|w| &w.unit);
    let unit = units.next().filter(|first| units.all(|unit| unit == *first));
    let numbers = written.iter().flatten();
    let comma = numbers.clone().any(|w| w.value == Value::Comma) && !numbers.clone().any(|w| w.value == Value::Point);
    let key = |(cell, written): (&String, &Option<Written>)| {
        let cell = cell.trim();
        if cell.chars().all(|c| matches!(c, '-' | '–' | '—')) {
            return None;
        }
        if let Some(date) = date(cell) {
            return Some(Key::Date(date));
        }
        let number = written.as_ref().filter(|w| w.unit.is_empty() || Some(&w.unit) == unit);
        Some(match number.and_then(|w| w.number(comma)) {
            Some(number) => Key::Number(number),
            None => text(cell),
        })
    };
    cells.iter().zip(&written).map(key).collect()
}

fn text(cell: &str) -> Key {
    let whole = cell.to_lowercase();
    let even = whole.replace('ё', "е");
    let mut parts = Vec::new();
    let mut rest = even.as_str();
    // "2" comes before "10" inside of a text too.
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
        let (part, tail) = rest.split_at(end);
        parts.push(match part.parse() {
            Ok(number) if digits => Part::Number(number),
            _ => Part::Letters(part.to_string()),
        });
        rest = tail;
    }
    Key::Text(parts, whole)
}

/// `2026-12-25` or `25.12.2026`, maybe with `14:30` behind it.
fn date(cell: &str) -> Option<[u32; 6]> {
    let (day, time) = cell.split_once([' ', 'T']).unwrap_or((cell, ""));
    let number = |part: &str, most: usize| {
        let good = (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        good.then(|| part.parse::<u32>().ok()).flatten()
    };
    let three = |sign: char| {
        let mut parts = day.split(sign);
        let parts = (parts.next()?, parts.next()?, parts.next()?, parts.next());
        parts.3.is_none().then_some([parts.0, parts.1, parts.2])
    };
    let [year, month, day] = three('-').or_else(|| three('.').map(|[day, month, year]| [year, month, day]))?;
    if year.len() != 4 {
        return None;
    }
    let (year, month, day) = (number(year, 4)?, number(month, 2)?, number(day, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut date = [year, month, day, 0, 0, 0];
    if !time.trim().is_empty() {
        let parts: Vec<&str> = time.trim().split(':').collect();
        if !(2..=3).contains(&parts.len()) {
            return None;
        }
        for (place, part) in date[3..].iter_mut().zip(parts) {
            *place = number(part, 2)?;
        }
    }
    Some(date)
}

/// How sure one can be of what the point or the comma in a number is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Value {
    /// There is none, or it does not matter.
    Whole,
    /// A comma stands before the fraction: `1,5`.
    Comma,
    /// A point does, or commas part the thousands: `1.5`, `1,200,300`.
    Point,
    /// `1,200`
    EitherComma,
    /// `1.200`
    EitherPoint,
}

/// A number as it stands in a cell.
#[derive(Debug)]
struct Written {
    /// The digits before the last point or comma and behind it. Without either everything stands in the first.
    whole: String,
    rest: String,
    minus: bool,
    value: Value,
    /// What is measured, if it is written: `kg`. In small letters.
    unit: String,
}

fn is_space(letter: char) -> bool {
    matches!(letter, ' ' | '\u{A0}' | '\u{202F}' | '\u{2009}')
}

impl Written {
    fn read(cell: &str) -> Option<Self> {
        let mut text = cell.trim();
        let mut minus = false;
        // `-$5` and `$-5`.
        while let Some(first) = text.chars().next().filter(|c| !c.is_ascii_digit()) {
            match first {
                '-' | '−' | '–' if !minus => minus = true,
                '+' if !minus => {}
                '.' | ',' => break,
                _ if SIGNS.contains(first) || is_space(first) => {}
                _ => return None,
            }
            text = &text[first.len_utf8()..];
        }
        let inside = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '\'' | '’') || is_space(c);
        let end = text.find(|c| !inside(c)).unwrap_or(text.len());
        // A point at the end belongs to what follows: `5 р.`, `1.`
        let number = text[..end].trim_end_matches(|c: char| !c.is_ascii_digit());
        let after = text[number.len()..].trim_matches(|c: char| is_space(c) || SIGNS.contains(c));
        if number.is_empty() || after.contains(|c: char| c.is_ascii_digit()) || after.chars().count() > 12 {
            return None;
        }
        let (whole, rest, value) = Self::parts(number)?;
        Some(Self { whole, rest, minus, value, unit: after.to_lowercase() })
    }

    /// The digits before and behind the last point or comma.
    fn parts(number: &str) -> Option<(String, String, Value)> {
        let (points, commas) = (number.matches('.').count(), number.matches(',').count());
        // The last one stands before the fraction, unless there are several of its kind.
        let last = number.rfind(['.', ',']);
        let fraction = last.filter(|at| if number.as_bytes()[*at] == b',' { commas == 1 } else { points == 1 });
        let (head, tail) = match fraction {
            Some(at) => (&number[..at], &number[at + 1..]),
            None => (number, ""),
        };
        if !tail.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let groups: Vec<&str> = head.split(|c: char| !c.is_ascii_digit()).collect();
        let parted = groups.len() > 1;
        // Thousands stand in threes, or it is a telephone and no number.
        if parted && (!(1..=3).contains(&groups[0].len()) || groups[1..].iter().any(|g| g.len() != 3)) {
            return None;
        }
        // One comma with three digits behind it may part thousands as well.
        let either = !parted && tail.len() == 3 && (1..=3).contains(&head.len()) && !head.starts_with('0');
        let value = match fraction.map(|at| number.as_bytes()[at]) {
            Some(b',') if either => Value::EitherComma,
            Some(b'.') if either => Value::EitherPoint,
            Some(b',') => Value::Comma,
            Some(_) => Value::Point,
            None if commas > 1 => Value::Point,
            None if points > 1 => Value::Comma,
            None => Value::Whole,
        };
        Some((groups.concat(), tail.to_string(), value))
    }

    /// `comma`: in this column a comma stands before the fraction.
    fn number(&self, comma: bool) -> Option<f64> {
        let thousands = matches!((self.value, comma), (Value::EitherComma, false) | (Value::EitherPoint, true));
        let point = if thousands { "" } else { "." };
        let number: f64 = format!("0{}{point}{}", self.whole, self.rest).parse().ok()?;
        // There is no zero below zero here.
        Some(if self.minus && number != 0.0 { -number } else { number })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chance::chance;

    fn sorted(cells: &[&str], down: bool) -> Vec<String> {
        let cells: Vec<String> = cells.iter().map(|c| c.to_string()).collect();
        order(&cells, down).into_iter().map(|n| cells[n].clone()).collect()
    }

    /// They stand in the right order here; however they are mixed, it comes out again.
    fn check(right: &[&str]) {
        for seed in 1..30 {
            let mut next = chance(seed);
            let mut mixed = right.to_vec();
            (1..mixed.len()).rev().for_each(|n| mixed.swap(n, next(n + 1)));
            assert_eq!(sorted(&mixed, false), right, "from {mixed:?}");
        }
        let empty = right.iter().filter(|c| c.is_empty()).count();
        let mut down = right[..right.len() - empty].to_vec();
        down.reverse();
        down.extend(std::iter::repeat_n("", empty));
        assert_eq!(sorted(right, true), down);
    }

    #[test]
    fn numbers_are_compared_as_numbers() {
        check(&["-10", "-3", "0", "2", "10", "100", ""]);
        check(&["−7", "3 %", "12%", "100%"]);
        check(&["900 ₽", "1 200,50 ₽", "1\u{A0}200,75 ₽", "12\u{202F}000 ₽", ""]);
        check(&["$-5", "$900", "$1,200.5", "$1,200,300"]);
        check(&["1.200,50 €", "1.300,00 €", "12.000 €"]);
        check(&[".5", "0.75", "1.125", "1.2", "3"]);
        check(&["9 кг", "10 кг", "1 000 КГ"]);
    }

    #[test]
    fn the_column_says_what_a_comma_is() {
        // Thousands, as long as nothing speaks against it.
        check(&["900", "1,200", "2,500"]);
        check(&["0,125", "0,9", "1,200", "3"]);
        check(&["1,200", "1,5", "900"]);
        check(&["2.5", "900", "1,200"]);
        check(&["2,5", "900", "1.200"]);
    }

    #[test]
    fn dates_are_compared_as_dates() {
        check(&["31.12.2025", "01.02.2026", "3.02.2026", "25.12.2026", ""]);
        check(&["2025-12-31", "2026-02-01", "2026-12-25"]);
        check(&["2025-12-31", "01.02.2026", "2026-02-01 9:30", "01.02.2026 14:05"]);
        assert_eq!(date("2026-13-01"), None);
        assert_eq!(date("1.2.3"), None);
        assert_eq!(date("2026-12-25 и позже"), None);
    }

    #[test]
    fn the_rest_goes_by_letters() {
        check(&["ёж", "Ежевика", "ель", "жук"]);
        check(&["все", "всё", "Вся"]);
        check(&["apple", "Banana", "cherry", "Анна", "борис"]);
        check(&["Глава 2", "глава 10", "Глава 10а"]);
        check(&["1.2.9", "1.2.10", "192.168.0.1"]);
        check(&["+7 900 123-45-67", "+7 901 000-00-00"]);
        check(&["9:05", "12:30"]);
        // In one column: numbers, dates, words, nothing.
        check(&["5", "01.02.2026", "нет", ""]);
    }

    #[test]
    fn what_is_alike_stays_as_it_was() {
        assert_eq!(sorted(&["б", "А", "а", "", "A", "—"], false), ["A", "А", "а", "б", "", "—"]);
        assert_eq!(sorted(&["а", "—", "А", "б"], true), ["б", "а", "А", "—"]);
        assert_eq!(sorted(&["1,0", "1", "1,00"], true), ["1,0", "1", "1,00"]);
        assert!(sorted(&[], true).is_empty());
    }

    #[test]
    fn anything_can_be_put_in_order() {
        const PIECES: [&str; 16] =
            ["1", "23", ",", ".", " ", "-", "—", "$", "₽", "ё", "Ж", "2026-01-02", "999", "\u{A0}", ":", "日"];
        for seed in 1..3000 {
            let mut next = chance(seed);
            let cells: Vec<String> =
                (0..next(12)).map(|_| (0..next(6)).map(|_| PIECES[next(PIECES.len())]).collect()).collect();
            // Sorting would panic if two cells were each before the other.
            let mut all = order(&cells, seed % 2 == 0);
            all.sort_unstable();
            assert!(all.into_iter().eq(0..cells.len()));
        }
    }
}

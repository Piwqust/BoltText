//! Dates without a library: reading them, cutting them down to a month or a day, and writing them.

pub const DAY: f64 = 86_400_000.0;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_RU: [&str; 12] = ["янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
const LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const LONG_RU: [&str; 12] = [
    "январь",
    "февраль",
    "март",
    "апрель",
    "май",
    "июнь",
    "июль",
    "август",
    "сентябрь",
    "октябрь",
    "ноябрь",
    "декабрь",
];
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DAYS_RU: [&str; 7] = ["вс", "пн", "вт", "ср", "чт", "пт", "сб"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Moment {
    pub year: i64,
    /// From one, like the day.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// From Sunday.
    pub weekday: usize,
}

impl Moment {
    pub fn of(ms: f64) -> Self {
        // As far as JavaScript goes.
        let ms = ms.clamp(-8.64e15, 8.64e15);
        let days = (ms / DAY).floor() as i64;
        let rest = (ms - days as f64 * DAY) / 1000.0;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        Self {
            year: yoe + era * 400 + (month <= 2) as i64,
            month: month as u32,
            day: (doy - (153 * mp + 2) / 5 + 1) as u32,
            hour: (rest / 3600.0) as u32,
            minute: (rest / 60.0) as u32 % 60,
            second: rest as u32 % 60,
            weekday: (days + 4).rem_euclid(7) as usize,
        }
    }
}

/// Milliseconds since 1970 at midnight of a day. Months beyond twelve run into the next year.
pub fn midnight(year: i64, month: i64, day: i64) -> f64 {
    // A little further than `Moment` goes: whoever counts on from there has to get past the end.
    let year = year.saturating_add((month - 1).div_euclid(12)).clamp(-300_000, 300_000);
    let month = (month - 1).rem_euclid(12) + 1;
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as f64 * DAY
}

/// `2024-03-05`, `2024-03-05T10:20:30Z`, `2024/3/5`, `05.03.2024`, `2024-03`, `2024`, `10:30`, `Mar 5 2024`.
pub fn read(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || text.len() > 40 {
        return None;
    }
    let (mut numbers, mut month, mut clock) = (Vec::new(), None, Vec::new());
    let mut zone = 0.0;
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if bytes[at].is_ascii_digit() {
            while at < bytes.len() && bytes[at].is_ascii_digit() {
                at += 1;
            }
            let digits = &text[start..at];
            let value: i64 = digits.parse().ok()?;
            let sign = start.checked_sub(1).map(|before| bytes[before]);
            let timed = bytes.get(at) == Some(&b':') || sign == Some(b':');
            if !clock.is_empty() && matches!(sign, Some(b'+' | b'-')) {
                // `+03:00` or `+0300`
                let minutes: String = text[at..].chars().filter(char::is_ascii_digit).collect();
                let (hours, minutes) =
                    if digits.len() == 4 { (value / 100, value % 100) } else { (value, minutes.parse().unwrap_or(0)) };
                let way = if sign == Some(b'-') { -1.0 } else { 1.0 };
                zone = way * (hours as f64 * 60.0 + minutes as f64) * 60_000.0;
                break;
            } else if timed {
                clock.push(value);
            } else if sign != Some(b'.') || clock.is_empty() {
                numbers.push((value, digits.len()));
            }
        } else if bytes[at].is_ascii_alphabetic() {
            while at < bytes.len() && bytes[at].is_ascii_alphabetic() {
                at += 1;
            }
            let word = &text[start..at];
            let known = |name: &str| word.get(..3).is_some_and(|short| short.eq_ignore_ascii_case(name));
            if let Some(found) = MONTHS.iter().position(|name| known(name)) {
                month = Some(found as i64 + 1);
            } else if !DAYS.iter().any(|name| known(name)) && !matches!(word, "T" | "Z" | "GMT" | "UTC") {
                return None;
            }
        } else if bytes[at].is_ascii() {
            at += 1;
        } else {
            return None;
        }
    }
    let numbers: Vec<(i64, usize)> = numbers;
    let (year, month, day) = match (numbers.as_slice(), month) {
        ([], None) if !clock.is_empty() => (1970, 1, 1),
        ([(year, 4..)], None) => (*year, 1, 1),
        ([(year, 4..), (month, _)], None) => (*year, *month, 1),
        ([(year, 4..), (month, _), (day, _), ..], None) => (*year, *month, *day),
        ([(day, _), (month, _), (year, 4..), ..], None) if text.contains('.') => (*year, *month, *day),
        ([(month, _), (day, _), (year, 4..), ..], None) => (*year, *month, *day),
        ([(year, 4..)], Some(month)) => (*year, month, 1),
        ([(day, 1 | 2), (year, 4..), ..] | [(year, 4..), (day, 1 | 2), ..], Some(month)) => (*year, month, *day),
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let of = |at: usize| clock.get(at).copied().unwrap_or(0) as f64;
    Some(midnight(year, month, day) + of(0) * 3_600_000.0 + of(1) * 60_000.0 + of(2) * 1000.0 - zone)
}

/// The part of a date a `timeUnit` keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Year,
    YearQuarter,
    YearMonth,
    YearMonthDate,
    YearMonthDateHours,
    Quarter,
    Month,
    Date,
    Day,
    Hours,
}

impl Unit {
    pub fn of(word: &str) -> Option<Self> {
        Some(match word.trim_start_matches("utc") {
            "year" => Self::Year,
            "yearquarter" => Self::YearQuarter,
            "yearmonth" => Self::YearMonth,
            "yearmonthdate" | "yeardayofyear" => Self::YearMonthDate,
            "yearmonthdatehours" => Self::YearMonthDateHours,
            "quarter" => Self::Quarter,
            "month" => Self::Month,
            "date" => Self::Date,
            "day" => Self::Day,
            "hours" => Self::Hours,
            _ => return None,
        })
    }

    /// From when to when it goes, if it has a place in time and does not come back every year.
    pub fn span(self, ms: f64) -> Option<(f64, f64)> {
        let now = Moment::of(ms);
        let (year, month, day) = (now.year, now.month as i64, now.day as i64);
        Some(match self {
            Self::Year => (midnight(year, 1, 1), midnight(year + 1, 1, 1)),
            Self::YearQuarter => {
                let first = (month - 1) / 3 * 3 + 1;
                (midnight(year, first, 1), midnight(year, first + 3, 1))
            }
            Self::YearMonth => (midnight(year, month, 1), midnight(year, month + 1, 1)),
            Self::YearMonthDate => (midnight(year, month, day), midnight(year, month, day) + DAY),
            Self::YearMonthDateHours => {
                let hour = (ms / 3_600_000.0).floor() * 3_600_000.0;
                (hour, hour + 3_600_000.0)
            }
            _ => return None,
        })
    }

    /// The name of what comes back, and its place among the others.
    pub fn name(self, ms: f64, russian: bool) -> (usize, String) {
        let now = Moment::of(ms);
        match self {
            Self::Quarter => {
                let quarter = (now.month as usize - 1) / 3;
                (quarter, if russian { format!("{} кв.", quarter + 1) } else { format!("Q{}", quarter + 1) })
            }
            Self::Month => {
                let month = now.month as usize - 1;
                (month, if russian { MONTHS_RU } else { MONTHS }[month].to_string())
            }
            Self::Date => (now.day as usize, now.day.to_string()),
            // The week begins with Monday where Russian is spoken.
            Self::Day if russian => ((now.weekday + 6) % 7, DAYS_RU[now.weekday].to_string()),
            Self::Day => (now.weekday, DAYS[now.weekday].to_string()),
            Self::Hours => (now.hour as usize, format!("{:02}:00", now.hour)),
            Self::Year => (0, write(ms, "%Y", russian)),
            Self::YearQuarter => (0, format!("{} {}", now.year, Self::Quarter.name(ms, russian).1)),
            Self::YearMonth => (0, write(ms, "%b %Y", russian)),
            Self::YearMonthDate => (0, write(ms, "%d.%m.%Y", russian)),
            Self::YearMonthDateHours => (0, write(ms, "%d.%m.%Y %H:%M", russian)),
        }
    }
}

/// With the signs of `strftime`, as far as d3 has them.
pub fn write(ms: f64, format: &str, russian: bool) -> String {
    let now = Moment::of(ms);
    let month = now.month as usize - 1;
    let mut out = String::new();
    let mut letters = format.chars();
    while let Some(letter) = letters.next() {
        if letter != '%' {
            out.push(letter);
            continue;
        }
        let mut sign = letters.next();
        let bare = sign == Some('-');
        if matches!(sign, Some('-' | '_' | '0')) {
            sign = letters.next();
        }
        let two = |value: u32| if bare { value.to_string() } else { format!("{value:02}") };
        match sign {
            Some('Y') => out.push_str(&now.year.to_string()),
            Some('y') => out.push_str(&format!("{:02}", now.year.rem_euclid(100))),
            Some('m') => out.push_str(&two(now.month)),
            Some('d') => out.push_str(&two(now.day)),
            Some('e') => out.push_str(&now.day.to_string()),
            Some('H') => out.push_str(&two(now.hour)),
            Some('I') => out.push_str(&two((now.hour + 11) % 12 + 1)),
            Some('p') => out.push_str(if now.hour < 12 { "AM" } else { "PM" }),
            Some('M') => out.push_str(&two(now.minute)),
            Some('S') => out.push_str(&two(now.second)),
            Some('b') => out.push_str(if russian { MONTHS_RU } else { MONTHS }[month]),
            Some('B') => out.push_str(if russian { LONG_RU } else { LONG }[month]),
            Some('a' | 'A') => out.push_str(if russian { DAYS_RU } else { DAYS }[now.weekday]),
            Some('q') => out.push_str(&(month / 3 + 1).to_string()),
            Some('%') => out.push('%'),
            _ => {}
        }
    }
    out
}

/// Good places for marks between two moments, about `count` of them, and how to write them.
pub fn ticks(from: f64, to: f64, count: usize, russian: bool) -> Vec<(f64, String)> {
    let (from, to) = (from.clamp(-8.64e15, 8.64e15), to.clamp(-8.64e15, 8.64e15));
    let span = to - from;
    if !span.is_finite() || span <= 0.0 {
        return vec![(from, write(from, "%d.%m.%Y", russian))];
    }
    let rough = span / count.max(1) as f64;
    const MINUTE: f64 = 60_000.0;
    const HOUR: f64 = 60.0 * MINUTE;
    let steps = [
        1000.0,
        5000.0,
        15_000.0,
        30_000.0,
        MINUTE,
        5.0 * MINUTE,
        15.0 * MINUTE,
        30.0 * MINUTE,
        HOUR,
        3.0 * HOUR,
        6.0 * HOUR,
        12.0 * HOUR,
        DAY,
        2.0 * DAY,
        7.0 * DAY,
    ];
    let mut out = Vec::new();
    if rough <= 10.0 * DAY {
        let step = steps.into_iter().find(|step| *step >= rough).unwrap_or(7.0 * DAY);
        // Weeks begin on Monday.
        let shift = if step == 7.0 * DAY { 4.0 * DAY } else { 0.0 };
        let mut at = ((from - shift) / step).ceil() * step + shift;
        while at <= to && out.len() < 200 {
            let now = Moment::of(at);
            let format = if step >= DAY || now.hour == 0 && now.minute == 0 && now.second == 0 {
                "%-d %b"
            } else if step >= MINUTE {
                "%H:%M"
            } else {
                "%H:%M:%S"
            };
            out.push((at, write(at, format, russian)));
            at += step;
        }
        return out;
    }
    let months = [1, 3, 6].into_iter().find(|months| *months as f64 * 40.0 * DAY >= rough);
    let first = Moment::of(from);
    match months {
        Some(step) => {
            let mut month = (first.month as i64 - 1) / step * step + 1;
            while out.len() < 200 {
                let at = midnight(first.year, month, 1);
                if at > to {
                    break;
                }
                if at >= from {
                    let format = if Moment::of(at).month == 1 { "%Y" } else { "%b" };
                    out.push((at, write(at, format, russian)));
                }
                month += step;
            }
        }
        None => {
            let years = rough / (365.25 * DAY);
            let size = 10f64.powf(years.log10().floor()).max(1.0);
            let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|part| part * size).find(|step| *step >= years * 0.99);
            let step = step.unwrap_or(10.0 * size) as i64;
            let mut year = first.year.div_euclid(step) * step;
            while out.len() < 200 {
                let at = midnight(year, 1, 1);
                if at > to {
                    break;
                }
                if at >= from {
                    out.push((at, year.to_string()));
                }
                year += step;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_there_and_back() {
        for (text, back) in [
            ("2024-02-29", "2024-02-29 00:00:00"),
            ("2024-02-29T13:45:10Z", "2024-02-29 13:45:10"),
            ("2024-02-29T13:45:10.123", "2024-02-29 13:45:10"),
            ("2024-02-29T13:45:00+03:00", "2024-02-29 10:45:00"),
            ("2024/3/5", "2024-03-05 00:00:00"),
            ("05.03.2024", "2024-03-05 00:00:00"),
            ("3/5/2024", "2024-03-05 00:00:00"),
            ("2024-03", "2024-03-01 00:00:00"),
            ("1969", "1969-01-01 00:00:00"),
            ("Mar 5 2024", "2024-03-05 00:00:00"),
            ("5 March 2024 10:30", "2024-03-05 10:30:00"),
        ] {
            assert_eq!(write(read(text).expect(text), "%Y-%m-%d %H:%M:%S", false), back, "{text}");
        }
        for text in ["", "abc", "2024-13-01", "завтра", "12", "99999999999999999999"] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!(Moment::of(0.0).weekday, 4);
    }

    #[test]
    fn marks_in_time() {
        let of = |a: &str, b: &str| -> Vec<String> {
            ticks(read(a).unwrap(), read(b).unwrap(), 6, true).into_iter().map(|tick| tick.1).collect()
        };
        assert_eq!(of("2024-01-01", "2024-06-30"), ["2024", "фев", "мар", "апр", "май", "июн"]);
        assert_eq!(of("2000-01-01", "2020-01-01"), ["2000", "2005", "2010", "2015", "2020"]);
        assert!(ticks(-1e300, 1e300, 6, false).len() <= 200);
        // The last years there are, where a mark may not stand still.
        assert!(ticks(7e15, 8.6e15, 6, false).len() <= 200);
        assert!(ticks(-8.6e15, -7e15, 6, false).len() <= 200);
        assert!(read("10:30+9223372036854775807").is_some_and(f64::is_finite));
    }
}

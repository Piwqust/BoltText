//! What a channel shows: a field of the data, cut into bins or months, counted or summed, and what is said of its scale
//! and its axis.

use serde_json::{Map, Value};

use super::time::{self, Unit};
use crate::Mistake;

/// The channels that are drawn, by their place in lists.
pub const X: usize = 0;
pub const Y: usize = 1;
pub const X2: usize = 2;
pub const Y2: usize = 3;
pub const COLOUR: usize = 4;
pub const SIZE: usize = 5;
pub const THETA: usize = 6;
pub const TEXT: usize = 7;
/// Beside each other within one step.
pub const OFFSET: usize = 8;
pub const DETAIL: usize = 9;
pub const CHANNELS: usize = 10;

pub type Row = Map<String, Value>;

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Val {
    #[default]
    None,
    Num(f64),
    Time(f64),
    Name(String),
    /// A bin, or a month.
    Span(f64, f64),
}

impl Val {
    pub fn middle(&self) -> Option<f64> {
        match self {
            Self::Num(value) | Self::Time(value) => Some(*value),
            Self::Span(from, to) => Some((from + to) / 2.0),
            _ => None,
        }
    }

    /// Something that is the same for the same values.
    pub fn key(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Num(value) | Self::Time(value) => format!("{value}"),
            Self::Name(name) => name.clone(),
            Self::Span(from, to) => format!("{from}..{to}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Quantity,
    Name,
    Rank,
    Time,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agg {
    Count,
    Distinct,
    Sum,
    Mean,
    Median,
    Min,
    Max,
}

impl Agg {
    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "count" | "valid" => Self::Count,
            "distinct" => Self::Distinct,
            "sum" => Self::Sum,
            "mean" | "average" => Self::Mean,
            "median" => Self::Median,
            "min" => Self::Min,
            "max" => Self::Max,
            _ => return None,
        })
    }

    fn title(self, field: &str, russian: bool) -> String {
        let word = match (self, russian) {
            (Self::Count, true) => return "Количество".into(),
            (Self::Count, false) => return "Count of Records".into(),
            (Self::Distinct, true) => "Разных",
            (Self::Distinct, false) => "Distinct",
            (Self::Sum, true) => "Сумма",
            (Self::Sum, false) => "Sum of",
            (Self::Mean, true) => "Среднее",
            (Self::Mean, false) => "Mean of",
            (Self::Median, true) => "Медиана",
            (Self::Median, false) => "Median of",
            (Self::Min, true) => "Минимум",
            (Self::Min, false) => "Min of",
            (Self::Max, true) => "Максимум",
            (Self::Max, false) => "Max of",
        };
        if russian { format!("{word}: {field}") } else { format!("{word} {field}") }
    }

    pub fn work(self, values: &[Val]) -> f64 {
        if self == Self::Distinct {
            let mut keys: Vec<String> = values.iter().map(Val::key).collect();
            keys.sort();
            keys.dedup();
            return keys.len() as f64;
        }
        let mut numbers: Vec<f64> = values.iter().filter_map(Val::middle).filter(|value| value.is_finite()).collect();
        let sum = numbers.iter().sum::<f64>();
        match self {
            Self::Count | Self::Distinct => values.len() as f64,
            Self::Sum => sum,
            Self::Mean => sum / numbers.len() as f64,
            Self::Min => numbers.into_iter().fold(f64::NAN, f64::min),
            Self::Max => numbers.into_iter().fold(f64::NAN, f64::max),
            Self::Median => {
                numbers.sort_by(f64::total_cmp);
                match numbers.len() {
                    0 => f64::NAN,
                    long if long % 2 == 1 => numbers[long / 2],
                    long => (numbers[long / 2 - 1] + numbers[long / 2]) / 2.0,
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Curve {
    Linear,
    Log,
    Root,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stack {
    Zero,
    Share,
    Centre,
    Off,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Sort {
    Up,
    Down,
    /// As the data has it.
    Data,
    List(Vec<String>),
    /// By what another channel shows, down or up.
    Channel(usize, bool),
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: Option<String>,
    pub kind: Kind,
    pub agg: Option<Agg>,
    pub bin: Option<Bin>,
    pub unit: Option<Unit>,
    /// The same for every row: a colour or a number that is meant as it is, or a place on the scale.
    pub value: Option<Value>,
    pub datum: Option<Value>,
    pub title: Option<String>,
    /// Whether an axis or a legend is drawn.
    pub shown: bool,
    pub grid: Option<bool>,
    pub format: Option<String>,
    pub angle: Option<f32>,
    pub ticks: Option<usize>,
    pub curve: Curve,
    pub zero: Option<bool>,
    pub nice: bool,
    pub reverse: bool,
    pub domain: Option<Vec<Value>>,
    pub range: Option<Vec<Value>>,
    pub sort: Sort,
    pub stack: Option<Stack>,
    /// The names in their order, when only their places in time tell it.
    pub order: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bin {
    most: f64,
    step: Option<f64>,
    start: f64,
    stop: f64,
}

/// A word of the language that is not drawn here.
fn unknown(what: &str, word: &str) -> Mistake {
    Mistake::new(&format!("{what} {word} is not supported"), &format!("{word} не поддерживается"))
}

impl Field {
    pub fn read(from: &Value, channel: usize) -> Result<Self, Mistake> {
        let Some(from) = from.as_object() else {
            return Err(Mistake::new(
                "a channel has to be an object with a field",
                "канал — это объект в скобках с полем field",
            ));
        };
        let word = |key: &str| from.get(key).and_then(Value::as_str);
        let inside = |key: &str, name: &str| from.get(key).and_then(|part| part.get(name));
        let guide = if matches!(channel, X | Y) { "axis" } else { "legend" };
        let agg = match from.get("aggregate") {
            None | Some(Value::Null) => None,
            Some(Value::String(word)) => {
                Some(Agg::of(word).ok_or_else(|| unknown("the aggregate", word))?)
            }
            Some(_) => return Err(Mistake::new(
                    "only aggregates with a simple name are supported",
                    "aggregate умеет только простые имена: count, sum, mean и другие",
                )),
        };
        let bin = match from.get("bin") {
            Some(Value::Bool(true)) => Some((None, None)),
            Some(Value::Object(bin)) => {
                Some((bin.get("maxbins").and_then(Value::as_f64), bin.get("step").and_then(Value::as_f64)))
            }
            _ => None,
        };
        let bin = bin.map(|(most, step)| Bin {
            most: most.unwrap_or(10.0).clamp(1.0, 500.0),
            step: step.filter(|step| *step > 0.0),
            start: 0.0,
            stop: 0.0,
        });
        let unit = match word("timeUnit").or_else(|| inside("timeUnit", "unit").and_then(Value::as_str)) {
            None => None,
            Some(word) => {
                Some(Unit::of(word).ok_or_else(|| unknown("the time unit", word))?)
            }
        };
        let kind = match word("type") {
            Some("quantitative" | "Q") => Kind::Quantity,
            Some("temporal" | "T") => Kind::Time,
            Some("ordinal" | "O") => Kind::Rank,
            Some("nominal" | "N") => Kind::Name,
            Some(word) => return Err(unknown("the type", word)),
            None if agg.is_some() || bin.is_some() => Kind::Quantity,
            None if unit.is_some() => Kind::Time,
            None if from.get("datum").is_some_and(Value::is_number) => Kind::Quantity,
            None if from.get("sort").is_some_and(Value::is_array) => Kind::Rank,
            None if matches!(channel, X2 | Y2 | SIZE | THETA) => Kind::Quantity,
            None => Kind::Name,
        };
        let sort = match from.get("sort") {
            Some(Value::Null) => Sort::Data,
            Some(Value::Array(list)) => Sort::List(list.iter().map(name).collect()),
            Some(Value::String(word)) => match word.as_str() {
                "descending" => Sort::Down,
                "x" | "y" | "color" | "size" | "-x" | "-y" | "-color" | "-size" => {
                    let down = word.starts_with('-');
                    let by = match word.trim_start_matches('-') {
                        "x" => X,
                        "y" => Y,
                        "color" => COLOUR,
                        _ => SIZE,
                    };
                    Sort::Channel(by, down)
                }
                _ => Sort::Up,
            },
            Some(Value::Object(by)) => {
                let down = by.get("order").and_then(Value::as_str) == Some("descending");
                let by = match by.get("encoding").and_then(Value::as_str) {
                    Some("x") => Some(X),
                    Some("y") => Some(Y),
                    Some("color") => Some(COLOUR),
                    // By a field: as a rule it is the one the other axis shows.
                    _ if channel == X => Some(Y),
                    _ if channel == Y => Some(X),
                    _ => None,
                };
                by.map_or(Sort::Up, |by| Sort::Channel(by, down))
            }
            _ => Sort::Up,
        };
        let stack = match from.get("stack") {
            Some(Value::Null | Value::Bool(false)) => Some(Stack::Off),
            Some(Value::String(word)) if word == "normalize" => Some(Stack::Share),
            Some(Value::String(word)) if word == "center" => Some(Stack::Centre),
            Some(_) => Some(Stack::Zero),
            None => None,
        };
        let curve = match inside("scale", "type").and_then(Value::as_str) {
            Some("log" | "symlog") => Curve::Log,
            Some("sqrt" | "pow") => Curve::Root,
            _ => Curve::Linear,
        };
        let title = |value: &Value| match value {
            Value::Null => Some(String::new()),
            Value::String(text) => Some(text.clone()),
            Value::Array(lines) => Some(lines.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
            _ => None,
        };
        let own = inside(guide, "title").or_else(|| inside("header", "title")).or_else(|| from.get("title"));
        let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned();
        let flag = |value: Option<&Value>| value.and_then(Value::as_bool);
        Ok(Self {
            name: word("field").map(str::to_string),
            kind,
            agg,
            bin,
            unit,
            value: from.get("value").cloned(),
            datum: from.get("datum").cloned(),
            title: own.and_then(title),
            shown: !matches!(from.get(guide), Some(Value::Null)),
            grid: flag(inside(guide, "grid")),
            format: word("format").or_else(|| inside(guide, "format").and_then(Value::as_str)).map(str::to_string),
            angle: inside(guide, "labelAngle").and_then(Value::as_f64).map(|angle| angle as f32),
            ticks: inside(guide, "tickCount").and_then(Value::as_u64).map(|count| count.clamp(1, 60) as usize),
            curve,
            zero: flag(inside("scale", "zero")),
            nice: flag(inside("scale", "nice")).unwrap_or(true),
            reverse: flag(inside("scale", "reverse")).unwrap_or(false),
            domain: list(inside("scale", "domain")),
            range: list(inside("scale", "range")),
            sort,
            stack,
            order: Vec::new(),
        })
    }

    /// Whether every value has its own step on the scale.
    pub fn is_names(&self) -> bool {
        matches!(self.kind, Kind::Name | Kind::Rank)
    }

    /// Whether it shows something of the data, and not the same everywhere.
    pub fn varies(&self) -> bool {
        self.name.is_some() || self.agg.is_some()
    }

    pub fn heading(&self, russian: bool) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        let name = self.name.as_deref().unwrap_or_default();
        match self.agg {
            Some(agg) => agg.title(name, russian),
            None if self.bin.is_some() && !russian => format!("{name} (binned)"),
            None => name.to_string(),
        }
    }

    /// Looks through all rows once, for the bins and for the order of names that stand for dates.
    pub fn prepare(&mut self, rows: &[Row], russian: bool) {
        if let Some(bin) = &mut self.bin {
            let numbers = rows.iter().filter_map(|row| number(raw(row, self.name.as_deref()?)?));
            let (least, most) = numbers.fold((f64::MAX, f64::MIN), |(a, b), value| (a.min(value), b.max(value)));
            if least <= most {
                bin.prepare(least, most);
            }
        }
        if let (Some(unit), true) = (self.unit, self.is_names()) {
            let dates = rows.iter().filter_map(|row| date(raw(row, self.name.as_deref()?)?));
            let mut names: Vec<(usize, i64, String)> = dates
                .map(|ms| {
                    let (place, name) = unit.name(ms, russian);
                    (place, unit.span(ms).map_or(0, |span| span.0 as i64), name)
                })
                .collect();
            names.sort();
            names.dedup();
            self.order = names.into_iter().map(|name| name.2).collect();
        } else if self.kind == Kind::Time && self.unit.is_some_and(|unit| unit.span(0.0).is_none()) {
            // Months without a year have no place in time.
            self.kind = Kind::Rank;
            self.prepare(rows, russian);
        }
    }

    /// What a row shows here, before anything is counted.
    pub fn of(&self, row: &Row, russian: bool) -> Val {
        if let Some(datum) = &self.datum {
            return self.typed(datum, russian);
        }
        let Some(value) = self.name.as_deref().and_then(|name| raw(row, name)) else { return Val::None };
        if let Some(bin) = &self.bin {
            return number(value).map_or(Val::None, |value| {
                let (from, to) = bin.of(value);
                if self.is_names() {
                    Val::Name(format!("{} – {}", plain(from), plain(to)))
                } else {
                    Val::Span(from, to)
                }
            });
        }
        if let Some(unit) = self.unit {
            return match date(value) {
                None => Val::None,
                Some(ms) if self.is_names() => Val::Name(unit.name(ms, russian).1),
                Some(ms) => unit.span(ms).map_or(Val::Time(ms), |(from, to)| Val::Span(from, to)),
            };
        }
        self.typed(value, russian)
    }

    fn typed(&self, value: &Value, _russian: bool) -> Val {
        match self.kind {
            Kind::Quantity => number(value).map_or(Val::None, Val::Num),
            Kind::Time => date(value).map_or(Val::None, Val::Time),
            _ => Val::Name(name(value)),
        }
    }
}

impl Bin {
    fn prepare(&mut self, least: f64, most: f64) {
        let span = if most > least { most - least } else { least.abs().max(1.0) };
        let step = self.step.unwrap_or_else(|| {
            let level = self.most.log10().ceil();
            // Never nothing: nothing times ten stays nothing.
            let mut step = 10f64.powf(span.log10().round() - level).max(f64::MIN_POSITIVE);
            while (span / step).ceil() > self.most {
                step *= 10.0;
            }
            for part in [5.0, 2.0] {
                if span / (step / part) <= self.most {
                    step /= part;
                }
            }
            step
        });
        // Not more bins than anybody could see.
        let step = step.max(span / 500.0);
        self.start = (least / step + 1e-9).floor() * step;
        self.stop = ((most / step - 1e-9).ceil() * step).max(self.start + step);
        self.step = Some(step);
    }

    fn of(&self, value: f64) -> (f64, f64) {
        let step = self.step.unwrap_or(1.0);
        let value = value.min(self.stop - step).max(self.start);
        let from = self.start + step * ((value - self.start) / step + 1e-9).floor();
        (from, from + step)
    }
}

/// `a`, or `b` inside of `a` for `a.b`.
fn raw<'a>(row: &'a Row, name: &str) -> Option<&'a Value> {
    if let Some(value) = row.get(name) {
        return Some(value).filter(|value| !value.is_null());
    }
    let mut parts = name.split(['.', '[', ']', '\'', '"']).filter(|part| !part.is_empty());
    let first = row.get(parts.next()?)?;
    let found = parts.try_fold(first, |value, part| match value {
        Value::Array(list) => list.get(part.parse::<usize>().ok()?),
        value => value.get(part),
    });
    found.filter(|value| !value.is_null())
}

pub fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        Value::Bool(on) => Some(*on as u8 as f64),
        _ => None,
    };
    number.filter(|number| number.is_finite() && number.abs() < 1e100)
}

fn date(value: &Value) -> Option<f64> {
    match value {
        // A year is meant, not a second after 1970.
        Value::Number(number) => {
            number.as_f64().map(|ms| if (1000.0..3000.0).contains(&ms) { time::midnight(ms as i64, 1, 1) } else { ms })
        }
        Value::String(text) => time::read(text),
        Value::Object(parts) => {
            let of = |key: &str, or: i64| parts.get(key).and_then(Value::as_i64).unwrap_or(or);
            Some(time::midnight(of("year", 2012), of("month", 1).clamp(1, 12), of("date", 1).clamp(1, 31)))
        }
        _ => None,
    }
    .filter(|ms| ms.is_finite() && ms.abs() < 8.64e15)
}

/// A value as a name.
pub fn name(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "—".into(),
        Value::Number(number) => number.as_f64().map_or_else(|| number.to_string(), plain),
        other => other.to_string(),
    }
}

/// A number as short as it can be written.
pub fn plain(value: f64) -> String {
    if value.abs() >= 1e15 || value != 0.0 && value.abs() < 1e-6 {
        return format!("{value:e}");
    }
    let rounded = (value * 1e6).round() / 1e6;
    if rounded == 0.0 { "0".into() } else { format!("{rounded}") }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn counting() {
        let values: Vec<Val> = [3.0, 1.0, 2.0, 2.0].map(Val::Num).to_vec();
        let of = |agg: Agg| agg.work(&values);
        assert_eq!([of(Agg::Count), of(Agg::Sum), of(Agg::Mean), of(Agg::Median)], [4.0, 8.0, 2.0, 2.0]);
        assert_eq!([of(Agg::Min), of(Agg::Max), of(Agg::Distinct)], [1.0, 3.0, 3.0]);
        assert!(Agg::Mean.work(&[]).is_nan());
    }

    #[test]
    fn bins_are_round() {
        let mut bin = Bin { most: 10.0, step: None, start: 0.0, stop: 0.0 };
        bin.prepare(3.0, 97.0);
        assert_eq!((bin.start, bin.stop, bin.step), (0.0, 100.0, Some(10.0)));
        assert_eq!([bin.of(3.0), bin.of(10.0), bin.of(100.0)], [(0.0, 10.0), (10.0, 20.0), (90.0, 100.0)]);
        bin.step = None;
        bin.prepare(5.0, 5.0);
        assert!(bin.of(5.0).0 <= 5.0 && bin.of(5.0).1 >= 5.0);
        // The smallest number there is.
        bin.step = None;
        bin.prepare(0.0, 5e-324);
        assert!(bin.of(0.0).1 > 0.0);
    }

    #[test]
    fn fields_inside_fields() {
        let row = json!({ "a": { "b": [1, 2] }, "c.d": 3, "e": null });
        let row = row.as_object().unwrap();
        assert_eq!(raw(row, "a.b[1]"), Some(&json!(2)));
        assert_eq!(raw(row, "c.d"), Some(&json!(3)));
        assert_eq!(raw(row, "e"), None);
        assert_eq!(raw(row, "x.y"), None);
    }
}

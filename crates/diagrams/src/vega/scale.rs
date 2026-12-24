//! From values to places: scales with steps for names, and lines for numbers and dates.

use std::collections::HashMap;

use super::{
    field::{Curve, Val, plain},
    time,
};

#[derive(Clone, Debug)]
pub enum Scale {
    /// Names, one step each, and which step belongs to whom.
    Names {
        places: HashMap<String, usize>,
        count: usize,
        from: f32,
        to: f32,
    },
    Line {
        low: f64,
        high: f64,
        from: f32,
        to: f32,
        curve: Curve,
    },
}

/// Where each name stands among the others. One that comes twice stands where it came first.
pub fn places(names: &[String]) -> HashMap<String, usize> {
    let mut places = HashMap::with_capacity(names.len());
    for (at, name) in names.iter().enumerate() {
        places.entry(name.clone()).or_insert(at);
    }
    places
}

impl Scale {
    pub fn at(&self, value: &Val) -> Option<f32> {
        match self {
            Self::Names { places, .. } => {
                let Val::Name(name) = value else { return None };
                Some(self.first() + self.step() * *places.get(name)? as f32)
            }
            Self::Line { .. } => self.place(value.middle()?),
        }
    }

    fn first(&self) -> f32 {
        let (Self::Names { from, .. } | Self::Line { from, .. }) = self;
        from + self.step() / 2.0
    }

    /// From one name to the next. It has a sign: up is less.
    pub fn step(&self) -> f32 {
        match self {
            Self::Names { count, from, to, .. } => (to - from) / (*count).max(1) as f32,
            Self::Line { .. } => 0.0,
        }
    }

    pub fn place(&self, value: f64) -> Option<f32> {
        let Self::Line { low, high, from, to, curve, .. } = self else { return None };
        let (low, high, value) = (curve.bend(*low), curve.bend(*high), curve.bend(value));
        if !value.is_finite() || !low.is_finite() || !high.is_finite() {
            return None;
        }
        let share = if high == low { 0.5 } else { ((value - low) / (high - low)) as f32 };
        // Far out of the picture is as good as anywhere out of it.
        Some(from + share.clamp(-50.0, 50.0) * (to - from))
    }

    /// Where bars stand: at zero, or at the end that is nearest to it.
    pub fn ground(&self) -> Option<f32> {
        match self {
            Self::Line { curve: Curve::Log, low, .. } => self.place(*low),
            Self::Line { low, high, .. } => self.place(0f64.clamp(low.min(*high), high.max(*low))),
            Self::Names { .. } => None,
        }
    }
}

impl Curve {
    fn bend(self, value: f64) -> f64 {
        match self {
            Self::Linear => value,
            Self::Log if value > 0.0 => value.log10(),
            Self::Log => f64::NAN,
            Self::Root => value.abs().sqrt() * value.signum(),
        }
    }
}

/// The round step that cuts `span` into about `count` pieces.
pub fn round_step(span: f64, count: usize) -> f64 {
    let rough = span / count.max(1) as f64;
    if !rough.is_finite() || rough <= 0.0 {
        return 1.0;
    }
    let size = 10f64.powf(rough.log10().floor());
    let part = rough / size;
    size * if part >= 7.07 {
        10.0
    } else if part >= 3.16 {
        5.0
    } else if part >= 1.41 {
        2.0
    } else {
        1.0
    }
}

/// Widens two ends to round numbers.
pub fn nice(low: f64, high: f64, count: usize) -> (f64, f64) {
    let step = round_step(high - low, count);
    ((low / step + 1e-9).floor() * step, (high / step - 1e-9).ceil() * step)
}

/// Places for marks and what is written there.
pub fn ticks(low: f64, high: f64, curve: Curve, count: usize, format: Option<&str>) -> Vec<(f64, String)> {
    let (low, high) = (low.min(high), low.max(high));
    if curve == Curve::Log && low > 0.0 {
        let powers = (low.log10().floor() as i32)..=(high.log10().ceil() as i32);
        let parts: &[f64] = if high / low > 1000.0 { &[1.0] } else { &[1.0, 2.0, 5.0] };
        let all = powers.flat_map(|power| parts.iter().map(move |part| part * 10f64.powi(power)));
        let inside = all.filter(|value| *value >= low * 0.999 && *value <= high * 1.001);
        return inside.take(60).map(|value| (value, write(value, 0, format))).collect();
    }
    if high <= low {
        return vec![(low, write(low, 0, format))];
    }
    let step = round_step(high - low, count);
    let places = (-step.log10().floor()).clamp(0.0, 10.0) as usize;
    let (first, last) = ((low / step - 1e-6).ceil(), (high / step + 1e-6).floor());
    let count = (last - first).clamp(0.0, 100.0) as usize;
    (0..=count)
        .map(|at| (first + at as f64) * step)
        .map(|value| (if value.abs() < step / 1e6 { 0.0 } else { value }, places))
        .map(|(value, places)| (value, write(value, places, format)))
        .collect()
}

/// `places` after the point, thousands apart; or by the signs of d3: `,.2f`, `$,.0f`, `.1%`, `.2s`, `~s`, `d`.
pub fn write(value: f64, places: usize, format: Option<&str>) -> String {
    let Some(format) = format.filter(|format| !format.is_empty()) else {
        let text = if places == 0 { plain(value) } else { format!("{value:.places$}") };
        return minus(&if value.abs() >= 10_000.0 { grouped(&text, '\u{A0}') } else { text });
    };
    let kind = format.chars().last().unwrap_or('g');
    let own =
        format.split_once('.').map(|(_, after)| after.chars().take_while(char::is_ascii_digit).collect::<String>());
    let own = own.and_then(|digits| digits.parse::<usize>().ok()).map(|places| places.min(12));
    let short = format.contains('~');
    let trim = |text: String| {
        if short && text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
    };
    let mut text = match kind {
        '%' | 'p' => format!(
            "{}%",
            trim(format!("{:.*}", own.unwrap_or(if kind == '%' && !short { 0 } else { 2 }), value * 100.0))
        ),
        'f' | 'F' => trim(format!("{value:.*}", own.unwrap_or(places.max(if short { 6 } else { 0 })))),
        'd' => format!("{value:.0}"),
        'e' => format!("{value:e}"),
        's' => {
            let sizes = [(1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ")];
            let (size, letter) = sizes.into_iter().find(|(size, _)| value.abs() >= *size).unwrap_or((1.0, ""));
            let part = value / size;
            let whole = part.abs().log10().floor().max(0.0) as usize + 1;
            let after = own.unwrap_or(if short { 6 } else { 3 }).saturating_sub(whole);
            format!("{}{letter}", trim(format!("{part:.after$}")))
        }
        _ => own.map_or_else(
            || plain(value),
            |digits| {
                let whole = value.abs().max(1e-12).log10().floor().max(0.0) as usize + 1;
                plain(format!("{value:.*}", digits.saturating_sub(whole)).parse().unwrap_or(value))
            },
        ),
    };
    if format.contains(',') {
        text = grouped(&text, ',');
    }
    if format.contains('$') {
        text = match text.strip_prefix('-') {
            Some(text) => format!("-${text}"),
            None => format!("${text}"),
        };
    }
    if format.starts_with('+') && value > 0.0 {
        text.insert(0, '+');
    }
    minus(&text)
}

fn minus(text: &str) -> String {
    text.strip_prefix('-').map_or_else(|| text.to_string(), |rest| format!("\u{2212}{rest}"))
}

fn grouped(text: &str, mark: char) -> String {
    let start = text.find(|letter: char| letter.is_ascii_digit()).unwrap_or(0);
    let long = text[start..].bytes().take_while(u8::is_ascii_digit).count();
    let mut out = text[..start].to_string();
    for (at, digit) in text[start..start + long].chars().enumerate() {
        if at > 0 && (long - at).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(digit);
    }
    out + &text[start + long..]
}

/// A value for a label in the drawing or in a legend.
pub fn label(value: &Val, format: Option<&str>, russian: bool) -> String {
    match value {
        Val::None => String::new(),
        Val::Name(name) => name.clone(),
        Val::Time(ms) => time::write(*ms, format.unwrap_or("%d.%m.%Y"), russian),
        Val::Span(from, to) => format!("{} – {}", write(*from, 0, format), write(*to, 0, format)),
        // Sums of tenths end in nines.
        Val::Num(value) => write((value * 1e4).round() / 1e4, 0, format),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_marks() {
        let of = |low, high, count| {
            ticks(low, high, Curve::Linear, count, None).into_iter().map(|t| t.1).collect::<Vec<_>>()
        };
        assert_eq!(of(0.0, 100.0, 5), ["0", "20", "40", "60", "80", "100"]);
        assert_eq!(of(0.0, 0.5, 5), ["0.0", "0.1", "0.2", "0.3", "0.4", "0.5"]);
        assert_eq!(of(-1.0, 1.0, 4), ["−1.0", "−0.5", "0.0", "0.5", "1.0"]);
        assert_eq!(of(0.0, 20000.0, 2), ["0", "10\u{A0}000", "20\u{A0}000"]);
        assert_eq!(nice(3.0, 97.0, 5), (0.0, 100.0));
        assert_eq!(ticks(1.0, 1e5, Curve::Log, 5, None).len(), 6);
        assert!(ticks(-1e300, 1e300, Curve::Linear, 5, None).len() < 102);
    }

    #[test]
    fn formats() {
        for (value, format, text) in [
            (1234.5, ",.2f", "1,234.50"),
            (0.256, ".1%", "25.6%"),
            (0.25, "%", "25%"),
            (1234567.0, ".2s", "1.2M"),
            (1500.0, "~s", "1.5k"),
            (-1234.0, "$,.0f", "−$1,234"),
            (3.0, "d", "3"),
            (12.0, "+", "+12"),
        ] {
            assert_eq!(write(value, 0, Some(format)), text, "{format}");
        }
    }
}

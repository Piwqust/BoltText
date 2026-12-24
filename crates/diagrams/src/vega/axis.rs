//! The two axes: from where to where they go, how long they are, and what is written beside them.

use super::{
    field::{Agg, Curve, Field, Kind, OFFSET, Val, X, X2, Y, Y2, number},
    read::{Form, Layer, Room, Spec},
    scale::{Scale, nice, places, ticks},
    stack, time,
};
use crate::{
    svg::{Canvas, Shape, Tools, Type},
    text::Face,
};

const TEXT: f32 = 12.0;
/// Labels longer than this end in three dots.
const LONGEST: f32 = 260.0;

enum Domain {
    Names(Vec<String>),
    Line { low: f64, high: f64, time: bool, curve: Curve },
}

pub struct Axis {
    channel: usize,
    domain: Domain,
    pub long: f32,
    pub scale: Scale,
    title: String,
    shown: bool,
    grid: bool,
    labels: Labels,
    /// Whether the ends were given, so that something may lie outside.
    pub fixed: bool,
}

#[derive(Default)]
struct Labels {
    /// Where on the axis, from its beginning, and the lines there.
    all: Vec<(f32, Vec<String>)>,
    angle: f32,
    /// How far they reach away from the axis.
    deep: f32,
    /// How far the first and the last one go beyond its ends.
    before: f32,
    after: f32,
}

impl Axis {
    pub fn new(spec: &Spec, channel: usize, tools: &Tools) -> Self {
        let layers = &spec.layers;
        let fields: Vec<&Field> =
            layers.iter().filter_map(|layer| layer.field(channel)).filter(|field| field.value.is_none()).collect();
        let domain = domain(layers, channel, &fields);
        let mut title = Vec::new();
        for field in &fields {
            let heading = field.heading(spec.russian);
            if !heading.trim().is_empty() && !title.contains(&heading) {
                title.push(heading);
            }
        }
        let names = matches!(domain, Domain::Names(_));
        let shown = fields.iter().any(|field| field.shown);
        let grid = fields.iter().find_map(|field| field.grid).unwrap_or(!names && shown);
        let title = crate::text::lines(&title.join(", ")).join(" ");
        let long = long(spec, channel, &domain, tools);
        let reverse = fields.iter().any(|field| field.reverse);
        let scale = domain.scale(long, (channel == Y && !names) != reverse);
        let fixed = fields.iter().any(|field| field.domain.is_some());
        let mut axis = Self { channel, domain, long, scale, title, shown, grid, labels: Labels::default(), fixed };
        if shown {
            axis.labels = axis.label(&fields, spec.russian, &tools.face);
        }
        axis
    }

    /// Moves the axis to its place in the drawing.
    pub fn begin_at(&mut self, start: f32) {
        let (Scale::Names { from, to, .. } | Scale::Line { from, to, .. }) = &mut self.scale;
        *from += start;
        *to += start;
    }

    fn label(&self, fields: &[&Field], russian: bool, face: &Face) -> Labels {
        let format = fields.iter().find_map(|field| field.format.as_deref());
        let angle = fields.iter().find_map(|field| field.angle);
        let count = fields.iter().find_map(|field| field.ticks);
        let flat = self.channel == X;
        let mut labels = Labels::default();
        match &self.domain {
            Domain::Names(names) => {
                let step = self.scale.step().abs();
                let room = step - 6.0;
                let mut lines: Vec<Vec<String>> = names.iter().map(|name| vec![shorten(name, format, face)]).collect();
                if flat && angle.is_none_or(|angle| angle == 0.0) && !fits(&lines, room, face) {
                    let broken: Vec<_> = lines.iter().map(|line| face.wrap(&line[0], TEXT, false, room)).collect();
                    // Words are not cut for it.
                    let whole = lines.iter().flat_map(|line| line[0].split_whitespace());
                    if whole.map(|word| face.width(word, TEXT, false)).all(|wide| wide <= room)
                        && broken.iter().all(|lines| lines.len() <= 3)
                    {
                        lines = broken;
                    } else {
                        labels.angle = -45.0;
                    }
                }
                if flat && let Some(angle) = angle.filter(|angle| *angle != 0.0) {
                    let angle = angle.rem_euclid(360.0);
                    labels.angle = if (180.0..360.0).contains(&angle) { angle - 360.0 } else { angle - 180.0 };
                    labels.angle = labels.angle.clamp(-90.0, -20.0);
                }
                // As many as there is room for.
                let near = if labels.angle == 0.0 && flat { 1 } else { (15.0 / step).ceil().max(1.0) as usize };
                let all = lines.into_iter().enumerate().filter(|(at, _)| at % near == 0);
                labels.all = all.map(|(at, lines)| (step * (at as f32 + 0.5), lines)).collect();
            }
            Domain::Line { low, high, time: true, .. } => {
                let count = count.unwrap_or((self.long / if flat { 70.0 } else { 40.0 }) as usize).max(2);
                let all = time::ticks(*low, *high, count, russian).into_iter();
                labels.all = all
                    .filter_map(|(ms, text)| {
                        let text = format.map_or(text, |format| time::write(ms, format, russian));
                        Some((self.scale.place(ms)?, vec![text]))
                    })
                    .collect();
            }
            Domain::Line { low, high, curve, .. } => {
                let count = count.unwrap_or((self.long / if flat { 64.0 } else { 42.0 }) as usize).max(2);
                // There is no half of a record.
                let whole = fields.iter().all(|field| matches!(field.agg, Some(Agg::Count | Agg::Distinct)));
                let count = if whole { count.min((high - low).abs().max(1.0) as usize) } else { count };
                let all = ticks(*low, *high, *curve, count, format).into_iter();
                labels.all = all.filter_map(|(value, text)| Some((self.scale.place(value)?, vec![text]))).collect();
            }
        }
        let wide = |lines: &Vec<String>| face.widest(lines, TEXT, false);
        if !flat {
            labels.deep = labels.all.iter().map(|(_, lines)| wide(lines)).fold(0.0, f32::max);
            return labels;
        }
        if labels.angle != 0.0 {
            let (sin, cos) = labels.angle.to_radians().sin_cos();
            labels.deep = labels.all.iter().map(|(_, lines)| wide(lines) * -sin + 8.0 * cos).fold(0.0, f32::max) + 2.0;
            labels.before = labels.all.iter().map(|(at, lines)| wide(lines) * cos + 4.0 - at).fold(0.0, f32::max);
            return labels;
        }
        if !matches!(self.domain, Domain::Names(_)) {
            // None over the other.
            labels.all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut end = f32::MIN;
            labels.all.retain(|(at, lines)| {
                let half = wide(lines) / 2.0;
                let free = at - half > end + 4.0;
                if free {
                    end = at + half;
                }
                free
            });
        }
        let most = labels.all.iter().map(|(_, lines)| lines.len()).max().unwrap_or(1);
        labels.deep = most as f32 * 15.0;
        labels.before = labels.all.iter().map(|(at, lines)| wide(lines) / 2.0 - at).fold(0.0, f32::max);
        labels.after = labels.all.iter().map(|(at, lines)| at + wide(lines) / 2.0 - self.long).fold(0.0, f32::max);
        labels
    }

    /// The room beside the chart for what is written there.
    pub fn deep(&self) -> f32 {
        let labels = if self.shown && self.labels.deep > 0.0 { self.labels.deep + 10.0 } else { 0.0 };
        labels + if self.has_title() { 20.0 } else { 0.0 }
    }

    pub fn over(&self) -> (f32, f32) {
        (self.labels.before, self.labels.after)
    }

    fn has_title(&self) -> bool {
        self.shown && !self.title.is_empty()
    }

    /// Lines behind the data. The other axis lies from `from` to `to`.
    pub fn grid(&self, canvas: &mut Canvas, start: f32, from: f32, to: f32, tools: &Tools) {
        if !self.grid {
            return;
        }
        for (at, _) in &self.labels.all {
            let (at, line) = (start + at, Shape::line(tools.paint.grid));
            if self.channel == X { canvas.line(at, from, at, to, line) } else { canvas.line(from, at, to, at, line) }
        }
    }

    /// Labels and title beside the edge at `edge`.
    pub fn draw(&self, canvas: &mut Canvas, start: f32, edge: f32, tools: &Tools) {
        let paint = &tools.paint;
        if !self.shown {
            return;
        }
        let set = Type::new(TEXT, paint.soft);
        let title = Type::new(TEXT, paint.ink).middle();
        let middle = start + self.long / 2.0;
        if self.channel == Y {
            for (at, lines) in &self.labels.all {
                canvas.block(edge - 8.0, start + at, lines, set.end());
            }
            canvas.text_up(edge - self.deep() + 9.0, middle, &self.title, title);
            return;
        }
        for (at, lines) in &self.labels.all {
            if self.labels.angle == 0.0 {
                for (n, line) in lines.iter().enumerate() {
                    canvas.text(start + at, edge + 17.0 + n as f32 * 15.0, line, set.middle());
                }
            } else {
                canvas.turned(start + at + 4.0, edge + 13.0, self.labels.angle, &lines[0], set.end());
            }
        }
        canvas.text(middle, edge + self.deep(), &self.title, title);
    }

    pub fn is_names(&self) -> bool {
        matches!(self.domain, Domain::Names(_))
    }
}

fn fits(lines: &[Vec<String>], room: f32, face: &Face) -> bool {
    lines.iter().all(|line| face.widest(line, TEXT, false) <= room)
}

fn shorten(name: &str, format: Option<&str>, face: &Face) -> String {
    let name = match name.parse::<f64>() {
        Ok(value) if format.is_some() => super::scale::write(value, 0, format),
        _ => crate::text::lines(name).join(" "),
    };
    if face.width(&name, TEXT, false) <= LONGEST {
        return name;
    }
    let mut short = String::new();
    for letter in name.chars() {
        if face.width(&short, TEXT, false) > LONGEST - 12.0 {
            break;
        }
        short.push(letter);
    }
    short + "…"
}

fn long(spec: &Spec, channel: usize, domain: &Domain, tools: &Tools) -> f32 {
    let room = if channel == X { spec.width } else { spec.height };
    let Domain::Names(names) = domain else {
        return match room {
            Room::Wide(wide) => wide,
            _ if channel == X => 460.0,
            _ => 260.0,
        };
    };
    let count = names.len().max(1) as f32;
    let beside = spec.layers.iter().any(|layer| layer.field(OFFSET).is_some());
    let beside = if beside { stack::names(&spec.layers, OFFSET).len() as f32 } else { 0.0 };
    match room {
        Room::Wide(wide) => wide,
        Room::Step(step) => (step * count).min(8000.0),
        Room::Free if channel == X => {
            let widest = names.iter().map(|name| tools.face.width(name, TEXT, false)).fold(0.0, f32::max);
            let least = if beside > 0.0 { beside * 16.0 + 14.0 } else { 28.0 };
            let step = (widest + 12.0).clamp(least, least.max(84.0));
            // Few bars stay apart, many get narrow.
            let step = step.min((680.0 / count).max(least.min(18.0)));
            (step * count).clamp(120.0, 8000.0)
        }
        Room::Free => ((beside * 16.0 + 12.0).max(28.0) * count).min(8000.0),
    }
}

fn domain(layers: &[Layer], channel: usize, fields: &[&Field]) -> Domain {
    if fields.iter().any(|field| field.is_names()) {
        return Domain::Names(stack::names(layers, channel));
    }
    let time = fields.iter().any(|field| field.kind == Kind::Time);
    let curve = fields.iter().map(|field| field.curve).find(|curve| *curve != Curve::Linear).unwrap_or(Curve::Linear);
    let other = if channel == X { X2 } else { Y2 };
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    let mut take = |value: f64| {
        if value.is_finite() && (curve != Curve::Log || value > 0.0) {
            (low, high) = (low.min(value), high.max(value));
        }
    };
    for layer in layers {
        let along = if layer.lying() { X } else { Y };
        for point in &layer.points {
            for channel in [channel, other] {
                match &point.vals[channel] {
                    Val::Span(from, to) => {
                        take(*from);
                        take(*to);
                    }
                    Val::Num(value) | Val::Time(value) if point.stack.is_none() || channel != along => take(*value),
                    _ => {}
                }
            }
            if let Some((from, to)) = point.stack
                && channel == along
            {
                take(from);
                take(to);
            }
        }
    }
    let given: Option<Vec<f64>> = fields.iter().find_map(|field| field.domain.as_ref()).map(|ends| {
        let read = |end: &serde_json::Value| {
            if time { end.as_str().and_then(time::read).or(number(end)) } else { number(end) }
        };
        ends.iter().filter_map(read).collect()
    });
    if let Some([from, .., to]) = given.as_deref()
        && (curve != Curve::Log || *from > 0.0 && *to > 0.0)
        && from != to
    {
        return Domain::Line { low: *from, high: *to, time, curve };
    }
    if low > high {
        (low, high) = if curve == Curve::Log { (1.0, 10.0) } else { (0.0, 1.0) };
    }
    if time {
        if low == high {
            (low, high) = (low - time::DAY / 2.0, high + time::DAY / 2.0);
        } else if layers
            .iter()
            .any(|layer| layer.mark.form == Form::Bar && layer.field(channel).is_some_and(|f| f.unit.is_none()))
        {
            // Room for half a bar at both ends.
            let more =
                (high - low) / layers.iter().map(|layer| layer.points.len()).max().unwrap_or(1).max(2) as f64 / 1.6;
            (low, high) = (low - more, high + more);
        }
        return Domain::Line { low, high, time, curve };
    }
    if curve == Curve::Log {
        let round = |value: f64, up: bool| {
            let power = value.log10();
            10f64.powf(if up { (power - 1e-9).ceil() } else { (power + 1e-9).floor() })
        };
        let (low, high) = (round(low, false), round(high, true));
        return Domain::Line { low, high: if low == high { low * 10.0 } else { high }, time, curve };
    }
    let binned = fields.iter().any(|field| field.bin.is_some());
    let zero = fields.iter().find_map(|field| field.zero).unwrap_or(!binned);
    if zero {
        (low, high) = (low.min(0.0), high.max(0.0));
    }
    if low == high {
        (low, high) = if low == 0.0 { (0.0, 1.0) } else { (low - low.abs() / 2.0, high + high.abs() / 2.0) };
    }
    if !binned && fields.iter().all(|field| field.nice) {
        (low, high) = nice(low, high, 6);
    }
    Domain::Line { low, high, time, curve }
}

impl Domain {
    fn scale(&self, long: f32, turned: bool) -> Scale {
        let (from, to) = if turned { (long, 0.0) } else { (0.0, long) };
        match self {
            Self::Names(names) => Scale::Names { places: places(names), count: names.len(), from, to },
            Self::Line { low, high, curve, .. } => Scale::Line { low: *low, high: *high, from, to, curve: *curve },
        }
    }
}

impl Axis {
    /// To the length it has been given.
    pub fn shrink(&mut self) {
        self.scale = self.domain.scale(self.long, false);
        self.labels = Labels::default();
        self.shown = false;
        self.grid = false;
    }
}

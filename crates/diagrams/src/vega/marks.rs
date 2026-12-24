//! The marks themselves.

use std::{collections::HashMap, f32::consts::PI};

use super::{
    field::{COLOUR, DETAIL, Field, OFFSET, SIZE, TEXT, Val, X, X2, Y, Y2, name, number},
    plot::Colours,
    read::{Bend, Form, Layer, Point, Spec},
    scale::{Scale, label, places},
    stack,
};
use crate::{
    paint::{Rgb, on},
    svg::{Anchor, Canvas, Shape, Tools, Type, num},
};

pub struct Area {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// The greatest number that is shown as a size.
pub fn most(layers: &[Layer]) -> Option<f64> {
    let all = layers.iter().flat_map(|layer| &layer.points).filter_map(|point| point.vals[SIZE].middle());
    all.fold(None, |most: Option<f64>, value| Some(most.map_or(value, |most| most.max(value))))
        .filter(|most| *most > 0.0)
}

pub fn radius(value: f64, most: f64) -> f32 {
    2.0 + 13.0 * ((value / most).clamp(0.0, 1.0) as f32).sqrt()
}

/// From one edge to the other, sorted.
type Reach = (f32, f32);

#[allow(clippy::too_many_arguments)]
pub fn draw(
    canvas: &mut Canvas,
    spec: &Spec,
    at: usize,
    layer: &Layer,
    (x, y): (&Scale, &Scale),
    area: &Area,
    colours: &Colours,
    tools: &Tools,
) {
    let paint = &tools.paint;
    let mark = &layer.mark;
    let lying = layer.lying();
    let place = |point: &Point, channel: usize| {
        let scale = if matches!(channel, X | X2) { x } else { y };
        scale.at(&point.vals[channel])
    };
    let middle = ((area.left + area.right) / 2.0, (area.top + area.bottom) / 2.0);
    let opacity = |shape: Shape, or: f32| match mark.opacity.unwrap_or(or) {
        share if share < 1.0 => shape.opacity(share),
        _ => shape,
    };
    match mark.form {
        Form::Bar => {
            let (along, across) = if lying { (x, y) } else { (y, x) };
            let (value, other, beside) = if lying { (X, Y, X2) } else { (Y, X, Y2) };
            let groups = if layer.field(OFFSET).is_some() { stack::names(&spec.layers, OFFSET) } else { Vec::new() };
            let groups = (places(&groups), groups.len());
            let wide = bar_width(layer, across, other, area, lying);
            for point in &layer.points {
                let (from, to) = match (point.stack, &point.vals[value]) {
                    (Some((from, to)), _) => (along.place(from), along.place(to)),
                    (None, Val::Span(from, to)) => (along.place(*from), along.place(*to)),
                    (None, Val::None) => continue,
                    (None, value) => (place(point, beside).or(along.ground()), along.at(value)),
                };
                let (Some(from), Some(to)) = (from, to) else { continue };
                let reach = match &point.vals[other] {
                    Val::Span(a, b) => match (across.place(*a), across.place(*b)) {
                        (Some(a), Some(b)) => (a.min(b) + 0.75, a.max(b) - 0.75),
                        _ => continue,
                    },
                    Val::None if layer.field(other).is_some() => continue,
                    Val::None => {
                        let centre = if lying { middle.1 } else { middle.0 };
                        (centre - 13.0, centre + 13.0)
                    }
                    val => {
                        let Some(centre) = across.at(val) else { continue };
                        match (&point.vals[OFFSET], groups.1) {
                            (Val::Name(name), count) if count > 0 => {
                                let step = across.step().abs() * 0.84 / count as f32;
                                let place = groups.0.get(name).copied().unwrap_or(0) as f32;
                                let start = centre - step * count as f32 / 2.0 + place * step;
                                let gap = (step * 0.06).clamp(0.3, 1.5);
                                (start + gap, start + step - gap)
                            }
                            _ => (centre - wide / 2.0, centre + wide / 2.0),
                        }
                    }
                };
                let shape = opacity(Shape::fill(colours.of(layer, at, point)), 1.0);
                // Whatever lies on something else is parted from it by the page.
                let shape = if point.stack.is_some() { shape.stroke(paint.paper) } else { shape };
                let round = if point.stack.is_some() { 0.0 } else { 3.0 };
                bar(canvas, reach, (from, to), lying, round, shape);
            }
        }
        Form::Rect => {
            for point in &layer.points {
                let reach = |scale: &Scale, one: usize, two: usize, all: Reach| match &point.vals[one] {
                    Val::Span(a, b) => Some((scale.place(*a)?, scale.place(*b)?)),
                    Val::None if layer.field(one).is_none() => Some(all),
                    Val::Name(_) => {
                        let (centre, half) = (scale.at(&point.vals[one])?, scale.step().abs() / 2.0);
                        Some((centre - half, centre + half))
                    }
                    val => {
                        let a = scale.at(val)?;
                        let b = scale.at(&point.vals[two]).unwrap_or(a + 1.0);
                        Some((a, b))
                    }
                };
                let across = reach(x, X, X2, (area.left, area.right));
                let down = reach(y, Y, Y2, (area.top, area.bottom));
                let (Some(across), Some(down)) = (across, down) else { continue };
                let (left, right) = (across.0.min(across.1), across.0.max(across.1));
                let (top, bottom) = (down.0.min(down.1), down.0.max(down.1));
                let gap = if layer.field(X).is_some() && layer.field(Y).is_some() { 0.75 } else { 0.0 };
                let shape = opacity(Shape::fill(colours.of(layer, at, point)), 1.0);
                canvas.rect(left + gap, top + gap, right - left - 2.0 * gap, bottom - top - 2.0 * gap, 1.5, shape);
            }
        }
        Form::Line | Form::Area => {
            let (along, across) = if lying { (X, Y) } else { (Y, X) };
            let scale = if lying { x } else { y };
            for run in runs(layer) {
                let colour = colours.of(layer, at, run[0]);
                let mut points: Vec<(f32, f32, f32)> = Vec::new();
                for point in &run {
                    let Some(far) = place(point, across) else { continue };
                    let (low, high) = match point.stack {
                        Some((from, to)) => (scale.place(from), scale.place(to)),
                        None => {
                            let end = place(point, if lying { X2 } else { Y2 });
                            (end.or(scale.ground()), scale.at(&point.vals[along]))
                        }
                    };
                    if let (Some(low), Some(high)) = (low, high) {
                        points.push((far, low, high));
                    }
                }
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                let turn = |(far, value): (f32, f32)| if lying { (value, far) } else { (far, value) };
                let top: Vec<_> = points.iter().map(|point| turn((point.0, point.2))).collect();
                if top.is_empty() {
                    continue;
                }
                let filled = mark.form == Form::Area;
                let stacked = run.iter().any(|point| point.stack.is_some());
                if filled {
                    let low: Vec<_> = points.iter().rev().map(|point| turn((point.0, point.1))).collect();
                    // Backwards, a step before is a step after.
                    let back = match mark.bend {
                        Bend::StepBefore => Bend::StepAfter,
                        Bend::StepAfter => Bend::StepBefore,
                        bend => bend,
                    };
                    let path = curve(&top, mark.bend, "M", lying) + &curve(&low, back, "L", lying) + "Z";
                    let share = if stacked { 0.82 } else { 0.18 };
                    canvas.path(&path, opacity(Shape::fill(colour), share));
                }
                if !filled || !stacked || mark.line {
                    let line = Shape::line(colour).width(mark.width.unwrap_or(2.0));
                    let line = if mark.dash { Shape { dash: Some((6.0, 4.0)), ..line } } else { line };
                    let line = if filled || mark.opacity.is_none() { line } else { line.opacity(1.0) };
                    canvas.path(&curve(&top, mark.bend, "M", lying), line);
                }
                if mark.point || top.len() == 1 {
                    for (x, y) in top {
                        canvas.circle(x, y, 3.5, Shape::fill(colour).stroke(paint.paper).width(1.5));
                    }
                }
            }
        }
        Form::Point | Form::Circle | Form::Square => {
            let most = most(&spec.layers);
            for point in &layer.points {
                let (Some(x), Some(y)) = (
                    place(point, X).or(layer.field(X).is_none().then_some(middle.0)),
                    place(point, Y).or(layer.field(Y).is_none().then_some(middle.1)),
                ) else {
                    continue;
                };
                let colour = colours.of(layer, at, point);
                let fixed = layer.field(SIZE).and_then(|field| field.value.as_ref()).and_then(number);
                let size = match (point.vals[SIZE].middle(), most) {
                    (Some(value), Some(most)) => radius(value, most),
                    _ => fixed
                        .map(|size| size as f32)
                        .or(mark.size)
                        .map_or(4.0, |area| (area / PI).sqrt().clamp(0.8, 60.0)),
                };
                let hollow = mark.form == Form::Point && mark.filled != Some(true);
                let shape = if hollow {
                    Shape { stroke: Some(colour), ..opacity(Shape::fill(colour), 0.12) }.width(1.5)
                } else {
                    opacity(Shape::fill(colour), 0.8).stroke(paint.paper).width(0.8)
                };
                if mark.form == Form::Square {
                    let side = size * PI.sqrt();
                    canvas.rect(x - side / 2.0, y - side / 2.0, side, side, 1.0, shape);
                } else {
                    canvas.circle(x, y, size, shape);
                }
            }
        }
        Form::Rule => {
            for point in &layer.points {
                let (x1, y1) = (place(point, X), place(point, Y));
                if x1.is_none() && layer.field(X).is_some() || y1.is_none() && layer.field(Y).is_some() {
                    continue;
                }
                let line = Shape::line(colours.of(layer, at, point)).width(mark.width.unwrap_or(1.3));
                let line = if mark.dash { Shape { dash: Some((6.0, 4.0)), ..line } } else { line };
                let (left, right) = match x1 {
                    Some(x1) => (x1, place(point, X2).unwrap_or(x1)),
                    None => (area.left, area.right),
                };
                let (top, bottom) = match y1 {
                    // A line that has an end in x alone lies.
                    Some(y1) => (y1, place(point, Y2).unwrap_or(y1)),
                    None => (area.top, area.bottom),
                };
                canvas.line(left, top, right, bottom, line);
            }
        }
        Form::Tick => {
            for point in &layer.points {
                let (Some(cx), Some(cy)) = (
                    place(point, X).or(layer.field(X).is_none().then_some(middle.0)),
                    place(point, Y).or(layer.field(Y).is_none().then_some(middle.1)),
                ) else {
                    continue;
                };
                let other = if lying { y } else { x };
                let half = (other.step().abs() * 0.35).clamp(6.0, 14.0);
                let shape = opacity(Shape::fill(colours.of(layer, at, point)), 0.75);
                if lying {
                    canvas.rect(cx - 0.9, cy - half, 1.8, 2.0 * half, 0.0, shape);
                } else {
                    canvas.rect(cx - half, cy - 0.9, 2.0 * half, 1.8, 0.0, shape);
                }
            }
        }
        Form::Text => texts(canvas, spec, at, layer, (x, y), middle, colours, tools),
        Form::Arc => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn texts(
    canvas: &mut Canvas,
    spec: &Spec,
    at: usize,
    layer: &Layer,
    (x, y): (&Scale, &Scale),
    middle: (f32, f32),
    colours: &Colours,
    tools: &Tools,
) {
    let mark = &layer.mark;
    let field = layer.field(TEXT);
    let fixed = field.and_then(|field| field.value.as_ref()).map(name).or(mark.text.clone());
    let own = mark.colour.is_some() || layer.field(COLOUR).is_some();
    // Text in the cells of a map has to be read on them.
    let ground = spec.layers[..at].iter().rfind(|under| under.mark.form == Form::Rect && under.field(COLOUR).is_some());
    for (n, point) in layer.points.iter().enumerate() {
        let text = match (&fixed, field) {
            (Some(text), _) => text.clone(),
            (None, Some(field)) => label(&point.vals[TEXT], field.format.as_deref(), spec.russian),
            _ => continue,
        };
        let (Some(px), Some(py)) = (
            x.at(&point.vals[X]).or(layer.field(X).is_none().then_some(middle.0)),
            y.at(&point.vals[Y]).or(layer.field(Y).is_none().then_some(middle.1)),
        ) else {
            continue;
        };
        let cell = ground.and_then(|under| under.points.get(n).map(|point| colours.of(under, 0, point)));
        let colour: Rgb = match (own, cell) {
            (true, _) => colours.of(layer, at, point),
            (false, Some(cell)) => on(cell),
            _ => tools.paint.ink,
        };
        let mut set = Type::new(mark.font_size.unwrap_or(11.5), colour);
        set.bold = mark.bold;
        set.anchor = match mark.align.as_deref() {
            Some("left") => Anchor::Start,
            Some("right") => Anchor::End,
            _ => Anchor::Middle,
        };
        let down = match mark.baseline.as_deref() {
            Some("top") => set.size * 0.8,
            Some("bottom" | "alphabetic") => -2.0,
            _ => set.size * 0.35,
        };
        canvas.text(px + mark.dx, py + mark.dy + down, &text, set);
    }
}

/// How thick a bar is when it has no beginning and no end of its own.
fn bar_width(layer: &Layer, across: &Scale, channel: usize, area: &Area, lying: bool) -> f32 {
    let own = layer.mark.size.or_else(|| {
        let field: &Field = layer.field(SIZE)?;
        field.value.as_ref().and_then(number).map(|size| size.clamp(1.0, 400.0) as f32)
    });
    if let Some(own) = own {
        return own;
    }
    if matches!(across, Scale::Names { .. }) {
        return (across.step().abs() * 0.7).min(44.0).max(across.step().abs().min(1.0));
    }
    // As thick as the nearest neighbours let it be.
    let mut places: Vec<f32> = layer.points.iter().filter_map(|point| across.at(&point.vals[channel])).collect();
    places.sort_by(f32::total_cmp);
    let near = places.windows(2).map(|pair| pair[1] - pair[0]).filter(|gap| *gap > 0.5).fold(f32::MAX, f32::min);
    let whole = if lying { area.bottom - area.top } else { area.right - area.left };
    (near.min(whole / 4.0) * 0.7).clamp(1.0, 30.0)
}

/// A bar with a round end, and a flat one where it stands.
fn bar(canvas: &mut Canvas, (a, b): Reach, (from, to): (f32, f32), lying: bool, round: f32, shape: Shape) {
    let round = round.min((b - a) / 2.0).min((to - from).abs());
    if round <= 0.2 {
        let (low, high) = (from.min(to), from.max(to));
        return if lying {
            canvas.rect(low, a, high - low, b - a, 0.0, shape);
        } else {
            canvas.rect(a, low, b - a, high - low, 0.0, shape);
        };
    }
    let back = to - round * (to - from).signum();
    let (a, b, from, to, back, c, d) = (num(a), num(b), num(from), num(to), num(back), num(a + round), num(b - round));
    let path = if lying {
        format!("M{from} {a}H{back}Q{to} {a} {to} {c}V{d}Q{to} {b} {back} {b}H{from}Z")
    } else {
        format!("M{a} {from}V{back}Q{a} {to} {c} {to}H{d}Q{b} {to} {b} {back}V{from}Z")
    };
    canvas.path(&path, shape);
}

/// The points of each line: those that share colour and detail.
fn runs(layer: &Layer) -> Vec<Vec<&Point>> {
    let mut runs: Vec<Vec<&Point>> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for point in &layer.points {
        // A line in shades of a number is one line all the same.
        let colour = if let Val::Name(name) = &point.vals[COLOUR] { name.as_str() } else { "" };
        let key = format!("{colour}\n{}", point.vals[DETAIL].key());
        let place = *known.entry(key).or_insert(runs.len());
        if place == runs.len() {
            runs.push(Vec::new());
        }
        runs[place].push(point);
    }
    runs
}

fn curve(points: &[(f32, f32)], bend: Bend, start: &str, lying: bool) -> String {
    let at = |(x, y): (f32, f32)| format!("{} {}", num(x), num(y));
    let mut out = format!("{start}{}", at(points[0]));
    if bend == Bend::Smooth && points.len() > 2 {
        // Tangents that never go over the points: Fritsch and Carlson.
        let turn = |(x, y): (f32, f32)| if lying { (y, x) } else { (x, y) };
        let p: Vec<(f32, f32)> = points.iter().map(|point| turn(*point)).collect();
        let slope = |a: usize| {
            let wide = p[a + 1].0 - p[a].0;
            if wide.abs() < 1e-3 { 0.0 } else { (p[a + 1].1 - p[a].1) / wide }
        };
        let last = p.len() - 1;
        let tangent = |at: usize| match at {
            0 => slope(0),
            at if at == last => slope(last - 1),
            at => {
                let (a, b) = (slope(at - 1), slope(at));
                if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
            }
        };
        for n in 0..last {
            let third = (p[n + 1].0 - p[n].0) / 3.0;
            let one = turn((p[n].0 + third, p[n].1 + third * tangent(n)));
            let two = turn((p[n + 1].0 - third, p[n + 1].1 - third * tangent(n + 1)));
            out.push_str(&format!("C{} {} {}", at(one), at(two), at(points[n + 1])));
        }
        return out;
    }
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let corner = |along: f32| if lying { ((a.0, along), (b.0, along)) } else { ((along, a.1), (along, b.1)) };
        let corners = match bend {
            Bend::StepAfter => Some(corner(if lying { b.1 } else { b.0 })),
            Bend::StepBefore => Some(corner(if lying { a.1 } else { a.0 })),
            Bend::Step => Some(corner(if lying { (a.1 + b.1) / 2.0 } else { (a.0 + b.0) / 2.0 })),
            _ => None,
        };
        if let Some((one, two)) = corners {
            out.push_str(&format!("L{}L{}", at(one), at(two)));
        }
        out.push_str(&format!("L{}", at(b)));
    }
    out
}

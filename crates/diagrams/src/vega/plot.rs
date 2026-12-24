//! Puts a chart together: axes, marks and the legend beside them.

use std::collections::HashMap;

use super::{
    axis::Axis,
    field::{COLOUR, Field, SIZE, THETA, Val, X, Y},
    marks,
    read::{Form, Layer, Point, Spec},
    scale::{label, places, write},
    stack,
};
use crate::{
    Drawing, Mistake,
    paint::{self, Rgb, mix},
    pie,
    svg::{Canvas, Shape, Tools, Type, num},
};

const PAD: f32 = 14.0;

/// What colour stands for what.
pub struct Colours {
    pub names: Vec<String>,
    pub places: HashMap<String, usize>,
    list: Vec<Rgb>,
    /// From the least to the greatest number.
    span: Option<(f64, f64)>,
    ends: Vec<Rgb>,
    /// For each layer that has none of its own.
    plain: Vec<Rgb>,
}

impl Colours {
    fn new(layers: &[Layer], tools: &Tools) -> Self {
        let paint = &tools.paint;
        let fields = || layers.iter().filter_map(|layer| layer.field(COLOUR)).filter(|field| field.varies());
        let names = stack::names(layers, COLOUR);
        let own: Vec<Rgb> = fields()
            .find_map(|field| field.range.as_ref())
            .map(|range| range.iter().filter_map(|colour| paint::read(colour.as_str()?)).collect())
            .unwrap_or_default();
        let numbers = layers.iter().flat_map(|layer| &layer.points).filter_map(|point| point.vals[COLOUR].middle());
        let (low, high) = numbers.fold((f64::MAX, f64::MIN), |(a, b), value| (a.min(value), b.max(value)));
        let ends = match own.as_slice() {
            [_, _, ..] => own.clone(),
            _ => vec![mix(paint.accent, paint.paper, 0.12), mix(paint.accent, paint.ink, 0.9)],
        };
        let ranked = fields().any(|field| field.kind == super::field::Kind::Rank);
        let list = (0..names.len().max(1))
            .map(|at| match own.as_slice() {
                [] if ranked && names.len() > 1 => ramp(&ends, 0.2 + 0.8 * at as f32 / (names.len() - 1) as f32),
                [] => paint.hue(at),
                own => own[at % own.len()],
            })
            .collect();
        let mut headings: Vec<String> = Vec::new();
        let plain = layers.iter().map(|layer| match layer.mark.form {
            Form::Text => paint.ink,
            Form::Rule => paint.wire,
            _ => {
                let along = if layer.lying() { X } else { Y };
                let heading = layer.field(along).map_or(String::new(), |field| field.heading(false));
                let at = headings.iter().position(|other| *other == heading).unwrap_or_else(|| {
                    headings.push(heading);
                    headings.len() - 1
                });
                paint.hue(at)
            }
        });
        let plain = plain.collect();
        Self { places: places(&names), names, list, span: (low <= high).then_some((low, high)), ends, plain }
    }

    pub fn of(&self, layer: &Layer, at: usize, point: &Point) -> Rgb {
        let fixed = layer.field(COLOUR).and_then(|field| field.value.as_ref()).and_then(|value| value.as_str());
        let own = fixed.and_then(paint::read).or(layer.mark.colour).unwrap_or(self.plain[at]);
        match (&point.vals[COLOUR], self.span) {
            (Val::Name(name), _) => self.places.get(name).map_or(own, |at| self.list[*at]),
            (Val::None, _) | (_, None) => own,
            (value, Some((low, high))) => {
                let share = if high > low { (value.middle().unwrap_or(low) - low) / (high - low) } else { 1.0 };
                ramp(&self.ends, share as f32)
            }
        }
    }
}

fn ramp(ends: &[Rgb], share: f32) -> Rgb {
    let place = share.clamp(0.0, 1.0) * (ends.len() - 1) as f32;
    let at = (place as usize).min(ends.len() - 2);
    mix(ends[at + 1], ends[at], place - at as f32)
}

pub fn draw(mut spec: Spec, tools: &Tools) -> Result<Drawing, Mistake> {
    let colours = Colours::new(&spec.layers, tools);
    if let Some(layer) = spec.layers.iter().find(|layer| layer.mark.form == Form::Arc) {
        return ring(&spec, layer, &colours, tools);
    }
    if spec.layers.iter().all(|layer| layer.points.is_empty()) {
        return Err(Mistake::new("the chart has no data", "у графика нет данных"));
    }
    if spec.layers.iter().all(|layer| layer.field(X).is_none() && layer.field(Y).is_none()) {
        return Err(Mistake::new("the chart needs x or y", "графику нужен x или y"));
    }
    for layer in &mut spec.layers {
        stack::stack(layer, &colours.places);
    }
    let paint = &tools.paint;
    let (mut x, mut y) = (Axis::new(&spec, X, tools), Axis::new(&spec, Y, tools));
    for (axis, channel) in [(&mut x, X), (&mut y, Y)] {
        // One row of bars needs no height.
        if spec.layers.iter().all(|layer| layer.field(channel).is_none()) {
            axis.long = 40.0;
            axis.shrink();
        }
    }
    let legend = legend(&spec, &colours, tools);
    let title = if spec.title.trim().is_empty() {
        Vec::new()
    } else {
        tools.face.wrap(&spec.title, 15.0, true, (x.long + legend.wide).max(360.0))
    };
    let title_wide = tools.face.widest(&title, 15.0, true);
    let (before, after) = x.over();
    let left = PAD + y.deep().max(before);
    let mut top = PAD + if title.is_empty() { 0.0 } else { title.len() as f32 * 20.0 + 8.0 };
    let mut canvas = Canvas::default();
    let right = left + x.long + after.max(if legend.wide > 0.0 { 20.0 + legend.wide } else { 4.0 });
    let width = (right + PAD).max(title_wide + 2.0 * PAD);
    for (at, line) in title.iter().enumerate() {
        canvas.text(
            left + x.long / 2.0,
            PAD + 13.0 + at as f32 * 20.0,
            line,
            Type::new(15.0, paint.ink).middle().bold(),
        );
    }
    // A title wider than the chart hangs over both its sides.
    let hang = (title_wide / 2.0 - (left + x.long / 2.0 - PAD)).max(0.0);
    let over = (left + x.long / 2.0 + title_wide / 2.0 + PAD - width).max(0.0);
    top += 8.0;
    let bottom = top + y.long;
    x.grid(&mut canvas, left, top, bottom, tools);
    y.grid(&mut canvas, top, left, left + x.long, tools);
    x.begin_at(left);
    y.begin_at(top);
    let clip = x.fixed || y.fixed;
    if clip {
        // Room for half a line at the edge.
        canvas.body.push_str(&format!(
            "<clipPath id=\"plot\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath><g clip-path=\"url(#plot)\">",
            num(left - 1.0),
            num(top - 1.0),
            num(x.long + 2.0),
            num(y.long + 2.0)
        ));
    }
    let area = marks::Area { left, top, right: left + x.long, bottom };
    for (at, layer) in spec.layers.iter().enumerate() {
        marks::draw(&mut canvas, &spec, at, layer, (&x.scale, &y.scale), &area, &colours, tools);
    }
    if clip {
        canvas.body.push_str("</g>");
    }
    // The ground the bars stand on lies over their ends.
    let ground =
        |axis: &Axis, back: f32| if axis.is_names() { None } else { axis.scale.ground().filter(|_| back > 0.0) };
    let base = Shape::line(paint.edge);
    if spec.layers.iter().any(|layer| layer.lying() && layer.mark.form == Form::Bar) {
        let at = ground(&x, x.long).unwrap_or(left);
        canvas.line(at, top, at, bottom, base);
    } else if spec.layers.iter().any(|layer| layer.field(Y).is_some()) {
        let at = ground(&y, y.long).unwrap_or(bottom).clamp(top, bottom);
        canvas.line(left, at, left + x.long, at, base);
    }
    x.draw(&mut canvas, left, bottom, tools);
    y.draw(&mut canvas, top, left, tools);
    legend.draw(&mut canvas, left + x.long + after.max(20.0), top, tools);
    let height = (bottom + x.deep() + 4.0).max(top + legend.high) + PAD;
    if hang > 0.0 || over > 0.0 {
        let body = format!("<g transform=\"translate({} 0)\">{}</g>", num(hang), canvas.body);
        return Ok(crate::svg::wrap(&body, width + hang + over, height, &tools.style));
    }
    Ok(canvas.finish(width, height, &tools.style))
}

fn ring(spec: &Spec, layer: &Layer, colours: &Colours, tools: &Tools) -> Result<Drawing, Mistake> {
    let format = layer.field(THETA).and_then(|field| field.format.as_deref());
    let mut parts: Vec<(usize, pie::Part)> = Vec::new();
    for point in &layer.points {
        let value = point.vals[THETA].middle().unwrap_or(if layer.field(THETA).is_none() { 1.0 } else { 0.0 });
        let place = match &point.vals[COLOUR] {
            Val::Name(name) => colours.places.get(name).copied().unwrap_or(usize::MAX),
            _ => parts.len(),
        };
        let name = label(&point.vals[COLOUR], format, spec.russian);
        parts.push((place, pie::Part { name, value, colour: Some(colours.of(layer, 0, point)) }));
    }
    parts.sort_by_key(|part| part.0);
    if parts.len() > 200 {
        return Err(Mistake::new("there are too many parts for one ring", "слишком много частей для одного круга"));
    }
    let parts: Vec<pie::Part> = parts.into_iter().map(|part| part.1).collect();
    pie::draw(&spec.title, &parts, layer.mark.hole, tools)
}

/// What the colours and the sizes mean.
struct Legend {
    colour_title: String,
    names: Vec<(Rgb, Vec<String>)>,
    ramp: Option<(Vec<Rgb>, String, String)>,
    size_title: String,
    sizes: Vec<(f32, String)>,
    wide: f32,
    high: f32,
}

const ROW: f32 = 20.0;

fn legend(spec: &Spec, colours: &Colours, tools: &Tools) -> Legend {
    let face = &tools.face;
    let of = |channel: usize| -> Option<&Field> {
        let fields = spec.layers.iter().filter_map(|layer| layer.field(channel));
        let mut fields = fields.filter(|field| field.varies() || field.datum.is_some());
        fields.next().filter(|field| field.shown)
    };
    let mut legend = Legend {
        colour_title: String::new(),
        names: Vec::new(),
        ramp: None,
        size_title: String::new(),
        sizes: Vec::new(),
        wide: 0.0,
        high: 0.0,
    };
    let title = |text: &str| face.width(text, 12.0, true);
    if let Some(field) = of(COLOUR) {
        legend.colour_title = field.heading(spec.russian);
        if !colours.names.is_empty() {
            const MOST: usize = 24;
            let shown = colours.names.iter().zip(&colours.list).take(MOST);
            legend.names = shown.map(|(name, colour)| (*colour, face.wrap(name, 12.0, false, 200.0))).collect();
            if colours.names.len() > MOST {
                legend.names.push((tools.paint.paper, vec!["…".into()]));
            }
            for (_, lines) in &legend.names {
                legend.wide = legend.wide.max(face.widest(lines, 12.0, false) + 20.0);
                legend.high += ROW + (lines.len() as f32 - 1.0) * 15.0;
            }
        } else if let Some((low, high)) = colours.span {
            let time = field.kind == super::field::Kind::Time;
            let text = |value: f64| match time {
                true => label(&Val::Time(value), field.format.as_deref(), spec.russian),
                false => write((value * 100.0).round() / 100.0, 0, field.format.as_deref()),
            };
            let (low, high) = (text(low), text(high));
            legend.wide = 24.0 + face.width(&low, 12.0, false).max(face.width(&high, 12.0, false));
            legend.ramp = Some((colours.ends.clone(), low, high));
            legend.high += 128.0;
        }
        if !legend.colour_title.is_empty() {
            legend.high += 22.0;
            legend.wide = legend.wide.max(title(&legend.colour_title));
        }
    }
    if let Some(field) = of(SIZE)
        && let Some(most) = marks::most(&spec.layers)
        && spec.layers.iter().any(|layer| matches!(layer.mark.form, Form::Point | Form::Circle | Form::Square))
    {
        legend.size_title = field.heading(spec.russian);
        let step = super::scale::round_step(most, 3);
        let values = (1..=5).map(|at| at as f64 * step).filter(|value| *value <= most * 1.001);
        legend.sizes = values
            .map(|value| (marks::radius(value, most), write((value * 1e6).round() / 1e6, 0, field.format.as_deref())))
            .collect();
        for (radius, text) in &legend.sizes {
            legend.wide = legend.wide.max(28.0 + face.width(text, 12.0, false));
            legend.high += (radius * 2.0 + 6.0).max(ROW);
        }
        legend.high += 32.0;
        legend.wide = legend.wide.max(title(&legend.size_title));
    }
    legend
}

impl Legend {
    fn draw(&self, canvas: &mut Canvas, x: f32, top: f32, tools: &Tools) {
        let paint = &tools.paint;
        let (head, set) = (Type::new(12.0, paint.ink).bold(), Type::new(12.0, paint.soft));
        let mut y = top;
        if !self.colour_title.is_empty() {
            canvas.text(x, y + 10.0, &self.colour_title, head);
            y += 22.0;
        }
        for (colour, lines) in &self.names {
            canvas.rect(x, y + 1.0, 11.0, 11.0, 3.0, Shape::fill(*colour));
            for (at, line) in lines.iter().enumerate() {
                canvas.text(x + 18.0, y + 11.0 + at as f32 * 15.0, line, set);
            }
            y += ROW + (lines.len() as f32 - 1.0) * 15.0;
        }
        if let Some((ends, low, high)) = &self.ramp {
            canvas.body.push_str("<linearGradient id=\"ramp\" x1=\"0\" y1=\"1\" x2=\"0\" y2=\"0\">");
            for (at, colour) in ends.iter().enumerate() {
                let share = at as f32 / (ends.len() - 1) as f32;
                canvas.body.push_str(&format!(
                    "<stop offset=\"{}\" stop-color=\"{}\"/>",
                    num(share),
                    paint::hex(*colour)
                ));
            }
            canvas.body.push_str("</linearGradient>");
            canvas.body.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"12\" height=\"112\" rx=\"3\" fill=\"url(#ramp)\"/>",
                num(x),
                num(y)
            ));
            canvas.text(x + 20.0, y + 10.0, high, set);
            canvas.text(x + 20.0, y + 111.0, low, set);
            y += 128.0;
        }
        if !self.sizes.is_empty() {
            y += 10.0;
            canvas.text(x, y + 10.0, &self.size_title, head);
            y += 22.0;
            for (radius, text) in &self.sizes {
                let high = (radius * 2.0 + 6.0).max(ROW);
                canvas.circle(x + 10.0, y + high / 2.0, *radius, Shape::line(paint.soft).width(1.3));
                canvas.text(x + 28.0, y + high / 2.0 + 4.0, text, set);
                y += high;
            }
        }
    }
}

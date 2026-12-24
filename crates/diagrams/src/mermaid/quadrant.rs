//! Quadrants: a square in four parts with points on it. The crate lets long names run over the edge and each other.

use mermaid_svg::ast::QuadrantDiagram;

use super::board;
use crate::{
    Drawing, Mistake,
    paint::{mix, read},
    svg::{Canvas, Shape, Tools, Type},
    text::lines,
};

const PAD: f32 = 16.0;
const TEXT: f32 = 12.0;
const LINE: f32 = 16.0;

/// Left, top, width and height.
type Place = (f32, f32, f32, f32);

fn cover(a: Place, b: Place) -> f32 {
    let along = |a: f32, wide: f32, b: f32, other: f32| ((a + wide).min(b + other) - a.max(b)).max(0.0);
    along(a.0, a.2, b.0, b.2) * along(a.1, a.3, b.1, b.3)
}

pub fn draw(chart: &QuadrantDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    let (paint, face) = (&tools.paint, &tools.face);
    let size = |own: Option<f64>| own.map_or(480.0, |own| (own as f32).clamp(160.0, 4000.0));
    let (wide, high) = (size(chart.chart_width), size(chart.chart_height));
    let (half_x, half_y) = (wide / 2.0, high / 2.0);
    let wrap = |text: &Option<String>, size: f32, most: f32| {
        let text = text.as_deref().map(|text| lines(text).join(" ")).unwrap_or_default();
        if text.trim().is_empty() { Vec::new() } else { face.wrap(&text, size, false, most) }
    };
    let below = [&chart.x_axis_left, &chart.x_axis_right].map(|text| wrap(text, TEXT, half_x - 16.0));
    let beside = [&chart.y_axis_top, &chart.y_axis_bottom].map(|text| wrap(text, TEXT, half_y - 16.0));
    let deep = |names: &[Vec<String>; 2]| match names.iter().map(Vec::len).max().unwrap_or(0) {
        0 => 0.0,
        count => count as f32 * LINE + 8.0,
    };

    let inner = deep(&beside) + wide;
    let mut width = inner + 2.0 * PAD;
    let mut canvas = Canvas::default();
    let top = board::title(&mut canvas, chart.title.as_deref(), &mut width, tools);
    let left = (width - inner) / 2.0 + deep(&beside);
    let middle = (left + half_x, top + half_y);

    let mut taken: Vec<Place> = Vec::new();
    let parts = [(&chart.q2, left, top, 0.6), (&chart.q1, middle.0, top, 1.0), (&chart.q3, left, middle.1, 0.3)];
    for (name, x, y, share) in parts.into_iter().chain([(&chart.q4, middle.0, middle.1, 0.6)]) {
        canvas.rect(x, y, half_x, half_y, 0.0, Shape::fill(mix(paint.panel, paint.paper, share)));
        let name = wrap(name, 13.0, half_x - 20.0);
        for (at, line) in name.iter().enumerate() {
            let set = Type::new(13.0, paint.soft).middle();
            canvas.text(x + half_x / 2.0, y + 20.0 + at as f32 * 17.0, line, set);
        }
        let widest = face.widest(&name, 13.0, false);
        taken.push((x + (half_x - widest) / 2.0, y + 6.0, widest, name.len() as f32 * 17.0));
    }
    taken.extend([(middle.0 - 1.0, top, 2.0, high), (left, middle.1 - 1.0, wide, 2.0)]);
    let line = Shape::line(paint.edge);
    canvas.line(middle.0, top, middle.0, top + high, line);
    canvas.line(left, middle.1, left + wide, middle.1, line);
    canvas.rect(left, top, wide, high, 0.0, line);
    let set = Type::new(TEXT, paint.ink).middle();
    for (at, names) in below.iter().enumerate() {
        let x = left + half_x * (at as f32 + 0.5);
        for (n, name) in names.iter().enumerate() {
            canvas.text(x, top + high + 20.0 + n as f32 * LINE, name, set);
        }
    }
    for (at, names) in beside.iter().enumerate() {
        let y = top + half_y * (at as f32 + 0.5);
        for (n, name) in names.iter().enumerate() {
            canvas.text_up(left - 10.0 - (names.len() - 1 - n) as f32 * LINE, y, name, set);
        }
    }

    let points: Vec<(f32, f32, f32)> = chart
        .points
        .iter()
        .map(|point| {
            let class = point.class_name.as_ref().and_then(|name| chart.classes.get(name));
            let radius = point.radius.or(class.and_then(|class| class.radius)).or(chart.point_radius).unwrap_or(5.0);
            let at = |share: f64| if share.is_finite() { share.clamp(0.0, 1.0) as f32 } else { 0.0 };
            (left + at(point.x) * wide, top + (1.0 - at(point.y)) * high, (radius as f32).clamp(1.0, 200.0))
        })
        .collect();
    taken.extend(points.iter().map(|(x, y, r)| (x - r, y - r, 2.0 * r, 2.0 * r)));
    for (point, &(x, y, r)) in chart.points.iter().zip(&points) {
        let class = point.class_name.as_ref().and_then(|name| chart.classes.get(name));
        let own = |own: &Option<String>, class: Option<&String>| own.as_ref().or(class).cloned();
        let fill = own(&point.color, class.and_then(|class| class.color.as_ref()));
        let edge = own(&point.stroke_color, class.and_then(|class| class.stroke_color.as_ref()));
        let thick = own(&point.stroke_width, class.and_then(|class| class.stroke_width.as_ref()));
        let thick = thick.and_then(|text| text.trim().trim_end_matches("px").parse::<f32>().ok());
        let shape = Shape::fill(fill.as_deref().and_then(read).unwrap_or(paint.hue(0)))
            .stroke(edge.as_deref().and_then(read).unwrap_or(paint.paper))
            .width(thick.filter(|thick| thick.is_finite()).unwrap_or(1.5).clamp(0.0, 40.0));
        canvas.circle(x, y, r, shape);
    }
    for (point, &(x, y, r)) in chart.points.iter().zip(&points) {
        let name = wrap(&Some(point.label.clone()), TEXT, 150.0);
        let (w, h) = (face.widest(&name, TEXT, false), name.len() as f32 * LINE);
        // Under the point, or where it covers the least; never over the edge.
        let inside = |(x, y): (f32, f32)| {
            let x = x.min(left + wide - w - 4.0).max(left + 4.0);
            (x, y.min(top + high - h - 2.0).max(top + 2.0), w, h)
        };
        let spots = [
            (x - w / 2.0, y + r + 3.0),
            (x - w / 2.0, y - r - h - 3.0),
            (x + r + 5.0, y - h / 2.0),
            (x - r - w - 5.0, y - h / 2.0),
        ];
        let covers = |place: Place| taken.iter().take(600).map(|other| cover(place, *other)).sum::<f32>();
        let mut best = (inside(spots[0]), f32::MAX);
        for place in spots.map(inside) {
            let covered = covers(place);
            if covered + 0.5 < best.1 {
                best = (place, covered);
            }
        }
        let (x, y, ..) = best.0;
        for (n, line) in name.iter().enumerate() {
            canvas.text(x + w / 2.0, y + 12.0 + n as f32 * LINE, line, Type::new(TEXT, paint.ink).middle());
        }
        taken.push(best.0);
    }
    Ok(canvas.finish(width, top + high + deep(&below) + PAD, &tools.style))
}

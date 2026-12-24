//! Pies and rings, with the names beside them.

use std::f32::consts::{PI, TAU};

use crate::{
    Drawing, Mistake,
    paint::{Rgb, on},
    svg::{Canvas, Shape, Tools, Type, num},
};

pub struct Part {
    pub name: String,
    pub value: f64,
    pub colour: Option<Rgb>,
}

const RADIUS: f32 = 120.0;
const PAD: f32 = 16.0;
const ROW: f32 = 24.0;

pub fn draw(title: &str, parts: &[Part], hole: f32, tools: &Tools) -> Result<Drawing, Mistake> {
    let paint = &tools.paint;
    let sum: f64 = parts.iter().map(|part| part.value).filter(|value| value.is_finite() && *value > 0.0).sum();
    if sum <= 0.0 {
        return Err(Mistake::new("a pie needs numbers above zero", "кругу нужны числа больше нуля"));
    }
    let share = |part: &Part| if part.value > 0.0 { (part.value / sum) as f32 } else { 0.0 };
    let names: Vec<Vec<String>> = parts.iter().map(|part| tools.face.wrap(&part.name, 13.0, false, 260.0)).collect();
    let shares: Vec<String> = parts.iter().map(|part| percent(share(part))).collect();
    let share_wide = tools.face.widest(&shares, 13.0, false);
    let name_wide = names.iter().map(|lines| tools.face.widest(lines, 13.0, false)).fold(0.0, f32::max);
    let high = |lines: &Vec<String>| ROW + (lines.len() as f32 - 1.0) * 17.0;
    let list: f32 = names.iter().map(high).sum();

    let title = if title.trim().is_empty() { Vec::new() } else { tools.face.wrap(title, 16.0, true, 460.0) };
    let title_wide = tools.face.widest(&title, 16.0, true);
    let body = 2.0 * RADIUS + 28.0 + 22.0 + name_wide + 18.0 + share_wide;
    let width = body.max(title_wide) + 2.0 * PAD;
    let left = (width - body) / 2.0;
    let mut canvas = Canvas::default();
    let mut y = PAD;
    for line in &title {
        canvas.text(width / 2.0, y + 14.0, line, Type::new(16.0, paint.ink).middle().bold());
        y += 21.0;
    }
    if !title.is_empty() {
        y += 12.0;
    }
    let tall = list.max(2.0 * RADIUS);
    let (x, middle) = (left + RADIUS, y + tall / 2.0);

    let hole = hole.clamp(0.0, 0.95) * RADIUS;
    let mut angle = -PI / 2.0;
    let mut row = middle - list / 2.0;
    for (at, part) in parts.iter().enumerate() {
        let share = share(part);
        let colour = part.colour.unwrap_or_else(|| paint.hue(at));
        let turn = share * TAU;
        if share > 0.0 {
            canvas
                .path(&slice(x, middle, RADIUS, hole, angle, turn), Shape::fill(colour).stroke(paint.paper).width(2.0));
        }
        let place = if hole > 0.0 { (RADIUS + hole) / 2.0 } else { RADIUS * 0.68 };
        let room = place * turn.min(PI);
        if room > tools.face.width(&shares[at], 12.0, false) + 12.0 && RADIUS - hole > 34.0 {
            let (sin, cos) = (angle + turn / 2.0).sin_cos();
            let set = Type::new(12.0, on(colour)).middle();
            canvas.text(x + cos * place, middle + sin * place + 4.0, &shares[at], set);
        }
        angle += turn;

        let start = left + 2.0 * RADIUS + 28.0;
        canvas.rect(start, row + 5.0, 12.0, 12.0, 3.0, Shape::fill(colour));
        for (n, line) in names[at].iter().enumerate() {
            canvas.text(start + 22.0, row + 15.5 + n as f32 * 17.0, line, Type::new(13.0, paint.ink));
        }
        canvas.text(width - left, row + 15.5, &shares[at], Type::new(13.0, paint.soft).end());
        row += high(&names[at]);
    }
    Ok(canvas.finish(width, y + tall + PAD, &tools.style))
}

fn percent(share: f32) -> String {
    let hundred = share * 100.0;
    if hundred > 0.0 && hundred < 1.0 { "<1%".into() } else { format!("{}%", hundred.round()) }
}

/// A slice from `from` on, `turn` wide, both as angles.
pub fn slice(x: f32, y: f32, outer: f32, inner: f32, from: f32, turn: f32) -> String {
    let at = |r: f32, angle: f32| format!("{} {}", num(x + r * angle.cos()), num(y + r * angle.sin()));
    if turn >= TAU - 0.001 {
        // An arc cannot come back to where it began.
        let ring = |r: f32, way: u8| {
            let (a, b, r) = (at(r, 0.0), at(r, PI), num(r));
            format!("M{a}A{r} {r} 0 1 {way} {b}A{r} {r} 0 1 {way} {a}Z")
        };
        return if inner > 0.0 { ring(outer, 1) + &ring(inner, 0) } else { ring(outer, 1) };
    }
    let (large, to) = ((turn > PI) as u8, from + turn);
    let (o, i) = (num(outer), num(inner));
    let arc = format!("{}A{o} {o} 0 {large} 1 {}", at(outer, from), at(outer, to));
    if inner > 0.0 {
        format!("M{arc}L{}A{i} {i} 0 {large} 0 {}Z", at(inner, to), at(inner, from))
    } else {
        format!("M{} {}L{arc}Z", num(x), num(y))
    }
}

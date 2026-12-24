//! Timelines, journeys and boards of cards: columns of boxes whose size follows their text. The crate gives them one
//! size and lets the text run over it.

use mermaid_svg::ast::{JourneyDiagram, KanbanDiagram, TimelineDiagram};

use crate::{
    Drawing, Mistake,
    paint::Rgb,
    svg::{Canvas, Shape, Tools, Type, num},
};

const PAD: f32 = 16.0;
const TEXT: f32 = 13.0;
const LINE: f32 = 17.0;

/// A box and its text in the middle of it.
struct Card {
    lines: Vec<String>,
    high: f32,
}

impl Card {
    fn new(text: &str, wide: f32, least: f32, tools: &Tools) -> Self {
        let lines = tools.face.wrap(text, TEXT, false, wide - 16.0);
        let high = (lines.len() as f32 * LINE + 14.0).max(least);
        Self { lines, high }
    }

    fn draw(&self, canvas: &mut Canvas, (x, y, wide, high): (f32, f32, f32, f32), ground: Rgb, ink: Rgb) {
        canvas.rect(x, y, wide, high, 4.0, Shape::fill(ground));
        canvas.block(x + wide / 2.0, y + high / 2.0, &self.lines, Type::new(TEXT, ink).middle());
    }
}

pub fn title(canvas: &mut Canvas, text: Option<&str>, wide: &mut f32, tools: &Tools) -> f32 {
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else { return PAD };
    let lines = tools.face.wrap(text, 16.0, true, (*wide - 2.0 * PAD).max(420.0));
    *wide = wide.max(tools.face.widest(&lines, 16.0, true) + 2.0 * PAD);
    for (at, line) in lines.iter().enumerate() {
        let set = Type::new(16.0, tools.paint.ink).middle().bold();
        canvas.text(*wide / 2.0, PAD + 14.0 + at as f32 * 21.0, line, set);
    }
    PAD + lines.len() as f32 * 21.0 + 12.0
}

pub fn timeline(chart: &TimelineDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    const WIDE: f32 = 150.0;
    const GAP: f32 = 12.0;
    let paint = &tools.paint;
    let count: usize = chart.sections.iter().map(|section| section.periods.len()).sum();
    if count == 0 {
        return Err(Mistake::empty());
    }
    let mut canvas = Canvas::default();
    let mut width = count as f32 * (WIDE + GAP) - GAP + 2.0 * PAD + 14.0;
    let columns = width;
    let mut y = title(&mut canvas, chart.title.as_deref(), &mut width, tools);
    let left = PAD + (width - columns) / 2.0;
    let named = chart.sections.iter().any(|section| section.name.is_some());
    let heads: Vec<Card> = chart
        .sections
        .iter()
        .map(|section| {
            let wide = section.periods.len().max(1) as f32 * (WIDE + GAP) - GAP;
            Card::new(section.name.as_deref().unwrap_or_default(), wide, 30.0, tools)
        })
        .collect();
    let head_high = heads.iter().map(|head| head.high).fold(0.0, f32::max);
    let periods = || chart.sections.iter().flat_map(|section| &section.periods);
    let dates: Vec<Card> = periods().map(|period| Card::new(&period.label, WIDE, 30.0, tools)).collect();
    let date_high = dates.iter().map(|date| date.high).fold(0.0, f32::max);
    if named {
        let mut x = left;
        for (at, (section, head)) in chart.sections.iter().zip(&heads).enumerate() {
            let wide = section.periods.len() as f32 * (WIDE + GAP) - GAP;
            if !section.periods.is_empty() && section.name.is_some() {
                head.draw(&mut canvas, (x, y, wide, head_high), paint.wash(at), paint.ink);
            }
            x += section.periods.len() as f32 * (WIDE + GAP);
        }
        y += head_high + 10.0;
    }
    let axis = y + date_high + 16.0;
    let (mut x, mut at, mut bottom) = (left, 0, axis);
    for (section_at, section) in chart.sections.iter().enumerate() {
        for period in &section.periods {
            let colour = match (named, chart.disable_multicolor) {
                (true, _) => section_at,
                (false, true) => 0,
                (false, false) => at,
            };
            dates[at].draw(&mut canvas, (x, y, WIDE, date_high), paint.wash(colour), paint.ink);
            let middle = x + WIDE / 2.0;
            let mut low = axis + 18.0;
            for event in &period.events {
                let card = Card::new(event, WIDE, 34.0, tools);
                canvas.line(middle, low - 18.0, middle, low, Shape::line(paint.edge));
                canvas.rect(x, low, WIDE, card.high, 4.0, Shape::fill(paint.panel).stroke(paint.edge));
                canvas.block(middle, low + card.high / 2.0, &card.lines, Type::new(TEXT, paint.ink).middle());
                low += card.high + 8.0;
                bottom = f32::max(bottom, low);
                low += 10.0;
            }
            canvas.circle(middle, axis, 4.5, Shape::fill(paint.hue(colour)).stroke(paint.paper).width(2.0));
            x += WIDE + GAP;
            at += 1;
        }
    }
    let end = x - GAP + 14.0;
    let mut whole = Canvas::default();
    whole.line(left, axis, end - 6.0, axis, Shape::line(paint.wire).width(1.3));
    crate::sequence::arrow_side(&mut whole, end, axis, 1.0, paint.wire);
    whole.add(canvas);
    Ok(whole.finish(width, bottom + PAD, &tools.style))
}

pub fn journey(chart: &JourneyDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    const WIDE: f32 = 134.0;
    const GAP: f32 = 12.0;
    const STEP: f32 = 24.0;
    let paint = &tools.paint;
    let tasks: Vec<_> = chart.sections.iter().flat_map(|section| &section.tasks).collect();
    if tasks.is_empty() {
        return Err(Mistake::empty());
    }
    let mut people: Vec<&str> = Vec::new();
    for person in tasks.iter().flat_map(|task| &task.actors) {
        if !person.is_empty() && !people.contains(&person.as_str()) {
            people.push(person);
        }
    }
    let mut canvas = Canvas::default();
    let mut width = tasks.len() as f32 * (WIDE + GAP) - GAP + 2.0 * PAD;
    let columns = width;
    let mut y = title(&mut canvas, chart.title.as_deref(), &mut width, tools);
    let left = PAD + (width - columns) / 2.0;
    // Who is who, in rows.
    let mut x = left;
    for (at, person) in people.iter().enumerate() {
        let wide = 16.0 + tools.face.width(person, 12.0, false) + 18.0;
        if x + wide > width - PAD + 18.0 && x > left {
            x = left;
            y += 19.0;
        }
        canvas.circle(x + 5.0, y + 6.0, 5.0, Shape::fill(paint.hue(at)));
        canvas.text(x + 15.0, y + 10.0, person, Type::new(12.0, paint.soft));
        x += wide;
    }
    if !people.is_empty() {
        y += 28.0;
    }
    let mut x = left;
    let heads: Vec<Card> = chart
        .sections
        .iter()
        .map(|section| Card::new(&section.name, section.tasks.len().max(1) as f32 * (WIDE + GAP) - GAP, 28.0, tools))
        .collect();
    let head_high = heads.iter().map(|head| head.high).fold(0.0, f32::max);
    if chart.sections.iter().any(|section| !section.name.trim().is_empty()) {
        for (at, (section, head)) in chart.sections.iter().zip(&heads).enumerate() {
            let wide = section.tasks.len() as f32 * (WIDE + GAP);
            if !section.tasks.is_empty() {
                head.draw(&mut canvas, (x, y, wide - GAP, head_high), paint.wash(at), paint.ink);
            }
            x += wide;
        }
        y += head_high + 8.0;
    }
    let cards: Vec<Card> = tasks.iter().map(|task| Card::new(&task.name, WIDE, 34.0, tools)).collect();
    let dots = if people.is_empty() { 0.0 } else { 14.0 };
    let high = cards.iter().map(|card| card.high).fold(0.0, f32::max) + dots;
    let top = y + high + 26.0;
    let place = |at: usize| {
        let score = tasks[at].score.clamp(1, 5) as f32;
        (left + at as f32 * (WIDE + GAP) + WIDE / 2.0, top + (5.0 - score) * STEP)
    };
    let path: Vec<String> = (0..tasks.len()).map(place).map(|(x, y)| format!("{} {}", num(x), num(y))).collect();
    let mut faces = Canvas::default();
    for level in 0..5 {
        let y = top + level as f32 * STEP;
        faces.line(left, y, left + columns - 2.0 * PAD, y, Shape::line(paint.grid));
    }
    faces.path(&format!("M{}", path.join("L")), Shape::line(paint.edge).width(1.3));
    for (at, (task, card)) in tasks.iter().zip(&cards).enumerate() {
        let (middle, face) = place(at);
        let x = middle - WIDE / 2.0;
        canvas.rect(x, y, WIDE, high, 4.0, Shape::fill(paint.panel).stroke(paint.edge));
        canvas.block(middle, y + (high - dots) / 2.0, &card.lines, Type::new(TEXT, paint.ink).middle());
        let who: Vec<usize> =
            task.actors.iter().filter_map(|actor| people.iter().position(|person| person == actor)).take(8).collect();
        for (n, person) in who.iter().enumerate() {
            let x = middle + (n as f32 - (who.len() as f32 - 1.0) / 2.0) * 13.0;
            canvas.circle(x, y + high - 11.0, 4.5, Shape::fill(paint.hue(*person)));
        }
        feeling(&mut faces, middle, face, task.score, tools);
    }
    canvas.add(faces);
    Ok(canvas.finish(width, top + 4.0 * STEP + 12.0 + PAD, &tools.style))
}

/// A face that says how it was, from one to five.
fn feeling(canvas: &mut Canvas, x: f32, y: f32, score: i32, tools: &Tools) {
    let paint = &tools.paint;
    let line = Shape::line(paint.ink).width(1.3);
    canvas.circle(x, y, 11.0, Shape::fill(paint.note).stroke(paint.wire).width(1.2));
    for side in [-1.0, 1.0] {
        canvas.circle(x + side * 3.8, y - 2.5, 1.2, Shape::fill(paint.ink));
    }
    let bend = (score.clamp(1, 5) - 3) as f32 * 2.2;
    let (from, to, low) = (num(x - 4.5), num(x + 4.5), num(y + 4.5 - bend / 3.0));
    canvas.path(&format!("M{from} {low}Q{} {} {to} {low}", num(x), num(y + 4.5 + bend)), line);
}

pub fn kanban(chart: &KanbanDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    const WIDE: f32 = 200.0;
    const GAP: f32 = 14.0;
    let paint = &tools.paint;
    if chart.columns.is_empty() {
        return Err(Mistake::empty());
    }
    let mut canvas = Canvas::default();
    let heads: Vec<Card> = chart.columns.iter().map(|column| Card::new(&column.label, WIDE, 32.0, tools)).collect();
    let head_high = heads.iter().map(|head| head.high).fold(0.0, f32::max);
    let mut cards = Canvas::default();
    let mut bottom = PAD + head_high + 60.0;
    for (at, column) in chart.columns.iter().enumerate() {
        let x = PAD + at as f32 * (WIDE + GAP);
        let mut y = PAD + head_high + 8.0;
        for task in &column.tasks {
            let lines = tools.face.wrap(&task.text, TEXT, false, WIDE - 36.0);
            // The ticket and who does it share a line if they can.
            let small = |text: &Option<String>| -> Vec<String> {
                let text = text.as_deref().filter(|text| !text.trim().is_empty());
                text.map(|text| tools.face.wrap(text, 11.0, false, WIDE - 36.0)).unwrap_or_default()
            };
            let (ticket, who) = (small(&task.ticket), small(&task.assigned));
            let wide = tools.face.widest(&ticket, 11.0, false) + tools.face.widest(&who, 11.0, false) + 10.0;
            let shared = !ticket.is_empty() && !who.is_empty() && wide <= WIDE - 36.0;
            let foot = if shared { ticket.len().max(who.len()) } else { ticket.len() + who.len() };
            let above = lines.len() as f32 * LINE + 16.0;
            let high = above + if foot > 0 { foot as f32 * 14.0 + 4.0 } else { 0.0 };
            cards.rect(x + 8.0, y, WIDE - 16.0, high, 4.0, Shape::fill(paint.paper).stroke(paint.edge));
            let mark = task.priority.as_deref().map(|word| word.trim().to_ascii_lowercase());
            let mark = match mark.as_deref() {
                Some("very high") => Some([0xe0, 0x3b, 0x3b]),
                Some("high") => Some([0xf0, 0x8a, 0x24]),
                Some("low" | "very low") => Some([0x4a, 0x9b, 0xe0]),
                _ => None,
            };
            if let Some(colour) = mark {
                cards.rect(x + 8.0, y + 4.0, 3.0, high - 8.0, 1.5, Shape::fill(colour));
            }
            for (n, line) in lines.iter().enumerate() {
                cards.text(x + 18.0, y + 20.0 + n as f32 * LINE, line, Type::new(TEXT, paint.ink));
            }
            let set = Type::new(11.0, paint.soft);
            let row = |at: usize| y + above + 8.0 + at as f32 * 14.0;
            for (n, line) in ticket.iter().enumerate() {
                cards.text(x + 18.0, row(n), line, set);
            }
            for (n, line) in who.iter().enumerate() {
                let n = if shared { n } else { n + ticket.len() };
                cards.text(x + WIDE - 18.0, row(n), line, set.end());
            }
            y += high + 8.0;
        }
        bottom = bottom.max(y);
    }
    for (at, head) in heads.iter().enumerate() {
        let x = PAD + at as f32 * (WIDE + GAP);
        canvas.rect(x, PAD, WIDE, bottom - PAD, 6.0, Shape::fill(paint.panel));
        head.draw(&mut canvas, (x, PAD, WIDE, head_high), paint.wash(at), paint.ink);
    }
    canvas.add(cards);
    let width = chart.columns.len() as f32 * (WIDE + GAP) - GAP + 2.0 * PAD;
    Ok(canvas.finish(width, bottom + PAD, &tools.style))
}

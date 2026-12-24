//! Classes. The crate lays them out without regard to their packages, so that boxes can end up on top of each other; its
//! flowcharts know groups. So a class diagram is laid out as a flowchart with empty boxes of the right size, and what is
//! in the boxes and at the ends of the lines is drawn here into the finished picture.

use std::collections::HashMap;

use mermaid_svg::ast::{
    ClassDiagram, ClassRelation, ClassRelationKind as Kind, EdgeHead, EdgeLine, FlowchartDiagram, MemberKind,
    NodeShape, UmlClass, Visibility,
};

use super::fit::ROOM;
use crate::{
    graph::{edge, group, node},
    paint::{Rgb, on, read},
    svg::{Canvas, Shape, Tools, Type, num},
    text::lines,
};

/// The first of the letters that stand for boxes.
const FIRST: u32 = 0xE200;
const MOST: usize = 0x1500;
/// What the crate makes of a text: so wide a letter, so high a line, and that much around them.
const LETTER: f32 = 7.5;
const LINE: f32 = 20.0;
const ROUND: (f32, f32) = (36.0, 24.0);

const NAME: f32 = 14.0;
const TEXT: f32 = 13.0;
const SMALL: f32 = 11.5;
const ROW: f32 = 18.0;
const SIDE: f32 = 11.0;

struct Row {
    text: String,
    /// Abstract and static.
    leans: bool,
    lined: bool,
}

struct Plate {
    /// None for a note.
    head: Option<(Option<String>, Vec<String>)>,
    parts: Vec<Vec<Row>>,
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
    ink: Option<Rgb>,
}

struct Wire {
    tail: End,
    head: End,
    dashed: bool,
    from: String,
    to: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    None,
    Triangle,
    Full,
    Hollow,
    Arrow,
    Circle,
}

pub fn is_plate(letter: char) -> bool {
    (FIRST..FIRST + MOST as u32).contains(&u32::from(letter))
}

#[derive(Default)]
pub struct Uml {
    plates: Vec<Plate>,
    wires: Vec<Wire>,
}

pub fn turn(chart: &ClassDiagram, title: Option<&str>, tools: &Tools) -> (FlowchartDiagram, Uml) {
    let mut out = FlowchartDiagram { direction: chart.direction, ..Default::default() };
    out.title = title.filter(|title| !title.trim().is_empty()).map(str::to_string);
    let mut uml = Uml::default();
    let mut ids: HashMap<&str, String> = HashMap::new();
    // `class A~T~` is called `A` elsewhere, and the crate takes that for another class.
    let bare = |class: &UmlClass| class.name.split_once('~').map(|part| part.0.to_string());
    for class in chart.classes.iter().take(MOST / 2) {
        let empty = class.members.is_empty() && class.stereotype.is_none();
        if empty && chart.classes.iter().any(|other| bare(other).as_deref() == Some(&class.name)) {
            continue;
        }
        ids.insert(&class.name, uml.add(&mut out, plate(class, chart, tools), tools));
    }
    for class in &chart.classes {
        if let (Some((name, _)), Some(id)) = (class.name.split_once('~'), ids.get(class.name.as_str()).cloned()) {
            ids.entry(name).or_insert(id);
        }
    }
    let mut deepest: HashMap<&str, usize> = HashMap::new();
    for space in &chart.namespaces {
        for name in &space.class_names {
            let deep = deepest.entry(name).or_default();
            *deep = space.depth.max(*deep);
        }
    }
    for (at, space) in chart.namespaces.iter().enumerate() {
        let label = space.label.as_deref().unwrap_or(&space.name);
        let mut one = group(&format!("ns{at}"), label);
        // A class belongs to the innermost of the packages it is listed in.
        one.node_ids = space
            .class_names
            .iter()
            .filter(|name| deepest.get(name.as_str()) == Some(&space.depth))
            .filter_map(|name| ids.get(name.as_str()).cloned())
            .collect();
        let parent = chart.namespaces[..at].iter().rposition(|other| other.depth + 1 == space.depth);
        out.subgraphs.push(one);
        if let Some(parent) = parent.filter(|_| space.depth > 0) {
            out.subgraphs[parent].child_subgraph_ids.push(format!("ns{at}"));
        }
    }
    drop_empty(&mut out);
    for link in &chart.relations {
        let (Some(from), Some(to)) = (ids.get(link.from.as_str()), ids.get(link.to.as_str())) else { continue };
        let label = link.label.as_deref().unwrap_or_default();
        uml.join(&mut out, (from, to), label, wire(link));
    }
    for note in chart.notes.iter().take(MOST / 4) {
        let text = tools.face.wrap(&note.text, 12.0, false, 220.0);
        let rows = text.into_iter().map(|text| Row { text, leans: false, lined: false }).collect();
        let plate = Plate { head: None, parts: vec![rows], fill: None, stroke: None, ink: None };
        let id = uml.add(&mut out, plate, tools);
        if let Some(target) = note.target.as_ref().and_then(|target| ids.get(target.as_str())) {
            let (from, to) = (String::new(), String::new());
            uml.join(&mut out, (target, &id), "", Wire { tail: End::None, head: End::None, dashed: true, from, to });
            // It stays in the package of its class.
            if let Some(group) = out.subgraphs.iter_mut().find(|group| group.node_ids.contains(target)) {
                group.node_ids.push(id);
            }
        }
    }
    (out, uml)
}

/// Groups with nothing in them would confuse the layout.
fn drop_empty(chart: &mut FlowchartDiagram) {
    while let Some(at) =
        chart.subgraphs.iter().position(|one| one.node_ids.is_empty() && one.child_subgraph_ids.is_empty())
    {
        let id = chart.subgraphs.remove(at).id;
        for one in &mut chart.subgraphs {
            one.child_subgraph_ids.retain(|child| *child != id);
        }
    }
}

fn plate(class: &UmlClass, chart: &ClassDiagram, tools: &Tools) -> Plate {
    let name = generics(&lines(class.label.as_deref().unwrap_or(&class.name)).join("\n"));
    let mut parts = [Vec::new(), Vec::new()];
    for member in &class.members {
        let sign = match member.visibility {
            Visibility::Public => "+",
            Visibility::Private => "−",
            Visibility::Protected => "#",
            Visibility::Package => "~",
            _ => "",
        };
        let text = member.text.trim();
        let (mut text, mut mark) = match text.strip_suffix(['*', '$']) {
            Some(rest) => (rest.to_string(), text.chars().last()),
            None => (text.to_string(), None),
        };
        // The sign may stand before the type too: `open()* bool`.
        for sign in ['*', '$'] {
            if let Some(at) = text.find(&format!("){sign} ")) {
                text.remove(at + 1);
                mark = Some(sign);
            }
        }
        let text = generics(&lines(&text).join(" "));
        let first = if sign.is_empty() { String::new() } else { format!("{sign} ") };
        for (at, line) in tools.face.wrap(&(first + &text), TEXT, false, 380.0).into_iter().enumerate() {
            let text = if at == 0 { line } else { format!("    {line}") };
            let row = Row { text, leans: mark == Some('*'), lined: mark == Some('$') };
            parts[(member.kind == MemberKind::Method) as usize].push(row);
        }
    }
    let mut plate = Plate {
        head: Some((class.stereotype.clone(), tools.face.wrap(&name, NAME, true, 320.0))),
        parts: parts.into_iter().filter(|rows| !rows.is_empty()).collect(),
        fill: None,
        stroke: None,
        ink: None,
    };
    let defs = std::iter::once("default").chain(class.classes.iter().map(String::as_str));
    let styles = defs.filter_map(|name| chart.class_defs.get(name)).chain([&class.style]);
    for (key, value) in styles.flatten() {
        let colour = read(value);
        match key.trim() {
            "fill" => plate.fill = colour.or(plate.fill),
            "stroke" => plate.stroke = colour.or(plate.stroke),
            "color" => plate.ink = colour.or(plate.ink),
            _ => {}
        }
    }
    plate
}

/// `List~int~` is how Mermaid writes `List<int>`.
fn generics(text: &str) -> String {
    if text.matches('~').count() < 2 {
        return text.to_string();
    }
    let mut letters = text.chars().peekable();
    let mut out = String::new();
    while let Some(letter) = letters.next() {
        let opens = letters.peek().is_some_and(|next| next.is_alphanumeric());
        out.push(match letter {
            '~' if opens => '<',
            '~' => '>',
            letter => letter,
        });
    }
    out
}

fn wire(link: &ClassRelation) -> Wire {
    let end = |kind: Kind| match kind {
        Kind::Inheritance | Kind::Realization => End::Triangle,
        Kind::Composition => End::Full,
        Kind::Aggregation => End::Hollow,
        Kind::Association | Kind::Dependency => End::Arrow,
        _ => End::None,
    };
    let (mut tail, mut head) = if link.reversed { (end(link.kind), End::None) } else { (End::None, end(link.kind)) };
    if let Some(kind) = link.to_kind {
        head = end(kind);
    }
    if link.lollipop_from {
        tail = End::Circle;
    }
    if link.lollipop_to {
        head = End::Circle;
    }
    let text = |card: &Option<String>| card.as_deref().map(|card| lines(card).join(" ")).unwrap_or_default();
    Wire {
        tail,
        head,
        dashed: matches!(link.kind, Kind::LinkDashed | Kind::Realization | Kind::Dependency),
        from: text(&link.from_card),
        to: text(&link.to_card),
    }
}

impl Plate {
    fn parts_high(&self) -> f32 {
        self.parts.iter().map(|rows| rows.len() as f32 * ROW + 12.0).sum()
    }

    fn head_high(&self) -> f32 {
        let Some((stereotype, name)) = &self.head else { return 0.0 };
        name.len() as f32 * ROW + 12.0 + if stereotype.is_some() { 15.0 } else { 0.0 }
    }

    fn size(&self, tools: &Tools) -> (f32, f32) {
        let face = &tools.face;
        let note = self.head.is_none();
        let size = if note { 12.0 } else { TEXT };
        let mut wide = self.parts.iter().flatten().map(|row| face.width(&row.text, size, false)).fold(0.0, f32::max);
        if let Some((stereotype, name)) = &self.head {
            wide = wide.max(face.widest(name, NAME, true));
            wide = wide.max(stereotype.as_ref().map_or(0.0, |word| face.width(word, SMALL, false) + 14.0));
        }
        (wide + 2.0 * SIDE, self.head_high() + self.parts_high())
    }

    fn draw(&self, canvas: &mut Canvas, (x, y, wide, high): (f32, f32, f32, f32), tools: &Tools) {
        let paint = &tools.paint;
        let Some((stereotype, name)) = &self.head else {
            canvas.rect(x, y, wide, high, 3.0, Shape::fill(paint.note).stroke(paint.note_edge));
            let rows: Vec<String> = self.parts.iter().flatten().map(|row| row.text.clone()).collect();
            canvas.block(x + wide / 2.0, y + high / 2.0, &rows, Type::new(12.0, paint.ink).middle());
            return;
        };
        let fill = self.fill.unwrap_or(paint.panel);
        let stroke = self.stroke.unwrap_or(paint.edge);
        let ink = self.ink.unwrap_or(if self.fill.is_some() { on(fill) } else { paint.ink });
        canvas.rect(x, y, wide, high, 4.0, Shape::fill(fill).stroke(stroke));
        // What the box is higher than its text goes between the parts.
        let more = (high - self.head_high() - self.parts_high()) / (self.parts.len() + 1) as f32;
        let middle = x + wide / 2.0;
        let mut low = y + more / 2.0 + 6.0;
        if let Some(word) = stereotype {
            canvas.text(middle, low + 11.0, &format!("«{word}»"), Type::new(SMALL, ink).middle());
            low += 15.0;
        }
        let leans = stereotype.as_deref().is_some_and(|word| word.starts_with("abstract"));
        for line in name {
            canvas.text(middle, low + 13.5, line, Type::new(NAME, ink).middle().bold().italic(leans));
            low += ROW;
        }
        low += 6.0 + more / 2.0;
        for rows in &self.parts {
            canvas.line(x, low, x + wide, low, Shape::line(stroke));
            let mut base = low + 6.0 + more / 2.0 + 13.0;
            for row in rows {
                canvas.text(x + SIDE, base, &row.text, Type::new(TEXT, ink).italic(row.leans));
                if row.lined {
                    let end = x + SIDE + tools.face.width(&row.text, TEXT, false);
                    canvas.line(x + SIDE, base + 2.5, end, base + 2.5, Shape::line(ink).width(0.8));
                }
                base += ROW;
            }
            low += rows.len() as f32 * ROW + 12.0 + more;
        }
    }
}

impl Uml {
    fn add(&mut self, chart: &mut FlowchartDiagram, plate: Plate, tools: &Tools) -> String {
        let (wide, high) = plate.size(tools);
        let across = ((wide - ROUND.0) / LETTER).ceil().max(1.0) as usize;
        let down = ((high - ROUND.1) / LINE).ceil().max(1.0) as usize;
        let letter = char::from_u32(FIRST + self.plates.len() as u32).unwrap_or(ROOM);
        let mut text: String = std::iter::once(letter).chain(std::iter::repeat_n(ROOM, across - 1)).collect();
        for _ in 1..down {
            text.push('\n');
            text.push(ROOM);
        }
        let id = format!("c{}", self.plates.len());
        chart.nodes.push(node(&id, &text, NodeShape::Rect));
        self.plates.push(plate);
        id
    }

    fn join(&mut self, chart: &mut FlowchartDiagram, (from, to): (&str, &str), label: &str, wire: Wire) {
        // The colour says later which line it is.
        let code = format!("#e2{:04x}", self.wires.len() & 0xFFFF);
        chart.edge_styles.insert(chart.edges.len(), vec![("stroke".into(), code)]);
        chart.edges.push(edge(from, to, label, EdgeLine::Solid, EdgeHead::None));
        self.wires.push(wire);
    }

    /// Draws the box that a text stands for into the rectangle it is in.
    pub fn plate(&self, text: &str, place: (f32, f32, f32, f32), tools: &Tools) -> Option<String> {
        let letter = text.chars().find(|letter| is_plate(*letter)).map(u32::from)?;
        let mut canvas = Canvas::default();
        self.plates.get((letter - FIRST) as usize)?.draw(&mut canvas, place, tools);
        Some(canvas.body)
    }

    /// Draws the line of this colour with its ends. The numbers beside them go on top of everything.
    pub fn wire(&self, colour: &str, d: &str, late: &mut Canvas, tools: &Tools) -> Option<String> {
        let wire = self.wires.get(usize::from_str_radix(colour.strip_prefix("#e2")?, 16).ok()?)?;
        let paint = &tools.paint;
        let mut canvas = Canvas::default();
        canvas.path(d, Shape::line(paint.wire).width(1.2).dash(wire.dashed));
        let mut points = points(d);
        let start = (away(&points)?, wire.tail, &wire.from);
        points.reverse();
        let end = (away(&points)?, wire.head, &wire.to);
        for ((point, way), kind, card) in [start, end] {
            tip(&mut canvas, kind, point, way, tools);
            let text = Type::new(12.0, paint.soft).rim(paint.paper);
            if card.is_empty() {
                continue;
            }
            let (dx, dy) = way;
            if dy.abs() < 0.5 {
                let wide = tools.face.width(card, 12.0, false);
                late.text(point.0 + dx * (wide / 2.0 + 20.0), point.1 + dy * 20.0 - 6.0, card, text.middle());
            } else {
                late.text(point.0 + dx * 20.0 + 9.0, point.1 + dy * 20.0 + 4.0, card, text);
            }
        }
        Some(canvas.body)
    }
}

/// Every pair of numbers in a path.
fn points(d: &str) -> Vec<(f32, f32)> {
    let parts = d.split(|letter: char| letter.is_ascii_alphabetic() || letter == ' ' || letter == ',');
    let numbers: Vec<f32> = parts.filter(|part| !part.is_empty()).map(|part| part.parse().unwrap_or(0.0)).collect();
    numbers.as_chunks().0.iter().map(|&[x, y]| (x, y)).collect()
}

/// The first point of a line and where it goes from there.
fn away(points: &[(f32, f32)]) -> Option<((f32, f32), (f32, f32))> {
    let first = *points.first()?;
    let far = |point: &&(f32, f32)| (point.0 - first.0).hypot(point.1 - first.1) > 0.5;
    let next = points.iter().find(far)?;
    let long = (next.0 - first.0).hypot(next.1 - first.1);
    Some((first, ((next.0 - first.0) / long, (next.1 - first.1) / long)))
}

/// The end of a line at `x`, `y`; the line goes away from there towards `dx`, `dy`.
fn tip(canvas: &mut Canvas, kind: End, (x, y): (f32, f32), (dx, dy): (f32, f32), tools: &Tools) {
    let paint = &tools.paint;
    let at =
        |along: f32, aside: f32| format!("{} {}", num(x + dx * along - dy * aside), num(y + dy * along + dx * aside));
    let hollow = Shape::fill(paint.paper).stroke(paint.wire).width(1.2);
    match kind {
        End::None => {}
        End::Triangle => canvas.path(&format!("M{}L{}L{}Z", at(0.0, 0.0), at(12.0, 6.5), at(12.0, -6.5)), hollow),
        End::Full | End::Hollow => {
            let shape = if kind == End::Full { Shape::fill(paint.wire).stroke(paint.wire) } else { hollow };
            canvas.path(&format!("M{}L{}L{}L{}Z", at(0.0, 0.0), at(8.0, 4.5), at(16.0, 0.0), at(8.0, -4.5)), shape);
        }
        End::Arrow => {
            let line = Shape::line(paint.wire).width(1.3);
            canvas.path(&format!("M{}L{}L{}", at(8.0, 4.5), at(0.0, 0.0), at(8.0, -4.5)), line);
        }
        End::Circle => canvas.circle(x + dx * 5.0, y + dy * 5.0, 5.0, hollow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generics_nest() {
        assert_eq!(generics("Cache~List~String~~"), "Cache<List<String>>");
        assert_eq!(generics("get() Map~string, int~ x"), "get() Map<string, int> x");
        assert_eq!(generics("~drop"), "~drop");
    }
}

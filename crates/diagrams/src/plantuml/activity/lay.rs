//! From steps to places. Every block has one way in at its top and one way out at its bottom, both on the same line, and
//! knows how far it reaches to the left and to the right of that line.

use super::read::Item;
use crate::{
    Drawing,
    paint::Rgb,
    sequence::arrow_down,
    svg::{Canvas, Shape, Tools, Type, num},
};

const TEXT: f32 = 13.0;
const SMALL: f32 = 12.0;
const LINE: f32 = 17.0;
/// Between two steps.
const GAP: f32 = 26.0;
const DOT: f32 = 9.0;
const PAD: f32 = 16.0;

/// A block that has been measured.
struct Block {
    left: f32,
    right: f32,
    high: f32,
    /// Whether the way goes on after it.
    open: bool,
    kind: Kind,
}

enum Kind {
    Start,
    Stop,
    End,
    Nothing,
    Break,
    Spot(String),
    Box {
        lines: Vec<String>,
        wide: f32,
        colour: Option<Rgb>,
        note: Option<(bool, Vec<String>, f32)>,
    },
    /// A question with two ways out of its sides, or many out of its foot.
    Choice {
        question: Question,
        ways: Vec<(Vec<String>, f32, Run)>,
        sides: bool,
    },
    While {
        question: Question,
        yes: Vec<String>,
        no: Vec<String>,
        run: Box<Run>,
        back: Option<(Vec<String>, f32)>,
    },
    Repeat {
        question: Question,
        yes: Vec<String>,
        no: Vec<String>,
        run: Box<Run>,
        back: Option<(Vec<String>, f32)>,
    },
    Fork {
        thin: bool,
        ways: Vec<(f32, Run)>,
        wide: f32,
    },
    Frame {
        name: String,
        run: Box<Run>,
    },
}

struct Question {
    lines: Vec<String>,
    /// Half of it.
    half: f32,
    high: f32,
}

/// Blocks under each other, and what stands beside the arrows that lead to them.
struct Run {
    blocks: Vec<(Vec<String>, Block)>,
    /// Beside the arrow after the last one.
    after: Vec<String>,
    left: f32,
    right: f32,
    high: f32,
    open: bool,
}

pub fn draw(title: &str, items: &[Item], tools: &Tools) -> Drawing {
    let run = Run::new(items, tools);
    let title = if title.is_empty() { Vec::new() } else { tools.face.wrap(title, 16.0, true, 420.0) };
    let half = tools.face.widest(&title, 16.0, true) / 2.0;
    let (left, right) = (run.left.max(half) + PAD, run.right.max(half) + PAD);
    let mut pen = Pen { lines: Canvas::default(), over: Canvas::default(), frames: Canvas::default(), tools };
    let mut y = PAD;
    for line in &title {
        pen.over.text(left, y + 14.0, line, Type::new(16.0, tools.paint.ink).middle().bold());
        y += 21.0;
    }
    if !title.is_empty() {
        y += 12.0;
    }
    pen.run(&run, left, y);
    let mut all = pen.frames;
    all.add(pen.lines);
    all.add(pen.over);
    all.finish(left + right, y + run.high + PAD, &tools.style)
}

fn label(text: &str, tools: &Tools) -> Vec<String> {
    if text.trim().is_empty() { Vec::new() } else { tools.face.wrap(text, SMALL, false, 150.0) }
}

impl Question {
    fn new(text: &str, tools: &Tools) -> Self {
        let lines = if text.trim().is_empty() { Vec::new() } else { tools.face.wrap(text, SMALL, false, 200.0) };
        if lines.is_empty() {
            return Self { lines, half: 12.0, high: 24.0 };
        }
        let high = lines.len() as f32 * 16.0 + 14.0;
        Self { half: tools.face.widest(&lines, SMALL, false) / 2.0 + 18.0, high, lines }
    }
}

impl Run {
    fn new(items: &[Item], tools: &Tools) -> Self {
        let mut blocks: Vec<(Vec<String>, Block)> = Vec::new();
        let mut before = Vec::new();
        for item in items {
            match item {
                Item::Arrow(text) => before = label(text, tools),
                Item::Note { left, text } => {
                    // Beside the last step; what is no step gets it below.
                    let lines = tools.face.wrap(text, SMALL, false, 180.0);
                    let wide = tools.face.widest(&lines, SMALL, false) + 20.0;
                    if let Some((_, block)) = blocks.last_mut()
                        && let Kind::Box { wide: own, note, .. } = &mut block.kind
                        && note.is_none()
                    {
                        let side = if *left { &mut block.left } else { &mut block.right };
                        *side = *own / 2.0 + 18.0 + wide;
                        block.high = block.high.max(lines.len() as f32 * 16.0 + 12.0);
                        *note = Some((*left, lines, wide));
                    } else {
                        let kind = Kind::Box { lines, wide, colour: Some(tools.paint.note), note: None };
                        let high = tools.face.wrap(text, SMALL, false, 180.0).len() as f32 * LINE + 14.0;
                        let block = Block { left: wide / 2.0, right: wide / 2.0, high, open: true, kind };
                        blocks.push((std::mem::take(&mut before), block));
                    }
                }
                item => blocks.push((std::mem::take(&mut before), Block::new(item, tools))),
            }
        }
        let gap = |label: &Vec<String>| GAP + (label.len() as f32 * 15.0 - 10.0).max(0.0);
        let beside = |label: &Vec<String>| tools.face.widest(label, SMALL, false) + 10.0;
        let mut run = Self { left: 8.0, right: 8.0, high: 0.0, open: true, blocks, after: before };
        for (at, (label, block)) in run.blocks.iter().enumerate() {
            run.left = run.left.max(block.left);
            run.right = run.right.max(block.right).max(if label.is_empty() { 0.0 } else { beside(label) });
            run.high += block.high + if at > 0 { gap(label) } else { 0.0 };
        }
        if !run.after.is_empty() {
            run.right = run.right.max(beside(&run.after));
            run.high += gap(&run.after) - GAP + 14.0;
        }
        run.open = run.blocks.last().is_none_or(|last| last.1.open);
        run
    }
}

impl Block {
    fn new(item: &Item, tools: &Tools) -> Self {
        let even = |half: f32, high: f32, open: bool, kind: Kind| Self { left: half, right: half, high, open, kind };
        match item {
            Item::Start => even(DOT, 2.0 * DOT, true, Kind::Start),
            Item::Stop => even(DOT + 2.0, 2.0 * DOT + 4.0, false, Kind::Stop),
            Item::End => even(DOT + 2.0, 2.0 * DOT + 4.0, false, Kind::End),
            Item::Detach => even(4.0, 1.0, false, Kind::Nothing),
            Item::Break => even(24.0, 20.0, false, Kind::Break),
            Item::Spot(text) => even(12.0, 24.0, true, Kind::Spot(text.clone())),
            Item::Action { text, colour } => {
                let lines = tools.face.wrap(text, TEXT, false, 250.0);
                let wide = (tools.face.widest(&lines, TEXT, false) + 26.0).max(56.0);
                let high = lines.len() as f32 * LINE + 14.0;
                even(wide / 2.0, high, true, Kind::Box { lines, wide, colour: *colour, note: None })
            }
            Item::If { question, yes, no } => {
                let question = Question::new(question, tools);
                let ways: Vec<_> = [yes, no].map(|way| (label(&way.0, tools), Run::new(&way.1, tools))).into();
                let room = |label: &Vec<String>| {
                    question.half + if label.is_empty() { 14.0 } else { tools.face.widest(label, SMALL, false) + 20.0 }
                };
                let places =
                    [-(ways[0].1.right + 14.0).max(room(&ways[0].0)), (ways[1].1.left + 14.0).max(room(&ways[1].0))];
                Self::choice(question, ways, places.into(), true)
            }
            Item::Switch { question, cases } => {
                let question = Question::new(question, tools);
                let mut x = 0.0;
                let mut ways = Vec::new();
                let mut places = Vec::new();
                for (text, items) in cases {
                    let (label, mut run) = (label(text, tools), Run::new(items, tools));
                    // The label stands to the right of the way down.
                    run.right = run.right.max(tools.face.widest(&label, SMALL, false) + 10.0);
                    x += run.left;
                    places.push(x);
                    x += run.right + 24.0;
                    ways.push((label, run));
                }
                let middle = (places[0] + places[places.len() - 1]) / 2.0;
                let places = places.into_iter().map(|place| place - middle).collect();
                Self::choice(question, ways, places, false)
            }
            Item::While { question, yes, no, items, back } => {
                let (question, run) = (Question::new(question, tools), Run::new(items, tools));
                let (yes, no) = (label(yes, tools), label(no, tools));
                let back = back.as_ref().map(|text| step(text, tools));
                let more = back.as_ref().map_or(0.0, |back| back.1);
                let left = run.left.max(question.half + tools.face.widest(&no, SMALL, false)) + 22.0;
                let right =
                    run.right.max(question.half).max(tools.face.widest(&yes, SMALL, false) + 10.0) + 22.0 + more;
                let least = back.as_ref().map_or(0.0, |back| back.0.len() as f32 * LINE + 34.0);
                let gap = GAP + if yes.is_empty() { 0.0 } else { 4.0 };
                let high = question.high + gap + run.high.max(least) + 28.0;
                Self { left, right, high, open: true, kind: Kind::While { question, yes, no, run: run.into(), back } }
            }
            Item::Repeat { items, question, yes, no, back } => {
                let (question, run) = (Question::new(question, tools), Run::new(items, tools));
                let (yes, no) = (label(yes, tools), label(no, tools));
                let back = back.as_ref().map(|text| step(text, tools));
                let more = back.as_ref().map_or(0.0, |back| back.1);
                let left = run.left.max(question.half);
                let right = run.right.max(question.half + tools.face.widest(&yes, SMALL, false) + 8.0) + 22.0 + more;
                let least = back.as_ref().map_or(0.0, |back| back.0.len() as f32 * LINE + 20.0);
                let high =
                    16.0 + GAP + run.high.max(least) + GAP + question.high + if no.is_empty() { 0.0 } else { 16.0 };
                let right = right.max(tools.face.widest(&no, SMALL, false) + 10.0);
                Self { left, right, high, open: true, kind: Kind::Repeat { question, yes, no, run: run.into(), back } }
            }
            Item::Fork { thin, ways } => {
                let mut x = 0.0;
                let mut placed = Vec::new();
                for items in ways {
                    let run = Run::new(items, tools);
                    x += run.left.max(14.0);
                    placed.push(x);
                    x += run.right.max(14.0) + 24.0;
                }
                let wide = (x - 24.0).max(40.0);
                let runs = ways.iter().map(|items| Run::new(items, tools));
                let ways: Vec<(f32, Run)> = placed.into_iter().map(|place| place - wide / 2.0).zip(runs).collect();
                let high = ways.iter().map(|way| way.1.high).fold(0.0, f32::max) + 2.0 * GAP + 8.0;
                let open = ways.iter().any(|way| way.1.open);
                even(wide / 2.0, high, open, Kind::Fork { thin: *thin, ways, wide })
            }
            Item::Frame { name, items } => {
                let run = Run::new(items, tools);
                let name = crate::text::lines(name).join(" ");
                // The way goes through the frame, past its name.
                let left = (run.left + 14.0).max(tools.face.width(&name, SMALL, true) + 18.0);
                let right = run.right.max(left / 2.0) + 14.0;
                let (high, open) = (run.high + 56.0, run.open);
                Self { left, right, high, open, kind: Kind::Frame { name, run: run.into() } }
            }
            Item::Arrow(_) | Item::Note { .. } => even(0.0, 0.0, true, Kind::Nothing),
        }
    }

    fn choice(question: Question, ways: Vec<(Vec<String>, Run)>, places: Vec<f32>, sides: bool) -> Self {
        let deep = ways.iter().map(|way| way.1.high).fold(0.0, f32::max);
        let open = ways.iter().any(|way| way.1.open);
        let most = ways.iter().map(|way| way.0.len()).max().unwrap_or(0) as f32;
        let head = question.high + if sides { 18.0 } else { 34.0 + most * 15.0 };
        let high = head + deep + if open { 18.0 } else { 0.0 };
        let mut left = question.half;
        let mut right = question.half;
        for ((_, run), place) in ways.iter().zip(&places) {
            left = left.max(run.left - place);
            right = right.max(run.right + place);
        }
        let ways = ways.into_iter().zip(places).map(|((label, run), place)| (label, place, run)).collect();
        Self { left, right, high, open, kind: Kind::Choice { question, ways, sides } }
    }
}

/// A step on the way back: its lines and how wide it is.
fn step(text: &str, tools: &Tools) -> (Vec<String>, f32) {
    let lines = tools.face.wrap(text, TEXT, false, 160.0);
    let wide = tools.face.widest(&lines, TEXT, false) + 24.0;
    (lines, wide)
}

struct Pen<'a> {
    frames: Canvas,
    lines: Canvas,
    over: Canvas,
    tools: &'a Tools,
}

impl Pen<'_> {
    /// A line through `points` with round corners, with an arrow at its end that goes down.
    fn way(&mut self, points: &[(f32, f32)], arrow: bool) {
        let mut d = format!("M{} {}", num(points[0].0), num(points[0].1));
        for at in 1..points.len() {
            let (from, to) = (points[at - 1], points[at]);
            if at + 1 < points.len() {
                let next = points[at + 1];
                let near = |a: (f32, f32), b: (f32, f32)| {
                    let long = (b.0 - a.0).hypot(b.1 - a.1).max(0.01);
                    let share = (5.0 / long).min(0.5);
                    (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share)
                };
                let (a, b) = (near(to, from), near(to, next));
                d += &format!("L{} {}Q{} {} {} {}", num(a.0), num(a.1), num(to.0), num(to.1), num(b.0), num(b.1));
            } else {
                d += &format!("L{} {}", num(to.0), num(to.1 - if arrow { 6.0 } else { 0.0 }));
            }
        }
        self.lines.path(&d, Shape::line(self.tools.paint.wire).width(1.2));
        if arrow && let Some(end) = points.last() {
            arrow_down(&mut self.lines, end.0, end.1, self.tools.paint.wire);
        }
    }

    fn label(&mut self, lines: &[String], x: f32, y: f32) {
        let set = Type::new(SMALL, self.tools.paint.soft).rim(self.tools.paint.paper);
        for (at, line) in lines.iter().enumerate() {
            self.over.text(x, y + at as f32 * 15.0, line, set);
        }
    }

    fn run(&mut self, run: &Run, x: f32, mut y: f32) {
        for (at, (label, block)) in run.blocks.iter().enumerate() {
            if at > 0 {
                let next = y + GAP + (label.len() as f32 * 15.0 - 10.0).max(0.0);
                // After an end nothing leads on.
                if run.blocks[at - 1].1.open {
                    self.way(&[(x, y), (x, next)], !matches!(block.kind, Kind::Nothing));
                }
                self.label(label, x + 8.0, y + 16.0);
                y = next;
            }
            self.block(block, x, y);
            y += block.high;
        }
        if !run.after.is_empty() {
            self.way(&[(x, y), (x, y + run.after.len() as f32 * 15.0 + 4.0)], false);
            self.label(&run.after, x + 8.0, y + 14.0);
        }
    }

    fn question(&mut self, question: &Question, x: f32, y: f32) {
        let paint = &self.tools.paint;
        let (half, high) = (question.half, question.high);
        let nose = if question.lines.is_empty() { half } else { 10.0 };
        let d = format!(
            "M{} {}H{}L{} {}L{} {}H{}L{} {}Z",
            num(x - half + nose),
            num(y),
            num(x + half - nose),
            num(x + half),
            num(y + high / 2.0),
            num(x + half - nose),
            num(y + high),
            num(x - half + nose),
            num(x - half),
            num(y + high / 2.0)
        );
        self.over.path(&d, Shape::fill(paint.panel).stroke(paint.edge));
        self.over.block(x, y + high / 2.0, &question.lines, Type::new(SMALL, paint.ink).middle());
    }

    fn step(&mut self, lines: &[String], (x, y, wide, high): (f32, f32, f32, f32), colour: Option<Rgb>) {
        let paint = &self.tools.paint;
        let shape = Shape::fill(colour.unwrap_or(paint.panel)).stroke(paint.edge);
        self.over.rect(x - wide / 2.0, y, wide, high, 8.0, shape);
        let ink = colour.filter(|colour| *colour != paint.note).map_or(paint.ink, crate::paint::on);
        self.over.block(x, y + high / 2.0, lines, Type::new(TEXT, ink).middle());
    }

    fn block(&mut self, block: &Block, x: f32, y: f32) {
        let paint = &self.tools.paint;
        let bottom = y + block.high;
        match &block.kind {
            Kind::Nothing => {}
            Kind::Start => self.over.circle(x, y + DOT, DOT, Shape::fill(paint.ink)),
            Kind::Stop => {
                self.over.circle(x, y + DOT + 2.0, DOT + 1.0, Shape::fill(paint.paper).stroke(paint.ink).width(1.3));
                self.over.circle(x, y + DOT + 2.0, DOT - 3.0, Shape::fill(paint.ink));
            }
            Kind::End => {
                let (middle, arm) = (y + DOT + 2.0, 5.0);
                let line = Shape::line(paint.ink).width(1.6);
                self.over.circle(x, middle, DOT + 1.0, Shape::fill(paint.paper).stroke(paint.ink).width(1.3));
                self.over.line(x - arm, middle - arm, x + arm, middle + arm, line);
                self.over.line(x - arm, middle + arm, x + arm, middle - arm, line);
            }
            Kind::Break => {
                self.over.text(x, y + 14.0, "break", Type::new(SMALL, paint.soft).middle().italic(true));
            }
            Kind::Spot(text) => {
                self.over.circle(x, y + 12.0, 12.0, Shape::fill(paint.note).stroke(paint.note_edge));
                self.over.text(x, y + 16.0, text, Type::new(SMALL, paint.ink).middle());
            }
            Kind::Box { lines, wide, colour, note } => {
                self.step(lines, (x, y, *wide, block.high), *colour);
                if let Some((left, lines, note_wide)) = note {
                    let way = if *left { -1.0 } else { 1.0 };
                    let (edge, middle) = (x + way * wide / 2.0, y + block.high / 2.0);
                    let high = lines.len() as f32 * 16.0 + 12.0;
                    let start = edge + way * 18.0;
                    self.lines.line(edge, middle, start, middle, Shape::line(paint.note_edge).dash(true));
                    let from = if *left { start - note_wide } else { start };
                    let shape = Shape::fill(paint.note).stroke(paint.note_edge);
                    self.over.rect(from, middle - high / 2.0, *note_wide, high, 3.0, shape);
                    self.over.block(from + note_wide / 2.0, middle, lines, Type::new(SMALL, paint.ink).middle());
                }
            }
            Kind::Choice { question, ways, sides } => {
                self.question(question, x, y);
                let middle = y + question.high / 2.0;
                let most = ways.iter().map(|way| way.0.len()).max().unwrap_or(0) as f32;
                let top = y + question.high + if *sides { 18.0 } else { 34.0 + most * 15.0 };
                let bus = y + question.high + 14.0;
                for (at, (label, place, run)) in ways.iter().enumerate() {
                    let to = x + place;
                    let arrow = !run.blocks.is_empty();
                    // An empty way goes down to where the others end.
                    let end = if arrow { top } else { bottom };
                    if *sides {
                        let way = if at == 0 { -1.0 } else { 1.0 };
                        let edge = x + way * question.half;
                        if arrow || !block.open {
                            self.way(&[(edge, middle), (to, middle), (to, end)], arrow);
                        } else {
                            self.way(&[(edge, middle), (to, middle), (to, end), (x, end)], false);
                        }
                        let set = Type::new(SMALL, self.tools.paint.soft);
                        let set = if at == 0 { set.end() } else { set };
                        for (n, line) in label.iter().enumerate() {
                            let up = (label.len() - 1 - n) as f32 * 15.0;
                            self.over.text(edge + way * 6.0, middle - 5.0 - up, line, set);
                        }
                    } else {
                        let foot = y + question.high;
                        if (to - x).abs() < 0.5 {
                            self.way(&[(x, foot), (to, end)], arrow);
                        } else {
                            self.way(&[(x, foot), (x, bus), (to, bus), (to, end)], arrow);
                        }
                        self.label(label, to + 8.0, bus + 16.0);
                    }
                    if arrow {
                        self.run(run, to, top);
                    }
                    if arrow && run.open {
                        let low = top + run.high;
                        if (to - x).abs() < 0.5 {
                            self.way(&[(to, low), (x, bottom)], false);
                        } else {
                            self.way(&[(to, low), (to, bottom), (x, bottom)], false);
                        }
                    } else if !arrow && !*sides && (to - x).abs() >= 0.5 {
                        self.way(&[(to, bottom), (x, bottom)], false);
                    }
                }
            }
            Kind::While { question, yes, no, run, back } => {
                self.question(question, x, y);
                let middle = y + question.high / 2.0;
                let top = y + question.high + GAP + if yes.is_empty() { 0.0 } else { 4.0 };
                self.way(&[(x, y + question.high), (x, top)], !run.blocks.is_empty());
                self.label(yes, x + 8.0, y + question.high + 16.0);
                self.run(run, x, top);
                let low = bottom - 16.0;
                let side = x + block.right - back.as_ref().map_or(0.0, |back| back.1 / 2.0) - 8.0;
                if run.open {
                    self.way(
                        &[(x, top + run.high), (x, low), (side, low), (side, middle), (x + question.half, middle)],
                        false,
                    );
                    crate::sequence::arrow_side(
                        &mut self.lines,
                        x + question.half,
                        middle,
                        -1.0,
                        self.tools.paint.wire,
                    );
                    if let Some((lines, wide)) = back {
                        let high = lines.len() as f32 * LINE + 14.0;
                        self.step(lines, (side, (middle + low - high) / 2.0, *wide, high), None);
                    }
                }
                let out = x - block.left + 8.0;
                self.way(&[(x - question.half, middle), (out, middle), (out, bottom), (x, bottom)], false);
                let set = Type::new(SMALL, self.tools.paint.soft).end();
                for (n, line) in no.iter().enumerate() {
                    let up = (no.len() - 1 - n) as f32 * 15.0;
                    self.over.text(x - question.half - 4.0, middle - 5.0 - up, line, set);
                }
            }
            Kind::Repeat { question, yes, no, run, back } => {
                self.question(&Question { lines: Vec::new(), half: 8.0, high: 16.0 }, x, y);
                let top = y + 16.0 + GAP;
                self.way(&[(x, y + 16.0), (x, top)], !run.blocks.is_empty());
                self.run(run, x, top);
                let tail = if no.is_empty() { 0.0 } else { 16.0 };
                let ask = bottom - tail - question.high;
                if run.open {
                    self.way(&[(x, top + run.high), (x, ask)], true);
                }
                self.question(question, x, ask);
                let middle = ask + question.high / 2.0;
                let side = x + block.right - back.as_ref().map_or(0.0, |back| back.1 / 2.0) - 8.0;
                self.way(&[(x + question.half, middle), (side, middle), (side, y + 8.0), (x + 8.0, y + 8.0)], false);
                crate::sequence::arrow_side(&mut self.lines, x + 8.0, y + 8.0, -1.0, self.tools.paint.wire);
                self.label(yes, x + question.half + 5.0, middle - 5.0);
                if let Some((lines, wide)) = back {
                    let high = lines.len() as f32 * LINE + 14.0;
                    self.step(lines, (side, (middle + y + 8.0 - high) / 2.0, *wide, high), None);
                }
                if tail > 0.0 {
                    self.way(&[(x, bottom - tail), (x, bottom)], false);
                    self.label(no, x + 8.0, bottom - 1.0);
                }
            }
            Kind::Fork { thin, ways, wide } => {
                let high = if *thin { 1.2 } else { 4.0 };
                let bar = |canvas: &mut Canvas, y: f32| {
                    canvas.rect(x - wide / 2.0, y, *wide, high, high / 2.0, Shape::fill(paint.wire));
                };
                bar(&mut self.over, y);
                if block.open {
                    bar(&mut self.over, bottom - high);
                }
                let top = y + 4.0 + GAP;
                for (place, run) in ways {
                    let to = x + place;
                    if run.blocks.is_empty() {
                        self.way(&[(to, y + high), (to, bottom - high)], true);
                        continue;
                    }
                    self.way(&[(to, y + high), (to, top)], true);
                    self.run(run, to, top);
                    if run.open {
                        self.way(&[(to, top + run.high), (to, bottom - high)], true);
                    }
                }
            }
            Kind::Frame { name, run } => {
                let (left, wide) = (x - block.left, block.left + block.right);
                self.frames.rect(left, y, wide, block.high, 5.0, Shape::fill(paint.group).stroke(paint.grid));
                let set = Type::new(SMALL, paint.soft).bold();
                self.over.text(left + 10.0, y + 17.0, name, set);
                let top = y + 40.0;
                self.way(&[(x, y), (x, top)], !run.blocks.is_empty());
                self.run(run, x, top);
                if run.open {
                    self.way(&[(x, top + run.high), (x, bottom)], false);
                }
            }
        }
    }
}

//! Sequence diagrams: who says what to whom, one step under the other. Mermaid, js-sequence and PlantUML are all read
//! into the `Chart` below. The columns stand as far apart as the texts between them need.

mod heads;
pub mod js;

pub use heads::figure;

use crate::{
    Drawing, Style,
    paint::{Rgb, mix},
    svg::{Canvas, Shape, Tools, Type, num},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look {
    #[default]
    Box,
    Actor,
    Boundary,
    Control,
    Entity,
    Database,
    Queue,
    Collections,
}

#[derive(Clone, Debug, Default)]
pub struct Person {
    pub name: String,
    pub look: Look,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Of(usize),
    /// Out of the drawing.
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Head {
    #[default]
    None,
    Arrow,
    Open,
    Cross,
    Circle,
    HalfTop,
    HalfBottom,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub from: End,
    pub to: End,
    pub text: String,
    pub dashed: bool,
    pub head: Head,
    pub tail: Head,
    pub colour: Option<Rgb>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left(usize),
    Right(usize),
    Over(usize, usize),
}

#[derive(Clone, Debug)]
pub enum Step {
    Message(Message),
    Note {
        side: Side,
        text: String,
    },
    /// Points to another diagram.
    Ref {
        from: usize,
        to: usize,
        text: String,
    },
    /// Somebody begins to work, and stops.
    Start(usize),
    Stop(usize),
    /// A frame, `loop` or `alt`, and what is said of it.
    Open {
        word: String,
        text: String,
    },
    Else {
        text: String,
    },
    Close,
    /// Coloured ground.
    Band(Option<Rgb>),
    BandEnd,
    Create(usize),
    Destroy(usize),
    /// Numbers before the messages: the first one and the step, or none from here on.
    Number(Option<(f64, f64)>),
    Divider(String),
    Pause(String),
}

/// People who belong together.
#[derive(Clone, Debug)]
pub struct Group {
    pub text: String,
    pub colour: Option<Rgb>,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Chart {
    pub title: Option<String>,
    pub people: Vec<Person>,
    pub steps: Vec<Step>,
    pub groups: Vec<Group>,
}

/// The end of an arrow to the right, or to the left when `way` is minus one, for others who need one.
pub fn arrow_side(canvas: &mut Canvas, x: f32, y: f32, way: f32, colour: Rgb) {
    heads::arrow(canvas, Head::Arrow, x, y, way, colour);
}

pub fn arrow_down(canvas: &mut Canvas, x: f32, y: f32, colour: Rgb) {
    let d = format!("M{} {}L{} {}H{}Z", num(x), num(y), num(x - 3.8), num(y - 8.0), num(x + 3.8));
    canvas.path(&d, Shape::fill(colour));
}

const PAD: f32 = 12.0;
const TEXT: f32 = 13.0;
const SMALL: f32 = 12.0;
/// Between the boxes of two people.
const GAP: f32 = 28.0;
/// How far a message to oneself goes out.
const LOOP: f32 = 30.0;
/// Half a bar of work.
const BAR: f32 = 5.0;
const NEST: f32 = 4.0;
const TAB: f32 = 20.0;

/// A step with its text broken into lines and its place from left to right.
#[derive(Default)]
struct Laid {
    lines: Vec<String>,
    wide: f32,
    span: Option<(f32, f32)>,
}

pub fn draw(chart: &Chart, style: &Style) -> Drawing {
    let tools = Tools::new(style);
    let heads: Vec<heads::Head> = chart.people.iter().map(|person| heads::Head::new(person, &tools)).collect();
    let mut laid = texts(chart, &tools);
    let x = columns(chart, &heads, &laid);
    let (mut left, mut right) = spans(chart, &tools, &heads, &x, &mut laid);
    for group in &chart.groups {
        left = left.min(x[group.from] - heads[group.from].half - 10.0);
        right = right.max(x[group.to] + heads[group.to].half + 10.0);
    }
    let title = tools.face.wrap(chart.title.as_deref().unwrap_or_default(), 16.0, true, (right - left).max(320.0));
    let title_wide = tools.face.widest(&title, 16.0, true);
    if title_wide > right - left {
        let more = (title_wide - (right - left)) / 2.0;
        (left, right) = (left - more, right + more);
    }
    let shift = PAD - left;
    let mut pen = Pen {
        chart,
        tools: &tools,
        heads: &heads,
        laid: &laid,
        x: x.iter().map(|x| x + shift).collect(),
        shift,
        width: right - left + 2.0 * PAD,
        ..Pen::empty(chart, &tools, &heads, &laid)
    };
    pen.draw(&title)
}

fn texts(chart: &Chart, tools: &Tools) -> Vec<Laid> {
    let face = &tools.face;
    let set = |text: &str, size: f32, most: f32| {
        let lines = if text.trim().is_empty() { Vec::new() } else { face.wrap(text, size, false, most) };
        let wide = face.widest(&lines, size, false);
        Laid { lines, wide, span: None }
    };
    let steps = chart.steps.iter().map(|step| match step {
        Step::Message(message) => set(&message.text, TEXT, 360.0),
        Step::Note { text, side: Side::Over(a, b) } if a != b => set(text, SMALL, 420.0),
        Step::Note { text, .. } => set(text, SMALL, 220.0),
        Step::Ref { text, .. } => set(text, SMALL, 320.0),
        Step::Divider(text) | Step::Pause(text) => set(text, SMALL, 420.0),
        _ => Laid::default(),
    });
    steps.collect()
}

/// Where the lifelines stand, the first one at zero.
fn columns(chart: &Chart, heads: &[heads::Head], laid: &[Laid]) -> Vec<f32> {
    let mut needs: Vec<Vec<(usize, f32)>> = vec![Vec::new(); heads.len()];
    let mut need = |a: usize, b: usize, room: f32| {
        if b < heads.len() {
            needs[b].push((a, room));
        }
    };
    for (step, laid) in chart.steps.iter().zip(laid) {
        match step {
            Step::Message(Message { from: End::Of(a), to: End::Of(b), .. }) if a == b => {
                need(*a, a + 1, LOOP + laid.wide + 24.0);
            }
            Step::Message(Message { from: End::Of(a), to: End::Of(b), .. }) => {
                // To somebody who comes in with it the arrow ends at his box.
                let new = chart.steps.iter().any(|step| matches!(step, Step::Create(who) if who == b));
                let half = if new { heads[*b].half } else { 0.0 };
                need(*a.min(b), *a.max(b), laid.wide + 40.0 + half);
            }
            Step::Note { side: Side::Right(a), .. } => need(*a, a + 1, laid.wide + 48.0),
            Step::Note { side: Side::Left(a), .. } if *a > 0 => need(a - 1, *a, laid.wide + 48.0),
            Step::Note { side: Side::Over(a, b), .. } if a == b => {
                need(*a, a + 1, laid.wide / 2.0 + 24.0);
                if *a > 0 {
                    need(a - 1, *a, laid.wide / 2.0 + 24.0);
                }
            }
            Step::Note { side: Side::Over(a, b), .. } => need(*a, *b, laid.wide - 24.0),
            Step::Ref { from, to, .. } if from != to => need(*from, *to, laid.wide),
            _ => {}
        }
    }
    let mut x: Vec<f32> = Vec::with_capacity(heads.len());
    for (at, needs) in needs.iter().enumerate() {
        let near = if at == 0 { 0.0 } else { x[at - 1] + heads[at - 1].half + heads[at].half + GAP };
        let place = needs.iter().map(|&(before, room)| x[before] + room).fold(near, f32::max);
        x.push(place);
    }
    x
}

/// Finds out how far every step and every frame reaches, breaks the texts of the frames, and tells how far it all goes.
fn spans(chart: &Chart, tools: &Tools, heads: &[heads::Head], x: &[f32], laid: &mut [Laid]) -> (f32, f32) {
    let first = heads.first().map_or(0.0, |head| -head.half);
    let last = heads.last().map_or(0.0, |head| x[x.len() - 1] + head.half);
    let mut all = (first, last);
    let mut frames: Vec<(usize, Option<(f32, f32)>)> = Vec::new();
    let join = |a: Option<(f32, f32)>, b: (f32, f32)| Some(a.map_or(b, |a| (a.0.min(b.0), a.1.max(b.1))));
    for at in 0..chart.steps.len() {
        let wide = laid[at].wide;
        let span = match &chart.steps[at] {
            Step::Message(message) => Some(match (message.from, message.to) {
                (End::Of(a), End::Of(b)) if a == b => (x[a] - 8.0, x[a] + LOOP + wide + 18.0),
                (End::Of(a), End::Of(b)) => (x[a.min(b)] - 8.0, x[a.max(b)] + 8.0),
                (End::Left, End::Of(a)) | (End::Of(a), End::Left) => (x[a] - wide.max(20.0) - 40.0, x[a] + 8.0),
                (End::Right, End::Of(a)) | (End::Of(a), End::Right) => (x[a] - 8.0, x[a] + wide.max(20.0) + 40.0),
                _ => (first, last),
            }),
            Step::Note { side, .. } => Some(match *side {
                Side::Right(a) => (x[a] + 14.0, x[a] + wide + 34.0),
                Side::Left(a) => (x[a] - wide - 34.0, x[a] - 14.0),
                Side::Over(a, b) => {
                    let half = ((x[b] - x[a]) / 2.0 + 22.0).max(wide / 2.0 + 10.0);
                    let half = if a == b { wide / 2.0 + 10.0 } else { half };
                    let middle = (x[a] + x[b]) / 2.0;
                    (middle - half, middle + half)
                }
            }),
            Step::Ref { from, to, .. } => {
                let half = ((x[*to] - x[*from]) / 2.0 + 30.0).max(wide / 2.0 + 12.0).max(40.0);
                let middle = (x[*from] + x[*to]) / 2.0;
                Some((middle - half, middle + half))
            }
            Step::Open { .. } | Step::Band(_) => {
                frames.push((at, None));
                None
            }
            Step::Close | Step::BandEnd => {
                let Some((open, inside)) = frames.pop() else { continue };
                let (from, mut to) = inside.unwrap_or((first, last));
                let from = from - 10.0;
                to += 10.0;
                if let Step::Open { word, .. } = &chart.steps[open] {
                    let tab = tools.face.width(word, SMALL, true) + 24.0;
                    let parts: Vec<(usize, &String, f32)> = own_parts(&chart.steps, open, at)
                        .map(|(at, text)| (at, text, if at == open { tab } else { 0.0 }))
                        .collect();
                    for (_, text, before) in &parts {
                        let lines = crate::text::lines(text);
                        let wide = tools.face.widest(&lines, SMALL, false).min(220.0);
                        to = to.max(from + before + wide + 22.0);
                    }
                    for (at, text, before) in parts {
                        if !text.trim().is_empty() {
                            laid[at].lines = tools.face.wrap(text, SMALL, false, to - from - before - 18.0);
                        }
                    }
                }
                laid[open].span = Some((from, to));
                Some((from, to))
            }
            _ => None,
        };
        if let Some(span) = span {
            if laid[at].span.is_none() {
                laid[at].span = Some(span);
            }
            all = (all.0.min(span.0), all.1.max(span.1));
            if let Some((_, inside)) = frames.last_mut() {
                *inside = join(*inside, span);
            }
        }
    }
    all
}

/// The frame that opens at `open` and closes at `close`: where its own branches are, and their texts.
fn own_parts(steps: &[Step], open: usize, close: usize) -> impl Iterator<Item = (usize, &String)> {
    let mut depth = 0;
    (open..close).filter_map(move |at| match &steps[at] {
        Step::Open { text, .. } => {
            depth += 1;
            (depth == 1).then_some((at, text))
        }
        Step::Close => {
            depth -= 1;
            None
        }
        Step::Else { text } if depth == 1 => Some((at, text)),
        _ => None,
    })
}

struct Pen<'a> {
    chart: &'a Chart,
    tools: &'a Tools,
    heads: &'a [heads::Head],
    laid: &'a [Laid],
    x: Vec<f32>,
    shift: f32,
    width: f32,
    y: f32,
    /// Where the last arrow was, for a bar that begins or ends with it.
    arrow: Option<f32>,
    head_high: f32,
    /// From where to where everybody lives. None: he is not there yet, or still there.
    born: Vec<Option<f32>>,
    dead: Vec<Option<f32>>,
    /// Where the bars that are still open began.
    bars: Vec<Vec<f32>>,
    /// The step, the top, and whether it is a frame or a band.
    frames: Vec<(usize, f32)>,
    count: Option<(f64, f64)>,
    under: Canvas,
    lives: Canvas,
    done_bars: Vec<(usize, usize, f32, f32)>,
    boxes: Canvas,
    over: Canvas,
}

impl<'a> Pen<'a> {
    fn empty(chart: &'a Chart, tools: &'a Tools, heads: &'a [heads::Head], laid: &'a [Laid]) -> Self {
        let people = chart.people.len();
        Self {
            chart,
            tools,
            heads,
            laid,
            x: Vec::new(),
            shift: 0.0,
            width: 0.0,
            y: PAD,
            arrow: None,
            head_high: heads.iter().map(|head| head.high).fold(0.0, f32::max),
            born: vec![None; people],
            dead: vec![None; people],
            bars: vec![Vec::new(); people],
            frames: Vec::new(),
            count: None,
            under: Canvas::default(),
            lives: Canvas::default(),
            done_bars: Vec::new(),
            boxes: Canvas::default(),
            over: Canvas::default(),
        }
    }

    fn draw(&mut self, title: &[String]) -> Drawing {
        let paint = &self.tools.paint;
        let (ink, edge, soft) = (paint.ink, paint.edge, paint.soft);
        if self.chart.title.as_ref().is_some_and(|title| !title.trim().is_empty()) {
            let set = Type::new(16.0, ink).middle().bold();
            for line in title {
                self.over.text(self.width / 2.0, self.y + 16.0, line, set);
                self.y += 21.0;
            }
            self.y += 12.0;
        }
        let top = self.y;
        if !self.chart.groups.is_empty() {
            self.y += if self.chart.groups.iter().any(|group| !group.text.is_empty()) { 26.0 } else { 8.0 };
        }
        let late: Vec<usize> = self
            .chart
            .steps
            .iter()
            .filter_map(|step| if let Step::Create(who) = step { Some(*who) } else { None })
            .collect();
        let bottom = self.y + self.head_high;
        for who in 0..self.heads.len() {
            if !late.contains(&who) {
                self.heads[who].draw(&mut self.over, self.tools, self.x[who], bottom, true);
                self.born[who] = Some(bottom);
            }
        }
        self.y = bottom + 14.0;
        for at in 0..self.chart.steps.len() {
            self.step(at);
        }
        while let Some((at, y)) = self.frames.pop() {
            self.frame(at, y);
        }
        self.y += 14.0;
        let end = self.y;
        for who in 0..self.heads.len() {
            while let Some(from) = self.bars[who].pop() {
                self.done_bars.push((self.bars[who].len(), who, from, end - 6.0));
            }
            let born = self.born[who].unwrap_or(bottom);
            let dead = self.dead[who].unwrap_or(end);
            self.lives.line(self.x[who], born, self.x[who], dead, Shape::line(edge));
            if self.dead[who].is_none() {
                self.heads[who].draw(&mut self.over, self.tools, self.x[who], end, false);
            }
        }
        self.y = end + self.head_high;
        for group in &self.chart.groups {
            let from = self.x[group.from] - self.heads[group.from].half - 10.0;
            let to = self.x[group.to] + self.heads[group.to].half + 10.0;
            let ground = group.colour.map_or(paint.group, |colour| mix(colour, paint.paper, 0.18));
            let shape = Shape::fill(ground).stroke(paint.grid);
            self.under.rect(from, top, to - from, self.y + 8.0 - top, 6.0, shape);
            let text = crate::text::lines(&group.text).join(" ");
            self.over.text((from + to) / 2.0, top + 17.0, &text, Type::new(SMALL, soft).middle().bold());
        }
        self.y += if self.chart.groups.is_empty() { PAD } else { PAD + 8.0 };

        let mut all = std::mem::take(&mut self.under);
        all.add(std::mem::take(&mut self.lives));
        self.done_bars.sort_by_key(|bar| bar.0);
        for &(level, who, from, to) in &self.done_bars {
            let x = self.x[who] - BAR + level as f32 * NEST;
            all.rect(x, from, 2.0 * BAR, (to - from).max(8.0), 2.0, Shape::fill(paint.panel).stroke(edge));
        }
        all.add(std::mem::take(&mut self.boxes));
        all.add(std::mem::take(&mut self.over));
        all.finish(self.width, self.y, &self.tools.style)
    }

    fn step(&mut self, at: usize) {
        let chart = self.chart;
        let laid = &self.laid[at];
        let paint = &self.tools.paint;
        let (from, to) = laid.span.map_or((0.0, 0.0), |(from, to)| (from + self.shift, to + self.shift));
        let middle = (from + to) / 2.0;
        match &chart.steps[at] {
            Step::Message(message) => return self.message(at, message),
            Step::Note { .. } => {
                let high = laid.lines.len() as f32 * 16.0 + 12.0;
                self.y += 4.0;
                let shape = Shape::fill(paint.note).stroke(paint.note_edge);
                self.over.rect(from, self.y, to - from, high, 3.0, shape);
                self.over.block(middle, self.y + high / 2.0, &laid.lines, Type::new(SMALL, paint.ink).middle());
                self.y += high + 8.0;
            }
            Step::Ref { .. } => {
                let high = laid.lines.len() as f32 * 16.0 + 30.0;
                self.y += 4.0;
                let shape = Shape::fill(paint.paper).stroke(paint.edge);
                self.over.rect(from, self.y, to - from, high, 3.0, shape);
                tab(&mut self.over, self.tools, "ref", from, self.y);
                self.over.block(middle, self.y + high / 2.0 + 8.0, &laid.lines, Type::new(SMALL, paint.ink).middle());
                self.y += high + 8.0;
            }
            Step::Start(who) => {
                let y = self.arrow.unwrap_or(self.y);
                self.bars[*who].push(y);
                return;
            }
            Step::Stop(who) => {
                let y = self.arrow.unwrap_or(self.y);
                if let Some(from) = self.bars[*who].pop() {
                    self.done_bars.push((self.bars[*who].len(), *who, from, y));
                }
                return;
            }
            Step::Open { .. } => {
                self.y += 6.0;
                self.frames.push((at, self.y));
                self.y += TAB.max(laid.lines.len() as f32 * 16.0 + 4.0) + 6.0;
            }
            Step::Else { .. } => {
                self.y += 6.0;
                if let Some(&(open, _)) = self.frames.last()
                    && let Some((from, to)) = self.laid[open].span
                {
                    let (from, to) = (from + self.shift, to + self.shift);
                    self.boxes.line(from, self.y, to, self.y, Shape::line(paint.edge).dash(true));
                    let set = Type::new(SMALL, paint.soft).rim(paint.paper);
                    for (n, line) in laid.lines.iter().enumerate() {
                        self.over.text(from + 9.0, self.y + 15.0 + n as f32 * 16.0, line, set);
                    }
                }
                self.y += laid.lines.len() as f32 * 16.0 + 8.0;
            }
            Step::Band(_) => {
                self.y += 4.0;
                self.frames.push((at, self.y));
                self.y += 6.0;
            }
            Step::Close | Step::BandEnd => {
                if let Some((open, top)) = self.frames.pop() {
                    self.y += 4.0;
                    self.frame(open, top);
                    self.y += 8.0;
                }
            }
            Step::Create(who) => {
                if self.next_message(at, *who) {
                    return;
                }
                self.birth(*who, self.y + self.head_high / 2.0);
            }
            Step::Destroy(who) => {
                if !self.next_message(at, *who) {
                    self.death(*who, self.arrow.unwrap_or(self.y));
                }
                return;
            }
            Step::Number(count) => {
                self.count = *count;
                return;
            }
            Step::Divider(_) => {
                self.y += 12.0 + laid.lines.len() as f32 * 8.0;
                let line = Shape::line(paint.edge);
                self.boxes.line(PAD, self.y - 1.5, self.width - PAD, self.y - 1.5, line);
                self.boxes.line(PAD, self.y + 1.5, self.width - PAD, self.y + 1.5, line);
                let high = laid.lines.len() as f32 * 16.0 + 8.0;
                if !laid.lines.is_empty() {
                    let (x, wide) = (self.width / 2.0, laid.wide + 24.0);
                    let shape = Shape::fill(paint.panel).stroke(paint.edge);
                    self.over.rect(x - wide / 2.0, self.y - high / 2.0, wide, high, 3.0, shape);
                    self.over.block(x, self.y, &laid.lines, Type::new(SMALL, paint.ink).middle().bold());
                }
                self.y += 12.0 + laid.lines.len() as f32 * 8.0;
            }
            Step::Pause(_) => {
                let high = laid.lines.len() as f32 * 16.0 + 14.0;
                for x in &self.x {
                    self.boxes.line(*x, self.y, *x, self.y + high, Shape::line(paint.paper).width(2.0).dash(true));
                }
                let set = Type::new(SMALL, paint.soft).middle().rim(paint.paper);
                self.over.block(self.width / 2.0, self.y + high / 2.0, &laid.lines, set);
                self.y += high;
            }
        }
        self.arrow = None;
    }

    /// Whether `who` takes part in the message that comes right after this step.
    fn next_message(&self, at: usize, who: usize) -> bool {
        let next = self.chart.steps[at + 1..].iter().find(|step| !matches!(step, Step::Create(_) | Step::Destroy(_)));
        matches!(next, Some(Step::Message(message)) if message.to == End::Of(who) || message.from == End::Of(who))
    }

    /// Steps of a kind that stand right before this one.
    fn before(&self, at: usize) -> impl Iterator<Item = &'a Step> {
        self.chart.steps[..at].iter().rev().take_while(|step| matches!(step, Step::Create(_) | Step::Destroy(_)))
    }

    /// His box, the middle of it at `y`.
    fn birth(&mut self, who: usize, y: f32) {
        let head = &self.heads[who];
        let bottom = y + head.high / 2.0;
        head.draw(&mut self.over, self.tools, self.x[who], bottom, true);
        self.born[who] = Some(bottom);
        self.y = self.y.max(bottom + 8.0);
    }

    fn death(&mut self, who: usize, y: f32) {
        if self.dead[who].is_some() {
            return;
        }
        // Somebody may go as soon as he has come.
        let y = self.born[who].map_or(y, |born| y.max(born + 14.0));
        while let Some(from) = self.bars[who].pop() {
            self.done_bars.push((self.bars[who].len(), who, from, y));
        }
        self.dead[who] = Some(y);
        let (x, shape) = (self.x[who], Shape::line(self.tools.paint.wire).width(1.5));
        self.over.line(x - 6.0, y - 6.0, x + 6.0, y + 6.0, shape);
        self.over.line(x + 6.0, y - 6.0, x - 6.0, y + 6.0, shape);
        self.y = self.y.max(y + 12.0);
    }

    fn message(&mut self, at: usize, message: &Message) {
        let laid = &self.laid[at];
        let paint = &self.tools.paint;
        let colour = message.colour.unwrap_or(paint.wire);
        let set = Type::new(TEXT, paint.ink);
        let high = laid.lines.len() as f32 * set.step();
        let created = match message.to {
            End::Of(who) => self.before(at).any(|step| matches!(step, Step::Create(new) if *new == who)).then_some(who),
            _ => None,
        };
        let killed: Vec<usize> =
            self.before(at).filter_map(|step| if let Step::Destroy(who) = step { Some(*who) } else { None }).collect();
        // The bars that begin with this arrow are there already when it arrives.
        let level = |who: usize| {
            let begun = self.chart.steps[at + 1..].iter().take_while(|step| matches!(step, Step::Start(_)));
            self.bars[who].len() + begun.filter(|step| matches!(step, Step::Start(new) if *new == who)).count()
        };
        // The edge of somebody's line or bar on the side the arrow is.
        let edge = |who: usize, right: bool, level: usize| match (level, right) {
            (0, _) => self.x[who],
            (level, true) => self.x[who] + BAR + (level - 1) as f32 * NEST,
            (_, false) => self.x[who] - BAR,
        };
        let number = self.count;
        let y;
        if let (End::Of(who), End::Of(other)) = (message.from, message.to)
            && who == other
        {
            let tall = (high - 2.0).max(16.0);
            self.y += 8.0;
            y = self.y;
            let begin = edge(who, true, self.bars[who].len());
            let end = edge(who, true, level(who));
            let out = self.x[who] + LOOP;
            let back = if message.head == Head::Arrow { end + 6.0 } else { end };
            self.over.path(
                &format!(
                    "M{} {}H{}Q{} {} {} {}V{}Q{} {} {} {}H{}",
                    num(begin),
                    num(y),
                    num(out - 4.0),
                    num(out),
                    num(y),
                    num(out),
                    num(y + 4.0),
                    num(y + tall - 4.0),
                    num(out),
                    num(y + tall),
                    num(out - 4.0),
                    num(y + tall),
                    num(back)
                ),
                Shape::line(colour).dash(message.dashed),
            );
            heads::arrow(&mut self.over, message.head, end, y + tall, -1.0, colour);
            self.over.block(out + 8.0, y + tall / 2.0, &laid.lines, set);
            self.y = y + tall + 10.0;
            self.arrow = Some(y + tall);
        } else {
            self.y += 4.0 + high;
            if let Some(who) = created {
                self.y = self.y.max(self.y - high + self.heads[who].high / 2.0);
            }
            self.y += 4.0;
            y = self.y;
            let (from, to) = laid.span.map_or((0.0, 0.0), |(from, to)| (from + self.shift, to + self.shift));
            let place = |end: End, other: End, level: usize| match end {
                End::Of(who) => {
                    let right = match other {
                        End::Of(other) => other > who,
                        End::Left => false,
                        End::Right => true,
                    };
                    match created {
                        Some(new) if new == who => self.x[who] + self.heads[who].half * if right { 1.0 } else { -1.0 },
                        _ => edge(who, right, level),
                    }
                }
                End::Left => from,
                End::Right => to,
            };
            let of = |end: End, arrives: bool| match end {
                End::Of(who) if arrives => level(who),
                End::Of(who) => self.bars[who].len(),
                _ => 0,
            };
            let begin = place(message.from, message.to, of(message.from, false));
            let end = place(message.to, message.from, of(message.to, true));
            let way = if end >= begin { 1.0 } else { -1.0 };
            let trim = |head: Head| if matches!(head, Head::Arrow | Head::Circle) { 7.0 } else { 0.0 };
            self.over.line(
                begin + way * trim(message.tail),
                y,
                end - way * trim(message.head),
                y,
                Shape::line(colour).dash(message.dashed),
            );
            heads::arrow(&mut self.over, message.head, end, y, way, colour);
            heads::arrow(&mut self.over, message.tail, begin, y, -way, colour);
            let far = matches!((message.from, message.to), (End::Of(a), End::Of(b)) if a.abs_diff(b) > 1);
            let set = if far { set.middle().rim(paint.paper) } else { set.middle() };
            for (n, line) in laid.lines.iter().enumerate() {
                let up = (laid.lines.len() - 1 - n) as f32 * set.step();
                self.over.text((begin + end) / 2.0, y - 6.0 - up, line, set);
            }
            self.y = y + 10.0;
            self.arrow = Some(y);
            if let Some(who) = created {
                self.birth(who, y);
            }
        }
        if let Some((now, step)) = number {
            self.count = Some((now + step, step));
            let start = match message.from {
                End::Of(who) => self.x[who],
                End::Left => laid.span.map_or(0.0, |span| span.0) + self.shift,
                End::Right => laid.span.map_or(0.0, |span| span.1) + self.shift,
            };
            let text = format!("{}", (now * 100.0).round() / 100.0);
            let wide = self.tools.face.width(&text, 10.0, false).max(8.0) + 8.0;
            let shape = Shape::fill(paint.paper).stroke(paint.edge);
            self.over.rect(start - wide / 2.0, y - 8.0, wide, 16.0, 8.0, shape);
            self.over.text(start, y + 3.5, &text, Type::new(10.0, paint.soft).middle());
        }
        for who in killed {
            self.death(who, y);
        }
    }

    fn frame(&mut self, open: usize, top: f32) {
        let Some((from, to)) = self.laid[open].span else { return };
        let (from, to) = (from + self.shift, to + self.shift);
        let paint = &self.tools.paint;
        match &self.chart.steps[open] {
            Step::Band(colour) => {
                let share = if self.tools.style.dark { 0.25 } else { 0.4 };
                let ground = colour.map_or(paint.panel, |colour| mix(colour, paint.paper, share));
                // The bands inside are done before the one around them.
                let mut under = Canvas::default();
                under.rect(from, top, to - from, self.y - top, 3.0, Shape::fill(ground));
                under.add(std::mem::take(&mut self.under));
                self.under = under;
            }
            Step::Open { word, .. } => {
                self.boxes.rect(from, top, to - from, self.y - top, 3.0, Shape::line(paint.edge));
                let wide = tab(&mut self.over, self.tools, word, from, top);
                let set = Type::new(SMALL, paint.soft).rim(paint.paper);
                for (n, line) in self.laid[open].lines.iter().enumerate() {
                    self.over.text(from + wide + 8.0, top + 14.5 + n as f32 * 16.0, line, set);
                }
            }
            _ => {}
        }
    }
}

/// The word in the corner of a frame.
fn tab(canvas: &mut Canvas, tools: &Tools, word: &str, x: f32, y: f32) -> f32 {
    let paint = &tools.paint;
    let wide = tools.face.width(word, SMALL, true) + 16.0;
    let (right, low) = (x + wide, y + TAB);
    let d = format!(
        "M{} {}H{}V{}L{} {}H{}Z",
        num(x),
        num(y),
        num(right),
        num(low - 6.0),
        num(right - 6.0),
        num(low),
        num(x)
    );
    canvas.path(&d, Shape::fill(paint.panel).stroke(paint.edge));
    canvas.text(x + 7.0, y + 14.0, word, Type::new(SMALL, paint.ink).bold());
    wide
}

//! The drawing under way: shapes and text in the order they come, one element each.

use std::fmt::Write as _;

use crate::{
    Drawing, Style,
    paint::{Paint, Rgb, hex},
    text::{Face, escape},
};

/// Everything is laid out for text of this size and scaled to the page's in the end.
pub const BASE: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// How text is set.
#[derive(Clone, Copy, Debug)]
pub struct Type {
    pub size: f32,
    pub colour: Rgb,
    pub anchor: Anchor,
    pub bold: bool,
    pub italic: bool,
    /// A rim in the colour of the page, for text that lies on lines.
    pub rim: Option<Rgb>,
}

impl Type {
    pub fn new(size: f32, colour: Rgb) -> Self {
        Self { size, colour, anchor: Anchor::Start, bold: false, italic: false, rim: None }
    }

    pub fn middle(self) -> Self {
        Self { anchor: Anchor::Middle, ..self }
    }

    pub fn end(self) -> Self {
        Self { anchor: Anchor::End, ..self }
    }

    pub fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub fn italic(self, italic: bool) -> Self {
        Self { italic, ..self }
    }

    pub fn rim(self, colour: Rgb) -> Self {
        Self { rim: Some(colour), ..self }
    }

    /// From one baseline to the next.
    pub fn step(&self) -> f32 {
        (self.size * 1.3).round()
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Shape {
    pub fill: Option<Rgb>,
    pub stroke: Option<Rgb>,
    pub width: f32,
    pub dash: Option<(f32, f32)>,
    /// Of the fill.
    pub opacity: Option<f32>,
}

impl Shape {
    pub fn fill(colour: Rgb) -> Self {
        Self { fill: Some(colour), width: 1.0, ..Self::default() }
    }

    pub fn line(colour: Rgb) -> Self {
        Self { stroke: Some(colour), width: 1.0, ..Self::default() }
    }

    pub fn stroke(self, colour: Rgb) -> Self {
        Self { stroke: Some(colour), ..self }
    }

    pub fn width(self, width: f32) -> Self {
        Self { width, ..self }
    }

    pub fn dash(self, on: bool) -> Self {
        Self { dash: on.then_some((4.0, 3.0)), ..self }
    }

    pub fn opacity(self, opacity: f32) -> Self {
        Self { opacity: Some(opacity), ..self }
    }

    fn write(&self, out: &mut String) {
        match self.fill {
            Some(colour) => _ = write!(out, " fill=\"{}\"", hex(colour)),
            None => out.push_str(" fill=\"none\""),
        }
        if let Some(opacity) = self.opacity {
            _ = write!(out, " fill-opacity=\"{}\"", num(opacity));
        }
        if let Some(colour) = self.stroke {
            _ = write!(out, " stroke=\"{}\" stroke-width=\"{}\"", hex(colour), num(self.width));
            if let Some((on, off)) = self.dash {
                _ = write!(out, " stroke-dasharray=\"{} {}\"", num(on), num(off));
            }
        }
        out.push_str("/>");
    }
}

#[derive(Default, Debug)]
pub struct Canvas {
    pub body: String,
}

impl Canvas {
    /// More than will be shown is not drawn: a few thousand pauses of a few thousand people would fill the memory.
    fn is_full(&self) -> bool {
        self.body.len() > crate::HEAVIEST
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, round: f32, shape: Shape) {
        if self.is_full() {
            return;
        }
        _ = write!(
            self.body,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"",
            num(x),
            num(y),
            num(w.max(0.0)),
            num(h.max(0.0))
        );
        if round > 0.0 {
            _ = write!(self.body, " rx=\"{}\"", num(round));
        }
        shape.write(&mut self.body);
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, shape: Shape) {
        if self.is_full() {
            return;
        }
        self.path(&format!("M{} {}L{} {}", num(x1), num(y1), num(x2), num(y2)), shape);
    }

    pub fn path(&mut self, d: &str, shape: Shape) {
        if self.is_full() {
            return;
        }
        _ = write!(self.body, "<path d=\"{d}\"");
        if shape.stroke.is_some() {
            self.body.push_str(" stroke-linejoin=\"round\"");
        }
        shape.write(&mut self.body);
    }

    pub fn circle(&mut self, x: f32, y: f32, r: f32, shape: Shape) {
        if self.is_full() {
            return;
        }
        _ = write!(self.body, "<circle cx=\"{}\" cy=\"{}\" r=\"{}\"", num(x), num(y), num(r));
        shape.write(&mut self.body);
    }

    /// One line, `y` is its baseline.
    pub fn text(&mut self, x: f32, y: f32, text: &str, set: Type) {
        if text.trim().is_empty() || self.is_full() {
            return;
        }
        _ = write!(self.body, "<text x=\"{}\" y=\"{}\" font-size=\"{}\"", num(x), num(y), num(set.size));
        self.set(set);
        self.body.push('>');
        escape(text, &mut self.body);
        self.body.push_str("</text>");
    }

    /// Text that goes up, its middle at `x`, `y`.
    pub fn text_up(&mut self, x: f32, y: f32, text: &str, set: Type) {
        self.turned(x, y, -90.0, text, set);
    }

    pub fn turned(&mut self, x: f32, y: f32, angle: f32, text: &str, set: Type) {
        if self.is_full() {
            return;
        }
        let (x, y) = (num(x), num(y));
        _ = write!(
            self.body,
            "<text transform=\"translate({x} {y}) rotate({})\" font-size=\"{}\"",
            num(angle),
            num(set.size)
        );
        self.set(set);
        self.body.push('>');
        escape(text, &mut self.body);
        self.body.push_str("</text>");
    }

    fn set(&mut self, set: Type) {
        _ = write!(self.body, " fill=\"{}\"", hex(set.colour));
        match set.anchor {
            Anchor::Start => {}
            Anchor::Middle => self.body.push_str(" text-anchor=\"middle\""),
            Anchor::End => self.body.push_str(" text-anchor=\"end\""),
        }
        if set.bold {
            self.body.push_str(" font-weight=\"bold\"");
        }
        if set.italic {
            self.body.push_str(" font-style=\"italic\"");
        }
        if let Some(colour) = set.rim {
            _ = write!(
                self.body,
                " stroke=\"{}\" stroke-width=\"4\" stroke-linejoin=\"round\" paint-order=\"stroke\"",
                hex(colour)
            );
        }
    }

    /// Lines under each other, the middle of the block at `y`.
    pub fn block(&mut self, x: f32, y: f32, lines: &[String], set: Type) {
        let step = set.step();
        let first = y - step * (lines.len() as f32 - 1.0) / 2.0 + set.size * 0.35;
        for (at, line) in lines.iter().enumerate() {
            self.text(x, first + at as f32 * step, line, set);
        }
    }

    pub fn add(&mut self, other: Canvas) {
        self.body.push_str(&other.body);
    }

    pub fn finish(self, width: f32, height: f32, style: &Style) -> Drawing {
        wrap(&self.body, width, height, style)
    }
}

/// A finished drawing around elements laid out in `width` and `height` for text of the base size.
pub fn wrap(body: &str, width: f32, height: f32, style: &Style) -> Drawing {
    let (width, height) = (width.ceil().max(1.0), height.ceil().max(1.0));
    let scale = if style.font_size.is_finite() { style.font_size.clamp(6.0, 72.0) } else { BASE } / BASE;
    let (wide, high) = ((width * scale).round(), (height * scale).round());
    let mut svg = String::with_capacity(body.len() + 256);
    _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{high}\" viewBox=\"0 0 {width} {height}\" \
         font-size=\"{BASE}\" font-family=\""
    );
    escape(&style.font, &mut svg);
    svg.push_str("\">");
    svg.push_str(body);
    svg.push_str("</svg>");
    Drawing { svg, width: wide, height: high }
}

/// A number with two places at most.
pub fn num(value: f32) -> String {
    if !value.is_finite() {
        return "0".into();
    }
    let hundredths = (value as f64 * 100.0).round() / 100.0;
    if hundredths == 0.0 { "0".into() } else { format!("{hundredths}") }
}

/// What every drawing here needs.
pub struct Tools {
    pub paint: Paint,
    pub face: Face,
    pub style: Style,
}

impl Tools {
    pub fn new(style: &Style) -> Self {
        Self { paint: Paint::new(style), face: Face::of(&style.font), style: style.clone() }
    }
}

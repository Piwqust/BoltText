//! Blocks of several lines: code on its panel, and what is shown finished while the caret is elsewhere —
//! formulas, diagrams, pages of HTML.
//!
//! The drawing of such a block belongs to its first line, the other lines take no height. With the caret in
//! it the block is its source again, and the drawing stands under the last line.

use std::{ops::Range, rc::Rc, sync::Arc};

use gpui_kit::RenderImage;
use letterpin_core::markdown::{Line, LineKind, Page};

use super::{
    layout::{Along, Drawing, Env, Face, Flow, LineLayout, Mark, Object, Rect, Rows, Style, Thing},
    live::{Picture, Source, put},
    math::{Formula, Made},
};
use crate::{i18n::t, theme::mix};

/// The room around the text of a code block.
const PAD: f32 = 18.0;
/// So many headings and no more are listed where the text says `[TOC]`.
const MOST_ENTRIES: usize = 400;

/// A diagram as a picture, with its size in points.
pub struct Sketch {
    pub image: Arc<RenderImage>,
    /// What it was painted from, to paint it larger.
    pub svg: Arc<str>,
    pub paper: [u8; 3],
    pub width: f32,
    pub height: f32,
}

#[derive(Clone)]
pub enum Shown {
    Formula(Rc<Formula>),
    Sketch(Rc<Sketch>),
    /// The number of the block among those of HTML.
    Page(usize),
}

/// A block that is shown finished.
pub struct Closed {
    pub shown: Shown,
    pub lines: Range<usize>,
    /// How many bytes the lines have, and between which places the text itself stands in them.
    pub len: usize,
    pub start: usize,
    pub enter: usize,
}

/// A line on the panel of a code block.
pub struct Panel<'a> {
    /// Whether it is the first line of the block, and the last.
    pub ends: (bool, bool),
    /// It holds nothing but the sign the block begins or ends with.
    pub fence: bool,
    /// Said in the corner.
    pub label: &'a str,
    /// Which line of the code this is, and how many there are.
    pub number: Option<(usize, usize)>,
}

impl Env<'_> {
    fn pad(&self) -> f32 {
        (PAD * self.ty.zoom).round()
    }

    /// How wide the text of a line may be: less in a list or a quote.
    pub fn room(&self, line: &Line) -> f32 {
        (self.width - self.indent(line)).max(60.0)
    }

    pub fn indent(&self, line: &Line) -> f32 {
        let size = self.ty.text_size;
        line.quote as f32 * (size * 1.15).round() + line.lists as f32 * (size * 1.6).round()
    }

    /// A formula in a line of its own, as large as there is room for.
    pub fn formula_alone(&self, source: &str, room: f32) -> Made {
        let size = (self.ty.text_size * 1.21).round();
        let made = self.maths.get(self.system, source, size, true)?;
        let wide = made.width + made.tag.as_ref().map_or(0.0, |t| t.width + size);
        if wide <= room {
            return Ok(made);
        }
        self.maths.get(self.system, source, (size * room / wide * 2.0).floor() / 2.0, true)
    }

    pub fn panel_line(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, width: f32, panel: Panel<'_>) {
        let size = self.ty.small_code();
        let mut height = self.ty.small_code_line();
        let prefix = s.line.prefix as usize;
        let mut flow = Flow::default();
        flow.hide(0..prefix);
        let text = &s.text[prefix..];
        let base = Style::new(Face::Code, size, self.look.ink);
        let (first, last) = panel.ends;
        let pad = self.pad();
        let edge = (pad * 0.7).round();
        let mut y = if first { edge } else { 0.0 };
        let mut below = if last { edge } else { 0.0 };
        if panel.fence {
            let faint = Style { colour: self.look.faint, ..base.sized(if first { 1.0 } else { 0.72 }) };
            if s.block_touched {
                flow.show(prefix, text, faint);
            } else {
                flow.hide(prefix..s.text.len());
                flow.show(s.text.len(), "", faint);
            }
            // The fences are the room above and below the code. The last one says nothing: it is a narrow margin, as wide
            // with the caret in the block as without it.
            (y, below, height) =
                if first { (6.0, 2.0, (height * 0.84).round()) } else { (0.0, 3.0, (height * 0.55).round()) };
        } else {
            self.coloured(&mut flow, text, prefix, s.spans, base);
        }
        if !panel.label.is_empty() && !s.block_touched {
            let line = self.word(panel.label, &Style::new(Face::Text, (size * 0.86).round(), self.look.soft));
            let x = left + width - pad * 0.8 - f32::from(line.width());
            out.marks.push(Mark::Label { x, y: 3.0, height, line: Box::new(line) });
        }
        let mut gutter = 0.0;
        if let Some((number, count)) = panel.number {
            let look = Style { colour: mix(self.look.faint, self.look.panel, 0.85), ..base.sized(0.88) };
            let digits = count.max(1).ilog10() as usize + 1;
            let room = self.letter_width(&look) * digits as f32;
            gutter = room.ceil() + pad * 0.75;
            if !panel.fence {
                let line = self.word(&(number + 1).to_string(), &look);
                let x = left + pad + room - f32::from(line.width());
                out.marks.push(Mark::Label { x, y, height, line: Box::new(line) });
            }
        }
        let begin = left + pad + gutter;
        let code = matches!(s.line.kind, LineKind::Code { .. });
        let cut = s.ways.cut_code.filter(|_| code);
        let room = cut.is_none().then_some(width - pad * 2.0 - gutter);
        let rows = Rows { width: room, height, hang: true, along: Along::Start };
        let block = self.block(flow, begin - cut.unwrap_or(0.0), y, rows);
        out.clip = cut.map(|_| (begin - 2.0, left + width - 6.0));
        out.height = y + block.height() + below;
        out.blocks.push(block);
        let radius = pad * 0.55;
        let (top, bottom) = (if first { radius } else { 0.0 }, if last { radius } else { 0.0 });
        let rect = Rect { x: left, y: 0.0, w: width, h: out.height };
        out.marks.insert(0, Mark::Plate { rect, colour: self.look.panel, radii: [top, top, bottom, bottom] });
    }

    /// The first line of a block that is shown finished.
    pub fn closed(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, width: f32, closed: &Closed, base: Style) {
        let rect = match &closed.shown {
            Shown::Page(page) => {
                self.page(s, out, left, width, &s.doc.pages[*page], base);
                Rect { x: left, y: 0.0, w: width, h: out.height }
            }
            shown => {
                let rect = self.shown(out, left, 0.0, width, shown);
                out.height = rect.h;
                rect
            }
        };
        let Closed { ref lines, len, start, enter, .. } = *closed;
        out.drawn = Some(Drawing { lines: lines.clone(), len, rect, start, enter });
    }

    /// A formula or a diagram in the middle of the page. Gives back the room it has taken.
    fn shown(&self, out: &mut LineLayout, left: f32, y: f32, width: f32, shown: &Shown) -> Rect {
        let air = (self.ty.text_line() * 0.42).round();
        let object = match shown {
            Shown::Formula(formula) => Object::formula(formula.clone(), self.look.ink),
            Shown::Sketch(sketch) => {
                let share = (width / sketch.width).min(1.0);
                let kind = Thing::Picture(sketch.image.clone(), 0.0);
                Object { width: sketch.width * share, up: sketch.height * share, down: 0.0, kind }
            }
            Shown::Page(_) => return Rect { x: left, y, w: 0.0, h: 0.0 },
        };
        let tag = match shown {
            Shown::Formula(formula) => formula.tag.clone(),
            _ => None,
        };
        let height = (object.up + object.down).ceil() + air * 2.0;
        let base = (y + air + object.up).round();
        if let Some(tag) = tag {
            let object = Object::formula(tag, self.look.ink);
            out.marks.push(Mark::Object { x: left + width - object.width, y: base, object });
        }
        let x = left + put(Along::Center, width, object.width);
        out.marks.push(Mark::Object { x, y: base, object });
        Rect { x: left, y, w: width, h: height }
    }

    /// Under the last line of a block that is being written: what it looks like, or what is wrong.
    pub fn under(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, width: f32) {
        if let Some(note) = &s.note {
            let style = Style::new(Face::Text, self.ty.text_size, self.look.red).sized(0.78);
            let height = (style.size * 1.7).round();
            let mut flow = Flow::default();
            flow.show(0, note, style);
            let pad = self.pad();
            let rows = Rows { width: Some(width - pad * 2.0), height, hang: false, along: Along::Start };
            let block = self.block(flow, left + pad, out.height + 6.0, rows);
            for (row, (x, down, line)) in block.rows.iter().flat_map(|row| row.pieces().map(move |p| (row, p))) {
                let (x, y) = (block.x + x, block.y + down);
                out.marks.push(Mark::Label { x, y, height: row.line, line: Box::new(line.clone()) });
            }
            out.height += 6.0 + block.height();
        }
        if let Some(shown) = &s.under {
            let rect = self.shown(out, left, out.height, width, shown);
            out.height += rect.h;
        }
    }

    fn page(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, width: f32, page: &Page, base: Style) {
        let inlines = s.doc.inlines_of(page.lines.clone());
        let mut y = 0.0;
        for (number, paragraph) in page.paragraphs.iter().enumerate() {
            let range = paragraph.range.start - s.start..paragraph.range.end - s.start;
            let from = inlines.partition_point(|i| i.range.end <= paragraph.range.start);
            let to = inlines.partition_point(|i| i.range.start < paragraph.range.end);
            let inside = &inlines[from.min(to)..to];
            let (flow, height) = self.paragraph(s, range, inside, paragraph.level, base, width);
            if flow.is_empty() {
                // Nothing but `<br>` is empty rows.
                let rows =
                    self.block(flow, left, y, Rows { width: None, height, hang: false, along: Along::Start }).rows;
                y += if rows.len() > 1 { height * rows.len() as f32 } else { 0.0 };
                continue;
            }
            if number > 0 && y > 0.0 {
                y += (self.ty.text_line() * 0.5).round();
            }
            // A picture by itself says where it wants to stand.
            let own = match inside {
                [one] if one.range == paragraph.range => self.picture_info(s.doc, one).and_then(|p| p.align),
                _ => None,
            };
            let along = Along::from(own.unwrap_or(paragraph.align));
            let block = self.block(flow, left, y, Rows { width: Some(width), height, hang: false, along });
            y += block.height();
            out.blocks.push(block);
        }
        out.height = y;
    }

    /// The headings of the text, each leading to its place.
    pub fn contents(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, width: f32, small: Style) {
        let prefix = s.line.prefix as usize;
        let mut flow = Flow::default();
        flow.hide(0..prefix);
        let line = self.ty.text_line();
        let row = (line * 0.94).round();
        if s.touched {
            flow.show(prefix, &s.text[prefix..], small);
        } else {
            let title = Style { weight: 600.0, colour: self.look.soft, ..Style::new(Face::Text, 0.0, self.look.soft) };
            let title = Style { size: (self.ty.text_size * 0.82).round(), ..title };
            flow.replace(prefix..s.text.len(), t("Contents", "Оглавление"), title);
        }
        let rows = Rows { width: None, height: row, hang: false, along: Along::Start };
        let block = self.block(flow, left, 0.0, rows);
        let mut y = block.height();
        out.blocks.push(block);
        let headings = &s.doc.headings;
        let least = headings.iter().map(|h| h.level).min().unwrap_or(1);
        for heading in headings.iter().filter(|h| !h.title.trim().is_empty()).take(MOST_ENTRIES) {
            let x = left + (heading.level - least) as f32 * (self.ty.text_size * 1.3).round();
            let colour = if heading.level == least { self.look.ink } else { self.look.soft };
            let style = Style::new(Face::Text, self.ty.text_size, colour).sized(0.94);
            let mut word = self.word(heading.title.trim(), &style);
            let room = (left + width - x).max(40.0);
            if f32::from(word.width()) > room {
                let end = word.index_for_x(gpui_kit::px(room - style.size)).unwrap_or(0);
                let title = heading.title.trim();
                word = self.word(&format!("{}…", title[..title.floor_char_boundary(end)].trim_end()), &style);
            }
            let rect = Rect { x, y, w: f32::from(word.width()), h: row };
            out.marks.push(Mark::Entry { rect, line: heading.line });
            out.marks.push(Mark::Label { x, y, height: row, line: Box::new(word) });
            y += row;
        }
        out.height = y;
    }

    /// Stands where a picture would be: it is not there, not here yet, or on the internet.
    pub fn frame(
        &self,
        picture: &Picture,
        address: &str,
        alt: &str,
        room: f32,
        alone: bool,
        size: Option<(f32, f32)>,
    ) -> Object {
        let style = Style::new(Face::Text, self.ty.text_size, self.look.soft).sized(0.8);
        let words = match picture {
            Picture::Loading | Picture::Ready(..) => String::new(),
            _ if !alone => {
                let name = address.split(['?', '#']).next().unwrap_or(address).trim_end_matches('/');
                let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
                if alt.is_empty() { name.to_string() } else { alt.to_string() }
            }
            Picture::Missing => format!("{}  {address}", t("Image not found:", "Нет такой картинки:")),
            Picture::Remote if address.contains("://") || address.starts_with("//") => {
                format!("{}  {address}", t("Image from the internet:", "Картинка из интернета:"))
            }
            Picture::Remote => {
                format!("{}  {address}", t("Image on another computer:", "Картинка на другом компьютере:"))
            }
        };
        let side = if alone { self.pad() } else { self.pad() * 0.5 };
        let mut line = self.word(&words, &style);
        let most = (size.map_or(room, |s| s.0.max(60.0)).min(room) - side * 2.0).max(20.0);
        if f32::from(line.width()) > most {
            let end = line.index_for_x(gpui_kit::px(most - style.size)).unwrap_or(0);
            line = self.word(&format!("{}…", words[..words.floor_char_boundary(end)].trim_end()), &style);
        }
        let letters = f32::from(line.width()) + side * 2.0;
        let row = self.ty.text_line();
        let (width, height) = match size {
            Some((w, h)) => (w.max(letters.min(room)), h.max(row * 0.86)),
            None if alone => (letters.max((420.0 * self.ty.zoom).min(room)), row * 2.0),
            None => (letters, row * 0.86),
        };
        // One among words stands in the middle of their row.
        let down = if alone || height > row { 0.0 } else { height * 0.3 };
        Object {
            width: width.round(),
            up: (height - down).round(),
            down: down.round(),
            kind: Thing::Frame { line: Box::new(line), colour: self.look.panel },
        }
    }
}

impl LineLayout {
    /// The line for a text that is written from right to left: what stood at the left stands at the right.
    pub fn mirror(&mut self, width: f32) {
        for block in &mut self.blocks {
            block.mirror(width);
        }
        for mark in &mut self.marks {
            match mark {
                Mark::Plate { rect, radii, .. } => {
                    rect.x = width - rect.x - rect.w;
                    radii.swap(0, 1);
                    radii.swap(2, 3);
                }
                Mark::Ring { rect, .. }
                | Mark::Tick { rect, .. }
                | Mark::Entry { rect, .. }
                | Mark::Icon { rect, .. } => {
                    rect.x = width - rect.x - rect.w;
                }
                Mark::Label { x, line, .. } => *x = width - *x - f32::from(line.width()),
                Mark::Object { x, object, .. } => *x = width - *x - object.width,
            }
        }
    }
}

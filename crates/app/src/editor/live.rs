//! A line of Markdown as finished text.
//!
//! Marks are hidden until the caret comes up to them. The heights of lines do not depend on the caret, so
//! that nothing jumps while it moves.

use std::{ops::Range, sync::Arc};

use folio_core::{
    markdown::{self, Alert, Align, Doc, Inline, InlineKind, Line, LineKind, Part, Row as TableRow},
    syntax::Span,
};
use gpui_kit::{Hsla, RenderImage};

use super::layout::{Along, Env, Face, Flow, LineLayout, Mark, Rect, Rows, Style};
use crate::{i18n::t, theme::mix};

/// The room around the text of a code block, and of a cell.
pub const PAD: f32 = 18.0;
pub(super) const CELL: (f32, f32) = (14.0, 7.0);

pub enum Picture {
    Ready(Arc<RenderImage>, (f32, f32)),
    Loading,
    Missing,
}

pub struct Source<'a> {
    pub text: &'a str,
    /// Where the line begins in the whole text.
    pub start: usize,
    pub number: usize,
    pub line: Line,
    pub doc: &'a Doc,
    /// The part of the text the caret or the selection touches.
    pub touch: Range<usize>,
    pub touched: bool,
    /// The caret is in the same code block.
    pub block_touched: bool,
    /// The colours of a line of code, counted from where the code begins.
    pub spans: &'a [Span],
    /// The widths of the columns of the table the line is in.
    pub columns: &'a [f32],
    pub picture: Option<Picture>,
}

impl Source<'_> {
    fn touches(&self, range: &Range<usize>) -> bool {
        self.touched && self.touch.start <= range.end && range.start <= self.touch.end
    }

    /// The part of the line that is touched, from its beginning.
    fn touch_in(&self) -> Option<Range<usize>> {
        self.touched.then(|| {
            self.touch.start.saturating_sub(self.start)..self.touch.end.saturating_sub(self.start).min(self.text.len())
        })
    }
}

/// The picture a line consists of, if it is nothing but a picture.
pub fn only_picture<'a>(text: &str, start: usize, line: &Line, doc: &'a Doc, number: usize) -> Option<&'a Inline> {
    let first = doc.inlines(number).first()?;
    let body = &text[line.body as usize..];
    let from = start + line.body as usize + body.len() - body.trim_start().len();
    let whole = first.range == (from..start + text.trim_end().len());
    (line.kind == LineKind::Text && matches!(first.kind, InlineKind::Image(_)) && whole).then_some(first)
}

fn alert_colour(env: &Env<'_>, alert: Alert) -> Hsla {
    match alert {
        Alert::Note => env.look.blue,
        Alert::Tip => env.look.green,
        Alert::Important => env.look.purple,
        Alert::Warning => env.look.yellow,
        Alert::Caution => env.look.red,
    }
}

fn alert_name(alert: Alert) -> &'static str {
    match alert {
        Alert::Note => t("Note", "Заметка"),
        Alert::Tip => t("Tip", "Совет"),
        Alert::Important => t("Important", "Важно"),
        Alert::Warning => t("Warning", "Внимание"),
        Alert::Caution => t("Caution", "Осторожно"),
    }
}

/// Size against the text, weight, room above and below in lines.
fn heading(level: u8) -> (f32, f32, f32, f32) {
    match level {
        1 => (1.95, 700.0, 0.55, 0.3),
        2 => (1.5, 700.0, 0.6, 0.22),
        3 => (1.22, 600.0, 0.5, 0.12),
        4 => (1.06, 600.0, 0.35, 0.08),
        5 => (0.98, 600.0, 0.3, 0.05),
        _ => (0.92, 600.0, 0.3, 0.05),
    }
}

impl Env<'_> {
    pub fn live(&self, s: &Source<'_>) -> LineLayout {
        let ty = self.ty;
        let (size, line_height) = (ty.text_size, ty.text_line());
        let em = size;
        let quote_step = (em * 1.15).round();
        let list_step = (em * 1.6).round();
        let quotes = s.line.quote as f32 * quote_step;
        let left = quotes + s.line.lists as f32 * list_step;
        let mut out = LineLayout::default();
        let quoted = s.line.quote > 0 && s.line.alert.is_none();
        let mut base = Style::new(Face::Text, size, if quoted { self.look.soft } else { self.look.ink });
        if s.line.item.and_then(|i| i.task).is_some_and(|t| t.1) {
            base.colour = self.look.soft;
        }
        let width = (self.width - left).max(60.0);
        let rows = |height: f32| Rows { width: Some(width), height, hang: false, along: Along::Start };
        let small = Style::new(Face::Code, ty.small_code(), self.look.faint);
        let len = s.text.len();
        let (prefix, body) = (s.line.prefix as usize, s.line.body as usize);

        match s.line.kind {
            LineKind::Blank => {
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, line_height, 0.0);
                flow.show(prefix, &s.text[prefix..], base);
                out.blocks.push(self.block(flow, left, 0.0, rows(line_height)));
                // Air between paragraphs. While something is written here the line is as tall as any other.
                out.height = (line_height * 0.62).round();
                let up = (line_height - out.height) / 2.0;
                out.blocks.iter_mut().for_each(|b| b.y -= up);
            }
            LineKind::Heading(level) => {
                let (scale, weight, above, below) = heading(level);
                let style = Style {
                    weight,
                    colour: self.look.strong,
                    ..Style::new(Face::Display, (size * scale).round(), base.colour)
                };
                let height = (style.size * 1.32).round();
                let above = if s.number == 0 { 0.0 } else { (above * line_height).round() };
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, height, above);
                if body > prefix {
                    if s.touched {
                        // The signs hang in the margin: the title itself stays where it is.
                        let mut marks = Flow::default();
                        marks.show(
                            prefix,
                            &s.text[prefix..body],
                            Style { colour: self.look.faint, weight: 600.0, size: style.size, ..base },
                        );
                        let mut marks = self.block(marks, 0.0, above, Rows { width: None, ..rows(height) });
                        marks.x = left - marks.width();
                        out.blocks.push(marks);
                    } else {
                        flow.hide(prefix..body);
                    }
                }
                self.inline(&mut flow, s, body..len, style);
                let block = self.block(flow, left, above, rows(height));
                out.height = above + block.height() + (below * line_height).round();
                out.blocks.push(block);
            }
            LineKind::Underline(_) => {
                let mut flow = Flow::default();
                flow.show(0, s.text, small);
                out.height = ty.small_code_line();
                out.blocks.push(self.block(flow, left, 0.0, rows(out.height)));
            }
            LineKind::Rule => {
                out.height = (line_height * 1.3).round();
                let mut flow = Flow::default();
                if s.touched {
                    flow.show(0, s.text, small);
                } else {
                    flow.hide(0..len);
                    flow.show(len, "", small);
                    let rect = Rect { x: left, y: (out.height / 2.0).round(), w: width, h: 1.0 };
                    out.marks.push(Mark::Plate {
                        rect,
                        colour: mix(self.look.soft, self.look.paper, 0.35),
                        radii: [0.0; 4],
                    });
                }
                out.blocks.push(self.block(flow, left, 0.0, rows(out.height)));
            }
            LineKind::Code { code, part } => {
                let info = &s.doc.codes[code as usize];
                let last = s.number + 1 == info.lines.end;
                let label = if part == Part::Open { info.language.clone() } else { String::new() };
                let ends = (part == Part::Open || !info.fenced && s.number == info.lines.start, last);
                self.panel_line(s, &mut out, left, width, part, ends, &label);
            }
            LineKind::Meta(part) | LineKind::Math(part) => {
                let math = matches!(s.line.kind, LineKind::Math(_));
                let label = if math { t("formula", "формула") } else { t("properties", "свойства") };
                let label = if part == Part::Open { label } else { "" };
                self.panel_line(s, &mut out, left, width, part, (part == Part::Open, part == Part::Close), label);
            }
            LineKind::Html | LineKind::Define => {
                let mut flow = Flow::default();
                flow.hide(0..prefix);
                flow.show(prefix, &s.text[prefix..], Style { colour: self.look.soft, ..small });
                let block = self.block(flow, left, 0.0, rows(ty.small_code_line()));
                out.height = block.height();
                out.blocks.push(block);
            }
            LineKind::AlertTitle => {
                let alert = s.line.alert.unwrap_or(Alert::Note);
                let style = Style { weight: 600.0, colour: alert_colour(self, alert), ..base };
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, line_height, 0.0);
                if s.touched {
                    flow.show(prefix, &s.text[prefix..], style);
                } else {
                    flow.replace(prefix..len, alert_name(alert), style);
                }
                out.height = line_height;
                out.blocks.push(self.block(flow, left, 0.0, rows(line_height)));
            }
            LineKind::Table { row, .. } => self.table_row(s, &mut out, left, row, base),
            LineKind::Text => {
                let air = if s.line.lists > 0 { (size * 0.12).round() } else { 0.0 };
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, line_height, air);
                let alone = only_picture(s.text, s.start, &s.line, s.doc, s.number);
                let mut y = air;
                if let (Some(_), Some(picture)) = (alone, &s.picture) {
                    if s.touched {
                        self.inline(&mut flow, s, body..len, base);
                        let block = self.block(flow, left, y, rows(line_height));
                        y += block.height();
                        out.blocks.push(block);
                    } else {
                        flow.hide(body..len);
                        flow.show(len, "", base);
                        out.blocks.push(self.block(flow, left, y, rows(line_height)));
                    }
                    y = self.picture(s, &mut out, left, y, width, picture);
                } else {
                    self.inline(&mut flow, s, body..len, base);
                    let block = self.block(flow, left, y, rows(line_height));
                    y += block.height();
                    out.blocks.push(block);
                }
                out.height = y + air;
            }
        }
        if s.line.quote > 0 {
            let colour = match s.line.alert {
                Some(alert) => alert_colour(self, alert),
                None => mix(self.look.soft, self.look.paper, 0.38),
            };
            for depth in 0..s.line.quote {
                let rect = Rect { x: depth as f32 * quote_step, y: 0.0, w: 3.0, h: out.height };
                out.marks.push(Mark::Plate { rect, colour, radii: [0.0; 4] });
            }
        }
        out
    }

    /// The quote signs and the list marker: drawn, or shown as they are written when the caret is in them.
    #[allow(clippy::too_many_arguments)]
    fn beginning(
        &self,
        s: &Source<'_>,
        flow: &mut Flow,
        out: &mut LineLayout,
        left: f32,
        base: Style,
        height: f32,
        y: f32,
    ) {
        let prefix = s.line.prefix as usize;
        if prefix == 0 {
            return;
        }
        let inside = s.touch_in().is_some_and(|touch| touch.start < prefix);
        if inside {
            let mut marks = Flow::default();
            marks.show(0, &s.text[..prefix], Style { colour: self.look.faint, weight: 400.0, ..base });
            let mut marks = self.block(marks, 0.0, y, Rows { width: None, height, hang: false, along: Along::Start });
            marks.x = left - marks.width();
            out.blocks.push(marks);
            return;
        }
        flow.hide(0..prefix);
        let Some(item) = s.line.item else { return };
        let size = self.ty.text_size;
        let middle = y + height / 2.0;
        if let Some((_, done)) = item.task {
            let side = (size * 0.98).round();
            let rect =
                Rect { x: left - side - (size * 0.5).round(), y: (middle - side / 2.0).round(), w: side, h: side };
            out.marks.push(Mark::Tick { rect, done });
        } else if let Some(number) = item.number {
            let style = Style { colour: self.look.soft, ..Style::new(Face::Text, size, self.look.soft) };
            let line = self.word(&format!("{number}."), &style);
            let x = left - f32::from(line.width()) - (size * 0.42).round();
            out.marks.push(Mark::Label { x, y, height, line: Box::new(line) });
        } else {
            let side = (size * 0.32).round().max(4.0);
            let rect =
                Rect { x: left - side - (size * 0.62).round(), y: (middle - side / 2.0).round(), w: side, h: side };
            let colour = mix(self.look.accent, self.look.soft, 0.55);
            out.marks.push(match s.line.lists {
                0 | 1 => Mark::Plate { rect, colour, radii: [side / 2.0; 4] },
                2 => Mark::Ring { rect, colour, radius: side / 2.0 },
                _ => Mark::Plate { rect, colour, radii: [1.0; 4] },
            });
        }
    }

    /// A line of a code block, or of something written like one.
    #[allow(clippy::too_many_arguments)]
    fn panel_line(
        &self,
        s: &Source<'_>,
        out: &mut LineLayout,
        left: f32,
        width: f32,
        part: Part,
        ends: (bool, bool),
        label: &str,
    ) {
        let size = self.ty.small_code();
        let height = self.ty.small_code_line();
        let prefix = s.line.prefix as usize;
        let mut flow = Flow::default();
        flow.hide(0..prefix);
        let text = &s.text[prefix..];
        let base = Style::new(Face::Code, size, self.look.ink);
        let mut y = 0.0;
        if part == Part::Body {
            self.coloured(&mut flow, text, prefix, s.spans, base);
            y = if ends.0 { PAD * 0.7 } else { 0.0 };
        } else {
            let faint = Style { colour: self.look.faint, ..base };
            if s.block_touched {
                flow.show(prefix, text, faint);
            } else {
                flow.hide(prefix..s.text.len());
                flow.show(s.text.len(), "", faint);
                if !label.is_empty() {
                    let line = self.word(label, &Style::new(Face::Text, (size * 0.86).round(), self.look.soft));
                    let x = left + width - PAD * 0.8 - f32::from(line.width());
                    out.marks.push(Mark::Label { x, y: 3.0, height, line: Box::new(line) });
                }
            }
            if part == Part::Open {
                y = 3.0;
            }
        }
        let room = Rows { width: Some(width - PAD * 2.0), height, hang: true, along: Along::Start };
        let block = self.block(flow, left + PAD, y, room);
        out.height = y
            + block.height()
            + if ends.1 && part == Part::Body { PAD * 0.7 } else { 0.0 }
            + if part == Part::Open { 1.0 } else { 0.0 };
        out.blocks.push(block);
        let (top, bottom) = (if ends.0 { 10.0 } else { 0.0 }, if ends.1 { 10.0 } else { 0.0 });
        let rect = Rect { x: left, y: 0.0, w: width, h: out.height };
        out.marks.insert(0, Mark::Plate { rect, colour: self.look.panel, radii: [top, top, bottom, bottom] });
    }

    fn picture(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, y: f32, width: f32, picture: &Picture) -> f32 {
        let y = y + 6.0;
        match picture {
            Picture::Ready(image, (w, h)) => {
                let scale = (width / w).min(620.0 / h).min(1.0);
                let rect = Rect { x: left, y, w: (w * scale).round(), h: (h * scale).round() };
                out.marks.push(Mark::Picture { rect, image: image.clone() });
                y + rect.h + 6.0
            }
            Picture::Loading | Picture::Missing => {
                let height = (self.ty.text_line() * 2.2).round();
                let rect = Rect { x: left, y, w: width.min(420.0), h: height };
                out.marks.push(Mark::Plate { rect, colour: self.look.panel, radii: [10.0; 4] });
                if matches!(picture, Picture::Missing) {
                    let name = s.doc.inlines(s.number).first().and_then(|i| match i.kind {
                        InlineKind::Image(url) => s.doc.urls.get(url as usize),
                        _ => None,
                    });
                    let text = format!("{}  {}", t("No picture:", "Нет картинки:"), name.map_or("", |n| n.as_str()));
                    let line =
                        self.word(&text, &Style::new(Face::Text, (self.ty.text_size * 0.82).round(), self.look.soft));
                    out.marks.push(Mark::Label { x: left + PAD, y, height, line: Box::new(line) });
                }
                y + height + 6.0
            }
        }
    }

    /// Text with its marks: `range` of the line, counted from its beginning.
    fn inline(&self, flow: &mut Flow, s: &Source<'_>, range: Range<usize>, base: Style) {
        let inlines = s.doc.inlines(s.number);
        let place = |at: usize| at.saturating_sub(s.start).clamp(range.start, range.end);
        let mut cuts = vec![range.start, range.end];
        for inline in inlines {
            let inside = inline.inside();
            cuts.extend([inline.range.start, inside.start, inside.end, inline.range.end].map(place));
        }
        cuts.sort_unstable();
        cuts.dedup();
        for cut in cuts.windows(2) {
            let (from, to) = (cut[0], cut[1]);
            let text = &s.text[from..to];
            let mut style = base;
            let mut shown: Option<String> = None;
            let (mut hidden, mut mark) = (false, false);
            for inline in inlines {
                let (start, end) = (place(inline.range.start), place(inline.range.end));
                if from < start || to > end || start == end {
                    continue;
                }
                let inside = inline.inside();
                let open = s.touches(&inline.full);
                let is_mark = from < place(inside.start) || from >= place(inside.end);
                let plain_code = inline.kind == InlineKind::Code;
                if is_mark {
                    if open {
                        mark = true;
                    } else if plain_code {
                        // Thin spaces stand where the ticks are: room at the ends of the plate. No row is
                        // broken at such a space, or a sliver of the plate would stay behind.
                        shown = Some("\u{202F}".into());
                    } else {
                        hidden = true;
                    }
                }
                match inline.kind {
                    InlineKind::Strong => style.weight = 700.0,
                    InlineKind::Emphasis => style.italic = true,
                    InlineKind::Strike => {
                        style.strike = true;
                        style.colour = self.look.soft;
                    }
                    InlineKind::Code => {
                        style = Style {
                            face: Face::Code,
                            size: (style.size * 0.88 * 2.0).round() / 2.0,
                            plate: true,
                            ..style
                        };
                    }
                    InlineKind::Link(_) | InlineKind::Url(_) if !is_mark => {
                        style.colour = self.look.accent;
                        style.underline = Some(self.look.accent.opacity(0.35));
                    }
                    InlineKind::Image(_) if !is_mark => {
                        style.colour = self.look.accent;
                        style.italic = true;
                    }
                    InlineKind::Math => {
                        style = Style {
                            face: Face::Code,
                            size: (style.size * 0.9 * 2.0).round() / 2.0,
                            italic: true,
                            colour: self.look.purple,
                            ..style
                        };
                    }
                    InlineKind::Html => {
                        style = Style {
                            face: Face::Code,
                            size: (style.size * 0.84 * 2.0).round() / 2.0,
                            colour: self.look.faint,
                            ..style
                        };
                    }
                    InlineKind::Footnote => {
                        style.colour = self.look.accent;
                        style.size = (style.size * 0.8).round();
                    }
                    InlineKind::Emoji(emoji) if !open => shown = Some(emoji.into()),
                    _ => {}
                }
            }
            if mark {
                style.colour = self.look.faint;
                style.underline = None;
            }
            match shown {
                _ if hidden => flow.hide(from..to),
                Some(shown) => flow.replace(from..to, &shown, style),
                None => flow.show(from, text, style),
            }
        }
        if range.is_empty() {
            flow.show(range.start, "", base);
        }
    }

    fn cell_flow(&self, s: &Source<'_>, cell: Range<usize>, whole: Range<usize>, base: Style) -> Flow {
        let text = &s.text[cell.clone()];
        let mut from = cell.start + text.len() - text.trim_start().len();
        let mut to = cell.start + text.trim_end().len();
        if from >= to {
            (from, to) = ((cell.start + 1).min(cell.end), (cell.start + 1).min(cell.end));
        }
        // Spaces typed at the end of a cell are seen while the caret is there.
        if let Some(touch) = s.touch_in().filter(|t| t.end > to && t.end <= cell.end) {
            to = touch.end;
        }
        let mut flow = Flow::default();
        flow.hide(whole.start..from);
        self.inline(&mut flow, s, from..to, base);
        flow.hide(to..whole.end);
        flow
    }

    fn table_row(&self, s: &Source<'_>, out: &mut LineLayout, left: f32, row: TableRow, base: Style) {
        let len = s.text.len();
        let table = match s.line.kind {
            LineKind::Table { table, .. } => &s.doc.tables[table as usize],
            _ => return,
        };
        if row == TableRow::Rule {
            let mut flow = Flow::default();
            flow.hide(0..len);
            out.blocks.push(self.block(
                flow,
                left,
                0.0,
                Rows { width: None, height: 0.0, hang: false, along: Along::Start },
            ));
            return;
        }
        let style =
            if row == TableRow::Head { Style { weight: 600.0, colour: self.look.strong, ..base } } else { base };
        let height = (self.ty.text_line() * 0.94).round();
        let cells = markdown::cells(s.text, s.line.prefix as usize);
        let count = s.columns.len().min(cells.len());
        let mut x = left;
        let mut from = 0;
        for (at, cell) in cells.iter().take(count).enumerate() {
            let end = if at + 1 == count { len } else { cell.end };
            let flow = self.cell_flow(s, cell.clone(), from..end, style);
            let along = match table.aligns.get(at) {
                Some(Align::Center) => Along::Center,
                Some(Align::Right) => Along::End,
                _ => Along::Start,
            };
            let room = Rows { width: Some(s.columns[at] - CELL.0 * 2.0), height, hang: false, along };
            let block = self.block(flow, x + CELL.0, CELL.1, room);
            out.height = out.height.max(block.height() + CELL.1 * 2.0);
            out.blocks.push(block);
            x += s.columns[at];
            from = cell.end;
        }
        if out.blocks.is_empty() {
            let mut flow = Flow::default();
            flow.show(0, s.text, style);
            out.blocks.push(self.block(
                flow,
                left,
                CELL.1,
                Rows { width: None, height, hang: false, along: Along::Start },
            ));
            out.height = height + CELL.1 * 2.0;
        }
        let whole = s.columns.iter().sum::<f32>();
        let last = s.number + 1 == table.lines.end;
        let (colour, thick) = if row == TableRow::Head {
            (mix(self.look.soft, self.look.paper, 0.5), 1.0)
        } else {
            (self.look.line, 1.0)
        };
        if row == TableRow::Head {
            let rect = Rect { x: left, y: 0.0, w: whole, h: out.height };
            out.marks.push(Mark::Plate { rect, colour: self.look.panel, radii: [8.0, 8.0, 0.0, 0.0] });
        }
        if !last || row == TableRow::Head {
            out.marks.push(Mark::Plate {
                rect: Rect { x: left, y: out.height - thick, w: whole, h: thick },
                colour,
                radii: [0.0; 4],
            });
        }
    }

    /// How wide the columns of a table are: as wide as what they hold, or squeezed into the page.
    pub fn columns<'a>(&self, count: usize, rows: impl Iterator<Item = Source<'a>>, room: f32) -> Vec<f32> {
        let mut widths = vec![0.0_f32; count];
        for row in rows {
            let head = matches!(row.line.kind, LineKind::Table { row: TableRow::Head, .. });
            let style = Style {
                weight: if head { 600.0 } else { 400.0 },
                ..Style::new(Face::Text, self.ty.text_size, self.look.ink)
            };
            for (width, cell) in widths.iter_mut().zip(markdown::cells(row.text, row.line.prefix as usize)) {
                let flow = self.cell_flow(&row, cell.clone(), cell, style);
                let block =
                    self.block(flow, 0.0, 0.0, Rows { width: None, height: 1.0, hang: false, along: Along::Start });
                *width = width.max(block.width().ceil() + 1.0);
            }
        }
        let least = self.ty.text_size * 2.5;
        widths.iter_mut().for_each(|w| *w = w.max(least) + CELL.0 * 2.0);
        squeeze(&mut widths, room);
        widths
    }
}

/// Takes room from the widest columns until all of them fit.
fn squeeze(widths: &mut [f32], room: f32) {
    let total: f32 = widths.iter().sum();
    if total <= room || widths.is_empty() {
        return;
    }
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut rest = room;
    let mut most = room / widths.len() as f32;
    for (at, width) in sorted.iter().enumerate() {
        let share = rest / (sorted.len() - at) as f32;
        most = share;
        if *width > share {
            break;
        }
        rest -= width;
    }
    let least = 56.0_f32.min(room / widths.len() as f32);
    widths.iter_mut().for_each(|w| *w = w.min(most.max(least)).floor());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_tables_are_squeezed_by_their_widest_columns() {
        let mut widths = [100.0, 900.0, 700.0];
        squeeze(&mut widths, 700.0);
        assert_eq!(widths, [100.0, 300.0, 300.0]);
        let mut narrow = [100.0, 200.0];
        squeeze(&mut narrow, 700.0);
        assert_eq!(narrow, [100.0, 200.0]);
    }
}

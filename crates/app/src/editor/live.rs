//! A line of Markdown as finished text.
//!
//! Marks are hidden until the caret comes up to them. The heights of lines do not depend on the caret, so
//! that nothing jumps while it moves.

use std::{collections::HashSet, ops::Range, sync::Arc};

use bolttext_core::{
    markdown::{self, Alert, Align, Doc, Inline, InlineKind, Line, LineKind, MetaForm, Part, Row as TableRow},
    syntax::Span,
};
use gpui_kit::{Hsla, RenderImage, Rgba, ShapedLine, SharedString, assets::IconName};

use super::{
    drawn::{Closed, Panel, Shown},
    layout::{Along, Bubble, Env, Face, Flow, LineLayout, Mark, Object, Plate, Rect, Rows, Style, Thing},
    math::Made,
};
use crate::{i18n::t, theme::mix};

/// The room around the text of a cell.
const CELL: (f32, f32) = (14.0, 7.0);
/// A formula by itself against one in a sentence, and that against the text: as KaTeX has it.
const FORMULA: f32 = 1.12;

pub enum Picture {
    /// With its own size in points.
    Ready(Arc<RenderImage>, (f32, f32)),
    Loading,
    Missing,
    /// On the internet, from where nothing is fetched.
    Remote,
}

/// What the person has chosen about the look of a text, and the state of this line.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Ways {
    pub code_numbers: bool,
    /// Long lines of code are cut off instead of broken; so far they are moved to the left.
    pub cut_code: Option<f32>,
    pub right_to_left: bool,
    /// An empty paragraph with the caret says what may be done there.
    pub hint: bool,
    /// What stands under this heading is not shown.
    pub folded: bool,
    /// How many tasks under this heading are done, and how many there are.
    pub tasks: Option<(usize, usize)>,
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
    /// The pictures in the line, in their order.
    pub pictures: &'a [Picture],
    pub ways: Ways,
    /// Addresses that lead nowhere.
    pub lost: &'a HashSet<String>,
    /// The line is the first of a block that is shown finished, not as it is written.
    pub closed: Option<Closed>,
    /// What stands under the last line of a block that is being written, and what is wrong in it.
    pub under: Option<Shown>,
    pub note: Option<SharedString>,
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

/// Pictures as they are met in a text.
pub fn is_picture(inline: &Inline) -> bool {
    matches!(inline.kind, InlineKind::Image(_) | InlineKind::Picture(_))
}

/// Whether a line is nothing but one picture.
pub fn only_picture(text: &str, start: usize, line: &Line, doc: &Doc, number: usize) -> bool {
    let Some(first) = doc.inlines(number).first().filter(|i| line.kind == LineKind::Text && is_picture(i)) else {
        return false;
    };
    let body = &text[line.body as usize..];
    let from = start + line.body as usize + body.len() - body.trim_start().len();
    first.range == (from..start + text.trim_end().len())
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

fn alert_icon(alert: Alert) -> IconName {
    match alert {
        Alert::Note => IconName::Info,
        Alert::Tip => IconName::Lightbulb,
        Alert::Important => IconName::MessageSquareWarning,
        Alert::Warning => IconName::TriangleAlert,
        Alert::Caution => IconName::OctagonAlert,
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
pub fn heading(level: u8) -> (f32, f32, f32, f32) {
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
        let left = self.indent(&s.line);
        let mut out = LineLayout::default();
        let quoted = s.line.quote > 0 && s.line.alert.is_none();
        let mut base = Style::new(Face::Text, size, if quoted { self.look.soft } else { self.look.ink });
        if s.line.item.and_then(|i| i.task).is_some_and(|t| t.1) {
            base.colour = self.look.soft;
        }
        let width = self.room(&s.line);
        let rows = |height: f32| Rows { width: Some(width), height, hang: false, along: Along::Start };
        let small = Style::new(Face::Code, ty.small_code(), self.look.faint);
        let len = s.text.len();
        let (prefix, body) = (s.line.prefix as usize, s.line.body as usize);
        let along = Along::from(s.line.align);
        let ends = |lines: &Range<usize>| (s.number == lines.start, s.number + 1 == lines.end);

        match s.line.kind {
            _ if let Some(closed) = &s.closed => {
                self.beginning(s, &mut Flow::default(), &mut out, left, base, line_height, 0.0);
                self.closed(s, &mut out, left, width, closed, base);
            }
            LineKind::Blank => {
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, line_height, 0.0);
                flow.show(prefix, &s.text[prefix..], base);
                out.blocks.push(self.block(flow, left, 0.0, rows(line_height)));
                if s.ways.hint && s.text.is_empty() {
                    let words = t("Type / to insert", "Нажмите / для вставки");
                    let line = Box::new(self.word(words, &Style { colour: self.look.faint, ..base }));
                    out.marks.push(Mark::Label { x: left + 3.0, y: 0.0, height: line_height, line });
                }
                // Air between paragraphs, less of it between the items of a list.
                out.height = (line_height * if s.line.lists > 0 { 0.42 } else { 0.62 }).round();
                let up = (line_height - out.height) / 2.0;
                out.blocks.iter_mut().for_each(|b| b.y -= up);
                for mark in &mut out.marks {
                    if let Mark::Label { y, .. } = mark {
                        *y -= up;
                    }
                }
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
                        // The signs hang in the margin: the title itself stays where it is. A narrow window has a
                        // narrow margin, and there they are smaller rather than cut off.
                        let signs = |size: f32| {
                            let mut marks = Flow::default();
                            let look = Style { colour: self.look.faint, weight: 600.0, size, ..base };
                            marks.show(prefix, &s.text[prefix..body], look);
                            self.block(marks, 0.0, above, Rows { width: None, ..rows(height) })
                        };
                        let mut marks = signs(style.size);
                        let share = (left + self.margin - 4.0) / marks.width().max(1.0);
                        if share < 1.0 {
                            marks = signs((style.size * share * 2.0).floor().max(8.0) / 2.0);
                        }
                        marks.x = left - marks.width();
                        out.blocks.push(marks);
                    } else {
                        flow.hide(prefix..body);
                    }
                }
                let open = self.inline(&mut flow, s, s.doc.inlines(s.number), body..len, style, width);
                let block = self.block(flow, left, above, Rows { along, ..rows(height) });
                out.height = above + block.height() + (below * line_height).round();
                let end = block.spot(len);
                let mut x = end.x + em * 0.4;
                if s.ways.folded {
                    let line = Box::new(self.word("…", &Style { colour: self.look.soft, ..style }));
                    let wide = f32::from(line.width());
                    out.marks.push(Mark::Label { x, y: end.y, height: end.height, line });
                    x += wide + em * 0.2;
                }
                if let Some((done, all)) = s.ways.tasks {
                    let small = Style::new(Face::Text, size, self.look.soft).sized(0.82);
                    let line = Box::new(self.word(&format!("{done}/{all}"), &small));
                    // It stands on the line of the title, however much smaller it is.
                    let stand = |line: &ShapedLine| f32::from(line.ascent - line.descent) / 2.0;
                    let y = (end.y + stand(&self.word("0", &style)) - stand(&line)).round();
                    x += em * 0.2;
                    if x + f32::from(line.width()) <= left + width + self.margin {
                        out.marks.push(Mark::Label { x, y, height: end.height, line });
                    }
                }
                out.blocks.push(block);
                self.bubble(&mut out, open);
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
                let body = info.body();
                self.panel_line(
                    s,
                    &mut out,
                    left,
                    width,
                    Panel {
                        ends: ends(&info.lines),
                        fence: part != Part::Body,
                        label: if part == Part::Open { &info.language } else { "" },
                        number: s.ways.code_numbers.then(|| (s.number.saturating_sub(body.start), body.len())),
                    },
                );
            }
            LineKind::Meta(part) => {
                let meta = s.doc.meta.as_ref();
                // The brackets of an object belong to it.
                let bare = meta.is_some_and(|m| m.form == MetaForm::Json) && !s.text.starts_with(';');
                let bare = bare && (part == Part::Body || s.text.starts_with(['{', '}']));
                let ends = meta.map_or((false, false), |m| ends(&m.lines));
                let label = if part == Part::Open { t("properties", "свойства") } else { "" };
                let panel = Panel { ends, fence: part != Part::Body && !bare, label, number: None };
                self.panel_line(s, &mut out, left, width, panel);
            }
            LineKind::Math(part) => {
                let lines = s.doc.math_of(s.number).map(|m| s.doc.maths[m].clone());
                let ends = lines.map_or((false, false), |lines| ends(&lines));
                let label = if ends.0 { t("formula", "формула") } else { "" };
                let sign = part != Part::Body && s.text[prefix..].trim() == "$$";
                self.panel_line(s, &mut out, left, width, Panel { ends, fence: sign, label, number: None });
            }
            LineKind::Html => {
                let page = s.doc.page_of(s.number).map(|p| &s.doc.pages[p]);
                let mut flow = Flow::default();
                flow.hide(0..prefix);
                let soft = Style { colour: self.look.soft, ..small };
                if page.is_none_or(|p| p.comment) {
                    flow.show(prefix, &s.text[prefix..], small);
                } else {
                    self.coloured(&mut flow, &s.text[prefix..], prefix, s.spans, soft);
                }
                let block = self.block(flow, left, 0.0, rows(ty.small_code_line()));
                out.height = block.height();
                out.blocks.push(block);
            }
            LineKind::Toc => self.contents(s, &mut out, left, width, small),
            LineKind::Define => {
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
                let side = (em * 0.98).round();
                let mut x = left;
                if s.touched {
                    flow.show(prefix, &s.text[prefix..], style);
                } else {
                    flow.replace(prefix..len, alert_name(alert), style);
                    let rect = Rect { x, y: ((line_height - side) / 2.0).round(), w: side, h: side };
                    out.marks.push(Mark::Icon { rect, icon: alert_icon(alert), colour: style.colour });
                    x += side + (em * 0.42).round();
                }
                out.height = line_height;
                out.blocks.push(self.block(flow, x, 0.0, rows(line_height)));
            }
            LineKind::Table { row, .. } => self.table_row(s, &mut out, left, row, base),
            LineKind::Text => {
                let air = if s.line.lists > 0 { (size * 0.12).round() } else { 0.0 };
                let mut flow = Flow::default();
                self.beginning(s, &mut flow, &mut out, left, base, line_height, air);
                let inlines = s.doc.inlines(s.number);
                let alone = only_picture(s.text, s.start, &s.line, s.doc, s.number) && !s.pictures.is_empty();
                let own = inlines.first().filter(|_| alone).and_then(|i| self.picture_info(s.doc, i));
                let along = own.and_then(|p| p.align).map_or(along, Along::from);
                let style = match inlines.first() {
                    Some(Inline { kind: InlineKind::Note(_), .. }) => base.sized(0.94),
                    _ => base,
                };
                let open = self.inline(&mut flow, s, inlines, body..len, style, width);
                let block = self.block(flow, left, air, Rows { along, ..rows(line_height) });
                let mut y = air + block.height();
                out.blocks.push(block);
                self.bubble(&mut out, open);
                if alone && s.touches(&inlines[0].full) {
                    // While its address is written the picture stands below.
                    let object = self.picture(s.doc, &inlines[0], &s.pictures[0], width, true);
                    let x = left + put(along, width, object.width);
                    out.marks.push(Mark::Object { x, y: y + 6.0 + object.up, object });
                    if let Some(Mark::Object { object, .. }) = out.marks.last() {
                        y += object.up + object.down + 12.0;
                    }
                }
                out.height = y + air;
            }
        }
        if s.under.is_some() || s.note.is_some() {
            self.under(s, &mut out, left, width);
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
        if s.ways.right_to_left && !matches!(s.line.kind, LineKind::Code { .. } | LineKind::Meta(_)) {
            out.mirror(self.width);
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

    /// What `<img>` says about a picture.
    pub fn picture_info<'a>(&self, doc: &'a Doc, inline: &Inline) -> Option<&'a markdown::Picture> {
        match inline.kind {
            InlineKind::Picture(at) => doc.pictures.get(at as usize),
            _ => None,
        }
    }

    /// A picture as large as it is, as it is told to be, or as there is room for. `alone`: in a line of its own.
    pub fn picture(&self, doc: &Doc, inline: &Inline, picture: &Picture, room: f32, alone: bool) -> Object {
        const TALLEST: f32 = 620.0;
        let info = self.picture_info(doc, inline);
        let zoom = self.ty.zoom;
        let length = |l: Option<f32>| l.map(|l| if l < 0.0 { -l * room } else { l * zoom });
        let (wide, tall) = (length(info.and_then(|p| p.width)), info.and_then(|p| p.height).filter(|h| *h > 0.0));
        let tall = tall.map(|h| h * zoom);
        let own = match picture {
            Picture::Ready(_, (w, h)) => Some((w * zoom, h * zoom)),
            _ => None,
        };
        let size = match (wide, tall, own) {
            (Some(w), Some(h), _) => Some((w, h)),
            (Some(w), None, Some(own)) => Some((w, own.1 * w / own.0)),
            (None, Some(h), Some(own)) => Some((own.0 * h / own.1, h)),
            (None, None, Some(own)) => {
                let share = (TALLEST * zoom / own.1).min(1.0);
                Some((own.0 * share, own.1 * share))
            }
            _ => None,
        };
        let fitted = size.map(|(w, h)| {
            let share = (room / w).min(1.0);
            ((w * share).round().max(1.0), (h * share).round().max(1.0))
        });
        if let (Picture::Ready(image, _), Some((width, up))) = (picture, fitted) {
            let radius = (width.min(up) * 0.12).min(8.0);
            return Object { width, up, down: 0.0, kind: Thing::Picture(image.clone(), radius) };
        }
        let url = match (inline.kind, info) {
            (InlineKind::Image(url), _) => Some(url),
            (_, info) => info.map(|p| p.url),
        };
        let address = url.and_then(|url| doc.urls.get(url as usize)).map_or("", |u| u.as_str());
        let alt = info.map_or("", |p| p.alt.trim());
        self.frame(picture, address, alt, room, alone, fitted)
    }

    /// The formula of a piece of a line.
    fn formula(&self, source: &str, style: &Style, alone: bool) -> Made {
        self.maths.get(self.system, source, style.size * FORMULA, alone)
    }

    /// Text with its marks: `range` of the line, counted from its beginning. Gives back the formula the
    /// caret is in: its place and what it looks like so far.
    fn inline(
        &self,
        flow: &mut Flow,
        s: &Source<'_>,
        inlines: &[Inline],
        range: Range<usize>,
        base: Style,
        room: f32,
    ) -> Option<(usize, Made)> {
        let place = |at: usize| at.saturating_sub(s.start).clamp(range.start, range.end);
        let words = matches!(s.closed, Some(Closed { shown: Shown::Page(_), .. }));
        let mut cuts = vec![range.start, range.end];
        for inline in inlines {
            let inside = inline.inside();
            cuts.extend([inline.range.start, inside.start, inside.end, inline.range.end].map(place));
        }
        cuts.sort_unstable();
        cuts.dedup();
        let mut open_formula = None;
        let mut pictures = s.pictures.iter();
        // One picture for every place of one, in the order of the text.
        let pictures: Vec<_> = inlines.iter().map(|i| if is_picture(i) { pictures.next() } else { None }).collect();
        let alone = self.is_picture_alone(s, inlines, &cuts, place);
        for cut in cuts.windows(2) {
            let (from, to) = (cut[0], cut[1]);
            let text = &s.text[from..to];
            let mut style = base;
            let mut shown: Option<String> = None;
            let (mut hidden, mut mark) = (false, false);
            // Something drawn stands for the whole piece; its first cut brings it.
            let mut object: Option<Option<Object>> = None;
            let mut after: Option<Object> = None;
            for (inline, picture) in inlines.iter().zip(&pictures) {
                let (start, end) = (place(inline.range.start), place(inline.range.end));
                if from < start || to > end || start == end {
                    continue;
                }
                let inside = inline.inside();
                let open = s.touches(&inline.full);
                let is_mark = from < place(inside.start) || from >= place(inside.end);
                if is_mark {
                    if open {
                        mark = true;
                    } else if inline.kind == InlineKind::Key {
                        shown = Some("\u{202F}\u{202F}".into());
                    } else if inline.kind == InlineKind::Code {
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
                        style = Style { face: Face::Code, plate: Some(Plate::Code), ..style.sized(0.88) };
                    }
                    InlineKind::Key => {
                        style = Style { plate: Some(Plate::Key), weight: 500.0, ..style.sized(0.82) };
                    }
                    InlineKind::Link(url) | InlineKind::Url(url) if !is_mark => {
                        // Not while its address is being written.
                        let lost = !open && s.doc.urls.get(url as usize).is_some_and(|url| s.lost.contains(url));
                        let (colour, line) = if lost {
                            (self.look.soft, self.look.red.opacity(0.55))
                        } else {
                            (self.look.accent, self.look.accent.opacity(0.35))
                        };
                        (style.colour, style.underline) = (colour, Some(line));
                    }
                    InlineKind::Image(_) | InlineKind::Picture(_) => {
                        let make = |picture: &Picture| self.picture(s.doc, inline, picture, room, alone);
                        if !open {
                            object = Some(picture.filter(|_| from == start).map(make));
                        } else {
                            if matches!(inline.kind, InlineKind::Picture(_)) {
                                style = Style { face: Face::Code, colour: self.look.faint, ..style.sized(0.84) };
                            } else if !is_mark {
                                (style.colour, style.italic) = (self.look.accent, true);
                            }
                            if to == end && !only_picture(s.text, s.start, &s.line, s.doc, s.number) {
                                after = picture.map(make);
                            }
                        }
                    }
                    InlineKind::Math => {
                        let source = &s.text[place(inside.start)..place(inside.end)];
                        let made = self.formula(source, &style, inline.open > 1);
                        match &made {
                            Ok(formula) if !open => {
                                let share = (room / formula.width).min(1.0);
                                let fitted = match share < 1.0 {
                                    true => self.formula(source, &style.sized(share), inline.open > 1).ok(),
                                    false => None,
                                };
                                let formula = fitted.unwrap_or_else(|| formula.clone());
                                object = Some((from == start).then(|| Object::formula(formula, style.colour)));
                            }
                            _ => {
                                (mark, hidden) = (mark || is_mark, false);
                                let wrong = made.is_err() && !open;
                                let colour = if wrong { self.look.red } else { self.look.purple };
                                style = Style { face: Face::Code, colour, ..style.sized(0.9) };
                                style.underline = wrong.then(|| self.look.red.opacity(0.4));
                                if open {
                                    if let Some(formula) = made.as_ref().ok().filter(|_| to == end) {
                                        after = Some(Object::strut(formula.up, formula.down));
                                    }
                                    open_formula = Some((start, made));
                                }
                            }
                        }
                    }
                    InlineKind::Html => {
                        style = Style { face: Face::Code, colour: self.look.faint, ..style.sized(0.84) };
                    }
                    InlineKind::Super => {
                        style.rise += style.size * 0.34;
                        style = style.sized(0.72);
                    }
                    InlineKind::Sub => {
                        style.rise -= style.size * 0.14;
                        style = style.sized(0.72);
                    }
                    InlineKind::Highlight => style.plate = Some(Plate::Marker(self.look.found)),
                    InlineKind::Underline => style.underline = Some(style.colour.opacity(0.75)),
                    InlineKind::Small => style = style.sized(0.84),
                    InlineKind::Span { ink, ground } => {
                        if let Some(ink) = ink {
                            style.colour = given(ink);
                            // It was chosen for another paper: its light is changed so far that it can be read.
                            if ground.is_none() {
                                let l = style.colour.l;
                                style.colour.l = if self.look.dark { l.max(0.6) } else { l.min(0.46) };
                            }
                        }
                        if let Some(ground) = ground {
                            style.plate = Some(Plate::Marker(given(ground)));
                        }
                    }
                    InlineKind::Break if !open => object = Some(Some(Object::line_break())),
                    InlineKind::Footnote(note) => {
                        style.colour = self.look.accent;
                        if !open && let Some(note) = s.doc.notes.get(note as usize) {
                            shown = Some(note.number.to_string());
                            style.rise += style.size * 0.34;
                            style = Style { weight: 600.0, ..style.sized(0.72) };
                        }
                    }
                    InlineKind::Note(note) => {
                        style.colour = if open { self.look.faint } else { self.look.accent };
                        if !open && let Some(note) = s.doc.notes.get(note as usize) {
                            shown = Some(if note.number > 0 { note.number.to_string() } else { note.name.clone() });
                            style.rise += style.size * 0.34;
                            style = Style { weight: 600.0, ..style.sized(0.72) };
                        }
                    }
                    InlineKind::Emoji(emoji) if !open => shown = Some(emoji.into()),
                    InlineKind::Char(letter) if !open => shown = Some(letter.into()),
                    _ => {}
                }
            }
            if mark {
                style.colour = self.look.faint;
                style.underline = None;
            }
            match (object, shown) {
                // Two halves of what is hidden or drawn already.
                (Some(None), _) => flow.hide(from..to),
                (Some(Some(object)), _) => flow.object(from..to, object),
                _ if hidden => flow.hide(from..to),
                (_, Some(shown)) => flow.replace(from..to, &shown, style),
                _ if words => flow.show_words(from, text, style),
                _ => flow.show(from, text, style),
            }
            if let Some(object) = after {
                flow.object(to..to, object);
            }
        }
        if range.is_empty() {
            flow.show(range.start, "", base);
        }
        open_formula
    }

    /// There is one picture and nothing else to be seen.
    fn is_picture_alone(
        &self,
        s: &Source<'_>,
        inlines: &[Inline],
        cuts: &[usize],
        place: impl Fn(usize) -> usize,
    ) -> bool {
        if inlines.iter().filter(|i| is_picture(i)).count() != 1 {
            return false;
        }
        cuts.windows(2).all(|cut| {
            let hidden = |i: &Inline| {
                let inside = i.inside();
                let marks = cut[1] <= place(inside.start) || cut[0] >= place(inside.end) || is_picture(i);
                place(i.range.start) <= cut[0] && cut[1] <= place(i.range.end) && marks
            };
            s.text[cut[0]..cut[1]].trim().is_empty() || inlines.iter().any(hidden)
        })
    }

    /// Shows under its row what the formula at the caret looks like.
    fn bubble(&self, out: &mut LineLayout, open: Option<(usize, Made)>) {
        let Some((at, made)) = open else { return };
        let spot = out.spot(at);
        let object = match made {
            Ok(formula) => Ok(Object::formula(formula, self.look.ink)),
            Err(words) if words.is_empty() => return,
            Err(words) => Err(self.word(&words, &Style::new(Face::Text, self.ty.text_size, self.look.red).sized(0.78))),
        };
        out.bubble = Some(Bubble { x: spot.x, y: spot.y + spot.height, object });
    }

    /// One paragraph of a block of HTML.
    pub fn paragraph(
        &self,
        s: &Source<'_>,
        range: Range<usize>,
        inlines: &[Inline],
        level: u8,
        base: Style,
        room: f32,
    ) -> (Flow, f32) {
        let (mut style, mut height) = (base, self.ty.text_line());
        if level > 0 {
            let (scale, weight, ..) = heading(level);
            style = Style { weight, face: Face::Display, colour: self.look.strong, ..base.sized(scale) };
            height = (style.size * 1.32).round();
        }
        let mut flow = Flow::default();
        self.inline(&mut flow, s, inlines, range, style, room);
        (flow, height)
    }

    fn cell_flow(
        &self,
        s: &Source<'_>,
        cell: Range<usize>,
        whole: Range<usize>,
        base: Style,
        room: f32,
    ) -> (Flow, Option<(usize, Made)>, Range<usize>) {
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
        let open = self.inline(&mut flow, s, s.doc.inlines(s.number), from..to, base, room);
        flow.hide(to..whole.end);
        (flow, open, from..to)
    }

    /// The room around the text of a cell.
    fn cell_room(&self) -> (f32, f32) {
        ((CELL.0 * self.ty.zoom).round(), (CELL.1 * self.ty.zoom).round())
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
        let cell = self.cell_room();
        let style =
            if row == TableRow::Head { Style { weight: 600.0, colour: self.look.strong, ..base } } else { base };
        let height = (self.ty.text_line() * 0.94).round();
        let cells = markdown::cells(s.text, s.line.prefix as usize);
        let count = s.columns.len().min(cells.len());
        let mut x = left;
        let mut from = 0;
        for (at, range) in cells.iter().take(count).enumerate() {
            let end = if at + 1 == count { len } else { range.end };
            let room = s.columns[at] - cell.0 * 2.0;
            let (flow, open, ends) = self.cell_flow(s, range.clone(), from..end, style, room);
            let along = match table.aligns.get(at) {
                Some(Align::Center) => Along::Center,
                Some(Align::Right) => Along::End,
                _ => Along::Start,
            };
            let rows = Rows { width: Some(room), height, hang: false, along };
            let mut block = self.block(flow, x + cell.0, cell.1, rows);
            block.ends = ends;
            out.height = out.height.max(block.height() + cell.1 * 2.0);
            out.blocks.push(block);
            self.bubble(out, open);
            x += s.columns[at];
            from = range.end;
        }
        if out.blocks.is_empty() {
            let mut flow = Flow::default();
            flow.show(0, s.text, style);
            out.blocks.push(self.block(
                flow,
                left,
                cell.1,
                Rows { width: None, height, hang: false, along: Along::Start },
            ));
            out.height = height + cell.1 * 2.0;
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
        // The last row has its line too, or an empty one would not be seen at all.
        if !last || row == TableRow::Head || cells.iter().all(|cell| s.text[cell.clone()].trim().is_empty()) {
            out.marks.push(Mark::Plate {
                rect: Rect { x: left, y: out.height - thick, w: whole, h: thick },
                colour,
                radii: [0.0; 4],
            });
        }
    }

    /// How wide what stands in each cell of a row is, and its longest word.
    pub fn cells(&self, count: usize, row: &Source<'_>, room: f32) -> Vec<(f32, f32)> {
        let head = matches!(row.line.kind, LineKind::Table { row: TableRow::Head, .. });
        let style = Style {
            weight: if head { 600.0 } else { 400.0 },
            ..Style::new(Face::Text, self.ty.text_size, self.look.ink)
        };
        let cells = markdown::cells(row.text, row.line.prefix as usize).into_iter().take(count);
        let width = |cell: Range<usize>| {
            let (flow, ..) = self.cell_flow(row, cell.clone(), cell, style, room);
            let rows = Rows { width: None, height: 1.0, hang: false, along: Along::Start };
            let block = self.block(flow, 0.0, 0.0, rows);
            (block.width().ceil() + 1.0, block.longest_word().ceil() + 1.0)
        };
        cells.map(width).collect()
    }

    /// How wide the columns of a table are: as wide as what they hold, or squeezed into the page.
    pub fn columns(&self, widths: Vec<(f32, f32)>, room: f32) -> Vec<f32> {
        let (least, cell) = (self.ty.text_size * 2.5, self.cell_room());
        let with_room = |width: f32| width.max(least) + cell.0 * 2.0;
        // An address is a word too, and may be longer than the page.
        let words: Vec<f32> = widths.iter().map(|w| with_room(w.1).min(room * 0.4)).collect();
        let mut widths: Vec<f32> = widths.iter().map(|w| with_room(w.0)).collect();
        squeeze(&mut widths, &words, room);
        widths
    }
}

/// Where something `wide` begins in a room.
pub fn put(along: Along, room: f32, wide: f32) -> f32 {
    match along {
        Along::Start => 0.0,
        Along::Center => ((room - wide) / 2.0).max(0.0).round(),
        Along::End => (room - wide).max(0.0).round(),
    }
}

/// A colour that is written in the text.
fn given([r, g, b, a]: [u8; 4]) -> Hsla {
    let part = |x: u8| x as f32 / 255.0;
    Rgba { r: part(r), g: part(g), b: part(b), a: part(a) }.into()
}

/// Takes room from the widest columns until all of them fit. As long as that is possible none becomes narrower than its
/// longest word.
fn squeeze(widths: &mut [f32], words: &[f32], room: f32) {
    let total: f32 = widths.iter().sum();
    if total <= room || widths.is_empty() {
        return;
    }
    if words.iter().sum::<f32>() <= room {
        // The width that no column may exceed, unless it has a longer word.
        let within =
            |most: f32| widths.iter().zip(words).map(move |(width, word)| width.min(most).max(word.min(*width)));
        let (mut fits, mut too_much) = (0.0, room);
        for _ in 0..24 {
            let middle = (fits + too_much) / 2.0;
            *(if within(middle).sum::<f32>() <= room { &mut fits } else { &mut too_much }) = middle;
        }
        let narrower: Vec<f32> = within(fits).map(f32::floor).collect();
        return widths.copy_from_slice(&narrower);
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
        let squeezed = |widths: &[f32], words: &[f32], room: f32| {
            let mut widths = widths.to_vec();
            squeeze(&mut widths, words, room);
            widths.iter().map(|width| width.round()).collect::<Vec<_>>()
        };
        let near = |widths: Vec<f32>, wanted: &[f32]| widths.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 1.0);
        assert!(near(squeezed(&[100.0, 900.0, 700.0], &[50.0; 3], 700.0), &[100.0, 300.0, 300.0]));
        assert_eq!(squeezed(&[100.0, 200.0], &[50.0; 2], 700.0), [100.0, 200.0]);
        // A long word keeps its column wide, and the others give way.
        assert!(near(squeezed(&[60.0, 500.0, 500.0], &[60.0, 300.0, 50.0], 500.0), &[60.0, 300.0, 140.0]));
        // Where the words alone are too wide all give way as before.
        assert_eq!(squeezed(&[400.0, 400.0], &[300.0; 2], 400.0), [200.0, 200.0]);
    }
}

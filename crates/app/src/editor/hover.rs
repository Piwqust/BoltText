//! What answers to the pointer in the text: the arrow beside a heading, the button that copies a block of
//! code, entries of the contents, pictures.

use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use bolttext_core::{
    buffer::Lines as _,
    markdown::{Align, InlineKind, LineKind},
};
use gpui_kit::{
    App, Bounds, ClipboardItem, Context, Corners, PathBuilder, Pixels, Point, TransformationMatrix, Window,
    assets::IconName, fill, point, px, size,
};

use super::{
    Editor, Placed,
    clipboard::for_others,
    drawn::Sketch,
    layout::{Mark, Rect, Thing},
    live::is_picture,
};
use crate::{
    picture::Source,
    settings::Settings,
    theme::{Look, mix},
};

/// The side of a button in the text, in points at the usual size.
const BUTTON: f32 = 26.0;
/// How long a button shows that the code was copied.
const SAID: Duration = Duration::from_millis(1400);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Press {
    Fold(usize),
    /// The first line of the block.
    Copy(usize),
    /// Goes to this line.
    Entry(usize),
}

/// What the pointer is over.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Hover {
    /// A heading or the first line of a block of code.
    line: Option<usize>,
    on: Option<Press>,
}

/// A picture on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureAt {
    /// Its source: `![…](…)` or `<img …>`, counted from the beginning of the text.
    pub range: Range<usize>,
    pub address: String,
    pub alt: String,
    /// Where it is in the window.
    pub bounds: Bounds<Pixels>,
    /// What the source says, if it is a tag.
    pub width: Option<f32>,
    pub align: Option<Align>,
    pub is_tag: bool,
    /// There is only a frame: it could not be found, or it is still being read.
    pub is_frame: bool,
}

impl Editor {
    /// A point of the window in the column of text.
    fn in_text(&self, position: Point<Pixels>) -> (f32, f64) {
        let origin = self.frame.bounds.origin;
        (f32::from(position.x - origin.x) - self.frame.left + self.scroll.x, f32::from(position.y - origin.y) as f64)
    }

    pub(super) fn zoom(&self) -> f32 {
        self.setting.as_ref().map_or(1.0, |s| s.ty.zoom)
    }

    /// The arrow that folds: before the title and the signs that hang there while it is written.
    pub(super) fn arrow(&self, placed: &Placed) -> Rect {
        let side = (18.0 * self.zoom()).round();
        let room = self.setting.as_ref().map_or(0.0, |s| s.room);
        let mirrored = self.setting.as_ref().is_some_and(|s| s.ways.right_to_left);
        let body = self.doc.as_ref().map_or(0, |d| d.line(placed.number).body as usize);
        let spot = placed.layout.spot(body);
        let left = placed.layout.blocks.iter().map(|b| b.x).fold(0.0, f32::min);
        let x = if mirrored { room + side * 0.35 - left } else { left - side * 1.35 };
        Rect { x, y: placed.y as f32 + spot.y + ((spot.height - side) / 2.0).round(), w: side, h: side }
    }

    /// The button that copies the block that begins in `first`, if a part of the block is on the screen.
    pub(super) fn copy_button(&self, first: usize) -> Option<Rect> {
        let doc = self.doc.as_ref()?;
        let block = doc.block_of(first)?;
        let mut lines = self.frame.lines.iter().filter(|p| block.contains(&p.number) && p.layout.height > 0.0);
        let top = lines.next()?;
        if top.layout.drawn.is_some() {
            return None;
        }
        let bottom = lines.next_back().unwrap_or(top);
        let side = (BUTTON * self.zoom()).round();
        let room = self.setting.as_ref().map_or(0.0, |s| s.room);
        // It keeps clear of the name of the language, and stays on the screen as long as the block does.
        let y = (top.y as f32 + 4.0).max(6.0);
        if y + side > bottom.y as f32 + bottom.layout.height {
            return None;
        }
        let named = top.layout.marks.iter().filter_map(|m| match m {
            Mark::Label { x, .. } if top.number == first && top.y > -10.0 => Some(*x),
            _ => None,
        });
        let right = named.filter(|x| *x > room / 2.0).fold(room - 5.0, f32::min);
        Some(Rect { x: right - side - 3.0, y, w: side, h: side })
    }

    fn hover_at(&self, position: Point<Pixels>) -> Hover {
        let nothing = Hover::default();
        let Some(doc) = self.doc.as_ref().filter(|_| self.is_live()) else { return nothing };
        if !self.frame.bounds.contains(&position) || self.on_scrollbar(position) {
            return nothing;
        }
        let (x, y) = self.in_text(position);
        let placed = self.frame.lines.iter().find(|p| p.y <= y && y < p.y + p.layout.height as f64);
        let Some(placed) = placed else { return nothing };
        let inside = |r: &Rect| r.contains(x, y as f32);
        match doc.line(placed.number).kind {
            LineKind::Heading(_) if doc.headings.binary_search_by_key(&placed.number, |h| h.line).is_ok() => {
                let on = inside(&self.arrow(placed)).then_some(Press::Fold(placed.number));
                Hover { line: Some(placed.number), on }
            }
            LineKind::Code { code, .. } => {
                let first = doc.codes[code as usize].lines.start;
                let on = self.copy_button(first).filter(inside).map(|_| Press::Copy(first));
                Hover { line: Some(first), on }
            }
            LineKind::Toc => {
                let down = (y - placed.y) as f32;
                let on = placed.layout.marks.iter().find_map(|mark| match mark {
                    Mark::Entry { rect, line } if rect.contains(x, down) => Some(Press::Entry(*line)),
                    _ => None,
                });
                Hover { line: None, on }
            }
            _ => nothing,
        }
    }

    /// The pointer has moved. Tells whether something looks different now.
    pub(super) fn hover(&mut self, position: Point<Pixels>, cx: &App) -> bool {
        let now = self.hover_at(position);
        let changed = std::mem::replace(&mut self.hovered, now) != now;
        if changed {
            self.glows.0.point(now.line, cx);
            self.glows.1.point(now.on, cx);
        }
        changed
    }

    pub(super) fn press_at(&self, position: Point<Pixels>) -> Option<Press> {
        self.hover_at(position).on
    }

    pub(super) fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        match press {
            Press::Fold(line) => self.toggle_fold(line, cx),
            Press::Entry(line) => self.go_to(line, 0, cx),
            Press::Copy(first) => {
                let Some(code) = self.code_of(first) else { return };
                cx.write_to_clipboard(ClipboardItem::new_string(for_others(code)));
                self.copied = Some((first, Instant::now()));
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SAID).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
                cx.notify();
            }
        }
    }

    /// The code of the block that begins in a line, without its fences and without the indent of a list.
    pub fn code_of(&self, first: usize) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let LineKind::Code { code, .. } = doc.line(first).kind else { return None };
        let mut out = String::new();
        for number in doc.codes.get(code as usize)?.body() {
            if number >= self.rope().line_count() {
                break;
            }
            let text = self.rope().line_text(number);
            out.push_str(text.get(doc.line(number).prefix as usize..).unwrap_or_default());
            out.push('\n');
        }
        out.pop();
        Some(out)
    }

    /// The picture under a point of the window.
    pub fn picture_at(&self, position: Point<Pixels>) -> Option<PictureAt> {
        let (x, y) = self.in_text(position);
        self.pictures_on_screen().into_iter().find(|(rect, _)| rect.contains(x, y as f32)).map(|(_, picture)| picture)
    }

    /// The picture or the diagram under a point of the window, to be looked at alone.
    pub(super) fn drawing_at(&self, position: Point<Pixels>, scale: f32) -> Option<Source> {
        if let Some(picture) = self.picture_at(position) {
            return self.picture_file(&picture.address).filter(|path| path.is_file()).map(Source::File);
        }
        self.sketch_at(position).map(|sketch| super::sketch::large(&sketch, scale * 2.0))
    }

    fn sketch_at(&self, position: Point<Pixels>) -> Option<Rc<Sketch>> {
        let doc = self.doc.as_ref().filter(|_| self.is_live())?;
        let (x, y) = self.in_text(position);
        let is_here = |p: &&Placed| {
            let drawn = p.layout.drawn.is_some() && matches!(doc.line(p.number).kind, LineKind::Code { .. });
            drawn && p.layout.pictures().iter().any(|(r, _)| r.contains(x, (y - p.y) as f32))
        };
        self.sketch_of(self.frame.lines.iter().find(is_here)?.number)
    }

    /// Whether a click with Ctrl, or any click while one reads, opens something here.
    pub(super) fn is_drawing_at(&self, position: Point<Pixels>) -> bool {
        self.sketch_at(position).is_some()
            || self
                .picture_at(position)
                .is_some_and(|p| self.picture_file(&p.address).is_some_and(|path| path.is_file()))
    }

    /// The picture whose source holds this place, if it is on the screen.
    pub fn picture_of(&self, at: usize) -> Option<PictureAt> {
        let mut all = self.pictures_on_screen().into_iter().map(|(_, picture)| picture);
        all.find(|p| p.range.start <= at && at <= p.range.end)
    }

    /// All pictures of the text that are on the screen, and where they are in the column of text.
    fn pictures_on_screen(&self) -> Vec<(Rect, PictureAt)> {
        let Some(doc) = self.doc.as_ref().filter(|_| self.is_live()) else { return Vec::new() };
        let mut out = Vec::new();
        for placed in &self.frame.lines {
            let lines = match &placed.layout.drawn {
                Some(drawing) if doc.line(placed.number).kind == LineKind::Html => drawing.lines.clone(),
                Some(_) => continue,
                None => placed.number..placed.number + 1,
            };
            let inlines = doc.inlines_of(lines).iter().filter(|i| is_picture(i));
            // They are drawn in the order they are written.
            for (inline, (rect, is_frame)) in inlines.zip(placed.layout.pictures()) {
                let info = match inline.kind {
                    InlineKind::Picture(at) => doc.pictures.get(at as usize),
                    _ => None,
                };
                let url = match inline.kind {
                    InlineKind::Image(url) => url,
                    _ => info.map_or(u32::MAX, |p| p.url),
                };
                let rect = Rect { y: rect.y + placed.y as f32, ..rect };
                let origin = self.frame.bounds.origin;
                let corner = point(origin.x + px(self.frame.left - self.scroll.x + rect.x), origin.y + px(rect.y));
                let alt = match info {
                    Some(info) => info.alt.clone(),
                    None => self.rope().text(inline.inside().start..inline.inside().end).into_owned(),
                };
                let picture = PictureAt {
                    range: inline.range.clone(),
                    address: doc.urls.get(url as usize).cloned().unwrap_or_default(),
                    alt,
                    bounds: Bounds::new(corner, size(px(rect.w), px(rect.h))),
                    width: info.and_then(|p| p.width),
                    align: info.and_then(|p| p.align),
                    is_tag: info.is_some(),
                    is_frame,
                };
                out.push((rect, picture));
            }
        }
        out
    }

    /// Paints the arrow and the button. `at` turns a place in the column of text into one of the window.
    pub(super) fn paint_tools(&self, look: &Look, at: &dyn Fn(&Rect) -> Bounds<Pixels>, window: &mut Window, cx: &App) {
        if !self.is_live() {
            return;
        }
        let Some(doc) = self.doc.as_ref() else { return };
        for placed in self.frame.lines.iter().filter(|p| matches!(doc.line(p.number).kind, LineKind::Heading(_))) {
            let folded = self.is_folded(placed.number);
            let there = if folded { 1.0 } else { self.glows.0.of(placed.number) };
            if there == 0.0 || placed.layout.blocks.is_empty() {
                continue;
            }
            let rect = self.arrow(placed);
            let hot = self.glows.1.of(Press::Fold(placed.number));
            if hot > 0.0 {
                let ground = look.hover.opacity(hot * there);
                window.paint_quad(fill(at(&rect), ground).corner_radii(Corners::all(px(5.0))));
            }
            let mirrored = cx.global::<Settings>().right_to_left;
            let points = match (folded, mirrored) {
                (false, _) => [(0.3, 0.41), (0.5, 0.61), (0.7, 0.41)],
                (true, false) => [(0.41, 0.3), (0.61, 0.5), (0.41, 0.7)],
                (true, true) => [(0.59, 0.3), (0.39, 0.5), (0.59, 0.7)],
            };
            let bounds = at(&rect);
            let spot = |(x, y): (f32, f32)| point(bounds.left() + px(rect.w * x), bounds.top() + px(rect.h * y));
            let mut path = PathBuilder::stroke(px(1.6 * self.zoom()));
            path.move_to(spot(points[0]));
            path.line_to(spot(points[1]));
            path.line_to(spot(points[2]));
            if let Ok(path) = path.build() {
                window.paint_path(path, mix(look.ink, look.soft, hot).opacity(there));
            }
        }
        for (first, there) in self.glows.0.seen() {
            if first < self.rope().line_count() && matches!(doc.line(first).kind, LineKind::Code { .. }) {
                self.paint_copy(first, there, look, at, window, cx);
            }
        }
    }

    /// The button that copies a block of code. `there`: how much of it is there.
    fn paint_copy(
        &self,
        first: usize,
        there: f32,
        look: &Look,
        at: &dyn Fn(&Rect) -> Bounds<Pixels>,
        window: &mut Window,
        cx: &App,
    ) {
        let Some(rect) = self.copy_button(first) else { return };
        let hot = self.glows.1.of(Press::Copy(first));
        let said = self.copied.is_some_and(|(line, since)| line == first && since.elapsed() < SAID);
        let ground = mix(look.ink, look.panel, 0.08 * hot);
        window.paint_quad(fill(at(&rect), ground.opacity(there)).corner_radii(Corners::all(px(6.0))));
        let side = (15.0 * self.zoom()).round();
        let inner = Rect { x: rect.x + (rect.w - side) / 2.0, y: rect.y + (rect.h - side) / 2.0, w: side, h: side };
        let (icon, colour) = match said {
            true => (IconName::Check, look.accent),
            false => (IconName::Copy, mix(look.ink, look.soft, hot)),
        };
        let still = TransformationMatrix::default();
        let _ = window.paint_svg(at(&inner), icon.path(), None, still, colour.opacity(there), cx);
    }
}

impl super::layout::LineLayout {
    /// Where the pictures of the line are, in their order, and whether there is only a frame.
    fn pictures(&self) -> Vec<(Rect, bool)> {
        let is_picture = |thing: &Thing| matches!(thing, Thing::Picture(..) | Thing::Sketch(..) | Thing::Frame { .. });
        let is_frame = |thing: &Thing| matches!(thing, Thing::Frame { .. });
        let mut out = Vec::new();
        for block in &self.blocks {
            for row in &block.rows {
                for (x, y, object) in row.objects().filter(|(.., o)| is_picture(&o.kind)) {
                    let height = object.up + object.down;
                    let rect = Rect { x: block.x + x, y: block.y + y - object.up, w: object.width, h: height };
                    out.push((rect, is_frame(&object.kind)));
                }
            }
        }
        for mark in &self.marks {
            if let Mark::Object { x, y, object } = mark
                && is_picture(&object.kind)
            {
                let rect = Rect { x: *x, y: y - object.up, w: object.width, h: object.up + object.down };
                out.push((rect, is_frame(&object.kind)));
            }
        }
        out
    }
}

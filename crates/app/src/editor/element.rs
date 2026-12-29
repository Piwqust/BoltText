//! Drawing. Everything is measured before the first thing is painted, so painting asks no questions.

use std::{
    ops::{Range, RangeInclusive},
    panic::Location,
    rc::Rc,
    time::Instant,
};

use bolttext_core::buffer::Lines as _;
use gpui_kit::{
    App, Bounds, ContentMask, Context, Corners, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler,
    Entity, GlobalElementId, Hitbox, HitboxBehavior, Hsla, ImageId, InspectorElementId, LayoutId, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, ScrollEvent, ShapedLine, Style, TextAlign,
    UnderlineStyle, Window, fill, point, px, relative, size,
};

use super::{
    CaretMove, Editor, Frame, Maths, Placed, Setting, Ways,
    ends::End,
    layout::{Block, Env, Face, LineLayout, Mark, Object, Plate, Rect, Style as TextLook, Thing, Type, display_of},
    shape::{Edges, Figure, Part},
    syntax_of,
    turn::Band,
};
use crate::{
    i18n::t,
    motion,
    settings::Settings,
    theme::{Look, look, mix},
};

pub(super) struct EditorElement {
    pub editor: Entity<Editor>,
}

/// A line where it is drawn.
pub(super) struct Drawn {
    pub y: f32,
    layout: Rc<LineLayout>,
    /// How far its task is on the way from not done to done, or back.
    ticked: f32,
}

impl Drawn {
    pub fn at_rest(y: f32, layout: Rc<LineLayout>) -> Self {
        Self { y, layout, ticked: 1.0 }
    }

    pub fn moved(self, by: f32) -> Self {
        Self { y: self.y + by, ..self }
    }
}

/// Everything to be painted, in points from the top left corner of the editor.
#[derive(Default)]
pub(super) struct Picture {
    left: f32,
    /// Text does not go to the left of this.
    clip: f32,
    lines: Vec<Drawn>,
    /// Which of them are drawn together, and how much of them is seen.
    bands: Vec<Band>,
    /// Pictures on their way in.
    fresh: Vec<(ImageId, f32)>,
    /// The rows of very long lines that are on the screen.
    rows: Vec<(f32, Block)>,
    here: Option<Rect>,
    numbers: Vec<(f32, f32, ShapedLine)>,
    guides: Vec<Rect>,
    found: Vec<(Rect, bool)>,
    /// One for every caret with something selected.
    selected: Vec<Figure>,
    /// The handles of what is selected.
    ends: Vec<End>,
    brackets: Vec<Rect>,
    unfinished: Vec<Rect>,
    misspelled: Vec<Rect>,
    caret: Option<Rect>,
    /// The other ones, if there are several.
    carets: Vec<Rect>,
    hint: Option<(f32, ShapedLine)>,
    veils: Vec<(Rect, f32)>,
    /// The bar at the side: where it is, how long, and how much of the pointer it feels.
    thumb: Option<(f32, f32, f32)>,
    ticks: Vec<f32>,
    row_height: f32,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = (Hitbox, Picture);

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style { size: size(relative(1.0).into(), relative(1.0).into()), ..Style::default() };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let picture = self.editor.update(cx, |editor, cx| {
            editor.drawing = true;
            let picture = editor.prepare(bounds, window, cx);
            editor.drawing = false;
            picture
        });
        (hitbox, picture)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        (hitbox, picture): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.editor.clone()), cx);
        self.point_at(hitbox, window, cx);
        self.listen(hitbox, window);
        let look = look(cx).clone();
        // On its way beside a panel the text may stand further to the left than it is going to.
        let slid = px(self.editor.read(cx).slid.min(0.0));
        let seen = Bounds::from_corners(point(bounds.left() + slid, bounds.top()), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: seen }), |window| {
            picture.paint(bounds, &look, window, cx);
            let at = |r: &Rect| picture.within(bounds, r);
            self.editor.read(cx).paint_tools(&look, &at, window, cx);
        });
    }
}

impl EditorElement {
    fn point_at(&self, hitbox: &Hitbox, window: &mut Window, cx: &mut App) {
        let position = window.mouse_position();
        let modifiers = window.modifiers();
        let zoom = cx.global::<Settings>().interface_zoom;
        let style = self.editor.update(cx, |editor, cx| {
            if editor.on_scrollbar(position) || editor.tick_at(position).is_some() {
                CursorStyle::Arrow
            } else if hitbox.is_hovered(window)
                && (editor.end_at(position, zoom).is_some()
                    || editor.press_at(position).is_some()
                    || editor.is_link_at(position, modifiers, window, cx))
            {
                CursorStyle::PointingHand
            } else {
                CursorStyle::IBeam
            }
        });
        window.set_cursor_style(style, hitbox);
    }

    fn listen(&self, hitbox: &Hitbox, window: &mut Window) {
        let (editor, over) = (self.editor.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && over.is_hovered(window) {
                editor.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
            }
        });
        let (editor, over) = (self.editor.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            editor.update(cx, |editor, cx| {
                if editor.drag.is_some() {
                    return editor.mouse_move(event, window, cx);
                }
                let position = if over.is_hovered(window) { event.position } else { outside() };
                let zoom = cx.global::<Settings>().interface_zoom;
                let changed = editor.hover(position, cx) | editor.hover_end(position, zoom);
                if changed
                    || over.is_hovered(window) && (editor.on_scrollbar(event.position) || event.modifiers.secondary(cx))
                {
                    cx.notify();
                }
            });
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                editor.update(cx, |editor, cx| editor.mouse_let_go(event.position, window, cx));
            }
        });
        let (editor, over) = (self.editor.clone(), hitbox.clone());
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            // With Ctrl the wheel changes the size of the text: that is the window's business.
            if phase == DispatchPhase::Bubble && over.should_handle_scroll(window) && !event.modifiers.secondary(cx) {
                editor.update(cx, |editor, cx| editor.wheel(event, window, cx));
            }
        });
    }
}

/// Code that is not broken goes no further than its panel.
fn cut(strip: &mut Rect, (left, right): (f32, f32)) {
    let end = (strip.x + strip.w).min(right);
    strip.x = strip.x.max(left);
    strip.w = (end - strip.x).max(0.0);
}

/// A point where nothing is.
fn outside() -> Point<Pixels> {
    point(px(-1e6), px(-1e6))
}

impl Editor {
    /// Lays out what is on the screen.
    fn prepare(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Picture {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let settings = cx.global::<Settings>();
        let ty = Type {
            text: settings.text_font.clone().into(),
            display: display_of(&settings.text_font),
            code: settings.code_font.clone().into(),
            text_size: settings.text_size * settings.interface_zoom,
            code_size: settings.code_size * settings.interface_zoom,
            tab: settings.tab_size,
            line: settings.line_height,
            zoom: settings.interface_zoom,
        };
        let ways = Ways {
            code_numbers: settings.code_numbers,
            cut_code: (!settings.wrap_code).then_some(0.0),
            right_to_left: settings.right_to_left,
            hint: settings.insert_hint,
            ..Ways::default()
        };
        let syntax = syntax_of(settings);
        (self.smooth, self.no_scrollbar) = (settings.smooth_scrolling, settings.hide_scrollbar);
        self.typewriter = settings.typewriter;
        self.slides = settings.caret_glide && !cx.reduce_motion();
        let (text_width, wrap, line_numbers, focus_mode) =
            (settings.text_width * settings.interface_zoom, settings.wrap, settings.line_numbers, settings.focus);
        let looks: Look = look(cx).clone();
        let live = self.is_live();
        let system = window.text_system().clone();
        let maths = cx.default_global::<Maths>().clone();
        let count = self.rope().line_count();
        let (left, room, number_width) = {
            let env = Env { system: &system, maths: &maths, look: &looks, ty: &ty, width: 0.0, margin: 0.0 };
            if live {
                let (left, room) = super::place::column(width, text_width);
                (left, room, 0.0)
            } else {
                let digits = (count.ilog10() as usize + 1).max(3);
                let numbers = if line_numbers {
                    (digits as f32 * env.letter_width(&number_look(&ty, looks.faint))).ceil()
                } else {
                    0.0
                };
                let left = if line_numbers { numbers + 42.0 } else { 28.0 };
                (left, (width - left - 28.0).max(80.0), numbers)
            }
        };
        self.frame.bounds = bounds;
        self.count_soon(cx);
        // More than the signs need makes no difference.
        let margin = left.min(80.0 * ty.zoom);
        self.settle(Setting { ty: ty.clone(), room, margin, wrap, live, look: looks.version, ways }, syntax, cx);
        self.section.source = left;
        let left = left + self.slid;

        self.hold(window, cx);
        self.advance(height, window, cx);
        if let Some(bring) = self.bring.take() {
            self.show(self.selection.head, bring, window, cx);
        }
        self.scroll_by(0.0, window, cx);
        if self.glide.abs() > 0.4 || self.drag_past != 0.0 {
            window.request_animation_frame();
        }

        let row = if live { ty.text_line() } else { ty.code_line() };
        let most = (height / row).ceil() as usize + 2;
        self.colour(self.scroll.line..self.scroll.line + most, cx);

        let mut picture = Picture {
            left: left - self.scroll.x,
            // What is selected begins a little before the letters, and has a handle there.
            clip: if live { self.slid.min(0.0) } else { left - 14.0 },
            row_height: row,
            ..Picture::default()
        };
        let mut lines = Vec::new();
        let mut number = self.seen_from(self.scroll.line);
        let mut y = -self.scroll.offset;
        while number < count && y < height as f64 {
            let layout = self.layout(number, window, cx);
            lines.push(Placed { number, y, layout: layout.clone() });
            y += layout.height as f64;
            number = self.seen_from(number + 1);
        }
        self.frame = Frame { bounds, left, lines };
        self.drawn_at = Some((self.scroll, self.version()));
        self.find_place(cx);

        self.place_text(&mut picture, height, window, cx);
        picture.bands = self.turn_lines(&mut picture.lines, height, cx);
        picture.fresh = self.arrivals.fresh(cx);
        if self.is_turning() || !picture.fresh.is_empty() || self.glows.0.is_moving() || self.glows.1.is_moving() {
            window.request_animation_frame();
        }
        if !live {
            self.place_code_help(&mut picture, &ty, &looks, number_width, width, line_numbers, window, &maths);
        }
        self.place_caret(&mut picture, window, cx);
        if self.is_blank() {
            let env = Env { system: &system, maths: &maths, look: &looks, ty: &ty, width: room, margin: left };
            let style = TextLook::new(
                if live { Face::Text } else { Face::Code },
                if live { ty.text_size } else { ty.code_size },
                looks.faint,
            );
            // Beside the panels there may be room for the first half only.
            let whole = t("Start writing, or drop a file here", "Начните писать или перетащите сюда файл");
            let word = Some(env.word(whole, &style))
                .filter(|word| f32::from(word.width()) <= room)
                .unwrap_or_else(|| env.word(t("Start writing", "Начните писать"), &style));
            picture.hint =
                self.frame.lines.first().map(|p| (p.y as f32 + p.layout.blocks.first().map_or(0.0, |b| b.y), word));
        }
        if focus_mode {
            picture.veils = self.veils(width, height, window, cx);
        } else {
            self.light = None;
        }
        self.ticked.retain(|ticked| motion::gone(ticked.1, cx) < 1.0);
        if !self.ticked.is_empty() {
            window.request_animation_frame();
        }
        let mouse = window.mouse_position();
        let hot = self.on_scrollbar(mouse) || self.drag == Some(super::Drag::Scrollbar);
        let hot = motion::share("thumb", hot, window, cx);
        picture.thumb = self.thumb().map(|(top, length)| (top, length, hot));
        if picture.thumb.is_some() && self.found.len() <= 2000 {
            let (total, _) = self.extent();
            let above = self.margins().0;
            let lines = self.found.iter().map(|r| self.rope().line_of(r.start));
            let mut seen = usize::MAX;
            for line in lines {
                if line != seen {
                    picture.ticks.push(((self.heights.above(line) + above) / total) as f32 * height);
                    seen = line;
                }
            }
        }
        picture
    }

    /// Goes on with scrolling that has been begun.
    fn advance(&mut self, height: f32, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let passed =
            self.last_frame.replace(now).map_or(0.016, |before| now.duration_since(before).as_secs_f64()).min(0.05);
        if self.glide.abs() > 0.4 {
            let step = self.glide * (1.0 - (-passed * 17.0).exp());
            let before = self.scroll;
            self.scroll_by(step, window, cx);
            self.glide -= step;
            if before == self.scroll && step.abs() > 0.01 {
                self.glide = 0.0;
            }
        } else if self.glide != 0.0 {
            self.scroll_by(self.glide, window, cx);
            self.glide = 0.0;
        }
        if self.drag_past != 0.0 && self.drag.is_some() {
            let speed = (self.drag_past.abs() * 14.0).min(height * 5.0) * self.drag_past.signum();
            self.scroll_by(speed as f64 * passed, window, cx);
            self.drag_to(window.mouse_position(), window, cx);
        }
    }

    /// The strips of a range of the text on the screen.
    pub(super) fn strips(
        &mut self,
        range: &Range<usize>,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Rect> {
        let rows = self.rows_on_screen(range, height, window, cx, |layout, src, _| layout.strips(src));
        rows.into_iter().map(|(_, row)| row).collect()
    }

    /// The same for what is selected: the ends of lines are too, and all rows are one figure.
    pub(super) fn figure(
        &mut self,
        range: &Range<usize>,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Figure {
        let rows = self.rows_on_screen(range, height, window, cx, LineLayout::rows);
        let [first, last] = self.lines_of(range);
        let left = [first, last].map(|line| self.rows_of_line(line, window, cx).0.map(|edges| edges.left));
        let left = left.into_iter().flatten().reduce(f32::min).unwrap_or(0.0);
        let mut parts: Vec<Part> = Vec::with_capacity(rows.len());
        let mut known = None;
        for (number, rect) in rows {
            let (line, whole, above, below) = match &known {
                Some((of, line)) if *of == number => line,
                _ => {
                    let (line, whole) = self.rows_of_line(number, window, cx);
                    let above = self.letters_beside(number, first..=last, false, window, cx);
                    let below = self.letters_beside(number, first..=last, true, window, cx);
                    &known.insert((number, (line, whole, above, below))).1
                }
            };
            let top = self.frame.lines.iter().find(|p| p.number == number).map_or(0.0, |p| p.y as f32);
            let row = whole.iter().position(|row| (row.y + top - rect.y).abs() < 1.0);
            parts.push(Part {
                rect,
                whole: row.map_or(rect, |at| Rect { y: rect.y, h: rect.h, ..whole[at] }),
                is_foot: row.is_none_or(|at| at + 1 == whole.len()),
                line: *line,
                above: *above,
                below: *below,
            });
        }
        let ends = self.frame.lines.last().is_none_or(|p| last <= p.number);
        let mut figure = Figure::over(&parts, left, ends);
        if !ends {
            figure.goes_on();
        }
        if self.frame.lines.first().is_some_and(|p| range.start < self.rope().line_range(p.number).start) {
            figure.comes_from_above();
        }
        figure
    }

    /// The lines a selection begins and ends in. What goes as far as the end of a line ends there, and not before the next one.
    pub(super) fn lines_of(&self, range: &Range<usize>) -> [usize; 2] {
        let [first, last] = [range.start, range.end].map(|at| self.rope().line_of(at));
        [first, if last > first && self.rope().line_range(last).start == range.end { last - 1 } else { last }]
    }

    /// All rows of a line as if all of it were selected, from its own top, and how far its letters go.
    fn rows_of_line(&mut self, line: usize, window: &mut Window, cx: &mut App) -> (Option<Edges>, Vec<Rect>) {
        let layout = self.layout(line, window, cx);
        if layout.grid.is_some() {
            // Its rows are cut where the room ends, and all of them there.
            return (None, Vec::new());
        }
        let mut rows = layout.rows(0..self.rope().line_range(line).len(), true);
        if let Some(clip) = layout.clip {
            rows.iter_mut().for_each(|row| cut(row, clip));
        }
        (Edges::of(&rows), rows)
    }

    /// The nearest line with letters above a line or below it, among the `lines` that are selected.
    fn letters_beside(
        &mut self,
        line: usize,
        lines: RangeInclusive<usize>,
        down: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Edges> {
        /// So many empty ones may stand between them.
        const FAR: usize = 6;
        let beside = |far: usize| if down { Some(line + far) } else { line.checked_sub(far) };
        let mut near = (1..=FAR).filter_map(beside).filter(|line| lines.contains(line));
        near.find_map(|line| self.rows_of_line(line, window, cx).0)
    }

    /// `of`: what is wanted of a line: its layout, the bytes in it, and whether the range goes on behind it.
    fn rows_on_screen(
        &mut self,
        range: &Range<usize>,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
        of: impl Fn(&LineLayout, Range<usize>, bool) -> Vec<Rect>,
    ) -> Vec<(usize, Rect)> {
        let mut out = Vec::new();
        for at in 0..self.frame.lines.len() {
            let Placed { number, y, layout } = &self.frame.lines[at];
            let (number, y, layout) = (*number, *y, layout.clone());
            let mut line = self.rope().line_range(number);
            if let Some(drawing) = &layout.drawn {
                // It answers for all lines of its block.
                line.end = (line.start + drawing.len).min(self.rope().len());
            }
            if range.start > line.end || range.end < line.start {
                continue;
            }
            let src = range.start.max(line.start) - line.start..range.end.min(line.end) - line.start;
            let mut strips = Vec::new();
            if let Some(grid) = layout.grid {
                for row in visible_rows(&grid, y, height) {
                    let block = self.grid_row(number, &grid, row, window, cx);
                    let part = LineLayout { blocks: vec![block], ..Default::default() };
                    let base = row as f64 * grid.row as f64;
                    strips.extend(
                        part.strips(src.clone())
                            .into_iter()
                            .map(|r| Rect { y: (y + base + (r.y as f64 - base)) as f32, ..r }),
                    );
                }
            } else {
                strips.extend(
                    of(&layout, src, range.end > line.end).into_iter().map(|r| Rect { y: r.y + y as f32, ..r }),
                );
            }
            if let Some(clip) = layout.clip {
                strips.iter_mut().for_each(|strip| cut(strip, clip));
            }
            out.extend(strips.into_iter().map(|strip| (number, strip)));
        }
        out
    }

    fn place_text(&mut self, picture: &mut Picture, height: f32, window: &mut Window, cx: &mut Context<Self>) {
        for at in 0..self.frame.lines.len() {
            let Placed { number, y, layout } = &self.frame.lines[at];
            let (number, y, layout) = (*number, *y, layout.clone());
            if let Some(grid) = layout.grid {
                for row in visible_rows(&grid, y, height) {
                    let mut block = self.grid_row(number, &grid, row, window, cx);
                    block.y = 0.0;
                    picture.rows.push(((y + row as f64 * grid.row as f64) as f32, block));
                }
            }
            let ticked =
                self.ticked.iter().find(|ticked| ticked.0 == number).map_or(1.0, |ticked| motion::gone(ticked.1, cx));
            picture.lines.push(Drawn { y: y as f32, layout, ticked });
        }
        let selection = self.selection.range();
        // The place that was just found is selected too: its own colour says enough.
        let found_here = self.found_now.and_then(|n| self.found.get(n)) == Some(&selection);
        if !selection.is_empty() && !found_here {
            let mut figure = self.figure(&selection, height, window, cx);
            picture.ends = self.place_ends(&figure, picture.left, window, cx);
            figure.held = !picture.ends.is_empty();
            picture.selected.push(figure);
        } else {
            self.place_ends(&Figure::default(), picture.left, window, cx);
        }
        let (carets, selected) = self.place_others(height, window, cx);
        picture.selected.extend(selected);
        if self.caret_on || self.drag.is_some() {
            let left = picture.left;
            picture.carets = carets.into_iter().map(|r| Rect { x: r.x + left, ..r }).collect();
        }
        if let Some(marked) = self.marked.clone() {
            let strips = self.strips(&marked, height, window, cx);
            picture.unfinished = strips.into_iter().map(|r| Rect { y: r.y + r.h - 4.0, h: 1.5, ..r }).collect();
        }
        picture.misspelled = self.mistakes(height, window, cx);
        if !self.found.is_empty()
            && let (Some(first), Some(last)) = (self.frame.lines.first(), self.frame.lines.last())
        {
            let shown = self.rope().line_range(first.number).start..self.rope().line_range(last.number).end;
            let found = self.found.clone();
            let from = found.partition_point(|r| r.end < shown.start);
            for (at, range) in found[from..].iter().enumerate().take_while(|(_, r)| r.start <= shown.end).take(2000) {
                let now = self.found_now == Some(from + at);
                picture.found.extend(self.strips(range, height, window, cx).into_iter().map(|r| (r, now)));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn place_code_help(
        &mut self,
        picture: &mut Picture,
        ty: &Type,
        looks: &Look,
        number_width: f32,
        width: f32,
        line_numbers: bool,
        window: &mut Window,
        maths: &Maths,
    ) {
        let system = window.text_system().clone();
        let env = Env { system: &system, maths, look: looks, ty, width: 0.0, margin: 0.0 };
        let here = self.caret_line();
        if let Some(placed) = self
            .frame
            .lines
            .iter()
            .find(|p| p.number == here)
            .filter(|p| self.selection.is_empty() && p.layout.grid.is_none())
        {
            picture.here = Some(Rect { x: 0.0, y: placed.y as f32, w: width, h: placed.layout.height });
        }
        if line_numbers {
            for placed in &self.frame.lines {
                let colour = if placed.number == here { looks.soft } else { looks.faint };
                let word = env.word(&(placed.number + 1).to_string(), &number_look(ty, colour));
                let x = 18.0 + self.slid + number_width - f32::from(word.width());
                picture.numbers.push((x, placed.y as f32, word));
            }
        }
        // Thin lines show which code belongs together. An empty line goes on with the ones around it.
        let letter = env.letter_width(&TextLook::new(Face::Code, ty.code_size, looks.ink));
        let step = if self.indent == "\t" { ty.tab } else { self.indent.len().max(2) };
        let indents: Vec<usize> = self.frame.lines.iter().map(|p| p.layout.indent).collect();
        for (at, placed) in self.frame.lines.iter().enumerate() {
            let indent = if indents[at] == usize::MAX {
                let near =
                    |mut list: Box<dyn Iterator<Item = &usize>>| list.find(|i| **i != usize::MAX).copied().unwrap_or(0);
                near(Box::new(indents[..at].iter().rev())).min(near(Box::new(indents[at..].iter())))
            } else {
                indents[at]
            };
            for column in (step..indent).step_by(step).take(24) {
                picture.guides.push(Rect {
                    x: (column as f32 * letter).round(),
                    y: placed.y as f32,
                    w: 1.0,
                    h: placed.layout.height,
                });
            }
        }
        if let Some((open, close)) = self.bracket_pair() {
            for at in [open, close] {
                let line = self.rope().line_of(at);
                if let Some(placed) = self.frame.lines.iter().find(|p| p.number == line && p.layout.grid.is_none()) {
                    let src = at - self.rope().line_range(line).start;
                    picture.brackets.extend(
                        placed.layout.strips(src..src + 1).into_iter().map(|r| Rect { y: r.y + placed.y as f32, ..r }),
                    );
                }
            }
        }
    }

    /// The bracket at the caret and the one that goes with it.
    fn bracket_pair(&self) -> Option<(usize, usize)> {
        const FAR: usize = 20_000;
        let rope = self.rope();
        let at = self.selection.head;
        let is_bracket = |c: char| "()[]{}".contains(c);
        let before = (at > 0).then(|| rope.floor_char_boundary(at - 1));
        let here =
            [Some(at).filter(|a| *a < rope.len()), before].into_iter().flatten().find(|a| is_bracket(rope.char(*a)))?;
        let letter = rope.char(here);
        let (other, forward) = match letter {
            '(' => (')', true),
            '[' => (']', true),
            '{' => ('}', true),
            ')' => ('(', false),
            ']' => ('[', false),
            _ => ('{', false),
        };
        let mut depth = 0;
        let mut step = |place: usize, c: char| {
            if c == letter {
                depth += 1;
            } else if c == other {
                depth -= 1;
            }
            (depth == 0).then_some(place)
        };
        if forward {
            let found = rope.char_indices_at(here).take(FAR).find_map(|(place, c)| step(place, c))?;
            Some((here, found))
        } else {
            let mut letters = rope.char_indices_at(here + 1);
            for _ in 0..FAR {
                let (place, c) = letters.prev()?;
                if let Some(found) = step(place, c) {
                    return Some((found, here));
                }
            }
            None
        }
    }

    fn place_caret(&mut self, picture: &mut Picture, window: &mut Window, cx: &mut Context<Self>) {
        const GLIDE: f32 = 0.085;
        let head = self.selection.head;
        let line = self.rope().line_of(head);
        let Some(y) = self.frame.lines.iter().find(|p| p.number == line).map(|p| p.y) else {
            self.caret_seen = None;
            return;
        };
        let spot = self.caret_spot(window, cx);
        // As tall as the letters rather than the row.
        let tall = (spot.height * 0.82).round().min(spot.height);
        let to = point(picture.left + spot.x - 1.0, (y + spot.y as f64) as f32 + ((spot.height - tall) / 2.0).round());
        // The end of a selection is where the pointer is: a caret on its way there would only be late.
        let slides = self.slides && self.selection.is_empty() && self.drag.is_none();
        match self.caret_seen {
            Some(_) if !slides => self.caret_move = None,
            Some((at, from, was)) if at != head => {
                let near = (from.x - to.x).abs() < 500.0 && (from.y - to.y).abs() < 240.0;
                self.caret_move = near.then(|| CaretMove { from, to, height: (was, tall), since: Instant::now() });
            }
            Some((_, from, _)) if from != to && self.caret_move.as_ref().is_none_or(|m| m.to != to) => {
                self.caret_move = None
            }
            _ => {}
        }
        let mut now = (to, tall);
        if let Some(moving) = &self.caret_move {
            let share = (moving.since.elapsed().as_secs_f32() / GLIDE).min(1.0);
            let eased = 1.0 - (1.0 - share).powi(3);
            let part = |a: f32, b: f32| a + (b - a) * eased;
            now = (point(part(moving.from.x, to.x), part(moving.from.y, to.y)), part(moving.height.0, tall));
            if share < 1.0 {
                window.request_animation_frame();
            } else {
                self.caret_move = None;
            }
        }
        self.caret_seen = Some((head, now.0, now.1));
        if self.caret_move.is_none() {
            self.caret_seen = Some((head, to, tall));
        }
        // At its end what is selected has a handle, and the caret would only stand beside it.
        let held = !self.selection.is_empty() && self.is_held(self.selection.head);
        // While a section folds the caret may stand under it, and is not where it is seen.
        let shown = (self.caret_on || self.drag.is_some()) && !self.reading && !held && !self.is_turning();
        if shown && self.focus.is_focused(window) {
            picture.caret = Some(Rect { x: now.0.x, y: now.0.y, w: 2.0, h: now.1 });
        }
    }
}

fn number_look(ty: &Type, colour: Hsla) -> TextLook {
    TextLook::new(Face::Code, (ty.code_size * 0.88 * 2.0).round() / 2.0, colour)
}

fn visible_rows(grid: &super::Grid, y: f64, height: f32) -> Range<usize> {
    let row = grid.row as f64;
    let first = ((-y / row).floor().max(0.0) as usize).min(grid.rows);
    let last = (((height as f64 - y) / row).ceil().max(0.0) as usize).min(grid.rows);
    first..last
}

impl Picture {
    /// A place in the column of text as one of the window.
    fn within(&self, bounds: Bounds<Pixels>, r: &Rect) -> Bounds<Pixels> {
        let origin = bounds.origin;
        Bounds::new(point(origin.x + px(self.left + r.x), origin.y + px(r.y)), size(px(r.w), px(r.h)))
    }

    fn paint(&self, bounds: Bounds<Pixels>, look: &Look, window: &mut Window, cx: &mut App) {
        let origin = bounds.origin;
        let at = |r: &Rect| Bounds::new(point(origin.x + px(r.x), origin.y + px(r.y)), size(px(r.w), px(r.h)));
        // In the column of text.
        let within = |r: &Rect| at(&Rect { x: r.x + self.left, ..*r });
        if let Some(here) = &self.here {
            window.paint_quad(fill(at(here), look.here));
        }
        for (x, y, number) in &self.numbers {
            let place = point(origin.x + px(*x), origin.y + px(*y));
            let _ = number.paint(place, px(self.row_height), TextAlign::Left, None, window, cx);
        }
        let clip = Bounds::from_corners(point(origin.x + px(self.clip), origin.y), bounds.bottom_right());
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            self.by_bands(bounds, window, |line, window| {
                for mark in &line.layout.marks {
                    self.paint_mark(mark, line, origin, look, window, cx);
                }
            });
            for guide in &self.guides {
                window.paint_quad(fill(within(guide), look.ink.opacity(0.09)));
            }
            for bracket in &self.brackets {
                window.paint_quad(fill(within(bracket), look.accent.opacity(0.22)).corner_radii(Corners::all(px(3.0))));
            }
            self.by_bands(bounds, window, |line, window| {
                for block in &line.layout.blocks {
                    self.paint_plates(block, line.y, origin, look, window);
                }
            });
            for (rect, now) in &self.found {
                let colour = if *now { look.found_now } else { look.found };
                // No taller than the letters need, so that rows do not run into each other.
                let less = (rect.h * 0.09).round();
                let place = Rect { x: rect.x - 1.0, y: rect.y + less, w: rect.w + 2.0, h: rect.h - less * 2.0 };
                window.paint_quad(fill(within(&place), colour).corner_radii(Corners::all(px(3.0))));
            }
            let column = point(origin.x + px(self.left), origin.y);
            let scale = window.scale_factor();
            for path in self.selected.iter().flat_map(|figure| figure.paths(column, scale)) {
                window.paint_path(path, look.selection);
            }
            self.by_bands(bounds, window, |line, window| {
                // Code that is not broken goes no further than its panel.
                let cut = line.layout.clip.map(|(left, right)| {
                    let strip = Rect { x: left, y: line.y, w: right - left, h: line.layout.height };
                    ContentMask { bounds: within(&strip) }
                });
                window.with_content_mask(cut, |window| {
                    for block in &line.layout.blocks {
                        self.paint_block(block, line.y, origin, look, window, cx);
                    }
                });
            });
            for (y, block) in &self.rows {
                self.paint_block(block, *y, origin, look, window, cx);
            }
            for word in &self.misspelled {
                let wave = UnderlineStyle { color: Some(look.red), thickness: px(1.0), wavy: true };
                let place = within(&Rect { y: word.y + word.h - 6.0, h: 1.0, ..*word });
                window.paint_underline(place.origin, place.size.width, &wave);
            }
            for strip in &self.unfinished {
                window.paint_quad(fill(within(strip), look.ink.opacity(0.6)));
            }
            if let Some((y, hint)) = &self.hint {
                let place = point(origin.x + px(self.left), origin.y + px(*y));
                let _ = hint.paint(place, px(self.row_height), TextAlign::Left, None, window, cx);
            }
            for line in &self.lines {
                self.paint_bubble(line, bounds, look, window, cx);
            }
            for (veil, dim) in &self.veils {
                window.paint_quad(fill(at(veil), look.paper.opacity(*dim)));
            }
            for end in &self.ends {
                window.paint_quad(fill(within(&end.bar), look.accent));
                let ball = fill(within(&end.ball), look.accent);
                window.paint_quad(ball.corner_radii(Corners::all(px(end.ball.w / 2.0))));
            }
            for caret in self.caret.iter().chain(self.caret.iter().flat_map(|_| &self.carets)) {
                window.paint_quad(fill(at(caret), look.accent).corner_radii(Corners::all(px(1.0))));
            }
        });
        if let Some((top, length, hot)) = self.thumb {
            let wide = 6.0 + 2.0 * hot;
            let place = Rect { x: f32::from(bounds.size.width) - wide - 3.0, y: top + 3.0, w: wide, h: length - 6.0 };
            for tick in &self.ticks {
                let place = Rect { x: f32::from(bounds.size.width) - 12.0, y: *tick, w: 9.0, h: 2.0 };
                window.paint_quad(fill(at(&place), look.yellow.opacity(0.8)));
            }
            let colour = look.ink.opacity(0.16 + 0.18 * hot);
            window.paint_quad(fill(at(&place), colour).corner_radii(Corners::all(px(wide / 2.0))));
        }
    }

    /// Every line, within what is to be seen of it.
    fn by_bands(&self, bounds: Bounds<Pixels>, window: &mut Window, mut paint: impl FnMut(&Drawn, &mut Window)) {
        for (lines, band) in &self.bands {
            let seen = band.map(|(top, bottom)| {
                let corner = |x: Pixels, y: f32| point(x, bounds.top() + px(y));
                ContentMask { bounds: Bounds::from_corners(corner(bounds.left(), top), corner(bounds.right(), bottom)) }
            });
            window.with_content_mask(seen, |window| {
                self.lines[lines.clone()].iter().for_each(|line| paint(line, window));
            });
        }
    }

    fn paint_block(
        &self,
        block: &Block,
        y: f32,
        origin: Point<Pixels>,
        look: &Look,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in &block.rows {
            for (x, down, line) in row.pieces() {
                let place = point(origin.x + px(self.left + block.x + x), origin.y + px(y + block.y + down));
                let _ = line.paint(place, px(row.line), TextAlign::Left, None, window, cx);
            }
            for (x, down, object) in row.objects() {
                self.paint_object(object, (block.x + x, y + block.y + down), origin, look, window, cx);
            }
        }
    }

    /// `y` is the line it stands on, from the top of the editor.
    fn paint_object(
        &self,
        object: &Object,
        (x, y): (f32, f32),
        origin: Point<Pixels>,
        look: &Look,
        window: &mut Window,
        cx: &mut App,
    ) {
        let rect = Rect { x, y: y - object.up, w: object.width, h: object.up + object.down };
        let corner = point(origin.x + px(self.left + rect.x), origin.y + px(rect.y));
        let bounds = Bounds::new(corner, size(px(rect.w), px(rect.h)));
        let radius = match &object.kind {
            Thing::Break | Thing::Strut => return,
            Thing::Formula(formula, colour) => {
                return formula.paint(point(corner.x, origin.y + px(y)), *colour, window, cx);
            }
            Thing::Picture(image, radius) => {
                let _ = window.paint_image(bounds, bounds, Corners::all(px(*radius)), image.clone(), 0, false);
                *radius
            }
            Thing::Sketch(image) => {
                let _ = window.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false);
                0.0
            }
            Thing::Frame { line, colour } => {
                let radius = (rect.h * 0.2).min(8.0);
                window.paint_quad(gpui_kit::quad(
                    bounds,
                    Corners::all(px(radius)),
                    *colour,
                    gpui_kit::Edges::all(px(1.0)),
                    look.line,
                    gpui_kit::BorderStyle::Solid,
                ));
                let inside = point(corner.x + (px(rect.w) - line.width()) / 2.0, corner.y);
                let _ = line.paint(inside, px(rect.h), TextAlign::Left, None, window, cx);
                radius
            }
        };
        let image = match &object.kind {
            Thing::Picture(image, _) | Thing::Sketch(image) => Some(image.id),
            _ => None,
        };
        if let Some((_, part)) = self.fresh.iter().find(|(fresh, _)| Some(*fresh) == image) {
            window.paint_quad(fill(bounds, look.paper.opacity(1.0 - part)).corner_radii(Corners::all(px(radius))));
        }
        // A picture lies over the colour of the selection. A diagram has the ground of the text, and is to look like it.
        let colour = if matches!(object.kind, Thing::Sketch(..)) { look.selection } else { look.accent.opacity(0.3) };
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        if self.selected.iter().any(|figure| figure.contains(cx, cy)) {
            window.paint_quad(fill(bounds, colour).corner_radii(Corners::all(px(radius))));
        }
    }

    /// The card with the formula that is being written.
    fn paint_bubble(&self, line: &Drawn, bounds: Bounds<Pixels>, look: &Look, window: &mut Window, cx: &mut App) {
        let Some(bubble) = &line.layout.bubble else { return };
        let (width, up, down) = match &bubble.object {
            Ok(object) => (object.width, object.up, object.down),
            Err(words) => (f32::from(words.width()), 13.0, 5.0),
        };
        let (side, air) = (12.0, 8.0);
        let most = f32::from(bounds.size.width) - self.left - width - side * 2.0 - 12.0;
        let x = bubble.x.min(most).max(8.0 - self.left);
        let card =
            Rect { x: x - side * 0.5, y: line.y + bubble.y + 5.0, w: width + side * 2.0, h: up + down + air * 2.0 };
        let place = self.within(bounds, &card);
        let shadow: Vec<_> = look.shadow().into_iter().skip(1).collect();
        window.paint_drop_shadows(place, Corners::all(px(8.0)), &shadow);
        window.paint_quad(gpui_kit::quad(
            place,
            Corners::all(px(8.0)),
            look.raised,
            gpui_kit::Edges::all(px(1.0)),
            look.line,
            gpui_kit::BorderStyle::Solid,
        ));
        match &bubble.object {
            Ok(object) => {
                let at = (card.x + side, (card.y + air + up).round());
                self.paint_object(object, at, bounds.origin, look, window, cx);
            }
            Err(words) => {
                let at = point(place.left() + px(side), place.top());
                let _ = words.paint(at, place.size.height, TextAlign::Left, None, window, cx);
            }
        }
    }

    fn paint_plates(&self, block: &Block, y: f32, origin: Point<Pixels>, look: &Look, window: &mut Window) {
        for row in &block.rows {
            for (from, to, plate) in &row.plates {
                let (share, radius, colour) = match plate {
                    Plate::Code => (0.76, 4.5, mix(look.ink, look.paper, 0.075)),
                    Plate::Key => (0.74, 5.0, look.raised),
                    Plate::Marker(colour) => (0.78, 3.0, *colour),
                };
                let high = (row.line * share).round();
                let place = point(
                    origin.x + px(self.left + block.x + row.x + from),
                    origin.y + px(y + block.y + row.y + row.top + ((row.line - high) / 2.0).round()),
                );
                let bounds = Bounds::new(place, size(px(to - from), px(high)));
                if *plate == Plate::Key {
                    // A key stands out a little: its lower edge can be seen.
                    let edge = mix(look.soft, look.paper, 0.45);
                    let below = Bounds::new(point(place.x, place.y + px(1.5)), bounds.size);
                    window.paint_quad(fill(below, edge).corner_radii(Corners::all(px(radius))));
                    window.paint_quad(gpui_kit::quad(
                        bounds,
                        Corners::all(px(radius)),
                        colour,
                        gpui_kit::Edges::all(px(1.0)),
                        edge,
                        gpui_kit::BorderStyle::Solid,
                    ));
                    continue;
                }
                window.paint_quad(fill(bounds, colour).corner_radii(Corners::all(px(radius))));
            }
        }
    }

    fn paint_mark(
        &self,
        mark: &Mark,
        on: &Drawn,
        origin: Point<Pixels>,
        look: &Look,
        window: &mut Window,
        cx: &mut App,
    ) {
        let y = on.y;
        let place = |r: &Rect| {
            Bounds::new(point(origin.x + px(self.left + r.x), origin.y + px(y + r.y)), size(px(r.w), px(r.h)))
        };
        match mark {
            Mark::Plate { rect, colour, radii: [a, b, c, d] } => {
                let corners =
                    Corners { top_left: px(*a), top_right: px(*b), bottom_right: px(*c), bottom_left: px(*d) };
                window.paint_quad(fill(place(rect), *colour).corner_radii(corners));
            }
            Mark::Ring { rect, colour, radius } => {
                let ring = gpui_kit::quad(
                    place(rect),
                    Corners::all(px(*radius)),
                    gpui_kit::transparent_black(),
                    gpui_kit::Edges::all(px(1.2)),
                    *colour,
                    gpui_kit::BorderStyle::Solid,
                );
                window.paint_quad(ring);
            }
            Mark::Tick { rect, done } => {
                let bounds = place(rect);
                let radius = Corners::all(px(rect.w * 0.27));
                // How much of the filled box there is: it grows out of the empty one, or gives way to it.
                let part = if *done { on.ticked } else { 1.0 - on.ticked };
                if part < 1.0 {
                    let edge = mix(look.soft, look.paper, 0.6);
                    let ground = gpui_kit::transparent_black();
                    let edges = gpui_kit::Edges::all(px(1.5));
                    let empty = gpui_kit::quad(bounds, radius, ground, edges, edge, gpui_kit::BorderStyle::Solid);
                    window.paint_quad(empty);
                }
                if part == 0.0 {
                    return;
                }
                let less = px(rect.w * 0.5 * (1.0 - part) * if *done { 0.7 } else { 0.3 });
                let filled = fill(bounds.inset(less), look.accent.opacity(part)).corner_radii(radius);
                window.paint_quad(filled);
                // The tick is drawn as by hand: down first, and then up.
                let spots = [(0.27, 0.52), (0.43, 0.68), (0.74, 0.33)];
                let spot = |x: f32, y: f32| point(bounds.left() + px(rect.w * x), bounds.top() + px(rect.h * y));
                let pen = if *done { ((part - 0.35) / 0.65).max(0.0) * 2.0 } else { 2.0 };
                let along = |from: (f32, f32), to: (f32, f32), part: f32| {
                    spot(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part)
                };
                let mut path = PathBuilder::stroke(px((rect.w * 0.12).max(1.5)));
                path.move_to(spot(spots[0].0, spots[0].1));
                path.line_to(along(spots[0], spots[1], pen.min(1.0)));
                if pen > 1.0 {
                    path.line_to(along(spots[1], spots[2], pen - 1.0));
                }
                if let Some(path) = path.build().ok().filter(|_| pen > 0.0) {
                    window.paint_path(path, look.on_accent.opacity(if *done { 1.0 } else { part }));
                }
            }
            Mark::Label { x, y: down, height, line } => {
                let place = point(origin.x + px(self.left + x), origin.y + px(y + down));
                let _ = line.paint(place, px(*height), TextAlign::Left, None, window, cx);
            }
            Mark::Object { x, y: down, object } => {
                self.paint_object(object, (*x, y + down), origin, look, window, cx);
            }
            Mark::Icon { rect, icon, colour } => {
                let still = gpui_kit::TransformationMatrix::default();
                let _ = window.paint_svg(place(rect), icon.path(), None, still, *colour, cx);
            }
            Mark::Entry { .. } => {}
        }
    }
}

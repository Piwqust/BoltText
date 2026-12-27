//! Letters from the system (every keyboard layout and input method) and the mouse.

use std::ops::Range;

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::InlineKind,
};
use gpui_kit::{
    Bounds, ClipboardItem, Context, EntityInputHandler, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, ScrollDelta, ScrollEvent, UTF16Selection, Window, point, px, size,
};

use super::{Bring, Drag, Editor, EditorEvent, layout::Mark};
use crate::settings::Settings;

impl Editor {
    fn in_bytes(&self, range: &Range<usize>) -> Range<usize> {
        let most = self.rope().len_utf16();
        self.rope().utf16_to_byte_idx(range.start.min(most))..self.rope().utf16_to_byte_idx(range.end.min(most))
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.rope().byte_to_utf16_idx(range.start)..self.rope().byte_to_utf16_idx(range.end)
    }

    /// Writes the letters an input method works on. However often it changes them, they are one step to take back.
    /// False: nothing can be written here.
    fn compose(
        &mut self,
        going_on: bool,
        range: Range<usize>,
        text: &str,
        after: Selection,
        cx: &mut Context<Self>,
    ) -> bool {
        let (steps, version) = (self.buffer.steps(), self.version());
        if !going_on {
            self.composed = steps;
        }
        self.replace(range, text, after, Doing::Typing, cx);
        if going_on && self.buffer.steps() > steps {
            self.buffer.join();
        }
        self.version() != version
    }

    /// The input method takes its letters away again. It says so too when there are none, and then nothing happens:
    /// what is selected is not its business.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.marked.take() else { return };
        if self.buffer.steps() > self.composed {
            // What they were written over comes back with them.
            self.step_back(true, cx);
        } else {
            let after = Selection::caret(range.start);
            self.compose(true, range, "", after, cx);
        }
    }

    /// Where a byte of the text is in the window, if its line is on the screen.
    pub(super) fn window_spot(
        &mut self,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let line = self.rope().line_of(at);
        let y = self.frame.lines.iter().find(|p| p.number == line)?.y;
        let spot = self.spot(line, at - self.rope().line_range(line).start, window, cx);
        let origin = self.frame.bounds.origin;
        let corner =
            point(origin.x + px(self.frame.left + spot.x - self.scroll.x), origin.y + px((y + spot.y as f64) as f32));
        Some(Bounds::new(corner, size(px(1.0), px(spot.height))))
    }
}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.in_bytes(&range);
        *adjusted = Some(self.to_utf16(&range));
        Some(self.rope().slice(range).to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let reversed = self.selection.head < self.selection.anchor;
        Some(UTF16Selection { range: self.to_utf16(&self.selection.range()), reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        self.paste_item(item, false, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if range.is_none() && text.is_empty() {
            return self.give_up(cx);
        }
        let range = range.map(|r| self.in_bytes(&r));
        match (range, self.marked.take()) {
            (Some(range), _) => {
                let after = Selection::caret(range.start + text.len());
                self.replace(range, text, after, Doing::Typing, cx);
            }
            (None, Some(range)) => {
                let after = Selection::caret(range.start + text.len());
                self.compose(true, range, text, after, cx);
            }
            (None, None) if self.tool_letter(text, cx) => return,
            (None, None) => self.typed_at_each(text, cx),
        }
        self.suggest(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if range.is_none() && text.is_empty() {
            return self.give_up(cx);
        }
        // An input method knows of one place only.
        self.one_caret(cx);
        let going_on = self.marked.is_some();
        let range = range.map(|r| self.in_bytes(&r)).or(self.marked.clone()).unwrap_or(self.selection.range());
        let start = range.start;
        let place = |utf16: usize| {
            let mut left = utf16;
            start
                + text
                    .char_indices()
                    .find(|(_, c)| {
                        left == 0 || {
                            left = left.saturating_sub(c.len_utf16());
                            false
                        }
                    })
                    .map_or(text.len(), |(at, _)| at)
        };
        let after = match selected {
            Some(selected) => Selection { anchor: place(selected.start), head: place(selected.end) },
            None => Selection::caret(start + text.len()),
        };
        if self.compose(going_on, range, text, after, cx) {
            self.marked = (!text.is_empty()).then(|| start..start + text.len());
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.in_bytes(&range);
        self.window_spot(range.start, window, cx)
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.at_point(point, window, cx);
        Some(self.rope().byte_to_utf16_idx(at))
    }
}

impl Editor {
    pub(super) fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.ends.grip = Point::default();
        if event.button == MouseButton::Left && self.on_scrollbar(event.position) {
            return self.hold_scrollbar(event.position, window, cx);
        }
        let zoom = cx.global::<Settings>().interface_zoom;
        if event.button == MouseButton::Left
            && !event.modifiers.modified()
            && let Some(end) = self.end_at(event.position, zoom)
        {
            return self.take_end(end, event.position, cx);
        }
        if event.button == MouseButton::Left
            && let Some(line) = self.tick_at(event.position)
        {
            return self.toggle_task(line, cx);
        }
        if event.button == MouseButton::Left
            && let Some(press) = self.press_at(event.position)
        {
            return self.press(press, cx);
        }
        let at = self.at_point(event.position, window, cx);
        self.glide = 0.0;
        self.tools_pressed();
        if event.button == MouseButton::Right {
            // The menu is about what is selected, or about the place under the pointer.
            if !self.selection.range().contains(&at) {
                self.select(Selection::caret(at), Bring::Near, cx);
                self.bring = None;
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        if event.modifiers.secondary(cx) && self.open_at(event.position, at, window, cx) {
            return;
        }
        if event.modifiers.alt && event.click_count == 1 && !self.reading {
            // With Shift it is a rectangle, without it one more caret.
            self.drag = Some(if event.modifiers.shift { Drag::Block } else { Drag::Letters });
            if event.modifiers.shift {
                self.others.corner = None;
                self.select_block(event.position, window, cx);
            } else {
                self.caret_here(at);
            }
            self.drag_from = self.selection.range();
            self.wake_caret(cx);
            cx.emit(EditorEvent::Moved);
            return cx.notify();
        }
        self.one_caret(cx);
        let plain = event.click_count == 1 && !event.modifiers.shift;
        if plain && self.press_tool(at, event.position, window, cx) {
            return;
        }
        let (range, drag) = match event.click_count {
            1 => (at..at, Drag::Letters),
            2 => (self.word_of(at), Drag::Words),
            _ => (self.whole_line(at), Drag::Lines),
        };
        self.drag = Some(drag);
        self.drag_from = range.clone();
        self.buffer.seal();
        self.goal = None;
        self.selection = if event.modifiers.shift && event.click_count == 1 {
            Selection { anchor: self.selection.anchor, head: at }
        } else {
            Selection { anchor: range.start, head: range.end }
        };
        if event.modifiers.shift && event.click_count == 1 {
            self.drag_from = self.selection.anchor..self.selection.anchor;
        }
        self.selection = self.off_line_ends(self.selection);
        self.meet_row(event.position, window, cx);
        self.wake_caret(cx);
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// What three clicks select. In a finished text it is the words of a paragraph, a heading, an item or a cell, without
    /// their marks and without the end of the line: what is written in their place is to remain one.
    fn whole_line(&self, at: usize) -> Range<usize> {
        let number = self.rope().line_of(at);
        let line = self.rope().line_range(number);
        let Some(doc) = self.doc.as_ref().filter(|_| self.is_live()) else {
            return line.start..(line.end + 1).min(self.rope().len());
        };
        if let Some(cell) = self.row_places(number).into_iter().find(|cell| at <= cell.end) {
            return cell;
        }
        let end = self.off_line_end(line.end);
        (line.start + doc.line(number).body as usize).min(end)..end
    }

    /// The word around a place. `_` belongs to a name like any letter, but not where it is a mark of the word.
    fn word_of(&self, at: usize) -> Range<usize> {
        let mut word = self.rope().word_at(at);
        let Some(doc) = self.doc.as_ref().filter(|_| self.is_live()) else { return word };
        for inline in doc.inlines(self.rope().line_of(at)) {
            let inside = inline.inside();
            let is_marked = matches!(inline.kind, InlineKind::Emphasis | InlineKind::Strong);
            if is_marked && word.start.max(inside.start) < word.end.min(inside.end) {
                word = word.start.max(inside.start)..word.end.min(inside.end);
            }
        }
        word
    }

    pub(super) fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            return self.mouse_up(window, cx);
        }
        if drag == Drag::Scrollbar {
            return self.move_scrollbar(event.position, window, cx);
        }
        self.carry_to(event.position, window, cx);
        let bounds = self.frame.bounds;
        self.drag_past = if event.position.y < bounds.top() {
            f32::from(event.position.y - bounds.top())
        } else if event.position.y > bounds.bottom() {
            f32::from(event.position.y - bounds.bottom())
        } else {
            0.0
        };
        self.drag_to(event.position, window, cx);
    }

    /// Selects from where the button went down to a point.
    pub(super) fn drag_to(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.carry_to(position, window, cx) {
            return;
        }
        // A handle is held at its ball, and what it holds is the place beside it.
        let position = position - self.ends.grip;
        let bounds = self.frame.bounds;
        let inside = point(position.x, position.y.clamp(bounds.top() + px(1.0), bounds.bottom() - px(1.0)));
        if self.drag == Some(Drag::Block) {
            return self.select_block(inside, window, cx);
        }
        let at = self.at_point(inside, window, cx);
        let here = match self.drag {
            Some(Drag::Words) => self.word_of(at),
            Some(Drag::Lines) => self.whole_line(at),
            _ => at..at,
        };
        let from = self.drag_from.clone();
        let here = self.past_drawing(here, from.start);
        let selection = if here.start < from.start {
            Selection { anchor: from.end, head: here.start }
        } else {
            Selection { anchor: from.start, head: here.end.max(from.end) }
        };
        let selection = self.off_line_ends(selection);
        if selection != self.selection {
            self.selection = selection;
            self.caret_on = true;
            cx.emit(EditorEvent::Moved);
        }
        self.meet_row(inside, window, cx);
        cx.notify();
    }

    /// A block that is shown finished is selected as a whole.
    fn past_drawing(&self, here: std::ops::Range<usize>, from: usize) -> std::ops::Range<usize> {
        let line = self.rope().line_of(here.start);
        let drawing = self.frame.lines.iter().filter_map(|p| p.layout.drawn.as_ref().map(|d| (p.number, d)));
        let mut drawing = drawing.filter(|(_, d)| d.lines.contains(&line));
        let Some((first, drawing)) = drawing.next() else { return here };
        let start = self.rope().line_range(first).start;
        let whole = start..(start + drawing.len).min(self.rope().len());
        if whole.contains(&from) || self.frame.lines.iter().any(|p| p.number == first && !p.layout.blocks.is_empty()) {
            here
        } else if from < whole.start {
            whole.end..whole.end
        } else {
            whole.start..whole.start
        }
    }

    /// Opens the picture, the diagram or the link that is here.
    fn open_at(&mut self, position: Point<Pixels>, at: usize, window: &Window, cx: &mut Context<Self>) -> bool {
        if let Some(source) = self.drawing_at(position, window.scale_factor()) {
            cx.emit(EditorEvent::Look(source));
        } else if let Some(address) = self.address_at(at) {
            cx.emit(EditorEvent::OpenLink(address));
        } else {
            return false;
        }
        true
    }

    /// The button was let go over the text. While one reads, a click that selected nothing opens what is there.
    pub(super) fn mouse_let_go(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let clicked = self.drag == Some(Drag::Letters) && self.selection.range().is_empty();
        self.mouse_up(window, cx);
        if clicked && self.reading && !window.modifiers().modified() {
            self.open_at(position, self.selection.head, window, cx);
        }
    }

    pub(super) fn mouse_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        self.drag_past = 0.0;
        if drag == Drag::Carry {
            return self.put_down(window, cx);
        }
        if drag != Drag::Scrollbar {
            self.carets_settle();
            self.touch_here();
            if !self.selection.is_empty() {
                self.bar_now(cx);
            }
        }
        cx.notify();
    }

    pub(super) fn wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let step =
            self.setting.as_ref().map_or(20.0, |s| if s.live { s.ty.text_line() * 0.8 } else { s.ty.code_line() });
        let delta = event.delta.pixel_delta(px(step));
        let (x, y) = (f32::from(delta.x), f32::from(delta.y) as f64);
        let sideways = if event.modifiers.shift && x == 0.0 { y as f32 } else { x };
        self.hold(window, cx);
        let under = if sideways != 0.0 { self.line_under(event.position) } else { None };
        if under.is_some_and(|line| self.push_code(line, -sideways)) {
        } else if sideways != 0.0 && self.setting.as_ref().is_some_and(|s| !s.wrap && !s.live) {
            let widest = self.frame.lines.iter().flat_map(|p| &p.layout.blocks).map(|b| b.width()).fold(0.0, f32::max);
            let room = self.setting.as_ref().map_or(0.0, |s| s.room);
            self.scroll.x = (self.scroll.x - sideways).clamp(0.0, (widest - room + 60.0).max(0.0));
        }
        if y != 0.0 {
            self.tools_scrolled();
        }
        if !event.modifiers.shift && y != 0.0 {
            match event.delta {
                // A finger on a touchpad moves the text itself; a wheel turns in steps that are smoothed.
                ScrollDelta::Pixels(_) => self.scroll_by(-y, window, cx),
                ScrollDelta::Lines(_) if self.smooth => self.glide -= y,
                ScrollDelta::Lines(_) => self.scroll_by(-y, window, cx),
            }
        }
        cx.notify();
    }

    fn line_under(&self, position: Point<Pixels>) -> Option<usize> {
        let y = f32::from(position.y - self.frame.bounds.origin.y) as f64;
        self.frame.lines.iter().find(|p| p.y <= y && y < p.y + p.layout.height as f64).map(|p| p.number)
    }

    /// The box of a task under the pointer.
    pub(super) fn tick_at(&self, position: Point<Pixels>) -> Option<usize> {
        let x = f32::from(position.x - self.frame.bounds.origin.x) - self.frame.left + self.scroll.x;
        let y = f32::from(position.y - self.frame.bounds.origin.y) as f64;
        self.frame.lines.iter().find_map(|placed| {
            let down = (y - placed.y) as f32;
            let hit = placed.layout.marks.iter().any(|mark| {
                matches!(mark, Mark::Tick { rect, .. }
                    if (rect.x - 4.0..rect.x + rect.w + 4.0).contains(&x) && (rect.y - 4.0..rect.y + rect.h + 4.0).contains(&down))
            });
            hit.then_some(placed.number)
        })
    }

    pub fn address_at(&self, at: usize) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let inline = doc.inlines(self.rope().line_of(at)).iter().find(|i| {
            matches!(i.kind, InlineKind::Link(_) | InlineKind::Url(_) | InlineKind::Image(_))
                && i.full.start <= at
                && at <= i.full.end
        })?;
        match inline.kind {
            InlineKind::Link(url) | InlineKind::Url(url) | InlineKind::Image(url) => {
                doc.urls.get(url as usize).cloned()
            }
            _ => None,
        }
    }

    pub(super) fn is_link_at(
        &mut self,
        position: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        (modifiers.secondary(cx) || self.reading) && self.is_markdown() && {
            let at = self.at_point(position, window, cx);
            self.is_drawing_at(position) || self.address_at(at).is_some()
        }
    }

    // ---- the scrollbar -------------------------------------------------------------------------

    pub(super) const SCROLLBAR: f32 = 14.0;

    /// The top and the height of the thumb, from the top of the editor.
    pub(super) fn thumb(&self) -> Option<(f32, f32)> {
        let height = f32::from(self.frame.bounds.size.height);
        let (total, above) = self.extent();
        // How long the text is nobody knows before it is read.
        if self.no_scrollbar || self.filling || height <= 0.0 || total <= height as f64 * 1.02 {
            return None;
        }
        let length = ((height as f64 * height as f64 / total) as f32).max(36.0);
        let share = (above / (total - height as f64)).clamp(0.0, 1.0) as f32;
        Some((share * (height - length), length))
    }

    pub(super) fn on_scrollbar(&self, position: Point<Pixels>) -> bool {
        self.thumb().is_some()
            && position.x >= self.frame.bounds.right() - px(Self::SCROLLBAR)
            && self.frame.bounds.contains(&position)
    }

    fn hold_scrollbar(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((top, length)) = self.thumb() else { return };
        let y = f32::from(position.y - self.frame.bounds.top());
        // On the thumb it is taken where it was touched; beside it, it jumps under the pointer.
        self.scrollbar_hold = if (top..top + length).contains(&y) { y - top } else { length / 2.0 };
        self.drag = Some(Drag::Scrollbar);
        self.move_scrollbar(position, window, cx);
    }

    fn move_scrollbar(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, length)) = self.thumb() else { return };
        let y = f32::from(position.y - self.frame.bounds.top()) - self.scrollbar_hold;
        let way = (f32::from(self.frame.bounds.size.height) - length).max(1.0);
        self.scroll_to_share((y / way) as f64, window, cx);
    }
}

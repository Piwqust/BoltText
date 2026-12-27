//! Where one is in a Markdown text: which heading the caret stands under, or what is read. The contents beside the text show
//! that, and so does one quiet line at the top edge once the heading itself has gone up. It lies over the text and moves
//! nothing, and a click goes to the heading.

use bolttext_core::buffer::Lines as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};

use super::{Bring, Editor, Placed, Selection};
use crate::{
    motion,
    settings::Settings,
    theme::{look, u},
};

/// The line over the text is so high, in points.
const STRIP: f32 = 30.0;
/// A heading that has come so near to the top of the window is the one that is read.
const NEAR: f32 = 80.0;
/// A heading one goes to by its name stands so far below the top: what follows it is what one came for.
const GOAL: f32 = 60.0;

/// Headings by their number in the text.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Place {
    /// The one that the caret is under, as long as the caret can be seen, or else the one that is read.
    pub here: Option<usize>,
    /// The one that what stands at the top of the window belongs to. Nothing, if it can be seen itself, or if a line at the
    /// top would lie over the paragraph the caret is in.
    pub above: Option<usize>,
}

/// The line at the top edge.
#[derive(Default)]
pub(super) struct Line {
    wanted: bool,
    /// How wide the editor is going to be in this frame, and where source text began in the last one, before it was moved aside.
    room: f32,
    pub source: f32,
    /// What it said last, and the line of that heading. It is still to be read while it goes away.
    title: SharedString,
    goal: usize,
}

/// Where the column of finished text begins in an editor of that width, and how wide it is.
pub fn column(width: f32, text_width: f32) -> (f32, f32) {
    let side = (width * 0.07).clamp(20.0, 72.0);
    let room = (width - side * 2.0).min(text_width).max(120.0).floor();
    (((width - room) / 2.0).floor(), room)
}

impl Editor {
    pub fn place(&self) -> Place {
        self.place
    }

    /// Whether the heading may stand at the top edge. `room`: how wide the editor is going to be. It is not laid out yet, and
    /// the heading has to stand over the text from the first frame on.
    pub fn show_section(&mut self, wanted: bool, room: f32) {
        (self.section.wanted, self.section.room) = (wanted, room);
    }

    /// The field for finding lies over the top of the text, so high. The first lines keep clear of it, and so does every
    /// place that is found.
    pub fn make_room_for_bar(&mut self, height: f32) {
        if self.bar == height {
            return;
        }
        let at_top = self.scroll.line == 0 && self.scroll.offset <= 0.5 - self.margins().0;
        self.bar = height;
        if at_top || self.scroll.line == 0 && self.scroll.offset < -self.margins().0 {
            self.scroll.offset = -self.margins().0;
        }
    }

    /// Moves the drawing of the text to the side, not the text: a panel beside it is on its way, and the text goes along
    /// without being laid out again.
    pub fn slide(&mut self, by: f32) {
        self.slid = by;
    }

    /// Goes to a heading somebody has chosen by its name.
    pub fn go_to_heading(&mut self, line: usize, cx: &mut Context<Self>) {
        let line = line.min(self.rope().line_count() - 1);
        let zoom = self.setting.as_ref().map_or(1.0, |setting| setting.ty.zoom);
        self.select(Selection::caret(self.rope().line_range(line).start), Bring::At((GOAL * zoom) as f64), cx);
    }

    pub(super) fn section_line(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let above = self.place.above.filter(|_| self.section.wanted);
        let heading = above.and_then(|number| self.doc.as_ref()?.headings.get(number)).filter(|h| !h.title.is_empty());
        let shown = heading.is_some();
        if let Some((title, goal)) = heading.map(|heading| (SharedString::from(&heading.title), heading.line)) {
            (self.section.title, self.section.goal) = (title, goal);
        }
        let share = motion::share("section", shown, window, cx);
        if share == 0.0 {
            return None;
        }
        let look = look(cx).clone();
        let goal = self.section.goal;
        let (left, wide) = if self.is_live() {
            let settings = cx.global::<Settings>();
            column(self.section.room, settings.text_width * settings.interface_zoom)
        } else {
            (self.section.source, self.setting.as_ref().map_or(0.0, |setting| setting.room))
        };
        // On its way beside a panel the text may stand further to the left than the editor.
        let out = self.slid.min(0.0);
        // A thin line as wide as the text, or the words of the text would seem to go on from the heading.
        let words = div()
            .w(px(wide))
            .h_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(look.line)
            .child(div().min_w_0().truncate().child(self.section.title.clone()));
        Some(
            div()
                .id("section")
                .block_mouse_except_scroll()
                .absolute()
                .top_0()
                .left(px(out))
                // The bar at the side goes up to the top.
                .right(px(14.0))
                .h(u(STRIP))
                .pl(px(left + self.slid - out))
                .bg(look.paper)
                .opacity(share)
                .text_size(u(12.5))
                .text_color(look.soft)
                .cursor_pointer()
                .hover(|line| line.text_color(look.ink))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go_to_heading(goal, cx);
                    window.focus(&this.focus, cx);
                }))
                .child(words),
        )
    }

    /// Finds out anew where one is. The window is being drawn: those who show it hear of it after that.
    pub(super) fn find_place(&mut self, cx: &mut Context<Self>) {
        let place = self.place_now();
        if place != self.place {
            self.place = place;
            let this = cx.weak_entity();
            cx.defer(move |cx| drop(this.update(cx, |_, cx| cx.notify())));
        }
    }

    fn place_now(&self) -> Place {
        let Some(doc) = &self.doc else { return Place::default() };
        let lines = &self.frame.lines;
        let zoom = self.setting.as_ref().map_or(1.0, |setting| setting.ty.zoom) as f64;
        let height = f32::from(self.frame.bounds.size.height) as f64;
        let bottom = |line: &Placed| line.y + line.layout.height as f64;
        let at = |y: f64| lines.iter().rev().find(|line| line.y <= y).and_then(|line| doc.heading_of(line.number));

        let caret = self.caret_line();
        let written = lines.iter().find(|line| line.number == caret).filter(|_| !self.reading);
        let here = if written.is_some_and(|line| bottom(line) > 0.0 && line.y < height) {
            doc.heading_of(caret)
        } else {
            // The last headings of a text never come to the top: towards the end one reads further down.
            let (total, gone) = self.extent();
            let left = (total - height - gone).max(0.0);
            at((NEAR as f64 * zoom).max(height * 0.6 - left))
        };

        let strip = STRIP as f64 * zoom;
        let covers = written.is_some_and(|line| bottom(line) > 0.0 && line.y < strip) || self.is_dragging();
        let above = at(NEAR as f64 * zoom).filter(|number| {
            let line = doc.headings[*number].line;
            let hidden = lines.first().is_none_or(|first| line < first.number)
                || lines.iter().find(|placed| placed.number == line).is_some_and(|placed| bottom(placed) <= strip);
            hidden && !covers
        });
        Place { here, above }
    }
}

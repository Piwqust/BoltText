//! The bar over a selection: formats and colours at hand.

use gpui_kit::Hsla;

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::{
    editor::formats::{Format, Paint},
    i18n::t,
};

/// A selection made with the keys gets its bar after this pause.
const PAUSE: Duration = Duration::from_millis(350);

/// Colours that can be read on light and on dark paper: the letters, and two strengths of the ground.
const HUES: &[(&str, &str, &str)] = &[
    ("Gray", "Серый", "#84878f"),
    ("Red", "Красный", "#d9484b"),
    ("Orange", "Оранжевый", "#d8731f"),
    ("Yellow", "Жёлтый", "#b98a10"),
    ("Green", "Зелёный", "#3a9460"),
    ("Blue", "Синий", "#3a7fd5"),
    ("Purple", "Фиолетовый", "#8d63d6"),
];
/// How much of the ground shows through.
const STRENGTHS: [&str; 2] = ["2e", "5c"];

fn colour_of(hex: &str) -> Hsla {
    let number = |at: usize| u32::from_str_radix(hex.get(at..at + 2).unwrap_or("ff"), 16).unwrap_or(255);
    let alpha = if hex.len() > 7 { number(7) as f32 / 255.0 } else { 1.0 };
    let solid: Hsla = gpui_kit::rgb(number(1) << 16 | number(3) << 8 | number(5)).into();
    solid.opacity(alpha)
}

impl Editor {
    /// The mouse has selected something, or stopped to.
    pub(in crate::editor) fn bar_now(&mut self, cx: &mut Context<Self>) {
        self.tools.bar = self.has_tools() && self.tools.open.is_none() && self.can_dress();
        cx.notify();
    }

    pub(super) fn bar_later(&mut self, cx: &mut Context<Self>) {
        self.tools.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                this.tools.waiting = None;
                if !this.selection.is_empty() && this.drag.is_none() {
                    this.bar_now(cx);
                }
            });
        }));
    }

    /// The bar over the selection is to be seen.
    pub(super) fn has_bar(&self) -> bool {
        let selection = self.selection.range();
        let found = self.found_now.and_then(|n| self.found.get(n)) == Some(&selection);
        self.tools.bar && !selection.is_empty() && !found && self.drag.is_none() && self.tools.open.is_none()
    }

    pub(super) fn draw_bar(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        if !self.has_bar() {
            return;
        }
        let selection = self.selection.range();
        let state = self.format_state();
        let format = |id: &'static str, on: bool, format: Format, cx: &mut Context<Self>| {
            command_button(id, on, look, cx).on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_format(format, cx);
                this.tools.bar = true;
            }))
        };
        let on = |f: Format| state.has(f);
        let painted = state.ink.is_some() || state.ground.is_some();
        let opened = self.tools.colours;
        let colours = button("colours", IconName::Baseline, painted || opened, look)
            .tooltip(tip(t("Colors", "Цвета")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tools.colours = !this.tools.colours;
                cx.notify();
            }));
        let bar = card(look)
            .flex()
            .items_center()
            .p(u(3.0))
            .child(format("format.strong", on(Format::Strong), Format::Strong, cx))
            .child(format("format.emphasis", on(Format::Emphasis), Format::Emphasis, cx))
            .child(format("format.underline", on(Format::Underline), Format::Underline, cx))
            .child(format("format.strike", on(Format::Strike), Format::Strike, cx))
            .child(format("format.highlight", on(Format::Highlight), Format::Highlight, cx))
            .child(colours)
            .child(bar_line(look))
            .child(format("format.code", on(Format::Code), Format::Code, cx))
            .child(format("format.math", on(Format::Math), Format::Math, cx))
            .child(command_button("format.link", state.link, look, cx).on_click(cx.listener(|this, _, _, cx| {
                this.insert_link(cx);
                this.tools.bar = false;
            })))
            .child(command_button("format.image", state.image, look, cx).on_click(cx.listener(
                |this, _, window, cx| {
                    this.ask_for_picture(None, window, cx);
                },
            )))
            .child(bar_line(look))
            .child(command_button("format.clear", false, look, cx).on_click(cx.listener(|this, _, _, cx| {
                this.clear_format(cx);
                this.tools.bar = true;
            })));
        let editor = cx.entity();
        let lines = selection.clone();
        let whole = fade(self.tools.number, bar);
        let bar = Float::new(&editor, whole, move |e, own, window, cx| {
            let target = e.selection_box(&lines, window, cx)?;
            let place = beside(e.frame.bounds, target, own, (Side::Above, Along::Middle, 7.0));
            e.tools.bar_box = Bounds::new(place, own);
            Some(place)
        });
        all.push(bar.into_any_element());
        if !opened {
            return;
        }
        // The bar stays where it is: its colours go to the other side of the selection, or below both.
        let palette = self.palette(state.ink.as_deref(), state.ground.as_deref(), look, cx);
        let palette = Float::new(&editor, fade(self.tools.number + 1, palette), move |e, own, window, cx| {
            let target = e.selection_box(&selection, window, cx)?.union(&e.tools.bar_box);
            Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Middle, 6.0)))
        });
        all.push(palette.into_any_element());
    }

    /// Where the selection is in the window: as tall as all of it, as wide as its first row.
    fn selection_box(
        &mut self,
        selection: &Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let height = f32::from(self.frame.bounds.size.height);
        let strips = self.strips(selection, false, height, window, cx);
        let top = strips.iter().map(|r| r.y).fold(f32::MAX, f32::min);
        let bottom = strips.iter().map(|r| r.y + r.h).fold(f32::MIN, f32::max);
        if top > bottom || bottom < 0.0 || top > height {
            return None;
        }
        let first = strips.iter().filter(|r| r.y < top + 4.0);
        let (from, to) = first.fold((f32::MAX, f32::MIN), |(a, b), r| (a.min(r.x), b.max(r.x + r.w)));
        let (left, _) = self.column();
        let corner = point(left + px(from), self.frame.bounds.top() + px(top.max(0.0)));
        Some(Bounds::new(corner, size(px(to - from), px(bottom.min(height) - top.max(0.0)))))
    }

    /// The colours of the letters in the first row, those of the ground below.
    fn palette(&self, ink: Option<&str>, ground: Option<&str>, look: &Look, cx: &mut Context<Self>) -> Div {
        let cell = |id: usize, paint: Paint, value: Option<String>, on: bool, title: &str, cx: &mut Context<Self>| {
            let colour = value.as_deref().map(colour_of);
            let (paper, accent) = (look.paper, look.accent);
            div()
                .id(("colour", id))
                .size(u(26.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .bg(paper)
                .border_1()
                .border_color(if on { accent } else { look.line })
                .hover(move |c| c.border_color(accent.opacity(0.7)))
                .tooltip(tip(title.to_string()))
                .map(|c| match (paint, colour) {
                    (Paint::Ink, _) => c.child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_size(u(14.0))
                            .text_color(colour.unwrap_or(look.ink))
                            .child(t("A", "А")),
                    ),
                    (Paint::Ground, Some(colour)) => c.child(div().size(u(18.0)).rounded(u(4.0)).bg(colour)),
                    (Paint::Ground, None) => c.child(icon(IconName::X, 13.0).text_color(look.faint)),
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_colour(paint, value.as_deref(), cx);
                    (this.tools.bar, this.tools.colours) = (true, true);
                }))
        };
        let title =
            |text: &'static str| div().px(u(2.0)).pt(u(4.0)).text_size(u(11.5)).text_color(look.soft).child(text);
        let mut inks = vec![cell(0, Paint::Ink, None, ink.is_none(), t("Default", "Обычный"), cx)];
        for (at, (english, russian, hex)) in HUES.iter().enumerate() {
            let on = ink == Some(*hex);
            inks.push(cell(at + 1, Paint::Ink, Some(hex.to_string()), on, t(english, russian), cx));
        }
        let grounds = STRENGTHS.iter().enumerate().map(|(row, alpha)| {
            let mut cells: Vec<AnyElement> = Vec::new();
            if row == 0 {
                let none = t("No background", "Без фона");
                cells.push(cell(100, Paint::Ground, None, ground.is_none(), none, cx).into_any_element());
            } else {
                cells.push(div().size(u(26.0)).flex_none().into_any_element());
            }
            for (at, (english, russian, hex)) in HUES.iter().enumerate() {
                let value = format!("{hex}{alpha}");
                let on = ground == Some(value.as_str());
                let id = 101 + row * 10 + at;
                cells.push(cell(id, Paint::Ground, Some(value), on, t(english, russian), cx).into_any_element());
            }
            div().flex().gap(u(4.0)).children(cells)
        });
        let grounds: Vec<_> = grounds.collect();
        card(look)
            .p(u(8.0))
            .flex()
            .flex_col()
            .gap(u(4.0))
            .child(title(t("Text", "Текст")).pt(px(0.0)))
            .child(div().flex().gap(u(4.0)).children(inks))
            .child(title(t("Background", "Фон")))
            .children(grounds)
    }
}

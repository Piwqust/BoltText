//! How many rows and columns a new table has: a field of cells for the mouse, two numbers for the keys.

use bolttext_core::Selection;

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::i18n::t;

/// The field of cells.
const FIELD: (usize, usize) = (6, 8);
const MOST: (usize, usize) = (100, 30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub rows: usize,
    pub columns: usize,
    /// The number the digits go into: the rows, or the columns.
    second: bool,
    /// The next digit begins the number anew.
    fresh: bool,
}

/// What came of a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Done {
    Changed,
    Taken,
}

impl Default for Size {
    fn default() -> Self {
        Self { rows: 4, columns: 3, second: false, fresh: true }
    }
}

impl Size {
    fn set(&mut self, rows: usize, columns: usize) {
        (self.rows, self.columns) = (rows.clamp(1, MOST.0), columns.clamp(1, MOST.1));
        self.fresh = true;
    }

    pub fn key(&mut self, name: &str) -> Option<Done> {
        let (rows, columns) = (self.rows, self.columns);
        match name {
            "Up" => self.set(rows.saturating_sub(1), columns),
            "Down" => self.set(rows + 1, columns),
            "Left" => self.set(rows, columns.saturating_sub(1)),
            "Right" => self.set(rows, columns + 1),
            "Indent" | "Outdent" => (self.second, self.fresh) = (!self.second, true),
            "Backspace" => {
                let number = if self.second { &mut self.columns } else { &mut self.rows };
                *number = (*number / 10).max(1);
                self.fresh = *number == 1;
            }
            "NewLine" => return Some(Done::Taken),
            _ => return None,
        }
        Some(Done::Changed)
    }

    /// True: it was a digit, or something that stands between two numbers.
    pub fn letter(&mut self, text: &str) -> bool {
        let Some(letter) = text.chars().next() else { return false };
        if let Some(digit) = letter.to_digit(10) {
            let (number, most) = if self.second { (&mut self.columns, MOST.1) } else { (&mut self.rows, MOST.0) };
            let new = if self.fresh { digit as usize } else { *number * 10 + digit as usize };
            *number = new.clamp(1, most);
            // A number does not begin with a nought.
            self.fresh = new == 0;
            return true;
        }
        let between = "xх×* ,".contains(letter);
        if between {
            (self.second, self.fresh) = (!self.second, true);
        }
        between
    }
}

impl Editor {
    pub(in crate::editor) fn ask_for_table(&mut self, cx: &mut Context<Self>) {
        if self.doc.is_none() {
            return;
        }
        if !self.has_tools() {
            return self.insert_table(4, 3, cx);
        }
        self.selection = Selection::caret(self.selection.head);
        self.open_tool(Open::Size(Size::default()), cx);
    }

    pub(super) fn take_size(&mut self, cx: &mut Context<Self>) {
        let Some(Open::Size(size)) = self.tools.open.take() else { return };
        self.insert_table(size.rows, size.columns, cx);
        cx.notify();
    }

    pub(super) fn draw_size(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(Open::Size(size)) = &self.tools.open else { return };
        let size = *size;
        let field = (0..FIELD.0).map(|r| {
            div().flex().gap(u(3.0)).children((0..FIELD.1).map(|c| {
                let on = r < size.rows && c < size.columns;
                div()
                    .id(("cell", r * FIELD.1 + c))
                    .flex_1()
                    .min_w(u(19.0))
                    .h(u(19.0))
                    .rounded(u(4.0))
                    .border_1()
                    .border_color(if on { look.accent.opacity(0.55) } else { look.line })
                    .bg(if on { look.accent.opacity(0.2) } else { look.panel })
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(Open::Size(size)) = &mut this.tools.open
                            && (size.rows, size.columns) != (r + 1, c + 1)
                        {
                            size.set(r + 1, c + 1);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Open::Size(size)) = &mut this.tools.open {
                            size.set(r + 1, c + 1);
                        }
                        this.take_size(cx);
                    }))
            }))
        });
        let number = |id: &'static str, value: usize, second: bool, tooltip: &'static str| {
            let here = size.second == second;
            div()
                .id(id)
                .w(u(38.0))
                .h(u(26.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(6.0))
                .bg(look.paper)
                .border_1()
                .border_color(if here { look.accent } else { look.line })
                .child(value.to_string())
                .tooltip(tip(tooltip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(Open::Size(size)) = &mut this.tools.open {
                        (size.second, size.fresh) = (second, true);
                        cx.notify();
                    }
                }))
        };
        let (accent, on_accent) = (look.accent, look.on_accent);
        let numbers = div()
            .mt(u(9.0))
            .flex()
            .items_center()
            .gap(u(6.0))
            .child(number("rows", size.rows, false, t("Rows", "Строк")))
            .child(div().text_color(look.soft).child("×"))
            .child(number("columns", size.columns, true, t("Columns", "Столбцов")))
            .child(div().flex_1())
            .child(
                div()
                    .id("insert")
                    .h(u(26.0))
                    .px(u(10.0))
                    .flex()
                    .items_center()
                    .rounded(u(6.0))
                    .bg(accent)
                    .text_color(on_accent)
                    .child(Touch::new([on_accent.opacity(0.12), on_accent.opacity(0.24)], 6.0))
                    .child(t("Insert", "Вставить"))
                    .on_click(cx.listener(|this, _, _, cx| this.take_size(cx))),
            );
        let card = card(look)
            .p(u(10.0))
            .child(div().flex().flex_col().gap(u(3.0)).children(field))
            .child(numbers)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| _ = this.close_tools(cx)));
        let at = self.selection.head;
        all.push(
            Float::new(&cx.entity(), self.fade(self.tools.number, Side::Below, card), move |e, own, window, cx| {
                let target = e.window_spot(at, window, cx)?;
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 6.0)))
            })
            .into_any_element(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_typed() {
        let mut size = Size::default();
        let mut write = |text: &str| {
            assert!(text.chars().all(|c| size.letter(c.encode_utf8(&mut [0; 4]))), "{text}");
            (size.rows, size.columns)
        };
        assert_eq!(write("12x5"), (12, 5));
        assert_eq!(write(" 7"), (7, 5));
        assert_eq!(write("0"), (70, 5));
        assert_eq!(write("9"), (100, 5));
        assert!(!size.letter("a"));
        assert_eq!((size.key("Right"), size.columns), (Some(Done::Changed), 6));
        assert_eq!(size.key("Undo"), None);
    }
}

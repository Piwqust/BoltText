//! A bar over the column under the mouse, and handles at the edges of a table that move its rows and columns and hold
//! their menus.

use bolttext_core::markdown::LineKind;
use gpui_kit::{MouseButton, MouseDownEvent};

use super::{
    carry::What,
    float::{Along, Float, Side, beside},
    *,
};
use crate::{
    editor::{
        layout::Mark,
        tables::{Change, Stand},
    },
    i18n::t,
};

/// How far outside of a table the mouse still means it.
const REACH: f32 = 26.0;

/// What of the table with this first line the mouse is on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hover {
    pub line: usize,
    pub row: usize,
    pub column: usize,
    /// The mouse is in the head or right above it: there the bar belongs.
    pub bar: bool,
}

/// A row or a column a menu is open for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub line: usize,
    pub row: Option<usize>,
    pub column: Option<usize>,
}

/// Where the lines between the rows and columns of a table are in the window.
pub struct Shape {
    /// From the first column on: from right to left if the text runs so.
    pub columns: Vec<Pixels>,
    /// Those on the screen; `first_row` is the number of the first of them.
    pub rows: Vec<Pixels>,
    pub first_row: usize,
}

impl Shape {
    pub fn left(&self) -> Pixels {
        self.columns[0].min(self.columns[self.columns.len() - 1])
    }

    pub fn width(&self) -> Pixels {
        (self.columns[self.columns.len() - 1] - self.columns[0]).abs()
    }

    fn row(&self, row: usize) -> Option<(Pixels, Pixels)> {
        let at = row.checked_sub(self.first_row)?;
        Some((*self.rows.get(at)?, *self.rows.get(at + 1)?))
    }

    fn column(&self, column: usize) -> Option<(Pixels, Pixels)> {
        let (one, other) = (*self.columns.get(column)?, *self.columns.get(column + 1)?);
        Some((one.min(other), one.max(other)))
    }

    /// The column at this place, or the nearest one.
    fn column_at(&self, x: Pixels) -> usize {
        let far = |c: &usize| self.column(*c).map_or(px(1e6), |(from, to)| (from - x).max(x - to).max(px(0.0)));
        (0..self.columns.len() - 1)
            .min_by(|a, b| far(a).partial_cmp(&far(b)).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or(0)
    }
}

impl Editor {
    pub(super) fn table_shape(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<Shape> {
        let doc = self.doc.clone()?;
        let lines = self.table_lines(&doc, line)?;
        // The columns stand where the head has them, whether it is on the screen or not.
        let head = self.layout(lines.start, window, cx);
        let (left, _) = self.column();
        let whole = head.marks.iter().find_map(|m| match m {
            Mark::Plate { rect, .. } if rect.h > 2.0 => Some((rect.x, rect.w)),
            _ => None,
        })?;
        let mirrored = self.setting.as_ref().filter(|s| s.ways.right_to_left).map(|s| s.room);
        let from = mirrored.map_or(whole.0, |room| room - whole.0 - whole.1);
        // Before the words of a cell there is as much room as before those of the first one.
        let air = head.blocks.first()?.x - from;
        let edges = head.blocks.iter().map(|b| b.x - air).chain(Some(from + whole.1));
        let columns: Vec<Pixels> = edges.map(|x| left + px(mirrored.map_or(x, |room| room - x))).collect();
        let top = self.frame.bounds.top();
        let mut rows = Vec::new();
        let mut first_row = None;
        for placed in self.frame.lines.iter().filter(|p| lines.contains(&p.number)) {
            let LineKind::Table { row, .. } = doc.line(placed.number).kind else { continue };
            let Some(number) = Self::row_number(row) else { continue };
            if first_row.is_none() {
                first_row = Some(number);
                rows.push(top + px(placed.y as f32));
            }
            rows.push(top + px(placed.y as f32 + placed.layout.height));
        }
        Some(Shape { columns, rows, first_row: first_row? })
    }

    /// The row or the column in the window.
    pub(super) fn part_box(
        &mut self,
        part: &Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let shape = self.table_shape(part.line, window, cx)?;
        let (top, bottom) = match part.row {
            Some(row) => shape.row(row)?,
            None => (*shape.rows.first()?, *shape.rows.last()?),
        };
        let (left, right) = match part.column {
            Some(column) => shape.column(column)?,
            None => (shape.left(), shape.left() + shape.width()),
        };
        Some(Bounds::from_corners(point(left, top), point(right, bottom)))
    }

    pub(super) fn hover_table(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let hover = self.table_under(at, window, cx);
        if hover != self.tools.table {
            self.tools.table = hover;
            cx.notify();
        }
    }

    fn table_under(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Option<Hover> {
        let doc = self.doc.clone()?;
        let is_table = |line: usize| matches!(doc.line(line).kind, LineKind::Table { .. });
        // The mouse may stand a little above or below it.
        let line = [px(0.0), px(REACH), px(-REACH)]
            .into_iter()
            .filter_map(|by| self.line_at(at.y + by))
            .find(|line| is_table(*line))?;
        let first = self.table_lines(&doc, line)?.start;
        let shape = self.table_shape(first, window, cx)?;
        let (top, bottom) = (*shape.rows.first()?, *shape.rows.last()?);
        let across = at.x >= shape.left() - px(4.0) && at.x <= shape.left() + shape.width() + px(REACH);
        if !across || at.y < top - px(REACH) || at.y > bottom + px(REACH) {
            return None;
        }
        let column = shape.column_at(at.x);
        let row = shape.rows.iter().skip(1).position(|y| at.y < *y).unwrap_or(shape.rows.len().saturating_sub(2));
        let bar = shape.first_row == 0 && at.y < *shape.rows.get(1)?;
        Some(Hover { line: first, row: row + shape.first_row, column, bar })
    }

    pub(super) fn draw_table(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let part = match &self.tools.open {
            Some(Open::Cells(part)) => Some(part.clone()),
            None => None,
            _ => return,
        };
        let hover = self.tools.table.clone();
        let line = part.as_ref().map(|p| p.line).or(hover.as_ref().map(|h| h.line));
        let Some(line) = line else { return };
        let row = part.as_ref().map_or(hover.as_ref().map(|h| h.row), |p| p.row);
        let column = part.as_ref().map_or(hover.as_ref().map(|h| h.column), |p| p.column);
        if let Some(row) = row {
            let handle = self.grip(("row", row), What::Row(line, row), true, part.is_some(), look, cx);
            all.push(
                Float::new(&cx.entity(), motion::appear(("row-comes", row), 0.0, handle), move |e, own, window, cx| {
                    let place = e.part_box(&Part { line, row: Some(row), column: None }, window, cx)?;
                    let x = place.right() - own.width / 2.0;
                    let inside = x.min(e.frame.bounds.right() - own.width - px(2.0));
                    Some(point(inside, place.center().y - own.height / 2.0))
                })
                .into_any_element(),
            );
        }
        if let Some(column) = column {
            let handle = self.grip(("column", column), What::Column(line, column), false, part.is_some(), look, cx);
            all.push(
                Float::new(
                    &cx.entity(),
                    motion::appear(("column-comes", column), 0.0, handle),
                    move |e, own, window, cx| {
                        let place = e.part_box(&Part { line, row: None, column: Some(column) }, window, cx)?;
                        let y = place.bottom() - own.height / 2.0;
                        (y < e.frame.bounds.bottom() - px(4.0)).then(|| point(place.center().x - own.width / 2.0, y))
                    },
                )
                .into_any_element(),
            );
        }
        // Both bars belong above the table, and there is room for one. Whoever has selected something wants the formats.
        if let Some(hover) = hover.filter(|h| h.bar && part.is_none() && !self.has_bar()) {
            self.draw_column_bar(hover, look, all, cx);
        }
    }

    /// The handle of a row stands upright, that of a column lies.
    fn grip(
        &self,
        id: (&'static str, usize),
        what: What,
        upright: bool,
        open: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        let (long, wide) = (u(26.0), u(12.0));
        let dot = || div().size(px(3.0)).flex_none().rounded_full().bg(if open { look.on_accent } else { look.soft });
        let accent = look.accent;
        div()
            .id(id)
            .occlude()
            .map(|d| if upright { d.w(wide).h(long).flex_col() } else { d.w(long).h(wide) })
            .flex()
            .items_center()
            .justify_center()
            .gap(px(3.0))
            .rounded_full()
            .bg(if open { accent } else { look.raised })
            .border_1()
            .border_color(if open { accent } else { look.line })
            .when(!open, |d| d.child(Touch::new([accent.opacity(0.18), accent.opacity(0.34)], 6.0)))
            .cursor_grab()
            .child(dot())
            .child(dot())
            .tooltip(tip(t("Click for the menu, drag to move", "Нажмите — меню, потяните — перенос")))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    cx.stop_propagation();
                    this.tools.open = None;
                    this.take_up(what.clone(), event.position, cx);
                }),
            )
    }

    /// Changes the table and keeps its bar where the mouse is.
    fn alter(&mut self, line: usize, change: Change, cx: &mut Context<Self>) {
        self.tools.open = None;
        self.change_table(line, change, cx);
    }

    fn draw_column_bar(&mut self, hover: Hover, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let (line, column) = (hover.line, hover.column);
        let Some(doc) = self.doc.clone() else { return };
        let stand = self
            .table_lines(&doc, line)
            .and_then(|lines| self.grid(&doc, lines))
            .and_then(|grid| grid.stands.get(column).copied())
            .unwrap_or_default();
        let part = |id: &'static str, name: IconName, on: bool, text: &'static str, change: Change| {
            button(id, name, on, look).tooltip(tip(text)).on_click(cx.listener(move |this, _, _, cx| {
                this.alter(line, change, cx);
                this.tools.table = Some(Hover { line, row: 0, column, bar: true });
            }))
        };
        let card = card(look)
            .id("column")
            // The mouse may go from here straight to where there is no text.
            .on_hover(cx.listener(|this, over: &bool, window, cx| this.tools_left(*over, window, cx)))
            .flex()
            .items_center()
            .p(u(3.0))
            .child(part(
                "left",
                IconName::TextAlignStart,
                stand == Stand::Left,
                t("Align left", "По левому краю"),
                Change::Stand(column, Stand::Left),
            ))
            .child(part(
                "center",
                IconName::TextAlignCenter,
                stand == Stand::Center,
                t("Center", "По центру"),
                Change::Stand(column, Stand::Center),
            ))
            .child(part(
                "right",
                IconName::TextAlignEnd,
                stand == Stand::Right,
                t("Align right", "По правому краю"),
                Change::Stand(column, Stand::Right),
            ))
            .child(bar_line(look))
            .child(part(
                "ascending",
                IconName::ArrowDownNarrowWide,
                false,
                t("Sort ascending", "Сортировать по возрастанию"),
                Change::Sort(column, false),
            ))
            .child(part(
                "descending",
                IconName::ArrowDownWideNarrow,
                false,
                t("Sort descending", "Сортировать по убыванию"),
                Change::Sort(column, true),
            ))
            .child(bar_line(look))
            .child(part(
                "before",
                IconName::BetweenVerticalStart,
                false,
                t("Column to the left", "Столбец слева"),
                Change::NewColumn(column),
            ))
            .child(part(
                "after",
                IconName::BetweenVerticalEnd,
                false,
                t("Column to the right", "Столбец справа"),
                Change::NewColumn(column + 1),
            ))
            .child(bar_line(look))
            .child(part(
                "delete",
                IconName::Trash,
                false,
                t("Delete column", "Удалить столбец"),
                Change::DeleteColumn(column),
            ));
        let number = line * 1000 + column;
        let card = card.with_animation(
            ("column-bar", number),
            Animation::new(Duration::from_millis(120)).with_easing(ease_out_quint()),
            |card, part| card.opacity(part),
        );
        all.push(
            Float::new(&cx.entity(), card, move |e, own, window, cx| {
                let place = e.part_box(&Part { line, row: Some(0), column: Some(column) }, window, cx)?;
                Some(beside(e.frame.bounds, place, own, (Side::Above, Along::Middle, 5.0)))
            })
            .into_any_element(),
        );
    }

    pub(super) fn draw_cells(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(Open::Cells(part)) = &self.tools.open else { return };
        let part = part.clone();
        let line = part.line;
        let item = |id: &'static str, name: IconName, title: &str, change: Change| {
            row(id, Some(name), title, SharedString::default(), look)
                .on_click(cx.listener(move |this, _, _, cx| this.alter(line, change, cx)))
        };
        let rows = match (part.row, part.column) {
            (Some(row), _) => [
                item("above", IconName::BetweenHorizontalStart, t("Row above", "Строка выше"), Change::NewRow(row)),
                item("below", IconName::BetweenHorizontalEnd, t("Row below", "Строка ниже"), Change::NewRow(row + 1)),
                item("delete", IconName::Trash, t("Delete row", "Удалить строку"), Change::DeleteRow(row)),
            ],
            (None, column) => {
                let column = column.unwrap_or(0);
                [
                    item(
                        "above",
                        IconName::BetweenVerticalStart,
                        t("Column to the left", "Столбец слева"),
                        Change::NewColumn(column),
                    ),
                    item(
                        "below",
                        IconName::BetweenVerticalEnd,
                        t("Column to the right", "Столбец справа"),
                        Change::NewColumn(column + 1),
                    ),
                    item(
                        "delete",
                        IconName::Trash,
                        t("Delete column", "Удалить столбец"),
                        Change::DeleteColumn(column),
                    ),
                ]
            }
        };
        let [first, second, last] = rows;
        let sorts = part.row.is_none().then(|| {
            let column = part.column.unwrap_or(0);
            let title =
                [t("Sort ascending", "Сортировать по возрастанию"), t("Sort descending", "Сортировать по убыванию")];
            [
                item("ascending", IconName::ArrowDownNarrowWide, title[0], Change::Sort(column, false)),
                item("descending", IconName::ArrowDownWideNarrow, title[1], Change::Sort(column, true)),
            ]
        });
        let card = card(look)
            .w(u(if part.row.is_some() { 196.0 } else { 246.0 }))
            .p(u(5.0))
            .when_some(sorts, |card, sorts| card.children(sorts).child(super::line(look)))
            .child(first)
            .child(second)
            .child(super::line(look))
            .child(last)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.tools.open = None;
                cx.notify();
            }));
        let along = if part.row.is_some() { Along::End } else { Along::Middle };
        all.push(
            Float::new(&cx.entity(), self.fade(self.tools.number, Side::Below, card), move |e, own, window, cx| {
                let place = e.part_box(&part, window, cx)?;
                // Below the handle, not below the whole column.
                let target = if part.row.is_some() {
                    Bounds::new(point(place.right() - px(8.0), place.center().y - px(13.0)), size(px(16.0), px(26.0)))
                } else {
                    Bounds::new(point(place.center().x - px(13.0), place.bottom() - px(8.0)), size(px(26.0), px(16.0)))
                };
                Some(beside(e.frame.bounds, target, own, (Side::Below, along, 5.0)))
            })
            .into_any_element(),
        );
    }
}

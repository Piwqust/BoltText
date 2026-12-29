//! The handle to the left of the block under the mouse, and its menu.

use bolttext_core::{
    Selection,
    markdown::{Alert, BlockKind, Doc, LineKind, ListKind},
};
use gpui_kit::{MouseButton, MouseDownEvent};

use super::{
    carry::What,
    float::{Along, Float, Side, beside},
    *,
};
use crate::{
    editor::{Bring, clipboard::for_others, keys},
    i18n::t,
    settings::Settings,
};

/// How far to the left of the text the mouse still means a block.
const REACH: f32 = 100.0;
const HANDLE: f32 = 20.0;

/// The name of the command that makes such a block, for its picture and its mark in the menu.
fn command_of(kind: BlockKind, list: Option<ListKind>) -> &'static str {
    match kind {
        BlockKind::Heading(level) => {
            const LEVELS: [&str; 6] = [
                "paragraph.heading-1",
                "paragraph.heading-2",
                "paragraph.heading-3",
                "paragraph.heading-4",
                "paragraph.heading-5",
                "paragraph.heading-6",
            ];
            LEVELS[(level.clamp(1, 6) - 1) as usize]
        }
        BlockKind::List(_) | BlockKind::Item => match list {
            Some(ListKind::Number) => "paragraph.ordered-list",
            Some(ListKind::Task) => "paragraph.task-list",
            _ => "paragraph.bullet-list",
        },
        BlockKind::Quote => "paragraph.quote",
        BlockKind::Alert(Alert::Note) => "paragraph.note",
        BlockKind::Alert(Alert::Tip) => "paragraph.tip",
        BlockKind::Alert(Alert::Important) => "paragraph.important",
        BlockKind::Alert(Alert::Warning) => "paragraph.warning",
        BlockKind::Alert(Alert::Caution) => "paragraph.caution",
        BlockKind::Code(_) => "paragraph.code",
        BlockKind::Table(_) => "paragraph.table",
        BlockKind::Math => "paragraph.math",
        BlockKind::Html => "paragraph.html",
        BlockKind::Meta => "paragraph.front-matter",
        BlockKind::Rule => "paragraph.rule",
        BlockKind::Define | BlockKind::Note | BlockKind::Paragraph => "paragraph.plain",
    }
}

const HEADINGS: &[&str] = &[
    "paragraph.plain",
    "paragraph.heading-1",
    "paragraph.heading-2",
    "paragraph.heading-3",
    "paragraph.heading-4",
    "paragraph.heading-5",
    "paragraph.heading-6",
];
const LISTS: &[&str] = &["paragraph.bullet-list", "paragraph.ordered-list", "paragraph.task-list"];
const ALERTS: &[&str] =
    &["paragraph.note", "paragraph.tip", "paragraph.important", "paragraph.warning", "paragraph.caution"];

impl Editor {
    fn kind_of(&self, doc: &Doc, lines: &Range<usize>) -> Option<(BlockKind, &'static str)> {
        let kind = doc.outer(lines.start)?.kind;
        let list = matches!(kind, BlockKind::List(_)).then(|| {
            // The first line may begin several lists; the outermost is meant.
            let mut list = doc.list_at(lines.start)?;
            while let Some(around) = doc.list_around(&list) {
                list = around;
            }
            Some(list.kind)
        });
        Some((kind, command_of(kind, list.flatten())))
    }

    pub(super) fn hover_block(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (left, room) = self.column();
        let across = at.x >= left - px(REACH) && at.x <= left + px(room);
        let line = self.line_at(at.y).filter(|_| across);
        let Some(doc) = self.doc.as_ref() else { return };
        let block = match line {
            // Between two blocks the last one is meant.
            Some(line) if self.is_empty_line(line) && doc.outer(line).is_none() => return,
            Some(line) => doc.outer(line).map(|b| self.with_section(b.lines)),
            None => None,
        };
        if block != self.tools.block {
            self.tools.block = block;
            cx.notify();
        }
    }

    /// With a folded heading goes what is folded under it.
    pub(super) fn with_section(&self, lines: Range<usize>) -> Range<usize> {
        if !self.is_folded(lines.start) {
            return lines;
        }
        let mut end = self.seen_from(lines.end).max(lines.end);
        while end > lines.end && self.is_empty_line(end - 1) {
            end -= 1;
        }
        lines.start..end
    }

    /// Where the handle of the block that begins in this line stands, if there is room for it.
    pub(super) fn handle_box(&self, line: usize) -> Option<Bounds<Pixels>> {
        let doc = self.doc.as_ref()?;
        let placed = self.frame.lines.iter().find(|p| p.number == line)?;
        let (left, room) = self.column();
        let mirrored = self.setting.as_ref().is_some_and(|s| s.ways.right_to_left);
        let (zoom, bounds) = (self.zoom(), self.frame.bounds);
        let side = (HANDLE * zoom).round();
        // Beside the first row of the text; what is tall has it at its top.
        let row = placed.layout.blocks.last().and_then(|b| b.rows.first().map(|r| (b.y + r.y, r.height)));
        let (y, height) = row.filter(|r| r.1 < 80.0 * zoom).unwrap_or((0.0, 40.0 * zoom));
        let y = bounds.top() + px((placed.y as f32 + y + (height - side) / 2.0).round());
        // What else hangs in the margin: the signs of a heading, the arrow that folds.
        let edge = if matches!(doc.line(line).kind, LineKind::Heading(_)) {
            let arrow = self.arrow(placed);
            if mirrored { arrow.x + arrow.w } else { arrow.x }
        } else {
            let gap = 5.0 * zoom;
            if mirrored { room + gap } else { -gap }
        };
        let x = left + px(if mirrored { edge + 1.0 } else { edge - side - 1.0 });
        let fits = x >= bounds.left() && x + px(side) <= bounds.right();
        let seen = y >= bounds.top() - px(4.0) && y < bounds.bottom() - px(8.0);
        (fits && seen).then(|| Bounds::new(point(x.round(), y), size(px(side), px(side))))
    }

    pub(super) fn draw_handle(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(lines) = self.tools.block.clone() else { return };
        let Some(doc) = self.doc.clone() else { return };
        let Some((kind, id)) = self.kind_of(&doc, &lines) else { return };
        let Some(command) = commands::by_id(id) else { return };
        let open = matches!(self.tools.open, Some(Open::Menu(_)));
        let line = lines.start;
        let grip = kind != BlockKind::Meta;
        let taken = lines.clone();
        let handle = div()
            .id("handle")
            .occlude()
            .size(px((HANDLE * self.zoom()).round()))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.0))
            .map(
                |h| if open { h.bg(look.pressed).felt("handle") } else { h.child(answer(false, look).named("handle")) },
            )
            .when(grip, |h| h.cursor_grab())
            // What the block is turns into what it can be taken by.
            .child(
                div().size(u(14.0)).flex_none().child(
                    lit(icon(command.icon, 14.0).text_color(if open { look.accent } else { look.faint }))
                        .shows(1.0, if grip { 0.0 } else { 1.0 })
                        .of("handle"),
                ),
            )
            .when(grip, |h| {
                h.child(div().absolute().inset_0().flex().items_center().justify_center().child(
                    div().size(u(14.0)).child(
                        lit(icon(IconName::GripVertical, 14.0).text_color(look.soft)).shows(0.0, 1.0).of("handle"),
                    ),
                ))
            })
            .tooltip(tip(if grip {
                t("Click for the menu, drag to move", "Нажмите — меню, потяните — перенос")
            } else {
                t("Click for the menu", "Нажмите, чтобы открыть меню")
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    cx.stop_propagation();
                    if matches!(this.tools.open, Some(Open::Menu(_))) {
                        this.tools.open = None;
                        return cx.notify();
                    }
                    if grip {
                        this.take_up(What::Block(taken.clone()), event.position, cx);
                    } else {
                        this.open_tool(Open::Menu(taken.clone()), cx);
                    }
                }),
            );
        all.push(
            Float::new(&cx.entity(), motion::appear(("handle", line), 0.0, handle), move |e, _, _, _| {
                e.handle_box(line).map(|b| b.origin)
            })
            .into_any_element(),
        );
    }

    /// Does something with the block a menu is open for, as if the caret stood in it.
    fn with_block(&mut self, lines: &Range<usize>, whole: bool, cx: &mut Context<Self>) {
        self.tools.open = None;
        self.tools.block = None;
        let start = self.start_of(lines.start);
        let prefix = self.doc.as_ref().map_or(0, |d| d.line(lines.start).body as usize);
        let end = self.end_of(lines.end - 1);
        let selection = if whole {
            Selection { anchor: start, head: end }
        } else {
            let here = self.selection.head;
            // The caret stays if it is in this block.
            Selection::caret(if (start..=end).contains(&here) { here } else { (start + prefix).min(end) })
        };
        self.select(selection, Bring::Near, cx);
        self.bring = None;
    }

    fn turn_into(&mut self, lines: Range<usize>, id: &'static str, cx: &mut Context<Self>) {
        let kind = self.doc.clone().and_then(|doc| self.kind_of(&doc, &lines)).map(|k| k.0);
        let several = lines.len() > 1 && kind == Some(BlockKind::Paragraph);
        self.with_block(&lines, false, cx);
        self.selection =
            Selection::caret((self.start_of(lines.start) + self.first_place(lines.start)).min(self.rope().len()));
        self.as_one(cx, |this, cx| {
            if several && id.starts_with("paragraph.heading") {
                this.join_lines(&lines, cx);
            } else if several && LISTS.contains(&id) {
                this.selection = Selection { anchor: this.start_of(lines.start), head: this.end_of(lines.end - 1) };
            }
            if id == "paragraph.plain" {
                match kind {
                    Some(BlockKind::Quote | BlockKind::Alert(_)) => {
                        let alert = if let Some(BlockKind::Alert(alert)) = kind { Some(alert) } else { None };
                        this.toggle_quote(alert, cx);
                    }
                    _ => this.make_plain(cx),
                }
            } else {
                this.make_block(id, cx);
            }
        });
        let caret = self.selection.head;
        self.select(Selection::caret(caret), Bring::Near, cx);
    }

    fn first_place(&self, line: usize) -> usize {
        self.doc.as_ref().map_or(0, |d| d.line(line).body as usize)
    }

    /// Makes one line of a paragraph that has several.
    fn join_lines(&mut self, lines: &Range<usize>, cx: &mut Context<Self>) {
        let edits = (lines.start + 1..lines.end)
            .map(|n| (self.end_of(n - 1)..self.start_of(n) + self.first_place(n), " ".to_string()))
            .collect();
        self.edit_lines(edits, cx);
    }

    /// What such a block can be turned into, row by row.
    fn turns(&self, kind: BlockKind, cx: &Context<Self>) -> Vec<Vec<&'static str>> {
        let alerts = if cx.global::<Settings>().alerts { ALERTS.to_vec() } else { Vec::new() };
        match kind {
            BlockKind::Paragraph => vec![HEADINGS.to_vec(), [LISTS, &["paragraph.quote"]].concat(), alerts],
            BlockKind::Heading(_) => vec![HEADINGS.to_vec()],
            BlockKind::List(_) => vec![LISTS.to_vec()],
            BlockKind::Quote | BlockKind::Alert(_) => {
                vec![[vec!["paragraph.plain", "paragraph.quote"], alerts].concat()]
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn draw_menu(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(Open::Menu(lines)) = &self.tools.open else { return };
        let lines = lines.clone();
        let first = lines.start;
        let Some(doc) = self.doc.clone() else { return };
        let Some((kind, now)) = self.kind_of(&doc, &lines) else { return };
        let turns = self.turns(kind, cx);
        let turns = (!turns.is_empty()).then(|| {
            let mut turn = |id: &'static str| {
                let lines = lines.clone();
                command_button(id, id == now, look, cx)
                    .size(u(30.0))
                    .on_click(cx.listener(move |this, _, _, cx| this.turn_into(lines.clone(), id, cx)))
            };
            let rows =
                turns.into_iter().map(|row| div().flex().children(row.into_iter().map(&mut turn).collect::<Vec<_>>()));
            div().flex().flex_col().gap(u(2.0)).p(u(1.0)).children(rows.collect::<Vec<_>>())
        });
        let key = |id: &str| commands::by_id(id).map(|c| commands::shown_key(c, cx)).unwrap_or_default();
        let meta = kind == BlockKind::Meta;
        type Do = fn(&mut Editor, Range<usize>, &mut Window, &mut Context<Editor>);
        let item = |id: &'static str, name: IconName, title: &str, key: SharedString, act: Do| {
            let lines = lines.clone();
            row(id, Some(name), title, key, look)
                .on_click(cx.listener(move |this, _, window, cx| act(this, lines.clone(), window, cx)))
        };
        let none = SharedString::default;
        let card = card(look)
            .id("menu")
            .w(u(236.0))
            .max_h(self.tallest())
            .overflow_y_scroll()
            .p(u(5.0))
            .when(turns.is_some(), |c| c.children(turns).child(line(look)))
            .when(!meta, |c| {
                c.child(item(
                    "duplicate",
                    IconName::CopyPlus,
                    t("Duplicate", "Дублировать"),
                    key("edit.duplicate"),
                    |e, lines, _, cx| {
                        e.with_block(&lines, false, cx);
                        e.duplicate_block(cx);
                    },
                ))
                .child(item(
                    "copy-markdown",
                    IconName::Copy,
                    t("Copy as Markdown", "Копировать как Markdown"),
                    none(),
                    |e, lines, _, cx| {
                        e.tools.open = None;
                        let text = e.rope().text(e.start_of(lines.start)..e.end_of(lines.end - 1)).into_owned();
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(for_others(text)));
                        cx.notify();
                    },
                ))
                .child(item(
                    "copy-html",
                    IconName::CodeXml,
                    t("Copy as HTML", "Копировать как HTML"),
                    none(),
                    |e, lines, window, cx| {
                        // The command copies what is selected.
                        e.with_block(&lines, true, cx);
                        window.dispatch_action(Box::new(keys::CopyHtml), cx);
                    },
                ))
            })
            .when(matches!(kind, BlockKind::Table(_)), |c| {
                c.child(item(
                    "copy-table",
                    IconName::Sheet,
                    t("Copy as CSV", "Копировать как CSV"),
                    none(),
                    |e, lines, _, cx| {
                        e.with_block(&lines, false, cx);
                        e.copy_table(cx);
                    },
                ))
            })
            .when(now == "paragraph.task-list", |c| {
                c.child(item(
                    "finished-down",
                    IconName::ListChecks,
                    t("Move finished tasks down", "Опустить выполненные"),
                    none(),
                    |e, lines, _, cx| {
                        e.with_block(&lines, false, cx);
                        e.sink_finished(lines.start, cx);
                    },
                ))
            })
            .child(item(
                "new",
                IconName::CornerDownLeft,
                t("New paragraph", "Новый абзац"),
                key("edit.create-paragraph"),
                |e, lines, _, cx| {
                    e.with_block(&lines, false, cx);
                    e.new_paragraph(cx);
                },
            ))
            .child(line(look))
            .child(item(
                "delete",
                IconName::Trash,
                t("Delete", "Удалить"),
                key("edit.delete-paragraph"),
                |e, lines, _, cx| {
                    e.with_block(&lines, false, cx);
                    e.delete_block(cx);
                },
            ))
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                // The handle closes its menu by itself.
                if !this.handle_box(first).is_some_and(|handle| handle.contains(&event.position)) {
                    this.tools.open = None;
                    cx.notify();
                }
            }));
        all.push(
            Float::new(&cx.entity(), self.fade(self.tools.number, Side::Below, card), move |e, own, _, _| {
                let target = e.handle_box(first)?;
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 4.0)))
            })
            .into_any_element(),
        );
    }
}

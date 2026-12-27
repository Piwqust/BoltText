//! The language of a block of code, chosen from a list after a click on its name.

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{BlockKind, LineKind, Part},
};
use gpui_kit::{
    AppContext as _, FocusHandle, Focusable, Render, ScrollStrategy, Subscription, UniformListScrollHandle, WeakEntity,
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    uniform_list,
};

use super::{
    float::{Along, Float, Side, beside},
    pick::{Found, languages},
    *,
};
use crate::{editor::layout::Mark, i18n::t, ui::marked};

const ROWS: usize = 8;

pub struct Form {
    editor: WeakEntity<Editor>,
    /// The first line of the block.
    pub line: usize,
    input: Entity<InputState>,
    found: Vec<Found>,
    selected: usize,
    list: UniformListScrollHandle,
    _input: Subscription,
}

impl Form {
    fn new(editor: WeakEntity<Editor>, line: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Language", "Язык")));
        input.update(cx, |input, cx| input.focus(window, cx));
        let _input = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.found = languages(input.read(cx).value().trim());
                this.selected = 0;
                this.list.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        let list = UniformListScrollHandle::new();
        Self { editor, line, input, found: languages(""), selected: 0, list, _input }
    }

    pub(super) fn fields(&self, cx: &App) -> Vec<FocusHandle> {
        vec![self.input.focus_handle(cx)]
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count > 0 {
            self.selected = (self.selected + if down { 1 } else { count - 1 }) % count;
            self.list.scroll_to_item(self.selected, ScrollStrategy::Center);
            cx.notify();
        }
    }

    fn take(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // What is not in the list may be a language all the same.
        let typed = self.input.read(cx).value().trim().to_string();
        let word = self.found.get(at).map(|f| f.0.clone()).unwrap_or(typed);
        let line = self.line;
        let _ = self.editor.update(cx, |editor, cx| {
            editor.close_form(window, cx);
            editor.set_code_language(line, &word, cx);
        });
    }

    fn rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let (word, title, places) = self.found.get(at)?;
                let selected = at == self.selected;
                Some(
                    div().px(u(5.0)).child(
                        div()
                            .id(("language", at))
                            .h(u(30.0))
                            .px(u(9.0))
                            .flex()
                            .items_center()
                            .gap(u(8.0))
                            .rounded(u(6.0))
                            .when(selected, |r| r.bg(look.pressed))
                            .when(!selected, |r| {
                                r.on_mouse_move(cx.listener(move |this, _, _, cx| {
                                    this.selected = at;
                                    cx.notify();
                                }))
                            })
                            .child(div().flex_1().min_w_0().truncate().child(marked(
                                title.clone().into(),
                                places,
                                look.accent,
                            )))
                            .when(!title.eq_ignore_ascii_case(word), |r| {
                                r.child(div().text_size(u(12.0)).text_color(look.soft).child(word.clone()))
                            })
                            .on_click(cx.listener(move |this, _, window, cx| this.take(at, window, cx))),
                    ),
                )
            })
            .collect()
    }
}

impl Focusable for Form {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let count = self.found.len();
        card(&look)
            .key_context("ToolForm")
            .w(u(230.0))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &Take, window, cx| this.take(this.selected, window, cx)))
            .on_action(cx.listener(|this, _: &Leave, window, cx| {
                let _ = this.editor.update(cx, |editor, cx| editor.close_form(window, cx));
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                let _ = this.editor.update(cx, |editor, cx| editor.close_form(window, cx));
            }))
            .child(div().px(u(5.0)).py(u(5.0)).child(Input::new(&self.input).appearance(false).small()))
            .when(count > 0, |c| {
                let height = count.min(ROWS) as f32 * 30.0;
                let list = uniform_list("languages", count, cx.processor(Self::rows));
                c.child(
                    div()
                        .border_t_1()
                        .border_color(look.line)
                        .py(u(5.0))
                        .child(list.h(u(height)).track_scroll(&self.list)),
                )
            })
    }
}

impl Editor {
    /// Writes another language into the first line of a block of code.
    pub(super) fn set_code_language(&mut self, line: usize, word: &str, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        if !matches!(doc.line(line).kind, LineKind::Code { part: Part::Open, .. }) {
            return;
        }
        let text = self.text_at(line);
        let prefix = doc.line(line).prefix as usize;
        let signs = text[prefix..].len() - text[prefix..].trim_start_matches(['`', '~']).len();
        let from = prefix + signs;
        let old = text[from..].find([' ', '{', '\r']).map_or(text.len(), |at| from + at);
        let start = self.start_of(line);
        // One goes on in the code.
        let body = if line + 1 < self.rope().line_count() { self.start_of(line + 1) } else { self.end_of(line) };
        let after = Selection::caret(body + word.len() - (old - from));
        self.replace(start + from..start + old, word, after, Doing::Other, cx);
    }

    /// The first line of the block of code whose name is at a point.
    pub(in crate::editor) fn code_name_at(&self, at: Point<Pixels>) -> Option<usize> {
        let doc = self.doc.as_ref().filter(|_| self.has_tools())?;
        let line = self.line_at(at.y)?;
        if !matches!(doc.line(line).kind, LineKind::Code { part: Part::Open, .. }) {
            return None;
        }
        let placed = self.frame.lines.iter().find(|p| p.number == line)?;
        let (left, _) = self.column();
        let x = f32::from(at.x - left);
        let hit = placed.layout.marks.iter().any(|mark| match mark {
            Mark::Label { x: from, line, .. } => from - 6.0 <= x && x <= from + f32::from(line.width()) + 6.0,
            _ => false,
        });
        hit.then_some(line)
    }

    pub(in crate::editor) fn ask_for_language(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.entity().downgrade();
        let form = cx.new(|cx| Form::new(editor, line, window, cx));
        self.open_tool(Open::Words(form), cx);
    }

    pub(super) fn draw_words(&mut self, form: Entity<Form>, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let line = form.read(cx).line;
        let whole = div().child(form);
        all.push(
            Float::new(&cx.entity(), fade(self.tools.number, whole), move |e, own, _, _| {
                let place = e.box_of(&(line..line + 1))?;
                Some(beside(e.frame.bounds, place, own, (Side::Below, Along::End, 2.0)))
            })
            .into_any_element(),
        );
    }

    /// A block of code without a language has no name to click on: one comes while the mouse is there.
    pub(super) fn draw_no_name(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(line) = self.tools.block.as_ref().map(|b| b.start) else { return };
        let Some(doc) = self.doc.clone() else { return };
        let Some(BlockKind::Code(code)) = doc.outer(line).map(|b| b.kind) else { return };
        let info = &doc.codes[code as usize];
        if !info.fenced
            || !info.language.is_empty()
            || info.lines.contains(&self.caret_line())
            || self.tools.open.is_some()
        {
            return;
        }
        let soft = look.soft;
        let name = div()
            .id("no-language")
            .occlude()
            .h(px(22.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .rounded(px(6.0))
            .text_size(u(12.0))
            .text_color(look.faint)
            .child(answer(false, look))
            .hover(move |b| b.text_color(soft))
            .child(t("language", "язык"))
            .on_click(cx.listener(move |this, _, window, cx| this.ask_for_language(line, window, cx)));
        all.push(
            Float::new(&cx.entity(), name, move |e, own, _, _| {
                // It leaves room for the button that copies the code.
                let button = e.copy_button(line)?;
                let place = e.box_of(&(line..line + 1))?;
                let (left, _) = e.column();
                let y = e.frame.bounds.top() + px(button.y + button.h / 2.0) - own.height / 2.0;
                (y < place.bottom() + px(20.0)).then(|| point(left + px(button.x - 2.0) - own.width, y))
            })
            .into_any_element(),
        );
    }
}

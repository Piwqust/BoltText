//! Finding and replacing in the open text.

use bolttext_core::search::Query;
use gpui_kit::{
    EventEmitter, KeyBinding,
    assets::IconName,
    component::{
        Icon, Selectable as _, Sizable as _,
        input::{Input, InputEvent, InputState},
    },
};

use super::*;

actions!(find_bar, [Next, Previous, ReplaceOne, ReplaceEvery, Close]);

pub struct Closed;

pub struct FindBar {
    editor: Entity<Editor>,
    _watch: Subscription,
    text: Entity<InputState>,
    with: Entity<InputState>,
    replace: bool,
    case: bool,
    word: bool,
    regex: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for FindBar {}

pub fn bind(cx: &mut App) {
    let (find, with) = (Some("FindBar > Input"), Some("ReplaceField > Input"));
    cx.bind_keys([
        KeyBinding::new("enter", Next, find),
        KeyBinding::new("down", Next, find),
        KeyBinding::new("shift-enter", Previous, find),
        KeyBinding::new("up", Previous, find),
        KeyBinding::new("escape", Close, find),
        KeyBinding::new("enter", ReplaceOne, with),
        KeyBinding::new(crate::commands::here_for_good("ctrl-enter"), ReplaceEvery, with),
        KeyBinding::new("escape", Close, with),
    ]);
}

impl FindBar {
    pub fn new(editor: Entity<Editor>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| InputState::new(window, cx).placeholder(t("Find", "Найти")));
        let with = cx.new(|cx| InputState::new(window, cx).placeholder(t("Replace with", "Заменить на")));
        let subscriptions = vec![cx.subscribe_in(&text, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(cx);
            }
        })];
        let watch = cx.observe(&editor, |_, _, cx| cx.notify());
        Self {
            editor,
            _watch: watch,
            text,
            with,
            replace: false,
            case: false,
            word: false,
            regex: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, editor: Entity<Editor>, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.replace = replace;
        let selected = editor.read(cx).selected_text();
        self._watch = cx.observe(&editor, |_, _, cx| cx.notify());
        self.editor = editor;
        // What is selected is what is looked for, if it is one line.
        if !selected.is_empty() && !selected.contains('\n') && selected.len() < 500 {
            self.text.update(cx, |text, cx| text.set_value(selected, window, cx));
        }
        self.text.update(cx, |text, cx| {
            text.focus(window, cx);
            text.select_all(window, cx);
        });
        self.search(cx);
    }

    pub fn look_in(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) {
        if self.editor != editor {
            self._watch = cx.observe(&editor, |_, _, cx| cx.notify());
            self.editor = editor;
            self.search(cx);
        }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query =
            Query { text: self.text.read(cx).value().to_string(), case: self.case, word: self.word, regex: self.regex };
        if self.editor.read(cx).query != query {
            self.editor.update(cx, |editor, cx| editor.find(query, cx));
        }
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| editor.find_next(forward, cx));
    }

    fn put(&mut self, all: bool, cx: &mut Context<Self>) {
        let with = self.with.read(cx).value().to_string();
        self.editor.update(cx, |editor, cx| editor.replace_found(&with, all, cx));
    }

    fn switch(
        &self,
        id: &'static str,
        name: IconName,
        tooltip: &'static str,
        on: bool,
        cx: &mut Context<Self>,
        flip: fn(&mut Self),
    ) -> Button {
        Button::new(id).ghost().xsmall().icon(Icon::empty().path(name.path())).tooltip(tooltip).selected(on).on_click(
            cx.listener(move |this, _, _, cx| {
                flip(this);
                this.search(cx);
            }),
        )
    }
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let editor = self.editor.read(cx);
        let (now, count) = editor.found();
        let (error, finding) = (editor.find_error.clone(), editor.is_finding());
        let empty = self.text.read(cx).value().is_empty();
        let told = match (&error, now, count) {
            (Some(_), ..) => t("invalid pattern", "ошибка в выражении").to_string(),
            _ if empty => String::new(),
            _ if finding => t("searching…", "ищу…").to_string(),
            (_, _, 0) => t("no matches", "не найдено").to_string(),
            (_, Some(now), count) => format!("{} / {}", i18n::grouped(now + 1), i18n::grouped(count)),
            (_, None, count) => i18n::grouped(count),
        };
        let bad = error.is_some() || (count == 0 && !empty && !finding);
        let field = |input: &Entity<InputState>| Input::new(input).appearance(false).small();
        let frame = || {
            div()
                .h(u(32.0))
                .px(u(4.0))
                .flex()
                .items_center()
                .rounded(u(7.0))
                .bg(look.paper)
                .border_1()
                .border_color(look.line)
        };
        div()
            .occlude()
            .w(u(430.0))
            .p(u(8.0))
            .flex()
            .flex_col()
            .gap(u(6.0))
            .rounded(u(11.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .shadow(look.shadow())
            .text_size(u(13.0))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &ReplaceOne, _, cx| this.put(false, cx)))
            .on_action(cx.listener(|this, _: &ReplaceEvery, _, cx| this.put(true, cx)))
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(Closed)))
            .child(
                div()
                    .key_context("FindBar")
                    .flex()
                    .items_center()
                    .gap(u(4.0))
                    .child(
                        frame()
                            .flex_1()
                            .min_w_0()
                            .child(div().flex_1().min_w_0().child(field(&self.text)))
                            .child(
                                div()
                                    .flex_none()
                                    .px(u(4.0))
                                    .text_size(u(12.0))
                                    .text_color(if bad { look.red } else { look.soft })
                                    .child(told),
                            )
                            .child(self.switch(
                                "case",
                                IconName::CaseSensitive,
                                t("Match case", "Учитывать регистр"),
                                self.case,
                                cx,
                                |s| s.case = !s.case,
                            ))
                            .child(self.switch(
                                "word",
                                IconName::WholeWord,
                                t("Whole words", "Слово целиком"),
                                self.word,
                                cx,
                                |s| s.word = !s.word,
                            ))
                            .child(self.switch(
                                "regex",
                                IconName::Asterisk,
                                t("Regular expression", "Регулярное выражение"),
                                self.regex,
                                cx,
                                |s| s.regex = !s.regex,
                            )),
                    )
                    .child(
                        Button::new("previous")
                            .ghost()
                            .xsmall()
                            .icon(Icon::empty().path(IconName::ArrowUp.path()))
                            .tooltip(t("Previous (Shift+Enter)", "Предыдущее (Shift+Enter)"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
                    )
                    .child(
                        Button::new("next")
                            .ghost()
                            .xsmall()
                            .icon(Icon::empty().path(IconName::ArrowDown.path()))
                            .tooltip(t("Next (Enter)", "Следующее (Enter)"))
                            .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
                    )
                    .child(
                        Button::new("close")
                            .ghost()
                            .xsmall()
                            .icon(Icon::empty().path(IconName::X.path()))
                            .tooltip(t("Close (Esc)", "Закрыть (Esc)"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))),
                    ),
            )
            .when(self.replace, |bar| {
                bar.child(
                    div()
                        .key_context("ReplaceField")
                        .flex()
                        .items_center()
                        .gap(u(6.0))
                        .child(frame().flex_1().min_w_0().child(field(&self.with)))
                        .child(
                            Button::new("one")
                                .small()
                                .label(t("Replace", "Заменить"))
                                .on_click(cx.listener(|this, _, _, cx| this.put(false, cx))),
                        )
                        .child(
                            Button::new("all")
                                .small()
                                .label(t("All", "Все"))
                                .on_click(cx.listener(|this, _, _, cx| this.put(true, cx))),
                        ),
                )
            })
    }
}

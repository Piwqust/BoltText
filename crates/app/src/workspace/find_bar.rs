//! Finding and replacing in the open text.

use bolttext_core::search::Query;
use gpui_kit::{
    EventEmitter, KeyBinding,
    assets::IconName,
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
};

use super::*;
use crate::controls::tool;

actions!(find_bar, [Next, Previous, ReplaceOne, ReplaceEvery, ToReplace, ToFind, Close]);

pub struct Closed;

pub struct FindBar {
    editor: Entity<Editor>,
    _watch: Subscription,
    text: Entity<InputState>,
    with: Entity<InputState>,
    replace: bool,
    /// How wide the text under it is, in points of the interface.
    room: f32,
    case: bool,
    word: bool,
    regex: bool,
    /// What it said last, and whether that is bad news. It says so until it is gone.
    told: (String, bool),
    leaves: bool,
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
        // From one field to the other; the buttons come after both.
        KeyBinding::new("tab", ToReplace, find),
        KeyBinding::new("shift-tab", ToFind, with),
        KeyBinding::new("enter", ReplaceOne, with),
        KeyBinding::new(crate::commands::here_for_good("ctrl-enter"), ReplaceEvery, with),
        KeyBinding::new("escape", Close, with),
    ]);
}

impl FindBar {
    /// `last`: what was looked for the last time.
    pub fn new(editor: Entity<Editor>, last: Option<&Query>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let last = last.cloned().unwrap_or_default();
        let text =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("Find", "Найти")).default_value(last.text.clone()));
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
            room: f32::MAX,
            case: last.case,
            word: last.word,
            regex: last.regex,
            told: Default::default(),
            leaves: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, editor: Entity<Editor>, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.replace = replace;
        // The place that was found is selected too. It is not what somebody wants to look for now: that stands in the field.
        let selected =
            Some(editor.read(cx)).filter(|e| !e.is_at_found()).map(|e| e.selected_text()).unwrap_or_default();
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

    /// What is being looked for, if anything.
    pub fn query(&self, cx: &App) -> Option<Query> {
        let text = self.text.read(cx).value().to_string();
        (!text.is_empty()).then_some(Query { text, case: self.case, word: self.word, regex: self.regex })
    }

    /// It is on its way out.
    pub fn leave(&mut self) {
        self.leaves = true;
    }

    pub fn set_room(&mut self, room: f32) {
        self.room = room;
    }

    /// How much of the text it lies over, in points of the interface.
    pub fn height(&self) -> f32 {
        if self.replace { 104.0 } else { 64.0 }
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.query(cx).unwrap_or_default();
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
    ) -> gpui_kit::base::Button {
        tool(id, name, tooltip, on, cx).on_click(cx.listener(move |this, _, _, cx| {
            flip(this);
            this.search(cx);
        }))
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
            (_, _, 0) if editor.replaced().is_some() => {
                let count = editor.replaced().unwrap_or_default();
                format!("{} {}", t("replaced:", "заменено:"), i18n::grouped(count))
            }
            (_, _, 0) => t("no matches", "не найдено").to_string(),
            (_, Some(now), count) => format!("{} / {}", i18n::grouped(now + 1), i18n::grouped(count)),
            (_, None, count) => i18n::grouped(count),
        };
        let bad = error.is_some() || (count == 0 && !empty && !finding && editor.replaced().is_none());
        if !self.leaves {
            self.told = (told, bad);
        }
        let (told, bad) = self.told.clone();
        let field = |input: &Entity<InputState>| Input::new(input).appearance(false).small();
        // What gives way in a narrow window: first the switches, then the arrows, which have keys. What is typed never does.
        let (switches, arrows) = (self.room >= 340.0, self.room >= 240.0);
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
            .w_full()
            .p(u(8.0))
            .flex()
            .flex_col()
            .gap(u(6.0))
            .rounded(u(CARD))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(13.0))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &ReplaceOne, _, cx| this.put(false, cx)))
            .on_action(cx.listener(|this, _: &ReplaceEvery, _, cx| this.put(true, cx)))
            .on_action(cx.listener(|this, _: &ToReplace, window, cx| {
                if this.replace {
                    this.with.update(cx, |with, cx| with.focus(window, cx));
                } else {
                    cx.propagate();
                }
            }))
            .on_action(
                cx.listener(|this, _: &ToFind, window, cx| this.text.update(cx, |text, cx| text.focus(window, cx))),
            )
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
                            .when(switches || self.case, |field| {
                                field.child(self.switch(
                                    "case",
                                    IconName::CaseSensitive,
                                    t("Match case", "Учитывать регистр"),
                                    self.case,
                                    cx,
                                    |s| s.case = !s.case,
                                ))
                            })
                            .when(switches || self.word, |field| {
                                field.child(self.switch(
                                    "word",
                                    IconName::WholeWord,
                                    t("Whole words", "Слово целиком"),
                                    self.word,
                                    cx,
                                    |s| s.word = !s.word,
                                ))
                            })
                            .when(switches || self.regex, |field| {
                                field.child(self.switch(
                                    "regex",
                                    IconName::Regex,
                                    t("Regular expression", "Регулярное выражение"),
                                    self.regex,
                                    cx,
                                    |s| s.regex = !s.regex,
                                ))
                            }),
                    )
                    .children(arrows.then(|| {
                        let hint = t("Previous (Shift+Enter)", "Предыдущее (Shift+Enter)");
                        tool("previous", IconName::ArrowUp, hint, false, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.step(false, cx)))
                    }))
                    .children(arrows.then(|| {
                        tool("next", IconName::ArrowDown, t("Next (Enter)", "Следующее (Enter)"), false, cx)
                            .on_click(cx.listener(|this, _, _, cx| this.step(true, cx)))
                    }))
                    .child(
                        tool("close", IconName::X, t("Close (Esc)", "Закрыть (Esc)"), false, cx)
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

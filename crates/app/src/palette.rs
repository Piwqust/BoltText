//! One field that finds everything: commands, files, headings, themes, languages.

use std::{ops::Range, path::PathBuf};

use folio_core::{Charset, search::fuzzy, syntax::Language};
use gpui_kit::{
    Action, AppContext as _, Context, Entity, EventEmitter, Hsla, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement as _, Render, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, UniformListScrollHandle, Window, actions,
    assets::IconName,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    uniform_list,
};

use crate::{
    i18n::t,
    theme::{look, u},
    ui::{icon, marked},
};

actions!(palette, [Next, Previous, NextPage, PreviousPage, Choose, Close]);

pub fn bind(cx: &mut gpui_kit::App) {
    let inside = Some("Palette > Input");
    cx.bind_keys([
        KeyBinding::new("down", Next, inside),
        KeyBinding::new("up", Previous, inside),
        KeyBinding::new("tab", Next, inside),
        KeyBinding::new("shift-tab", Previous, inside),
        KeyBinding::new("pagedown", NextPage, inside),
        KeyBinding::new("pageup", PreviousPage, inside),
        KeyBinding::new("enter", Choose, inside),
        KeyBinding::new("escape", Close, inside),
        KeyBinding::new("escape", Close, Some("Palette")),
    ]);
}

pub enum What {
    Run(Box<dyn Action>),
    Open(PathBuf),
    Line(usize),
    Theme(&'static str, bool),
    Language(Language),
    Charset(Charset),
    LastLine(crate::settings::LastLine),
    Font { code: bool, name: SharedString },
}

impl Clone for What {
    fn clone(&self) -> Self {
        match self {
            Self::Run(action) => Self::Run(action.boxed_clone()),
            Self::Open(path) => Self::Open(path.clone()),
            Self::Line(line) => Self::Line(*line),
            Self::Theme(name, dark) => Self::Theme(name, *dark),
            Self::Language(language) => Self::Language(*language),
            Self::Charset(charset) => Self::Charset(*charset),
            Self::LastLine(rule) => Self::LastLine(*rule),
            Self::Font { code, name } => Self::Font { code: *code, name: name.clone() },
        }
    }
}

#[derive(Clone)]
pub struct Choice {
    pub title: SharedString,
    pub detail: SharedString,
    pub icon: Option<IconName>,
    /// Paper, text and accent of a theme.
    pub swatch: Option<[Hsla; 3]>,
    pub key: SharedString,
    pub current: bool,
    pub what: What,
}

impl Choice {
    pub fn new(title: impl Into<SharedString>, what: What) -> Self {
        Self {
            title: title.into(),
            detail: SharedString::default(),
            icon: None,
            swatch: None,
            key: SharedString::default(),
            current: false,
            what,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Commands,
    Files,
    Recent,
    LastLine,
    Headings,
    Line,
    Themes,
    Languages,
    Charsets,
    Fonts,
}

pub enum PaletteEvent {
    Chosen(What),
    /// The choice has moved to this: a theme is shown at once.
    Seen(What),
    /// The first letter of the field asks for something else: `>`, `#`, `:`.
    Switch(Mode),
    Closed,
}

impl EventEmitter<PaletteEvent> for Palette {}

pub struct Palette {
    pub mode: Mode,
    input: Entity<InputState>,
    all: Vec<Choice>,
    /// What fits the field: the number of the choice and the letters that fit.
    shown: Vec<(usize, Vec<usize>)>,
    selected: usize,
    list: UniformListScrollHandle,
    _input: Subscription,
}

impl Palette {
    pub fn new(mode: Mode, all: Vec<Choice>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = match mode {
            Mode::Commands => t("What to do?", "Что сделать?"),
            Mode::Files => t(
                "Find a file. > for commands, # for headings, : for a line",
                "Найти файл. > команды, # заголовки, : строка",
            ),
            Mode::Recent => t("Files and folders opened lately", "Недавние файлы и папки"),
            Mode::LastLine => t("How should the file end?", "Чем заканчивать файл?"),
            Mode::Headings => t("Go to a heading", "Перейти к заголовку"),
            Mode::Line => t("Number of the line", "Номер строки"),
            Mode::Themes => t("Choose a theme", "Выбрать тему"),
            Mode::Languages => t("What language is this?", "Какой это язык?"),
            Mode::Charsets => t("Open again in another encoding", "Открыть заново в другой кодировке"),
            Mode::Fonts => t("Choose a font", "Выбрать шрифт"),
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(cx);
            }
        });
        let mut this = Self {
            mode,
            input,
            all,
            shown: Vec::new(),
            selected: 0,
            list: UniformListScrollHandle::new(),
            _input: subscription,
        };
        this.filter(cx);
        this.selected = this.shown.iter().position(|(n, _)| this.all[*n].current).unwrap_or(0);
        this.list.scroll_to_item(this.selected, ScrollStrategy::Center);
        this
    }

    /// Fills in what was found out after it was opened.
    pub fn set_choices(&mut self, all: Vec<Choice>, cx: &mut Context<Self>) {
        self.all = all;
        self.filter(cx);
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if self.mode == Mode::Files
            && let Some(mode) = match text.chars().next() {
                Some('>') => Some(Mode::Commands),
                Some('#' | '@') => Some(Mode::Headings),
                Some(':') => Some(Mode::Line),
                _ => None,
            }
        {
            return cx.emit(PaletteEvent::Switch(mode));
        }
        if self.mode == Mode::Line {
            let number = text.trim().trim_start_matches(':').parse::<usize>().ok().filter(|n| *n > 0);
            self.all = number
                .map(|n| Choice::new(format!("{} {n}", t("Line", "Строка")), What::Line(n - 1)))
                .into_iter()
                .collect();
            self.shown = (0..self.all.len()).map(|n| (n, Vec::new())).collect();
            self.selected = 0;
            return cx.notify();
        }
        let query = text.trim();
        if query.is_empty() {
            self.shown = (0..self.all.len()).map(|n| (n, Vec::new())).collect();
        } else {
            let mut found: Vec<(i32, usize, Vec<usize>)> = self
                .all
                .iter()
                .enumerate()
                .filter_map(|(n, choice)| {
                    // A file is also found by its folder, a command by its other name.
                    let by_title = fuzzy(&choice.title, query);
                    by_title.map(|(score, places)| (score + 40, n, places)).or_else(|| {
                        let both = format!("{} {}", choice.detail, choice.title);
                        fuzzy(&both, query).map(|(score, _)| (score, n, Vec::new()))
                    })
                })
                .collect();
            found.sort_by_key(|(score, n, _)| (-score, *n));
            self.shown = found.into_iter().map(|(_, n, places)| (n, places)).collect();
        }
        self.selected = 0;
        self.list.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.shown.len() as isize;
        if count == 0 {
            return;
        }
        let next = self.selected as isize + by;
        // One step past the end begins anew; a page stops there.
        self.selected = if by.abs() == 1 { next.rem_euclid(count) } else { next.clamp(0, count - 1) } as usize;
        self.list.scroll_to_item(self.selected, ScrollStrategy::Center);
        if let Some((n, _)) = self.shown.get(self.selected) {
            cx.emit(PaletteEvent::Seen(self.all[*n].what.clone()));
        }
        cx.notify();
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        match self.shown.get(at) {
            Some((n, _)) => cx.emit(PaletteEvent::Chosen(self.all[*n].what.clone())),
            None => cx.emit(PaletteEvent::Closed),
        }
    }

    fn rows(&mut self, range: Range<usize>, _: &mut Window, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let look = look(cx).clone();
        range
            .filter_map(|at| {
                let (n, places) = self.shown.get(at)?;
                let choice = &self.all[*n];
                let selected = at == self.selected;
                Some(
                    div().px(u(6.0)).child(
                        div()
                            .id(("choice", *n))
                            .h(u(36.0))
                            .px(u(10.0))
                            .flex()
                            .items_center()
                            .gap(u(10.0))
                            .rounded(u(7.0))
                            .text_color(look.ink)
                            .when(selected, |row| row.bg(look.pressed))
                            .when(!selected, |row| row.hover(|row| row.bg(look.hover)))
                            .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
                            .when_some(choice.icon, |row, name| {
                                row.child(icon(name, 15.0).text_color(if selected { look.accent } else { look.soft }))
                            })
                            .when_some(choice.swatch, |row, [paper, ink, accent]| {
                                row.child(
                                    div()
                                        .size(u(20.0))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .gap(u(2.0))
                                        .rounded_full()
                                        .bg(paper)
                                        .border_1()
                                        .border_color(look.ink.opacity(0.18))
                                        .child(div().w(u(3.0)).h(u(8.0)).rounded_full().bg(ink))
                                        .child(div().w(u(3.0)).h(u(8.0)).rounded_full().bg(accent)),
                                )
                            })
                            .child(div().flex_none().max_w(u(380.0)).truncate().child(marked(
                                choice.title.clone(),
                                places,
                                look.accent,
                            )))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(u(12.0))
                                    .text_color(look.soft)
                                    .child(choice.detail.clone()),
                            )
                            .when(choice.current, |row| row.child(icon(IconName::Check, 14.0).text_color(look.accent)))
                            .when(!choice.key.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .text_size(u(12.0))
                                        .text_color(look.soft)
                                        .child(choice.key.clone()),
                                )
                            }),
                    ),
                )
            })
            .collect()
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let count = self.shown.len();
        let height = (count.min(10) as f32) * 36.0;
        let nothing = match self.mode {
            Mode::Line => None,
            Mode::Headings if self.all.is_empty() => Some(t("There are no headings here", "Здесь нет заголовков")),
            _ if count == 0 => Some(t("Nothing found", "Ничего не нашлось")),
            _ => None,
        };
        div()
            .key_context("Palette")
            .on_action(cx.listener(|this, _: &Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.step(9, cx)))
            .on_action(cx.listener(|this, _: &PreviousPage, _, cx| this.step(-9, cx)))
            .on_action(cx.listener(|this, _: &Choose, _, cx| this.choose(this.selected, cx)))
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(PaletteEvent::Closed)))
            .occlude()
            .w(u(620.0))
            .max_w_full()
            .rounded(u(13.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .shadow(look.shadow())
            .text_size(u(14.0))
            .child(
                div()
                    .h(u(50.0))
                    .px(u(16.0))
                    .flex()
                    .items_center()
                    .gap(u(10.0))
                    .child(icon(IconName::Search, 16.0).text_color(look.soft))
                    .child(
                        div().flex_1().ml(u(-12.0)).child(Input::new(&self.input).appearance(false).text_size(u(15.0))),
                    ),
            )
            .when(count > 0, |root| {
                root.child(div().border_t_1().border_color(look.line).py(u(6.0)).child(
                    uniform_list("choices", count, cx.processor(Self::rows)).h(u(height)).track_scroll(&self.list),
                ))
            })
            .when_some(nothing, |root, text| {
                root.child(div().border_t_1().border_color(look.line).p(u(18.0)).text_color(look.soft).child(text))
            })
    }
}

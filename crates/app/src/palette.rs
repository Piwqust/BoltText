//! One field that finds everything: commands, files, headings, themes, languages.

use std::{
    ops::Range,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use bolttext_core::{
    Charset, LineEnding,
    search::{fuzzy, has_letters, letters},
    syntax::Language,
    wish::{Described, Wish, other_keyboard},
};
use gpui_kit::{
    Action, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement as _, Render, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, UniformListScrollHandle, Window, actions,
    assets::IconName,
    component::input::{Input, InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    uniform_list,
};

use crate::{
    glide::Glide,
    i18n::{grouped, t},
    page_icon,
    settings::Settings,
    theme::{look, u},
    ui::{icon, marked},
    workspace::Request,
};

/// The height of one choice.
const ROW: f32 = 36.0;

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
    /// A place in a file.
    Place(Request),
    Line(usize),
    /// By the line it stands in.
    Heading(usize),
    Language(Language),
    Charset(Charset),
    LastLine(crate::settings::LastLine),
    Ending(LineEnding),
    Font {
        code: bool,
        name: SharedString,
    },
}

impl Clone for What {
    fn clone(&self) -> Self {
        match self {
            Self::Run(action) => Self::Run(action.boxed_clone()),
            Self::Open(path) => Self::Open(path.clone()),
            Self::Place(request) => Self::Place(request.clone()),
            Self::Line(line) => Self::Line(*line),
            Self::Heading(line) => Self::Heading(*line),
            Self::Language(language) => Self::Language(*language),
            Self::Charset(charset) => Self::Charset(*charset),
            Self::LastLine(rule) => Self::LastLine(*rule),
            Self::Ending(ending) => Self::Ending(*ending),
            Self::Font { code, name } => Self::Font { code: *code, name: name.clone() },
        }
    }
}

#[derive(Clone)]
pub struct Choice {
    pub title: SharedString,
    pub detail: SharedString,
    /// Never shown: other words it is found by.
    pub says: SharedString,
    /// A file has the icon of its kind without one.
    pub icon: Option<IconName>,
    pub key: SharedString,
    pub current: bool,
    /// It can do nothing just now.
    pub idle: bool,
    pub what: What,
}

impl Choice {
    pub fn new(title: impl Into<SharedString>, what: What) -> Self {
        Self {
            title: title.into(),
            detail: SharedString::default(),
            says: SharedString::default(),
            icon: None,
            key: SharedString::default(),
            current: false,
            idle: false,
            what,
        }
    }

    fn described(&self) -> Described {
        Described::new(&[(&self.title, 100), (&self.key, 90), (&self.says, 66), (&self.detail, 40)])
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Commands,
    Files,
    Recent,
    LastLine,
    /// What links to the file in front.
    Links,
    Headings,
    Line,
    Languages,
    Charsets,
    Endings,
    Fonts,
}

pub enum PaletteEvent {
    Chosen(What),
    /// The first letter of the field asks for something else: `>`, `#`, `:`.
    Switch(Mode),
    Closed,
}

impl EventEmitter<PaletteEvent> for Palette {}

/// The work that still finds something for an open list. It ends with the list.
pub struct Filling {
    stop: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Filling {
    pub fn new(stop: Arc<AtomicBool>, task: Task<()>) -> Self {
        Self { stop, _task: task }
    }
}

impl Drop for Filling {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Palette {
    pub mode: Mode,
    input: Entity<InputState>,
    all: Vec<Choice>,
    /// The words the commands are found by.
    described: Vec<Described>,
    /// What fits the field: the number of the choice and the letters that fit.
    shown: Vec<(usize, Vec<usize>)>,
    selected: usize,
    list: UniformListScrollHandle,
    glide: Glide,
    /// The last line of the text, where one goes to a line.
    last: usize,
    filling: Option<Filling>,
    _input: Subscription,
}

impl Palette {
    pub fn new(mode: Mode, all: Vec<Choice>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = match mode {
            Mode::Commands => t("Type a command", "Введите команду"),
            Mode::Files => {
                t("Find a file (> commands, # headings, : line)", "Найти файл (> команды, # заголовки, : строка)")
            }
            Mode::Recent => t("Recent files and folders", "Недавние файлы и папки"),
            Mode::LastLine => t("End of file", "Конец файла"),
            Mode::Links => t("What links here", "Что ссылается сюда"),
            Mode::Headings => t("Go to a heading", "Перейти к заголовку"),
            Mode::Line => t("Line number", "Номер строки"),
            Mode::Languages => t("Choose a file type", "Выберите тип файла"),
            Mode::Charsets => t("Reopen with encoding", "Открыть заново в другой кодировке"),
            Mode::Endings => t("Line endings", "Концы строк"),
            Mode::Fonts => t("Choose a font", "Выбрать шрифт"),
        };
        let last = match all.first() {
            Some(Choice { what: What::Line(last), .. }) if mode == Mode::Line => *last,
            _ => 0,
        };
        let hint = if mode == Mode::Line { format!("{hint}: 1–{}", grouped(last + 1)) } else { hint.to_string() };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter(cx);
            }
        });
        let list = UniformListScrollHandle::new();
        let described = if mode == Mode::Commands { all.iter().map(Choice::described).collect() } else { Vec::new() };
        let mut this = Self {
            mode,
            input,
            all,
            described,
            shown: Vec::new(),
            selected: 0,
            glide: Glide::of_list(&list),
            list,
            last,
            filling: None,
            _input: subscription,
        };
        this.filter(cx);
        this.selected = this.shown.iter().position(|(n, _)| this.all[*n].current).unwrap_or(this.selected);
        this.list.scroll_to_item(this.selected, ScrollStrategy::Center);
        this
    }

    /// Fills in what was found out after it was opened.
    pub fn set_choices(&mut self, all: Vec<Choice>, cx: &mut Context<Self>) {
        self.all = all;
        self.filter(cx);
    }

    pub fn fill(&mut self, filling: Filling) {
        self.filling = Some(filling);
    }

    /// Nothing more is coming.
    pub fn filled(&mut self, cx: &mut Context<Self>) {
        self.filling = None;
        cx.notify();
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
            // A number that is too large means the end.
            let number = text.trim().trim_start_matches(':').parse::<usize>().ok().filter(|n| *n > 0);
            let choice = |n: usize| {
                let line = (n - 1).min(self.last);
                let title = format!("{} {}", t("Line", "Строка"), grouped(line + 1));
                let detail = if n - 1 > self.last { t("the last one", "последняя") } else { "" };
                Choice { detail: detail.into(), ..Choice::new(title, What::Line(line)) }
            };
            self.all = number.map(choice).into_iter().collect();
            self.shown = (0..self.all.len()).map(|n| (n, Vec::new())).collect();
            self.selected = 0;
            return cx.notify();
        }
        let query = text.trim();
        self.shown = if query.is_empty() {
            // What can do nothing now is only in the way until somebody asks for it.
            (0..self.all.len()).filter(|n| !self.all[*n].idle).map(|n| (n, Vec::new())).collect()
        } else {
            let mut found =
                if self.mode == Mode::Commands { by_wish(&self.all, &self.described, query) } else { Vec::new() };
            // By the letters, as names are found that one knows; at last by the same keys of the other keyboard.
            for text in [query, &other_keyboard(query)] {
                if found.is_empty() {
                    found = by_letters(&self.all, text);
                }
            }
            found.sort_by_key(|(score, n, _)| (self.all[*n].idle, -score, *n));
            found.into_iter().map(|(_, n, places)| (n, places)).collect()
        };
        // The first one that can do something.
        self.selected = self.shown.iter().position(|(n, _)| !self.all[*n].idle).unwrap_or(0);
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
        cx.notify();
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        match self.shown.get(at) {
            // It is there to be found, with its key. The field stays open.
            Some((n, _)) if self.all[*n].idle => {}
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
                            .h(u(ROW))
                            .px(u(10.0))
                            .flex()
                            .items_center()
                            .gap(u(10.0))
                            .rounded(u(7.0))
                            .text_color(if choice.idle { look.faint } else { look.ink })
                            .when(selected, |row| row.bg(look.pressed))
                            // One light for the keys and the pointer: it goes to where the pointer is moved. A list that is
                            // scrolled under a resting pointer leaves it where it is.
                            .when(!selected && !choice.idle, |row| {
                                row.on_mouse_move(cx.listener(move |this, _, _, cx| {
                                    if !cx.has_active_drag() && this.selected != at {
                                        this.selected = at;
                                        cx.notify();
                                    }
                                }))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
                            .map(|row| match (choice.icon, &choice.what) {
                                (Some(name), _) => {
                                    let ink = if selected { look.accent } else { look.soft };
                                    row.child(icon(name, 15.0).text_color(if choice.idle { look.faint } else { ink }))
                                }
                                (None, What::Open(path) | What::Place(Request { path, .. })) => {
                                    row.child(page_icon::of_file(path, 16.0))
                                }
                                _ => row,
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
                                    .text_color(if choice.idle { look.faint } else { look.soft })
                                    .child(choice.detail.clone()),
                            )
                            .when(choice.current, |row| row.child(icon(IconName::Check, 14.0).text_color(look.accent)))
                            .when(!choice.key.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .text_size(u(12.0))
                                        .text_color(if choice.idle { look.faint } else { look.soft })
                                        .child(choice.key.clone()),
                                )
                            }),
                    ),
                )
            })
            .collect()
    }
}

/// What was found: how well it fits, its number, and the letters of its title that fit.
type Found = Vec<(i32, usize, Vec<usize>)>;

/// By what the words mean.
fn by_wish(all: &[Choice], described: &[Described], query: &str) -> Found {
    let wish = Wish::new(query);
    let ranks = described.iter().enumerate().filter_map(|(n, thing)| Some((n, wish.rank_among(thing)?)));
    let mut found: Found = ranks.map(|(n, rank)| (rank as i32, n, wish.marks(&all[n].title))).collect();
    Wish::keep_good(&mut found, |one| one.0 as u32);
    found
}

/// By letters in their order, whatever is between them. A file is also found by its folder.
fn by_letters(all: &[Choice], query: &str) -> Found {
    let wanted = letters(query);
    let each = |(n, choice): (usize, &Choice)| {
        if !has_letters(&[&choice.detail, &choice.title], &wanted) {
            return None;
        }
        let by_title = fuzzy(&choice.title, query);
        by_title.map(|(score, places)| (score + 40, n, places)).or_else(|| {
            let both = format!("{} {}", choice.detail, choice.title);
            fuzzy(&both, query).map(|(score, _)| (score, n, Vec::new()))
        })
    };
    all.iter().enumerate().filter_map(each).collect()
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let count = self.shown.len();
        // Ten rows, or as many as a low window has room for under the field.
        let high = f32::from(crate::frame::room(window).height) / cx.global::<Settings>().interface_zoom;
        let most = ((high - 150.0) / ROW).floor().clamp(3.0, 10.0);
        let height = (count as f32).min(most) * ROW;
        let nothing = match self.mode {
            Mode::Line
                if self.all.is_empty() && !self.input.read(cx).value().trim().trim_start_matches(':').is_empty() =>
            {
                Some(t("A number is wanted here", "Здесь нужен номер строки"))
            }
            Mode::Line => None,
            Mode::Headings if self.all.is_empty() => Some(t("There are no headings here", "Здесь нет заголовков")),
            Mode::Links if self.all.is_empty() && self.filling.is_some() => Some(t("Looking…", "Ищу…")),
            Mode::Links if self.all.is_empty() => {
                Some(t("No other note links to this file", "В других заметках нет ссылок на этот файл"))
            }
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
            .w_full()
            .rounded(u(crate::workspace::CARD))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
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
                root.child(
                    div()
                        .relative()
                        .border_t_1()
                        .border_color(look.line)
                        .py(u(6.0))
                        .child(
                            uniform_list("choices", count, cx.processor(Self::rows))
                                .h(u(height))
                                .track_scroll(&self.list),
                        )
                        .child(self.glide.layer()),
                )
            })
            .when_some(nothing, |root, text| {
                root.child(div().border_t_1().border_color(look.line).p(u(18.0)).text_color(look.soft).child(text))
            })
    }
}

//! Choosing a theme: every one of them as a small page beside the text, and the window tries on the one under the
//! pointer, so that it is judged by one's own text.

use gpui_kit::{EventEmitter, FontWeight, KeyBinding, ScrollHandle, actions, assets::IconName};

use super::*;
use crate::{
    controls,
    glide::Glide,
    theme::{DISPLAY, Look, MONO, UI},
    ui::icon,
};
use bolttext_core::syntax::Token;

actions!(gallery, [Left, Right, Up, Down, Take, Leave]);

/// A card and the room after it, in points.
const CARD: (f32, f32) = (190.0, 104.0);
const GAP: f32 = 10.0;
/// Left and right of the cards.
const SIDE: f32 = 16.0;
/// The pointer has to rest on a card for so long before the window follows.
const REST: Duration = Duration::from_millis(110);

pub fn bind(cx: &mut App) {
    let here = Some("Gallery");
    cx.bind_keys([
        KeyBinding::new("left", Left, here),
        KeyBinding::new("right", Right, here),
        KeyBinding::new("up", Up, here),
        KeyBinding::new("down", Down, here),
        KeyBinding::new("enter", Take, here),
        KeyBinding::new("space", Take, here),
        KeyBinding::new("escape", Leave, here),
    ]);
}

/// How many cards stand beside each other in a window of that width, and how wide the panel is.
pub fn size(window: f32) -> (usize, f32) {
    let columns = if window > 1000.0 { 2 } else { 1 };
    (columns, columns as f32 * (CARD.0 + GAP) - GAP + SIDE * 2.0)
}

/// What of the settings makes the theme.
#[derive(Clone, PartialEq)]
struct Worn(Appearance, String, String);

impl Worn {
    fn of(settings: &Settings) -> Self {
        Self(settings.appearance, settings.light_theme.clone(), settings.dark_theme.clone())
    }

    /// The rest of the settings may change meanwhile.
    fn put_on(&self, settings: &mut Settings) {
        settings.appearance = self.0;
        (settings.light_theme, settings.dark_theme) = (self.1.clone(), self.2.clone());
    }

    fn with(mut self, name: &str, dark: bool) -> Self {
        self.0 = if dark { Appearance::Dark } else { Appearance::Light };
        *(if dark { &mut self.2 } else { &mut self.1 }) = name.into();
        self
    }
}

pub struct Closed;

impl EventEmitter<Closed> for Gallery {}

pub struct Gallery {
    pub focus: FocusHandle,
    all: Vec<(&'static str, Look)>,
    /// Which half is shown.
    dark: bool,
    /// What the person has settled on; the window may wear another one for a moment.
    settled: Worn,
    /// The one the keys or the pointer are on, among those shown.
    at: Option<usize>,
    columns: usize,
    scroll: ScrollHandle,
    glide: Glide,
    trying: Option<Task<()>>,
}

impl Gallery {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let scroll = ScrollHandle::new();
        Self {
            focus: cx.focus_handle(),
            all: theme::looks(),
            dark: look(cx).dark,
            settled: Worn::of(cx.global::<Settings>()),
            at: None,
            columns: 2,
            glide: Glide::new(&scroll),
            scroll,
            trying: None,
        }
    }

    fn shown(&self) -> impl Iterator<Item = &(&'static str, Look)> {
        self.all.iter().filter(|(_, look)| look.dark == self.dark)
    }

    fn settled_on(&self) -> &str {
        if self.dark { &self.settled.2 } else { &self.settled.1 }
    }

    /// The window wears a theme, but nothing is written down.
    fn wear(&self, worn: &Worn, cx: &mut Context<Self>) {
        let mut settings = cx.global::<Settings>().clone();
        if Worn::of(&settings) != *worn {
            worn.put_on(&mut settings);
            cx.set_global(settings);
            theme::apply(cx);
        }
    }

    fn try_on(&mut self, at: Option<usize>, wait: Duration, cx: &mut Context<Self>) {
        self.at = at;
        let name = at.and_then(|at| self.shown().nth(at)).map(|(_, look)| look.name);
        let settled = self.settled.clone();
        let worn = name.map_or(settled.clone(), |name| settled.with(name, self.dark));
        self.trying = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.wear(&worn, cx));
        }));
        cx.notify();
    }

    fn take(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(name) = self.shown().nth(at).map(|(_, look)| look.name) else { return };
        self.at = Some(at);
        self.settle(self.settled.clone().with(name, self.dark), cx);
    }

    fn settle(&mut self, worn: Worn, cx: &mut Context<Self>) {
        self.trying = None;
        settings::change(cx, |settings| worn.put_on(settings));
        self.settled = worn;
        cx.notify();
    }

    /// Whatever was only tried on is taken off again.
    pub fn undress(&mut self, cx: &mut Context<Self>) {
        self.trying = None;
        if Worn::of(cx.global::<Settings>()) != self.settled {
            // Something else may have been changed and written meanwhile, with the theme that was only tried on.
            self.settle(self.settled.clone(), cx);
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.shown().count();
        let now = self.at.or_else(|| self.shown().position(|(_, look)| look.name == self.settled_on()));
        let next = now.map_or(0, |at| at.saturating_add_signed(by).min(count.saturating_sub(1)));
        self.scroll.scroll_to_item(next / self.columns.max(1));
        self.try_on(Some(next), Duration::ZERO, cx);
    }

    /// The card the window goes back to when the pointer leaves them all: the one that is chosen in this half. None if the
    /// window wears that one anyway.
    fn home(&self, cx: &App) -> Option<usize> {
        use gpui_kit::WindowAppearance as System;
        let is_dark = match self.settled.0 {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System => matches!(cx.window_appearance(), System::Dark | System::VibrantDark),
        };
        let chosen = || self.shown().position(|(_, look)| look.name == self.settled_on());
        (is_dark != self.dark).then(chosen).flatten()
    }

    pub fn show_half(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.dark = dark;
        self.scroll.set_offset(Default::default());
        let at = self.shown().position(|(_, look)| look.name == self.settled_on());
        // The window goes along, or the cards could not be judged beside it.
        self.try_on(at, Duration::ZERO, cx);
    }

    fn card(&self, at: usize, title: &'static str, theirs: &Look, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let settled = theirs.name == self.settled_on();
        let on = self.at == Some(at);
        let page = sheet(title, theirs, settled, cx);
        div()
            .id(theirs.name)
            .w(u(CARD.0))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.try_on(Some(at), REST, cx);
                } else if this.at == Some(at) {
                    let home = this.home(cx);
                    this.try_on(home, REST, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.take(at, cx)))
            .child(
                div()
                    .p(u(5.0))
                    .rounded(u(12.0))
                    // The mark on the card says which it is. A frame around it would shout.
                    .when(on, |card| card.bg(look.pressed))
                    .child(page),
            )
    }
}

/// A theme as a small page in its own colours. `settled`: it is the one that was chosen.
pub fn sheet(title: &'static str, theirs: &Look, settled: bool, cx: &App) -> gpui_kit::Div {
    let look = look(cx);
    let dot = |colour: gpui_kit::Hsla| div().size(u(5.0)).rounded_full().bg(colour);
    let word = |text: &'static str, colour: gpui_kit::Hsla| div().text_color(colour).child(text);
    div()
        .h(u(CARD.1))
        .flex()
        .overflow_hidden()
        .rounded(u(8.0))
        .bg(theirs.paper)
        .border_1()
        .border_color(look.ink.opacity(0.13))
        .child(
            div()
                .w(u(15.0))
                .h_full()
                .flex_none()
                .pt(u(10.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(u(5.0))
                // What is cut off is cut off straight: the strip has the corners of the sheet itself.
                .rounded_l(u(7.0))
                .bg(theirs.chrome)
                .border_r_1()
                .border_color(theirs.line)
                .child(dot(theirs.accent))
                .child(dot(theirs.faint))
                .child(dot(theirs.faint)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px(u(12.0))
                .pt(u(9.0))
                .font_family(UI)
                .text_size(u(9.5))
                .line_height(u(14.0))
                .text_color(theirs.ink)
                .child(
                    div()
                        .font_family(DISPLAY)
                        .font_weight(FontWeight::BOLD)
                        .text_size(u(15.0))
                        .line_height(u(20.0))
                        .text_color(theirs.strong)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().min_w_0().truncate().child(title))
                        .when(settled, |line| {
                            line.child(
                                div()
                                    .size(u(18.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(theirs.accent)
                                    .child(icon(IconName::Check, 12.0).text_color(theirs.on_accent)),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(u(3.0))
                        .flex()
                        .gap(u(3.0))
                        .child(word(t("Text,", "Текст,"), theirs.ink))
                        .child(
                            word(t("a link", "ссылка"), theirs.accent)
                                .border_b_1()
                                .border_color(theirs.accent.opacity(0.5)),
                        )
                        .child(word(t("and", "и"), theirs.ink))
                        .child(word(t("a marker", "маркер"), theirs.ink).px(u(2.0)).rounded(u(2.0)).bg(theirs.found)),
                )
                .child(
                    div()
                        .mt(u(7.0))
                        .px(u(7.0))
                        .py(u(5.0))
                        .rounded(u(5.0))
                        .bg(theirs.panel)
                        .font_family(MONO)
                        .text_size(u(8.5))
                        .line_height(u(12.0))
                        .child(
                            div()
                                .flex()
                                .gap(u(4.0))
                                .child(word("let", theirs.token(Token::Keyword)))
                                .child(word("page", theirs.ink))
                                .child(word("=", theirs.token(Token::Operator)))
                                .child(word("\"BoltText\"", theirs.token(Token::String))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(u(4.0))
                                .child(word("open", theirs.token(Token::Function)))
                                .child(word("2026", theirs.token(Token::Number)))
                                .child(word("// …", theirs.token(Token::Comment))),
                        ),
                ),
        )
}

impl Focusable for Gallery {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let zoom = cx.global::<Settings>().interface_zoom;
        let (columns, width) = size(f32::from(crate::frame::room(window).width) / zoom);
        self.columns = columns;
        let shown: Vec<_> = self.shown().cloned().collect();
        let rows = shown.len().div_ceil(self.columns);
        let cards: Vec<AnyElement> = shown
            .iter()
            .enumerate()
            .map(|(at, (title, theirs))| self.card(at, title, theirs, cx).into_any_element())
            .collect();
        let mut lines: Vec<Vec<AnyElement>> = (0..rows).map(|_| Vec::new()).collect();
        for (at, card) in cards.into_iter().enumerate() {
            lines[at / self.columns].push(card);
        }
        let system = self.settled.0 == Appearance::System;
        let view = cx.entity().downgrade();
        let half = move |n: usize, _: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |this, cx| this.show_half(n == 1, cx));
        };
        let halves = vec![t("Light", "Светлые").into(), t("Dark", "Тёмные").into()];
        let this = cx.entity().downgrade();
        let flip = move |on: bool, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let now = if this.dark { Appearance::Dark } else { Appearance::Light };
                let mut worn = this.settled.clone();
                worn.0 = if on { Appearance::System } else { now };
                this.settle(worn, cx);
            });
        };
        div()
            .id("gallery")
            .key_context("Gallery")
            .track_focus(&self.focus)
            .occlude()
            .w(u(width))
            .h_full()
            .flex()
            .flex_col()
            .pt(u(TITLE))
            .bg(look.chrome)
            .border_l_1()
            .border_color(look.line)
            .text_color(look.ink)
            .on_action(cx.listener(|this, _: &Left, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.step(-(this.columns as isize), cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.step(this.columns as isize, cx)))
            .on_action(cx.listener(|this, _: &Take, _, cx| {
                if let Some(at) = this.at {
                    this.take(at, cx);
                }
                cx.emit(Closed);
            }))
            .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(Closed)))
            .child(
                div()
                    .flex_none()
                    .h(u(38.0))
                    .pl(u(SIDE))
                    .pr(u(8.0))
                    .flex()
                    .items_center()
                    .child(controls::segments("half", self.dark as usize, halves, half, cx))
                    .child(div().flex_1())
                    .child(
                        controls::tool("close-gallery", IconName::X, t("Close (Esc)", "Закрыть (Esc)"), false, cx)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("themes")
                            .flex_1()
                            .min_h_0()
                            .px(u(SIDE - 5.0))
                            .pt(u(6.0))
                            .pb(u(8.0))
                            .track_scroll(&self.scroll)
                            .overflow_y_scroll()
                            .children(
                                lines
                                    .into_iter()
                                    .map(|line| div().flex_none().pb(u(4.0)).flex().gap(u(GAP)).children(line)),
                            ),
                    )
                    .child(self.glide.layer()),
            )
            .child(
                div()
                    .flex_none()
                    .h(u(40.0))
                    .px(u(SIDE))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(u(10.0))
                    .border_t_1()
                    .border_color(look.line)
                    .text_size(u(12.5))
                    .text_color(look.soft)
                    .child(div().min_w_0().truncate().child(if columns > 1 {
                        t("Follow the system’s light or dark mode", "Светлая или тёмная, как в системе")
                    } else {
                        t("Follow system", "Как в системе")
                    }))
                    .child(controls::switch("as-windows", system, flip, window, cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;

    #[gpui_kit::test]
    fn the_window_stays_in_the_half_that_is_shown(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Settings::default());
            cx.global_mut::<Settings>().appearance = Appearance::Light;
            theme::init(cx);
            theme::apply(cx);
        });
        let gallery = cx.update(|cx| cx.new(Gallery::new));
        let later = |cx: &mut TestAppContext| {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            cx.update(|cx| look(cx).dark)
        };
        assert_eq!(gallery.read_with(cx, |gallery, cx| gallery.home(cx)), None);
        gallery.update(cx, |gallery, cx| gallery.show_half(true, cx));
        assert!(later(cx), "the window goes along");
        // The pointer has been on a card and leaves it.
        gallery.update(cx, |gallery, cx| {
            gallery.try_on(Some(3), REST, cx);
            let home = gallery.home(cx);
            gallery.try_on(home, REST, cx);
        });
        assert!(later(cx), "and does not flash back into the light");
        gallery.update(cx, |gallery, cx| gallery.undress(cx));
        assert!(!later(cx), "nothing was chosen");
    }
}

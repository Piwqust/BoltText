//! The controls of the settings and of the dialogs: rows with a name at the left and a switch, a list, a number or a
//! field at the right. All sizes grow with the interface.

use std::{collections::HashMap, rc::Rc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, TextAlign, Window,
    assets::IconName,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    relative,
};

use crate::{
    i18n,
    motion::{Plate, Touch, Touched as _, lit, sign},
    theme::{look, mix, u},
    ui::icon,
};

/// The height of everything that can be pressed or written into.
const HEIGHT: f32 = 30.0;
/// Lists and fields stand under one another with the same edge.
pub const WIDTH: f32 = 236.0;

/// A name, a quiet line under it if it needs one, and the control.
pub fn row(name: impl Into<SharedString>, about: Option<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    marked_row(name, None, about, control, cx)
}

/// The same with something small after the name.
pub fn marked_row(
    name: impl Into<SharedString>,
    mark: Option<AnyElement>,
    about: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let look = look(cx);
    div()
        .flex()
        .items_center()
        .gap(u(24.0))
        .py(u(8.0))
        .min_h(u(46.0))
        .child(label(name, mark, about, cx).flex_1().min_w_0())
        .child(div().flex_none().child(control))
        .text_color(look.ink)
}

/// The same with the control under the words: for what is wide.
pub fn tall_row(
    name: impl Into<SharedString>,
    mark: Option<AnyElement>,
    about: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div().flex().flex_col().gap(u(10.0)).py(u(10.0)).child(label(name, mark, about, cx)).child(control)
}

fn label(name: impl Into<SharedString>, mark: Option<AnyElement>, about: Option<SharedString>, cx: &App) -> Div {
    let look = look(cx);
    div()
        .flex()
        .flex_col()
        .gap(u(2.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(u(4.0))
                .text_size(u(14.0))
                .line_height(relative(1.4))
                .child(div().min_w_0().child(name.into()))
                .children(mark),
        )
        .when_some(about, |label, about| {
            label.child(div().text_size(u(12.5)).line_height(relative(1.45)).text_color(look.soft).child(about))
        })
}

pub fn switch(
    id: impl Into<ElementId>,
    on: bool,
    flip: impl Fn(bool, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let part = crate::motion::share((id.clone(), "knob"), on, window, cx);
    let look = look(cx);
    let ring = look.edge();
    let off = mix(look.ink, look.paper, if look.dark { 0.22 } else { 0.2 });
    div()
        .id(id)
        .tab_index(0)
        .flex()
        .items_center()
        .w(u(36.0))
        .h(u(20.0))
        // The track is 36 wide with a line around it, the knob 14.
        .pl(u(3.0 + 14.0 * part))
        .rounded_full()
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(move |s| s.border_color(ring))
        .cursor_pointer()
        .bg(mix(look.accent, off, part))
        .child(Touch::new([look.ink.opacity(0.07), look.ink.opacity(0.14)], 10.0))
        .child(div().size(u(14.0)).flex_none().rounded_full().bg(mix(look.on_accent, look.raised, part)))
        .on_click(move |_, window, cx| flip(!on, window, cx))
}

/// One of several, out of a list that opens.
pub fn choice(
    id: impl Into<ElementId>,
    width: f32,
    now: usize,
    options: Vec<SharedString>,
    choose: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let soft = look(cx).soft;
    let shown = options.get(now).cloned().unwrap_or_default();
    let choose = Rc::new(choose);
    Button::new(id)
        .outline()
        .small()
        .w(u(width))
        .h(u(HEIGHT))
        .accessibility_label(shown.clone())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(u(8.0))
                .text_size(u(13.5))
                .child(div().min_w_0().truncate().child(shown))
                .child(icon(IconName::ChevronsUpDown, 13.0).text_color(soft)),
        )
        .dropdown_menu(move |menu, window, _| {
            // As wide as the button it hangs under.
            let menu = menu.min_w(window.rem_size() * (width / 16.0)).max_h(window.rem_size() * 24.0).scrollable(true);
            options.iter().enumerate().fold(menu, |menu, (n, option)| {
                let choose = choose.clone();
                menu.item(
                    PopupMenuItem::new(option.clone())
                        .checked(n == now)
                        .on_click(move |_, window, cx| choose(n, window, cx)),
                )
            })
        })
        .into_any_element()
}

/// One of a few, all of them in sight.
pub fn segments(
    id: &'static str,
    now: usize,
    options: Vec<SharedString>,
    choose: impl Fn(usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let look = look(cx).clone();
    let choose = Rc::new(choose);
    let plate = Plate::new(now, look.paper, look.line, 7.0);
    let words: Vec<_> = options
        .into_iter()
        .enumerate()
        .map(|(n, option)| {
            let choose = choose.clone();
            let ring = look.edge();
            div()
                .id(n)
                .tab_index(0)
                .h(u(26.0))
                .px(u(12.0))
                .flex()
                .items_center()
                .rounded(u(7.0))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .text_size(u(13.0))
                .cursor_pointer()
                .focus_visible(move |s| s.border_color(ring))
                .on_click(move |_, window, cx| choose(n, window, cx))
                .felt(format!("{id}-{n}"))
                .child(plate.spot())
                .child(lit(option).ink(if n == now { look.ink } else { look.soft }, look.ink))
        })
        .collect();
    div()
        .id(id)
        .flex()
        .flex_none()
        .p(u(3.0))
        .gap(u(2.0))
        .rounded(u(9.0))
        .bg(look.pressed.opacity(0.6))
        .child(plate)
        .children(words)
}

/// The box around something that is written into.
pub fn frame(focused: bool, cx: &App) -> Div {
    let look = look(cx);
    div()
        .h(u(HEIGHT))
        .flex()
        .items_center()
        .rounded(u(7.0))
        .bg(look.paper)
        .border_1()
        .border_color(if focused { look.edge() } else { cx.theme().input })
        .text_size(u(13.5))
}

/// A picture in the colour of whatever it stands in.
pub fn plain_icon(name: IconName, size: f32) -> Icon {
    Icon::empty().path(name.path()).size(u(size))
}

/// A quiet button beside a field.
pub fn small_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).outline().small().h(u(HEIGHT)).text_size(u(13.5)).child(label.into())
}

/// A hint with the key that does the same.
pub fn hint_of(title: &str, action: &dyn gpui_kit::Action, cx: &App) -> SharedString {
    let key = crate::commands::by_action(action).map(|command| crate::commands::shown_key(command, cx));
    match key.filter(|key| !key.is_empty()) {
        Some(key) => format!("{title}  {key}").into(),
        None => title.to_string().into(),
    }
}

/// A small button that is only a sign. `on`: it is a switch, and stands on.
pub fn tool(
    id: impl Into<ElementId>,
    name: IconName,
    hint: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> gpui_kit::base::Button {
    let (look, hint) = (look(cx), hint.into());
    let edge = look.edge();
    gpui_kit::base::Button::new(id)
        .flex_none()
        .size(u(22.0))
        .rounded(u(6.0))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .focus_visible(move |button| button.border_color(edge))
        .when(on, |button| button.bg(look.accent.opacity(0.13)))
        .touched(look, 5.0)
        .child(match on {
            true => crate::motion::sign(name, 14.0, look.accent, look.accent),
            false => crate::motion::sign(name, 14.0, look.soft, look.ink),
        })
        .accessibility_label(hint.clone())
        .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
}

type Heard<V, T> = Rc<dyn Fn(&mut V, T, &mut Window, &mut Context<V>)>;

/// The fields a view writes into. Each is made when it is first shown and follows its value as long as nobody is
/// writing in it.
#[derive(Default)]
pub struct Fields {
    all: HashMap<SharedString, (Entity<InputState>, Subscription)>,
}

/// The bounds of a number, its step and what it is counted in.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub from: f32,
    pub to: f32,
    pub step: f32,
    pub unit: &'static str,
}

impl Range {
    pub const fn new(from: f32, to: f32, step: f32, unit: &'static str) -> Self {
        Self { from, to, step, unit }
    }

    fn digits(self) -> usize {
        match self.step {
            s if s >= 1.0 => 0,
            s if s >= 0.1 => 1,
            _ => 2,
        }
    }

    pub fn write(self, value: f32) -> String {
        let mut text = format!("{value:.*}", self.digits());
        if text.contains('.') {
            text = text.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        if i18n::is_russian() { text.replace('.', ",") } else { text }
    }

    /// What was typed, if it is a number within the bounds.
    pub fn read(self, text: &str) -> Option<f32> {
        let value = text.trim().replace(',', ".").parse::<f32>().ok()?;
        (self.from..=self.to).contains(&value).then_some(value)
    }

    /// One step up or down, to the next round number.
    pub fn next(self, value: f32, up: bool) -> f32 {
        let steps = value / self.step;
        let steps = if up { (steps + 0.001).floor() + 1.0 } else { (steps - 0.001).ceil() - 1.0 };
        let next = (steps * self.step).clamp(self.from, self.to);
        (next * 100.0).round() / 100.0
    }
}

impl Fields {
    /// The state behind a field, showing `value` unless somebody writes in it.
    fn state<V: 'static>(
        &mut self,
        id: impl Into<SharedString>,
        value: &str,
        hint: &str,
        heard: Heard<V, String>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<InputState> {
        let id = id.into();
        let (input, _) = self.all.entry(id).or_insert_with(|| {
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |input, cx| input.set_value(value.to_string(), window, cx));
            let events =
                cx.subscribe_in(&input, window, move |view, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        heard(view, text, window, cx);
                        cx.notify();
                    }
                    // What could not be used gives way to what is in force.
                    InputEvent::Blur => cx.notify(),
                    _ => {}
                });
            (input, events)
        });
        let input = input.clone();
        let writing = input.focus_handle(cx).is_focused(window);
        input.update(cx, |input, cx| {
            if input.presentation().placeholder().as_ref() != hint {
                input.set_placeholder(hint.to_string(), window, cx);
            }
            if !writing && input.value().as_ref() != value {
                input.set_value(value.to_string(), window, cx);
            }
        });
        input
    }

    /// A line of text.
    pub fn text<V: 'static>(
        &mut self,
        id: impl Into<SharedString>,
        value: &str,
        hint: &str,
        heard: impl Fn(&mut V, String, &mut Window, &mut Context<V>) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Div {
        let input = self.state(id, value, hint, Rc::new(heard), window, cx);
        let focused = input.focus_handle(cx).is_focused(window);
        frame(focused, cx)
            .child(div().flex_1().min_w_0().child(Input::new(&input).appearance(false).small().text_size(u(13.5))))
    }

    /// A number with − and +.
    pub fn number<V: 'static>(
        &mut self,
        id: impl Into<SharedString>,
        value: f32,
        range: Range,
        set: impl Fn(&mut V, f32, &mut Window, &mut Context<V>) + 'static,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> AnyElement {
        let id = id.into();
        let set: Heard<V, f32> = Rc::new(set);
        let typed = set.clone();
        let heard = move |view: &mut V, text: String, window: &mut Window, cx: &mut Context<V>| {
            if let Some(value) = range.read(&text) {
                typed(view, value, window, cx);
            }
        };
        let input = self.state(id.clone(), &range.write(value), "", Rc::new(heard), window, cx);
        let focused = input.focus_handle(cx).is_focused(window);
        let look = look(cx).clone();
        let step = |up: bool| {
            let next = range.next(value, up);
            let (set, input) = (set.clone(), input.clone());
            let stuck = next == value;
            div()
                .id((id.clone(), up as usize))
                .h_full()
                .w(u(28.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .when(!stuck, |button| button.cursor_pointer().touched(&look, 6.0))
                .on_click(cx.listener(move |view, _, window, cx| {
                    set(view, next, window, cx);
                    input.update(cx, |input, cx| input.set_value(range.write(next), window, cx));
                    cx.notify();
                }))
                .map(|button| {
                    let name = if up { IconName::Plus } else { IconName::Minus };
                    match stuck {
                        true => button.child(icon(name, 13.0).text_color(look.faint)),
                        false => button.child(sign(name, 13.0, look.soft, look.ink)),
                    }
                })
        };
        let (less, more) = (step(false), step(true));
        let field = Input::new(&input).appearance(false).small().px(u(2.0)).text_size(u(13.5));
        let alone = range.unit.is_empty();
        frame(focused, cx)
            .w(u(132.0))
            .child(less)
            // The number ends in the middle and its unit begins there.
            .child(div().flex_1().min_w_0().child(field.text_align(if alone {
                TextAlign::Center
            } else {
                TextAlign::Right
            })))
            .when(!alone, |frame| {
                let unit = div().flex_1().min_w_0().pl(u(2.0)).text_color(look.soft).text_size(u(12.5));
                frame.child(unit.child(range.unit))
            })
            .child(more)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_go_in_round_steps_and_stay_in_their_bounds() {
        let size = Range::new(9.0, 48.0, 1.0, "px");
        assert_eq!((size.next(17.0, true), size.next(17.0, false), size.next(17.4, true)), (18.0, 16.0, 18.0));
        assert_eq!((size.next(48.0, true), size.next(9.0, false)), (48.0, 9.0));
        let height = Range::new(1.1, 2.6, 0.1, "");
        assert_eq!((height.next(1.7, true), height.next(1.7, false)), (1.8, 1.6));
        assert_eq!(
            (height.read("1,8"), height.read("1.8"), height.read("9"), height.read("x")),
            (Some(1.8), Some(1.8), None, None)
        );
        let mut value = 1.1;
        for _ in 0..15 {
            value = height.next(value, true);
        }
        assert_eq!(value, 2.6);
        assert_eq!(Range::new(0.5, 600.0, 0.5, "s").write(5.0), "5");
    }
}

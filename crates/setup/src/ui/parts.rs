//! What can be pressed, and the lines of text. Everything answers the pointer with the same shade. What has the keys shows a
//! quiet edge, and only when somebody uses them.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, Div, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Toggled, Window, WindowControlArea,
    div, prelude::FluentBuilder as _, px, svg, white,
};

use super::{
    SetupView,
    look::{DISPLAY, Look, mix},
    motion::{self, share},
    touch::Touch,
};

/// What a control does.
pub type Act = Rc<dyn Fn(&mut SetupView, &mut Window, &mut Context<SetupView>)>;

pub fn act(does: impl Fn(&mut SetupView, &mut Window, &mut Context<SetupView>) + 'static) -> Act {
    Rc::new(does)
}

/// The controls of a page, in the order of the Tab key.
#[derive(Default)]
pub struct Controls {
    /// They stay from one frame to the next.
    pub handles: Vec<FocusHandle>,
    pub acts: Vec<(&'static str, Act)>,
    /// What Enter does when nothing has the keys, and what Escape does.
    pub first: Option<Act>,
    pub escape: Option<Act>,
}

/// What a page is made with.
pub struct Ui<'a, 'b> {
    pub look: Look,
    pub controls: Controls,
    /// This page is the one that is there. The other one is on its way out, and nobody can press anything on it.
    pub live: bool,
    pub window: &'a mut Window,
    pub cx: &'a mut Context<'b, SetupView>,
}

impl Ui<'_, '_> {
    /// A box that can be pressed.
    fn control(&mut self, id: &'static str, role: Role, name: &str, does: Act) -> (Stateful<Div>, bool) {
        if !self.live {
            return (div().id((id, 1usize)), false);
        }
        let at = self.controls.acts.len();
        if self.controls.handles.len() == at {
            self.controls.handles.push(self.cx.focus_handle().tab_stop(true).tab_index(at as isize));
        }
        self.controls.acts.push((id, does.clone()));
        let handle = &self.controls.handles[at];
        let has_keys = handle.is_focused(self.window) && self.window.last_input_was_keyboard();
        let control = div()
            .id(id)
            .track_focus(handle)
            .role(role)
            .aria_label(SharedString::from(name.to_string()))
            .cursor_pointer()
            .on_click(self.cx.listener(move |view, _, window, cx| does(view, window, cx)));
        (control, has_keys)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one most people want: marked as selected text is.
    First,
    Plain,
    /// Only a word.
    Quiet,
    /// For what may be lost for good. Enter never presses it.
    Red,
}

pub const BUTTON: f32 = 42.0;

pub fn button(ui: &mut Ui, id: &'static str, kind: Kind, name: &'static str, does: Act) -> AnyElement {
    let look = ui.look;
    if kind == Kind::First {
        ui.controls.first = Some(does.clone());
    }
    let (control, has_keys) = ui.control(id, Role::Button, name, does);
    let none = gpui_kit::transparent_black();
    let shade = |ink: Hsla| [ink.opacity(0.07), ink.opacity(0.15)];
    let (ground, ink, shades) = match kind {
        Kind::First => (look.marker, look.on_marker, shade(look.on_marker)),
        Kind::Plain => (look.plain, look.ink, [look.hover, look.pressed]),
        Kind::Quiet => (none, look.soft, [look.hover, look.pressed]),
        Kind::Red => (look.red.opacity(0.13), look.red, shade(look.red)),
    };
    let edge = if matches!(kind, Kind::First | Kind::Red) { ink } else { look.edge };
    control
        .relative()
        .flex_none()
        .h(px(BUTTON))
        .px(px(if kind == Kind::Quiet { 14.0 } else { 22.0 }))
        .flex()
        .items_center()
        .rounded(px(9.0))
        .bg(ground)
        .border_1()
        .border_color(if has_keys { edge } else { none })
        .text_color(ink)
        .text_size(px(14.5))
        .font_weight(if kind == Kind::Quiet { FontWeight::MEDIUM } else { FontWeight::SEMIBOLD })
        .whitespace_nowrap()
        .when(ui.live, |button| button.child(Touch { inks: shades, radius: 8.0 }))
        .child(name)
        .into_any_element()
}

const TICK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 18 18\"><path d=\"M4.6 9.4 7.7 12.5 13.6 6.1\" \
                    fill=\"none\" stroke=\"#000\" stroke-width=\"2.1\" stroke-linecap=\"round\" \
                    stroke-linejoin=\"round\"/></svg>";
const CLOSE: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><path d=\"M.5.5l9 9M9.5.5l-9 9\" \
                     stroke=\"#000\"/></svg>";
const SMALLER: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><path d=\"M0 5.5h10\" \
                       stroke=\"#000\"/></svg>";

/// The pictures above, for GPUI.
pub struct Pictures;

impl gpui_kit::AssetSource for Pictures {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let picture = match path {
            "setup/tick.svg" => TICK,
            "setup/close.svg" => CLOSE,
            "setup/smaller.svg" => SMALLER,
            _ => return Ok(None),
        };
        Ok(Some(picture.as_bytes().into()))
    }

    fn list(&self, _: &str) -> gpui_kit::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

const BOX: f32 = 18.0;
/// The box of a tick, with the room around it that answers the pointer too.
const ROOM: f32 = 8.0;
const GAP: f32 = 10.0;

/// A line with a tick box. The marker goes over the box from the left, as over a word.
pub fn tick(ui: &mut Ui, id: &'static str, on: bool, name: &'static str, does: Act) -> AnyElement {
    let look = ui.look;
    let state = SharedString::from(format!("{id} {}", ui.live));
    let part = share(state, on, motion::TICK, ui.window, ui.cx);
    let (control, has_keys) = ui.control(id, Role::CheckBox, name, does);
    let marked = div()
        .absolute()
        .top_0()
        .left_0()
        .h_full()
        .w(px(BOX * part))
        .overflow_hidden()
        .child(div().size(px(BOX)).rounded(px(5.0)).bg(look.marker))
        .child(svg().absolute().top_0().left_0().size(px(BOX)).path("setup/tick.svg").text_color(look.on_marker));
    control
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .relative()
        .ml(px(-ROOM))
        .px(px(ROOM))
        .h(px(32.0))
        .flex()
        .items_center()
        .gap(px(GAP))
        .rounded(px(7.0))
        .border_1()
        .border_color(if has_keys { look.edge } else { gpui_kit::transparent_black() })
        .when(ui.live, |line| line.child(Touch { inks: [look.hover, look.pressed], radius: 6.0 }))
        .child(
            div()
                .relative()
                .flex_none()
                .size(px(BOX))
                .rounded(px(5.0))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(5.0))
                        .border(px(1.5))
                        .border_color(look.edge.opacity(1.0 - part)),
                )
                .child(marked),
        )
        .child(div().text_size(px(14.0)).text_color(look.ink).whitespace_nowrap().child(name))
        .into_any_element()
}

/// Over a few ticks: what they are about.
pub fn heading(text: &'static str, look: &Look) -> Div {
    div()
        .h(px(24.0))
        .text_size(px(12.5))
        .line_height(px(18.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(look.soft)
        .child(text)
}

pub fn title(text: impl Into<SharedString>, look: &Look) -> Div {
    div()
        .font_family(DISPLAY)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(21.0))
        .line_height(px(28.0))
        .text_color(look.ink)
        .child(text.into())
}

pub fn text(text: impl Into<SharedString>, look: &Look) -> Div {
    div().text_size(px(14.0)).line_height(px(21.0)).text_color(look.soft).child(text.into())
}

/// At the right end of the line with the buttons.
pub fn note(text: impl Into<SharedString>, look: &Look) -> AnyElement {
    div().text_size(px(13.0)).text_color(look.soft).whitespace_nowrap().child(text.into()).into_any_element()
}

/// The buttons of the window at its upper right corner. Windows asks where they are, and does the rest.
pub fn caption(look: &Look) -> Div {
    let button = |id: &'static str, picture: &'static str, name: &'static str, area: WindowControlArea| {
        let (ground, ink) = match area {
            WindowControlArea::Close => (gpui_kit::rgb(0xC42B1C).into(), white()),
            _ => (look.hover, look.ink),
        };
        div()
            .id(id)
            .group(id)
            .role(Role::Button)
            .aria_label(name)
            .w(px(46.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |button| button.bg(ground))
            .window_control_area(area)
            .child(
                svg()
                    .size(px(10.0))
                    .path(picture)
                    .text_color(mix(look.ink, look.paper, 0.7))
                    .group_hover(id, move |picture| picture.text_color(ink)),
            )
    };
    use bolttext_setup::i18n::t;
    div()
        .absolute()
        .top_0()
        .right_0()
        .h(px(36.0))
        .flex()
        .child(button("smaller", "setup/smaller.svg", t("Minimize", "Свернуть"), WindowControlArea::Min))
        .child(button("close-window", "setup/close.svg", t("Close", "Закрыть"), WindowControlArea::Close))
}

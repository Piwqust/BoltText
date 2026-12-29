//! What comes up over the page and wants something: questions, a name to be written, notices. All of it is made of these pieces, and
//! nothing comes from the kit as it is there.
//!
//! - It stands higher than the page: a lighter ground, a fine edge, a shadow. Where the page has to wait it is dimmed.
//! - Every button has a ground and the same height. What costs something stands apart, at the left.
//! - The margins are the same on all sides.
//! - It says what exactly it is about: the file with its icon, how many lines.

use std::path::Path;

use gpui_kit::{
    App, BoxShadow, Context, Div, ElementId, FontWeight, Hsla, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Window,
    assets::IconName,
    black,
    component::{
        FocusableExt as _,
        button::{Button, ButtonCustomVariant, ButtonVariants as _},
        dialog::{Dialog, DialogEntrance},
        notification::Notification,
    },
    div, point,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    page_icon,
    settings::Settings,
    theme::{look, mix, u},
    ui::icon,
    workspace::CARD,
};

/// From the edge to what stands in it.
const ROOM: f32 = 22.0;

/// What a button is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// The one that is meant, and that Enter presses.
    Main,
    /// Something goes for good with it.
    Danger,
    Plain,
}

/// A card in the middle of the window, over a dimmed page.
pub fn over_page(card: Dialog, wide: f32, window: &Window, cx: &App) -> Dialog {
    plain(card, wide, cx).p(u(if is_low(window, cx) { 16.0 } else { ROOM })).centered()
}

/// Whether the window has too little height for all the air a card would like.
pub fn is_low(window: &Window, cx: &App) -> bool {
    f32::from(crate::frame::room(window).height) < 400.0 * cx.global::<Settings>().interface_zoom
}

/// A small card under something, `(x, y)` in points of the window. The page behind it stays as it is.
pub fn beside(card: Dialog, wide: f32, (x, y): (f32, f32), cx: &App) -> Dialog {
    let look = look(cx);
    let zoom = cx.global::<Settings>().interface_zoom;
    let shade = |down: f32, blur: f32, much: f32| BoxShadow {
        color: black().opacity(if look.dark { much * 2.4 } else { much }),
        offset: point(px(0.0), px(down * zoom)),
        blur_radius: px(blur * zoom),
        spread_radius: px(0.0),
        inset: false,
    };
    // Letters stand right beside it, so its edge is clearer than that of a card over a dimmed page.
    let card =
        plain(card, wide, cx).p(u(14.0)).border_color(mix(look.ink, look.raised, if look.dark { 0.13 } else { 0.1 }));
    card.shadow(vec![shade(2.0, 6.0, 0.10), shade(14.0, 40.0, 0.20)]).at(px(x), px(y))
}

fn plain(card: Dialog, wide: f32, cx: &App) -> Dialog {
    let look = look(cx);
    card.w(px(wide * cx.global::<Settings>().interface_zoom))
        .min_h(px(0.0))
        .bg(look.raised)
        .border_color(look.line)
        .rounded(u(CARD + 1.0))
        .text_color(look.ink)
        .entrance(DialogEntrance::FadeSlide)
        .close_button(false)
}

/// What it is about, in one sign.
#[derive(Clone)]
pub enum Sign {
    /// The page of this kind of file.
    File(std::path::PathBuf),
    Icon(IconName),
    /// Somebody should look twice.
    Careful,
}

impl Sign {
    pub fn file(path: &Path) -> Self {
        Self::File(path.to_path_buf())
    }

    fn draw(&self, cx: &App) -> Div {
        const SIDE: f32 = 40.0;
        let look = look(cx);
        let on_ground = |name: IconName, tint: Hsla| {
            div().w(u(SIDE)).rounded(u(11.0)).bg(tint.opacity(0.13)).child(icon(name, 19.0).text_color(tint))
        };
        let sign = match self {
            // The page is narrower than its picture, and begins where everything else in the card does.
            Self::File(path) => div().w(u(SIDE * 0.8)).child(div().flex_none().child(page_icon::of_file(path, 48.0))),
            Self::Icon(name) => on_ground(*name, look.accent),
            Self::Careful => on_ground(IconName::TriangleAlert, look.yellow),
        };
        sign.flex_none().h(u(SIDE)).flex().items_center().justify_center()
    }
}

/// The beginning of a card: what it is about, and one or two sentences.
pub fn head(sign: &Sign, title: SharedString, body: SharedString, cx: &App) -> Div {
    let look = look(cx);
    div().flex().gap(u(14.0)).child(sign.draw(cx)).child(
        div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(u(16.5))
                    .line_height(u(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(look.strong)
                    .child(title),
            )
            .child(div().mt(u(3.0)).text_size(u(14.0)).line_height(u(20.0)).text_color(look.soft).child(body)),
    )
}

/// The end of a card: `costly` at the left, everything else at the right, the main one last.
pub fn foot(costly: Option<Button>, others: Vec<Button>) -> Div {
    div().w_full().flex().items_center().gap(u(8.0)).children(costly).child(div().flex_1()).children(others)
}

/// The ground of something that can be pressed.
fn ground(tint: Hsla, words: Hsla, rest: f32, cx: &App) -> ButtonCustomVariant {
    // It lets through what it lies on: a card, a page or a panel.
    let on = |share: f32| tint.opacity(share);
    ButtonCustomVariant::new(cx).color(on(rest)).hover(on(rest + 0.06)).active(on(rest + 0.11)).foreground(words)
}

pub fn button(id: impl Into<ElementId>, weight: Weight, label: impl Into<SharedString>, cx: &App) -> Button {
    let look = look(cx);
    let button = Button::new(id);
    let button = match weight {
        // It is seen that this is the one: it needs no line around it when the keys are there.
        Weight::Main => button.primary().focus_ring(false),
        // The keys begin at the main one, and come last to what costs something.
        Weight::Danger => button.custom(ground(look.red, look.red, 0.11, cx)).tab_index(2),
        Weight::Plain => button.custom(ground(look.ink, look.ink, 0.08, cx)).tab_index(1),
    };
    button
        .h(u(34.0))
        .px(u(15.0))
        .rounded(px(9.0 * cx.global::<Settings>().interface_zoom))
        .child(div().text_size(u(13.5)).font_weight(FontWeight::MEDIUM).child(label.into()))
}

/// A lower one, for what stands in a line: a notice, a strip, a row of the settings.
pub fn small(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    let zoom = cx.global::<Settings>().interface_zoom;
    button(id, Weight::Plain, label, cx).tab_index(0).h(u(29.0)).px(u(12.0)).rounded(px(8.0 * zoom))
}

/// One of several ways, with a line about what comes of it.
pub fn way(
    id: impl Into<ElementId>,
    weight: Weight,
    sign: IconName,
    (label, why): (&'static str, &'static str),
    low: bool,
    cx: &App,
) -> Button {
    let look = look(cx);
    let (tint, ground) = match weight {
        Weight::Main => (look.accent, ground(look.accent, look.ink, 0.15, cx)),
        Weight::Danger => (look.red, ground(look.ink, look.ink, 0.05, cx)),
        Weight::Plain => (look.soft, ground(look.ink, look.ink, 0.05, cx)),
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(u(14.0))
                .line_height(u(19.0))
                .font_weight(FontWeight::MEDIUM)
                .when(weight == Weight::Danger, |label| label.text_color(look.red))
                .child(label),
        )
        .child(div().truncate().text_size(u(12.5)).line_height(u(17.0)).text_color(look.soft).child(why));
    Button::new(id)
        .custom(ground)
        .tab_index(weight as isize)
        .when(weight == Weight::Main, |button| button.focus_ring(false))
        .w_full()
        .h(u(if low { 42.0 } else { 52.0 }))
        .px(u(14.0))
        .rounded(px(10.0 * cx.global::<Settings>().interface_zoom))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(u(13.0))
                .child(icon(sign, 17.0).flex_none().text_color(tint))
                .child(words),
        )
}

/// What kind of notice it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// It has worked.
    Done,
    /// Something to know.
    Note,
    /// Something has not worked.
    Failed,
}

/// A line in the corner, which goes by itself.
pub fn notice(tone: Tone, said: impl Into<SharedString>, cx: &App) -> Notification {
    titled_notice(tone, None, said, cx)
}

pub fn titled_notice(tone: Tone, title: Option<SharedString>, said: impl Into<SharedString>, cx: &App) -> Notification {
    let said = said.into();
    let line = look(cx).line;
    // Put together here: the kit's sign stands higher than the words as soon as there is a button beside them.
    let draw = move |_: &mut Notification, _: &mut Window, cx: &mut Context<Notification>| {
        let look = look(cx);
        let (sign, tint) = match tone {
            Tone::Done => (IconName::CircleCheck, look.accent),
            Tone::Note => (IconName::Info, look.soft),
            Tone::Failed => (IconName::TriangleAlert, look.yellow),
        };
        let sign = div().flex_none().h(u(20.0)).flex().items_center().child(icon(sign, 17.0).text_color(tint));
        let title =
            title.clone().map(|title| div().font_weight(FontWeight::SEMIBOLD).text_color(look.strong).child(title));
        let words = div().flex_1().min_w_0().children(title).child(said.clone());
        let row = div().flex().gap(u(12.0)).text_size(u(13.5)).line_height(u(20.0)).text_color(look.ink);
        row.child(sign).child(words).into_any_element()
    };
    Notification::new().content(draw).rounded(u(CARD)).border_color(line).py(u(12.0)).pl(u(15.0)).pr(u(14.0))
}

/// Puts it into the window.
pub fn say(tone: Tone, said: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    use gpui_kit::component::WindowExt as _;
    let notice = notice(tone, said, cx);
    window.push_notification(notice, cx);
}

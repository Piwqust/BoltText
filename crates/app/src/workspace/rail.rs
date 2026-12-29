//! The icons for the files, finding, the contents, the themes and the settings. They stand in the line at the bottom, or in a
//! strip at the left edge: beside the open panel, always, or only when the pointer goes to the edge.

use gpui_kit::{Action, assets::IconName, component::tooltip::Tooltip};

use super::*;
use crate::{
    commands,
    motion::{Touched as _, sign},
};

/// How much of the line at the bottom the icons take.
pub(super) const ACROSS: f32 = 5.0 * 28.0 + 6.0;

/// The state of a strip that comes and goes.
#[derive(Default)]
pub struct Coming {
    out: bool,
    /// The pointer is at the edge, or on the strip: the strip hides from the edge what is over it.
    over: [bool; 2],
    waiting: Option<Task<()>>,
}

impl Workspace {
    /// The pointer came to the edge, or left the strip.
    fn over_rail(&mut self, part: usize, over: bool, cx: &mut Context<Self>) {
        // Somebody who selects text as far as the edge does not want the icons, nor who walks through the menu there.
        let over = over && self.menu.is_none() && !self.editor().is_some_and(|e| e.read(cx).is_dragging());
        self.coming.over[part] = over;
        let over = self.coming.over.contains(&true);
        // Going past the edge is no wish, and slipping off the strip for a moment is no farewell.
        let wait = Duration::from_millis(if over { 60 } else { 320 });
        self.coming.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                let over = this.coming.over.contains(&true);
                if this.coming.out != over {
                    this.coming.out = over;
                    cx.notify();
                }
            });
        }));
    }

    /// What lies over the text at the left edge while there is no strip beside it.
    pub(super) fn coming_rail(
        &self,
        shown: Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        // A small mark tells where it is.
        let edge = div()
            .id("edge-of-window")
            .absolute()
            .left_0()
            .top(u(TITLE))
            .bottom(u(STATUS))
            .flex()
            .items_center()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.over_rail(0, *over, cx)));
        let part = motion::share("strip-there", self.coming.out, window, cx);
        if part == 0.0 {
            return edge
                .w(u(16.0))
                .child(div().ml(u(3.0)).w(u(3.0)).h(u(34.0)).rounded_full().bg(look.ink.opacity(0.14)))
                .into_any_element();
        }
        let strip = div()
            .id("strip-over-text")
            .occlude()
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.over_rail(1, *over, cx)))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .rounded(u(CARD))
            .shadow(look.shadow())
            .child(self.rail(false, shown, cx));
        let place = strip.ml(u(6.0 - (RAIL + 6.0) * (1.0 - part))).opacity(part);
        edge.pr(u(12.0)).child(place).into_any_element()
    }

    /// One of the icons. `size`: of the button and of the picture on it. `idle`: why it can do nothing, if it cannot.
    #[allow(clippy::too_many_arguments)]
    fn rail_button(
        &self,
        id: &'static str,
        name: IconName,
        title: &'static str,
        on: bool,
        idle: Option<&'static str>,
        size: (f32, f32),
        action: Box<dyn Action>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let look = look(cx).clone();
        let view = cx.entity().downgrade();
        let key = commands::by_action(&*action).map(|c| commands::shown_key(c, cx)).unwrap_or_default();
        let hint: SharedString = match idle {
            Some(why) => why.into(),
            None if key.is_empty() => title.into(),
            None => format!("{title}  {key}").into(),
        };
        let (side, picture) = size;
        let radius = side / 4.0;
        let lively = !on && idle.is_none();
        div()
            .id(id)
            .size(u(side))
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(radius))
            .when(on, |button| button.bg(look.accent.opacity(0.11)))
            .when(lively, |button| button.touched(&look, radius))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .when(idle.is_none(), |button| {
                button.on_click(move |_, window, cx| {
                    // The two sides of the panel open and close under the pointer; their keys only ever lead there.
                    let side = match id {
                        "rail-files" => sidebar::Side::Files,
                        "rail-search" => sidebar::Side::Search,
                        _ => return window.dispatch_action(action.boxed_clone(), cx),
                    };
                    let _ = view.update(cx, |this, cx| this.turn_side(side, window, cx));
                })
            })
            .when(!lively, |button| button.felt(id))
            .child(match (on, idle) {
                (true, _) => sign(name, picture, look.accent, look.accent),
                (_, Some(_)) => sign(name, picture, look.soft.opacity(0.4), look.soft.opacity(0.4)),
                _ => sign(name, picture, look.soft, look.ink),
            })
    }

    /// All of them one beside another in the line at the bottom. They stay where they are when the panel opens over them, so that
    /// a second click closes it again.
    pub(super) fn icons_at_the_bottom(&self, shown: Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let side = shown.sidebar.then(|| self.sidebar.read(cx).side);
        let headings = self.contents.read(cx).has_any(cx);
        let none = t("No headings in this text", "В этом тексте нет заголовков");
        let mut button = |id, name, title, on, idle, action| {
            self.rail_button(id, name, title, on, idle, (24.0, 15.0), action, cx).h(u(21.0))
        };
        let (files, search) = (side == Some(sidebar::Side::Files), side == Some(sidebar::Side::Search));
        let buttons = [
            button(
                "rail-files",
                IconName::Files,
                t("Files", "Файлы"),
                files,
                None,
                Box::new(ShowFiles) as Box<dyn Action>,
            ),
            button(
                "rail-search",
                IconName::Search,
                t("Search in folder", "Найти в папке"),
                search,
                None,
                Box::new(ShowSearch),
            ),
            // It keeps its place, or the others would jump from one tab to the next.
            button(
                "rail-contents",
                IconName::TableOfContents,
                t("Contents", "Оглавление"),
                shown.contents && headings,
                (!headings).then_some(none),
                Box::new(ToggleToc),
            ),
            button(
                "rail-theme",
                IconName::Palette,
                t("Theme", "Тема"),
                self.gallery.is_some(),
                None,
                Box::new(PickTheme),
            ),
            button("rail-settings", IconName::Settings, t("Settings", "Настройки"), false, None, Box::new(Preferences)),
        ];
        div().absolute().left_0().bottom_0().h(u(STATUS)).pl(u(8.0)).flex().items_center().gap(u(4.0)).children(buttons)
    }

    /// `under_title`: it goes all the way up, and the line of the title runs over it. Otherwise it is only as tall as its
    /// buttons.
    pub(super) fn rail(&self, under_title: bool, shown: Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let line = look(cx).line;
        let side = shown.sidebar.then(|| self.sidebar.read(cx).side);
        // Without headings there are no contents to show, and no button for them.
        let headings = self.contents.read(cx).has_any(cx);
        let mut button = |id, name, title, on, action: Box<dyn Action>| {
            self.rail_button(id, name, title, on, None, (32.0, 17.0), action, cx)
        };
        div()
            .w(u(if under_title { RAIL } else { RAIL - 2.0 }))
            .when(under_title, |strip| strip.h_full().pt(u(TITLE + 4.0)).pb(u(7.0)))
            .when(!under_title, |strip| strip.py(u(4.0)))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(u(3.0))
            .child(button(
                "rail-files",
                IconName::Files,
                t("Files", "Файлы"),
                side == Some(sidebar::Side::Files),
                Box::new(ShowFiles),
            ))
            .child(button(
                "rail-search",
                IconName::Search,
                t("Search in folder", "Найти в папке"),
                side == Some(sidebar::Side::Search),
                Box::new(ShowSearch),
            ))
            .child(match under_title {
                true => div().flex_1(),
                false => div().my(u(2.0)).w(u(18.0)).h(px(1.0)).bg(line),
            })
            // The two above are one choice: what the panel shows. This is a switch of its own.
            .children(headings.then(|| {
                button(
                    "rail-contents",
                    IconName::TableOfContents,
                    t("Contents", "Оглавление"),
                    shown.contents,
                    Box::new(ToggleToc),
                )
            }))
            .child(button("rail-theme", IconName::Palette, t("Theme", "Тема"), false, Box::new(PickTheme)))
            .child(button(
                "rail-settings",
                IconName::Settings,
                t("Settings", "Настройки"),
                false,
                Box::new(Preferences),
            ))
    }
}

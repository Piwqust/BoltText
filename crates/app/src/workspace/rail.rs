//! The strip at the left edge: files, finding, contents, and the settings at the bottom. It stands beside the open panel.
//! Without the panel it is out of the way and comes when the pointer goes to the edge.

use gpui_kit::{Action, assets::IconName, component::tooltip::Tooltip};

use super::*;
use crate::{commands, motion::Touched as _, ui::icon};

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
        // Somebody who selects text as far as the edge does not want the icons.
        let over = over && !self.editor().is_some_and(|e| e.read(cx).is_dragging());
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

    /// `under_title`: it goes all the way up, and the line of the title runs over it. Otherwise it is only as tall as its
    /// buttons.
    pub(super) fn rail(&self, under_title: bool, shown: Shown, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let side = shown.sidebar.then(|| self.sidebar.read(cx).side);
        // Without headings there are no contents to show, and no button for them.
        let headings = self.contents.read(cx).has_any(cx);
        let view = cx.entity().downgrade();
        let button = |id: &'static str, name: IconName, title: &'static str, on: bool, action: Box<dyn Action>| {
            let view = view.clone();
            let key = commands::by_action(&*action).map(|c| commands::shown_key(c, cx)).unwrap_or_default();
            let hint: SharedString = if key.is_empty() { title.into() } else { format!("{title}  {key}").into() };
            div()
                .id(id)
                .group(id)
                .size(u(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(8.0))
                .when(on, |button| button.bg(look.accent.opacity(0.11)))
                .when(!on, |button| button.touched(&look, 8.0))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .on_click(move |_, window, cx| {
                    // The two sides of the panel open and close under the pointer; their keys only ever lead there.
                    let side = match id {
                        "rail-files" => sidebar::Side::Files,
                        "rail-search" => sidebar::Side::Search,
                        _ => return window.dispatch_action(action.boxed_clone(), cx),
                    };
                    let _ = view.update(cx, |this, cx| this.turn_side(side, window, cx));
                })
                .child(
                    icon(name, 17.0)
                        .text_color(if on { look.accent } else { look.soft })
                        .when(!on, |icon| icon.group_hover(id, |icon| icon.text_color(look.ink))),
                )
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
                false => div().my(u(2.0)).w(u(18.0)).h(px(1.0)).bg(look.line),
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

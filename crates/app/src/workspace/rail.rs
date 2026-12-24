//! The strip at the left edge: the menu, files, finding, contents, and the settings at the bottom.

use gpui_kit::{Action, assets::IconName, component::tooltip::Tooltip};

use super::*;
use crate::{commands, ui::icon};

impl Workspace {
    pub(super) fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let settings = cx.global::<Settings>();
        let side = settings.sidebar.then(|| self.sidebar.read(cx).side);
        let toc = settings.toc && self.contents.read(cx).has_any(cx);
        let button = |id: &'static str, name: IconName, title: &'static str, on: bool, action: Box<dyn Action>| {
            let key = commands::by_action(&*action).map(|c| commands::shown_key(c, cx)).unwrap_or_default();
            let hint: SharedString = if key.is_empty() { title.into() } else { format!("{title}  {key}").into() };
            div()
                .id(id)
                .group(id)
                .size(u(34.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(u(8.0))
                .when(on, |button| button.bg(look.accent.opacity(0.11)))
                .when(!on, |button| button.hover(|button| button.bg(look.hover)))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                .child(
                    icon(name, 18.0)
                        .text_color(if on { look.accent } else { look.soft })
                        .when(!on, |icon| icon.group_hover(id, |icon| icon.text_color(look.ink))),
                )
        };
        div()
            .w(u(RAIL))
            .h_full()
            .flex_none()
            .pt(u(TITLE + 6.0))
            .pb(u(8.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(u(4.0))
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
                t("Find in folder", "Найти в папке"),
                side == Some(sidebar::Side::Search),
                Box::new(ShowSearch),
            ))
            .child(button(
                "rail-contents",
                IconName::TableOfContents,
                t("Contents", "Оглавление"),
                toc,
                Box::new(ToggleToc),
            ))
            .child(div().flex_1())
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

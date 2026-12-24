//! What the window shows when nothing is open.

use gpui_kit::{Action, FontWeight, assets::IconName};

use super::*;
use crate::ui::{file_icon, icon, place_of};

impl Workspace {
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let line = |id: &'static str, name: IconName, title: &'static str, action: Box<dyn Action>, cx: &App| {
            let key =
                crate::commands::by_action(&*action).map(|c| crate::commands::shown_key(c, cx)).unwrap_or_default();
            div()
                .id(id)
                .h(u(38.0))
                .px(u(10.0))
                .mx(u(-10.0))
                .flex()
                .items_center()
                .gap(u(12.0))
                .rounded(u(8.0))
                .hover(|line| line.bg(look.hover))
                .child(icon(name, 16.0).text_color(look.accent))
                .child(div().flex_1().child(title))
                .child(div().text_size(u(12.0)).text_color(look.soft).child(key))
        };
        let recent: Vec<PathBuf> = cx.global::<desk::Desk>().recent.iter().take(6).cloned().collect();
        div().size_full().flex().items_center().justify_center().child(
            div()
                .w(u(440.0))
                .flex()
                .flex_col()
                .text_size(u(14.0))
                .child(
                    div()
                        .font_family(theme::DISPLAY)
                        .text_size(u(34.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(look.strong)
                        .child("Letterpin"),
                )
                .child(
                    div()
                        .mb(u(26.0))
                        .text_color(look.soft)
                        .child(t("Any text, as it should look.", "Любой текст — таким, каким он должен быть.")),
                )
                .child(
                    line("new-document", IconName::FilePlus, t("New document", "Новый документ"), Box::new(New), cx)
                        .on_click(cx.listener(|this, _, window, cx| this.new_page(window, cx))),
                )
                .child(
                    line("open-file", IconName::FileText, t("Open file…", "Открыть файл…"), Box::new(Open), cx)
                        .on_click(cx.listener(|this, _, window, cx| this.choose_files(window, cx))),
                )
                .child(
                    line(
                        "open-folder",
                        IconName::FolderOpen,
                        t("Open folder…", "Открыть папку…"),
                        Box::new(OpenFolder),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.choose_folder(false, window, cx))),
                )
                .child(
                    line(
                        "all-commands",
                        IconName::Command,
                        t("All commands", "Все команды"),
                        Box::new(ShowCommands),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_palette(Mode::Commands, window, cx))),
                )
                .when(!recent.is_empty(), |page| {
                    page.child(
                        div()
                            .mt(u(24.0))
                            .mb(u(4.0))
                            .text_size(u(12.0))
                            .text_color(look.soft)
                            .child(t("Recent", "Недавние")),
                    )
                    .children(recent.into_iter().enumerate().map(|(n, path)| {
                        div()
                            .id(("recent", n))
                            .h(u(32.0))
                            .px(u(10.0))
                            .mx(u(-10.0))
                            .flex()
                            .items_center()
                            .gap(u(12.0))
                            .rounded(u(8.0))
                            .hover(|line| line.bg(look.hover))
                            .child(icon(file_icon(FileKind::of(&path)), 15.0).text_color(look.faint))
                            .child(div().flex_none().max_w(u(220.0)).truncate().child(name_of(&path)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(u(12.0))
                                    .text_color(look.soft)
                                    .child(place_of(&path)),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open(vec![Request::new(path.clone())], window, cx)
                            }))
                    }))
                }),
        )
    }
}

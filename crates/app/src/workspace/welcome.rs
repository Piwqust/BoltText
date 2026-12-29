//! What the window shows when nothing is open.

use gpui_kit::{Action, assets::IconName};

use super::*;
use crate::{
    motion::Touched as _,
    ui::{icon, place_of},
};

impl Workspace {
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        // One after another, from the top.
        let comes = |number: usize, line: gpui_kit::Stateful<gpui_kit::Div>| {
            motion::appear_next(("welcome", number), number, line)
        };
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
                .touched(&look, 8.0)
                .child(icon(name, 16.0).text_color(look.accent))
                .child(div().flex_1().child(title))
                .child(div().text_size(u(12.0)).text_color(look.soft).child(key))
        };
        let recent: Vec<PathBuf> = cx.global::<desk::Desk>().recent.iter().take(6).cloned().collect();
        let is_new = recent.is_empty();
        // In a low window the page is longer than the window.
        let page = div().id("welcome").size_full().overflow_y_scroll();
        page.child(
            div().min_h_full().px(u(24.0)).py(u(20.0)).flex().items_center().justify_center().child(
                div()
                    .w(u(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .text_size(u(14.0))
                    .child(crate::ui::name_coming("name-welcome", 52.0, look.dark))
                    .child(
                        div()
                            .mt(u(8.0))
                            .mb(u(26.0))
                            .text_color(look.soft)
                            .child(t("Any text, the way it should look.", "Любой текст, каким он должен быть.")),
                    )
                    .child(comes(
                        1,
                        line("new-document", IconName::FilePlus, t("New tab", "Новая вкладка"), Box::new(New), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.new_page(window, cx))),
                    ))
                    .child(comes(
                        2,
                        line("open-file", IconName::FileText, t("Open file…", "Открыть файл…"), Box::new(Open), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.choose_files(window, cx))),
                    ))
                    .child(comes(
                        3,
                        line(
                            "open-folder",
                            IconName::FolderOpen,
                            t("Open folder…", "Открыть папку…"),
                            Box::new(OpenFolder),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.choose_folder(false, window, cx))),
                    ))
                    .child(comes(
                        4,
                        line(
                            "all-commands",
                            IconName::ListFilter,
                            t("All commands", "Все команды"),
                            Box::new(ShowCommands),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.open_palette(Mode::Commands, window, cx))),
                    ))
                    .when(!recent.is_empty(), |page| {
                        page.child(motion::appear_next(
                            "recent-title",
                            5,
                            div()
                                .mt(u(24.0))
                                .mb(u(4.0))
                                .text_size(u(12.0))
                                .text_color(look.soft)
                                .child(t("Recent", "Недавние")),
                        ))
                        .children(recent.into_iter().enumerate().map(|(n, path)| {
                            let row = div()
                                .id(("recent", n))
                                .h(u(32.0))
                                .px(u(10.0))
                                .mx(u(-10.0))
                                .flex()
                                .items_center()
                                .gap(u(12.0))
                                .rounded(u(8.0))
                                .touched(&look, 8.0)
                                .child(match super::ask::is_folder(&path) {
                                    true => icon(IconName::Folder, 16.0).text_color(look.faint).into_any_element(),
                                    false => page_icon::of_file(&path, 16.0),
                                })
                                .child(div().flex_none().max_w(u(220.0)).truncate().child(name_of(&path)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        // The folder it lies in says more than the disk.
                                        .text_ellipsis_start()
                                        .text_size(u(12.0))
                                        .text_color(look.soft)
                                        .child(place_of(&path)),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open(vec![Request::new(path.clone())], window, cx)
                                }));
                            comes(6 + n, row)
                        }))
                    })
                    // Whoever has opened nothing yet may want to know how it is done.
                    .when(is_new, |page| {
                        page.child(comes(
                            5,
                            line(
                                "guide",
                                IconName::BookOpen,
                                t("How to use BoltText", "Как пользоваться BoltText"),
                                Box::new(ShowGuide),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_guide(guide::Guide::BoltText, window, cx);
                            })),
                        ))
                    }),
            ),
        )
    }
}

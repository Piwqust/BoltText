//! Our own words about Letterpin: two pages of help, opened as texts to read, and the card with the version.

use gpui_kit::{FontWeight, component::Sizable as _};
use letterpin_core::file::OpenedText;

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    Letterpin,
    Markdown,
}

impl Workspace {
    pub(super) fn open_guide(&mut self, guide: Guide, window: &mut Window, cx: &mut Context<Self>) {
        let (title, text) = match guide {
            Guide::Letterpin => (
                t("How to use Letterpin", "Как пользоваться Letterpin"),
                t(
                    include_str!("../../assets/guide/letterpin.en.md"),
                    include_str!("../../assets/guide/letterpin.ru.md"),
                ),
            ),
            Guide::Markdown => (
                t("Markdown in one page", "Markdown на одной странице"),
                t(include_str!("../../assets/guide/markdown.en.md"), include_str!("../../assets/guide/markdown.ru.md")),
            ),
        };
        if let Some(at) = self.tabs.iter().position(|t| t.guide == Some(title)) {
            return self.show(at, window, cx);
        }
        let text = crate::win::words::guide(&text.replace("\r\n", "\n"));
        let editor = cx.new(|cx| {
            let mut editor = Editor::with_text(OpenedText::of(&text), cx);
            editor.set_reading(true, cx);
            editor
        });
        let tab = Tab { guide: Some(title), ..self.new_tab(Page::Text(editor), window, cx) };
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, tab);
        self.show(at, window, cx);
    }

    pub(super) fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let look = look(cx).clone();
            let this = this.clone();
            dialog.w(px(380.0)).child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(u(6.0))
                    .pb(u(6.0))
                    .child(img(crate::ui::logo()).size(u(72.0)).mb(u(6.0)))
                    .child(
                        div()
                            .font_family(theme::DISPLAY)
                            .text_size(u(24.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(look.strong)
                            .child("Letterpin"),
                    )
                    .child(div().text_size(u(13.0)).text_color(look.soft).child(format!(
                        "{} {}",
                        t("Version", "Версия"),
                        env!("CARGO_PKG_VERSION")
                    )))
                    .child(div().pt(u(8.0)).text_center().text_size(u(13.0)).line_height(u(20.0)).child(t(
                        "An editor for Markdown and any other text. Written in Rust after the example of MarkText.",
                        "Редактор для Markdown и любого другого текста. Написан на Rust по образцу MarkText.",
                    )))
                    .child(
                        div().pt(u(10.0)).child(
                            Button::new("about-guide")
                                .outline()
                                .small()
                                .label(t("How to use Letterpin", "Как пользоваться Letterpin"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = this.update(cx, |this, cx| this.open_guide(Guide::Letterpin, window, cx));
                                }),
                        ),
                    ),
            )
        });
    }
}

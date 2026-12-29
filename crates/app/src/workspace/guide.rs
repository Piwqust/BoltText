//! Our own words about BoltText: two pages of help, opened as texts to read, and the card with the version.

use super::*;
use bolttext_core::file::OpenedText;

use crate::card::Weight;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    BoltText,
    Markdown,
    News,
}

impl Workspace {
    pub(super) fn open_guide(&mut self, guide: Guide, window: &mut Window, cx: &mut Context<Self>) {
        let (title, text) = match guide {
            Guide::BoltText => (
                t("How to use BoltText", "Как пользоваться BoltText"),
                t(include_str!("../../assets/guide/bolttext.en.md"), include_str!("../../assets/guide/bolttext.ru.md")),
            ),
            Guide::News => (
                t("What’s new", "Что нового"),
                t(include_str!("../../../../CHANGELOG.md"), include_str!("../../../../CHANGELOG.ru.md")),
            ),
            Guide::Markdown => (
                t("Markdown cheat sheet", "Шпаргалка по Markdown"),
                t(include_str!("../../assets/guide/markdown.en.md"), include_str!("../../assets/guide/markdown.ru.md")),
            ),
        };
        if let Some(at) = self.tabs.iter().position(|t| t.guide.as_deref() == Some(title)) {
            return self.show(at, window, cx);
        }
        let text = crate::win::words::guide(&text.replace("\r\n", "\n"));
        let editor = cx.new(|cx| {
            let mut editor = Editor::with_text(OpenedText::of(&text), cx);
            editor.set_reading(true, cx);
            editor
        });
        let tab = Tab { guide: Some(title.into()), ..self.new_tab(Page::Text(editor), window, cx) };
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, tab);
        self.show(at, window, cx);
    }

    pub fn show_news(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_guide(Guide::News, window, cx);
    }

    pub(super) fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        window.open_dialog(cx, move |shell, window, cx| {
            // A low window has no room for the icon, and the name says the same.
            let low = card::is_low(window, cx);
            let look = look(cx).clone();
            let leads_to = |id: &'static str, weight: Weight, label: &'static str, guide: Guide| {
                let this = this.clone();
                card::button(id, weight, label, cx).flex_1().on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let _ = this.update(cx, |this, cx| this.open_guide(guide, window, cx));
                })
            };
            let buttons = div()
                .mt(u(22.0))
                .w_full()
                .flex()
                .gap(u(8.0))
                .child(leads_to("about-news", Weight::Plain, t("What’s new", "Что нового"), Guide::News))
                .child(leads_to("about-guide", Weight::Plain, t("How to use it", "Как пользоваться"), Guide::BoltText));
            let version = format!("{} {}", t("Version", "Версия"), bolttext_update::VERSION);
            let about = t(
                "An editor for Markdown and any other text. Written in Rust, inspired by MarkText.",
                "Редактор для Markdown и любого другого текста. Написан на Rust по образцу MarkText.",
            );
            card::over_page(shell, 372.0, window, cx).child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(!low, |all| all.child(div().mt(u(10.0)).mb(u(10.0)).child(page_icon::of_program(84.0))))
                    .child(div().mt(u(6.0)).child(crate::ui::name_coming("name-about", 40.0, look.dark)))
                    .child(div().mt(u(10.0)).text_size(u(13.0)).text_color(look.soft).child(version))
                    .child(
                        div()
                            .mt(u(12.0))
                            .px(u(10.0))
                            .text_center()
                            .text_size(u(14.0))
                            .line_height(u(21.0))
                            .child(about),
                    )
                    .child(buttons),
            )
        });
    }
}

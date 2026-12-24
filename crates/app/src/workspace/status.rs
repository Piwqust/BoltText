//! The line at the bottom: where the caret is, how much is written, how the file is written.

use gpui_kit::component::Sizable as _;

use super::*;

impl Workspace {
    pub(super) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let bar = div()
            .h(u(30.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(u(10.0))
            .text_size(u(12.0))
            .text_color(look.soft);
        let word = |text: String| div().px(u(8.0)).flex_none().child(text);
        if let Some(name) = &self.opening {
            return bar.child(word(format!("{} {name}…", t("Opening", "Открываю"))));
        }
        match self.active_tab().map(|t| &t.page) {
            Some(Page::Text(editor)) => {
                let editor = editor.read(cx);
                let (line, column) = editor.position();
                let stats = editor.stats();
                let mut left =
                    vec![format!("{} {}, {} {column}", t("Ln", "Стр"), i18n::grouped(line), t("Col", "кол"))];
                let words = i18n::count(stats.words, ["word", "words"], ["слово", "слова", "слов"]);
                if editor.has_selection() {
                    let letters = i18n::count(stats.letters, ["character", "characters"], ["знак", "знака", "знаков"]);
                    left.push(format!("{}: {words}, {letters}", t("Selected", "Выделено")));
                } else {
                    left.push(words);
                    if editor.is_markdown() && stats.words > 200 {
                        left.push(format!("{} {}", stats.minutes(), t("min to read", "мин чтения")));
                    } else if !editor.is_markdown() {
                        left.push(i18n::count(
                            editor.rope().len_lines(ropey::LineType::LF),
                            ["line", "lines"],
                            ["строка", "строки", "строк"],
                        ));
                    }
                }
                if editor.file.readonly {
                    left.push(t("read-only", "только чтение").into());
                }
                let (charset, ending, language) =
                    (editor.file.charset, editor.file.ending, crate::ui::name_of_language(editor.language()));
                let mode = editor.is_markdown().then(|| {
                    if editor.is_live() {
                        t("Finished", "Готовый вид")
                    } else {
                        t("Source", "Исходник")
                    }
                });
                let charset = if charset.bom && charset.is_utf8() { "UTF-8 BOM" } else { charset.name() };
                let item = |id: &'static str, label: &'static str, tooltip: &'static str| {
                    Button::new(id).ghost().xsmall().label(label).tooltip(tooltip).text_color(look.soft)
                };
                bar.child(div().flex().children(left.into_iter().map(word))).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(u(2.0))
                        .children(mode.map(|mode| {
                            item(
                                "mode",
                                mode,
                                t(
                                    "Switch between the finished text and its source",
                                    "Переключить готовый вид и исходник",
                                ),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_live(cx)))
                        }))
                        .child(item("charset", charset, t("Encoding", "Кодировка")).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.open_palette(Mode::Charsets, window, cx);
                            },
                        )))
                        .child(
                            item(
                                "ending",
                                ending.name(),
                                t("Line ends: switch between LF and CRLF", "Концы строк: переключить LF и CRLF"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let Some(editor) = this.editor().cloned() else { return };
                                let next = if editor.read(cx).file.ending == LineEnding::Lf {
                                    LineEnding::CrLf
                                } else {
                                    LineEnding::Lf
                                };
                                editor.update(cx, |editor, cx| editor.set_written(None, Some(next), cx));
                            })),
                        )
                        .child(item("language", language, t("Language of the text", "Язык текста")).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.open_palette(Mode::Languages, window, cx);
                            }),
                        )),
                )
            }
            Some(Page::Bytes(view)) => {
                let size = i18n::count(view.read(cx).len() as usize, ["byte", "bytes"], ["байт", "байта", "байт"]);
                bar.child(
                    div()
                        .flex()
                        .child(word(t("This is no text: shown byte by byte", "Это не текст: показаны байты").into()))
                        .child(word(size)),
                )
                .child(
                    Button::new("as-text")
                        .ghost()
                        .xsmall()
                        .label(t("Open as text anyway", "Всё равно открыть как текст"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_as_text(window, cx))),
                )
            }
            _ => bar,
        }
    }
}

//! The quiet line under the text: where the caret is and how the file is written. MarkText has none; here one opens any
//! file, so its encoding and its language are worth a glance.

use gpui_kit::component::Sizable as _;

use super::*;

impl Workspace {
    pub(super) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let bar = div()
            .h(u(27.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .px(u(8.0))
            .text_size(u(11.5))
            .text_color(look.soft);
        let word = |text: String| div().px(u(8.0)).flex_none().child(text);
        if let Some(name) = &self.opening {
            return bar.child(word(format!("{} {name}…", t("Opening", "Открываю"))));
        }
        match self.active_tab().map(|t| &t.page) {
            Some(Page::Text(editor)) => {
                let editor = editor.read(cx);
                let (line, column) = editor.position();
                let mut left =
                    vec![format!("{} {}, {} {column}", t("Ln", "Стр"), i18n::grouped(line), t("Col", "кол"))];
                if editor.has_selection() {
                    let letters = editor.stats().letters;
                    let letters = i18n::count(letters, ["character", "characters"], ["знак", "знака", "знаков"]);
                    left.push(format!("{} {letters}", t("Selected", "Выделено")));
                }
                if editor.reading {
                    left.push(t("Reading mode", "Режим чтения").into());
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
            Some(Page::Picture(view)) => {
                let size = view.read(cx).size().map(|(w, h)| format!("{w:.0} × {h:.0}"));
                bar.child(word(size.unwrap_or_default()))
            }
            _ => bar,
        }
    }
}

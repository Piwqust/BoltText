//! JSON laid out for reading. One value is laid out where it stands, in one step that can be taken back. A file with one
//! value in every line, a log for instance, would be no such file any more: it comes in a tab beside it.

use bolttext_core::{file::OpenedText, json, syntax::Language};

use super::*;

/// Files with a value in every line.
fn has_many(path: Option<&Path>) -> bool {
    let ending = path.and_then(Path::extension).map(|e| e.to_string_lossy().to_lowercase());
    matches!(ending.as_deref(), Some("jsonl" | "ndjson" | "geojsonl"))
}

impl Workspace {
    /// `apart`: every value over several lines; otherwise each in one.
    pub(super) fn tidy_json(&mut self, apart: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let (rope, range, path, version, caret) = {
            let editor = editor.read(cx);
            if editor.is_filling() {
                return self.say(
                    Tone::Note,
                    t("The file is still being read.", "Файл ещё читается с диска."),
                    window,
                    cx,
                );
            }
            let range = if editor.has_selection() { editor.selected() } else { 0..editor.rope().len() };
            (editor.rope().clone(), range, editor.file.path.clone(), editor.version(), editor.caret())
        };
        let whole = range.len() == rope.len();
        let beside = whole && apart && has_many(path.as_deref());
        let indent = if cx.global::<Settings>().real_tabs { "\t" } else { "  " };
        let start = range.start;
        // Many megabytes take a moment.
        let work = cx.background_spawn(async move {
            let text = rope.slice(range.clone()).to_string();
            let write = |text: &str| if apart { json::lay_out(text, indent) } else { json::in_one_line(text) };
            // The caret stays at the same letter: only blanks come and go.
            let before = caret.clamp(range.start, range.end) - range.start;
            let letters = text[..before].bytes().filter(|b| !b.is_ascii_whitespace()).count();
            write(&text).map(|new| {
                let at = new.bytes().enumerate().filter(|(_, b)| !b.is_ascii_whitespace()).map(|(at, _)| at);
                let at = at.clone().nth(letters).unwrap_or(new.len());
                // The end of the file stays as it was.
                let new = if whole && text.ends_with('\n') { new + "\n" } else { new };
                (range, new, at)
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = work.await;
            let _ = this.update_in(cx, |this, window, cx| match done {
                Ok((_, text, at)) if beside => {
                    let name = path.as_deref().map(name_of).unwrap_or_default();
                    this.show_apart(format!("{name} {}", t("line by line", "по строкам")), &text, at, window, cx);
                }
                Ok((range, text, at)) if editor.read(cx).version() == version => {
                    editor.update(cx, |editor, cx| editor.put_instead(range, &text, at, cx));
                }
                // Somebody has gone on writing.
                Ok(_) => {}
                Err(json::Wrong(at)) => {
                    editor.update(cx, |editor, cx| editor.go_to_place(start + at, cx));
                    let line = i18n::grouped(editor.read(cx).position().0);
                    let said = match i18n::is_russian() {
                        true => format!("Это не совсем JSON: ошибка в строке {line}, курсор стоит на ней"),
                        false => format!("This isn’t quite JSON: the cursor is at the mistake, in line {line}"),
                    };
                    this.say(Tone::Failed, said, window, cx);
                }
            });
        })
        .detach();
    }

    /// A text of our own making in a tab of its own. Nobody is asked about it when it is closed, until somebody writes in it.
    fn show_apart(&mut self, title: String, text: &str, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let title = SharedString::from(title);
        if let Some(old) = self.tabs.iter().position(|tab| tab.guide.as_ref() == Some(&title)) {
            self.close_now(old, window, cx);
        }
        let editor = cx.new(|cx| {
            let mut editor = Editor::with_text(OpenedText::of(text), cx);
            if let Some(json) = Language::all().into_iter().find(|l| l.name() == "JSON") {
                editor.set_language(json, cx);
            }
            editor.go_to_place(at, cx);
            editor
        });
        let tab = Tab { guide: Some(title), ..self.new_tab(Page::Text(editor), window, cx) };
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, tab);
        self.show(at, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use crate::tests::open;

    #[gpui_kit::test]
    async fn json_is_laid_out_where_it_stands(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        std::fs::write(&file, "{\"a\":1.0,\"b\":[2]}\n").unwrap();
        let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
        desk.with(|this, window, cx| this.tidy_json(true, window, cx));
        desk.settle();
        desk.settle();
        assert_eq!(desk.text(), "|{\n  \"a\": 1.0,\n  \"b\": [\n    2\n  ]\n}\n");
        desk.press("ctrl-z");
        assert_eq!(desk.text(), "|{\"a\":1.0,\"b\":[2]}\n");
        // What is wrong is shown, and nothing changes.
        desk.press("ctrl-home right right right right").write("x");
        desk.with(|this, window, cx| this.tidy_json(true, window, cx));
        desk.settle();
        desk.settle();
        assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "{\"a\"x:1.0,\"b\":[2]}\n");
    }

    #[gpui_kit::test]
    async fn a_log_of_json_is_laid_out_beside_itself(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jsonl");
        std::fs::write(&file, "{\"a\":1}\n{\"b\":2}\n").unwrap();
        let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
        desk.press("ctrl-end up");
        for _ in 0..2 {
            desk.with(|this, window, cx| this.tidy_json(true, window, cx));
            desk.settle();
            desk.settle();
            assert_eq!(desk.text(), "{\n  \"a\": 1\n}\n|{\n  \"b\": 2\n}\n", "at the same record");
            assert_eq!(desk.with(|this, _, _| this.tab_count()), 2);
            // It is only for looking: nobody has to be asked.
            assert!(!desk.with(|this, _, cx| this.has_unsaved(cx)));
            desk.press("ctrl-shift-tab");
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":1}\n{\"b\":2}\n");
    }
}

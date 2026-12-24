//! The text in other forms: HTML, PDF, paper, and whatever Pandoc knows.

use super::*;

impl Workspace {
    fn page_of(&self, cx: &App) -> Option<(SharedString, String)> {
        let editor = self.editor()?.read(cx);
        let title = self.active_tab()?.title(cx);
        let text = editor.rope().to_string();
        let page = if editor.is_markdown() {
            html::page(&title, &text)
        } else {
            html::code_page(&title, editor.language(), &text)
        };
        Some((title, page))
    }

    pub(super) fn export_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((title, page)) = self.page_of(cx) else { return };
        let old = self.active_tab().and_then(|t| t.path(cx));
        let folder = old.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
        let name =
            old.as_deref().and_then(Path::file_stem).map_or(title.to_string(), |s| s.to_string_lossy().into_owned());
        let answer = cx.prompt_for_new_path(&folder, Some(&format!("{name}.html")));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = answer.await else { return };
            let _ = this.update_in(cx, |this, window, cx| match file::write_whole(&path, page.as_bytes()) {
                Ok(()) => cx.open_with_system(&path),
                Err(error) => this.say(format!("{}: {error}", t("Couldn’t save", "Не удалось сохранить")), window, cx),
            });
        })
        .detach();
    }

    pub(super) fn copy_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, page)) = self.page_of(cx) {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(page));
            self.say(t("HTML is on the clipboard", "HTML в буфере обмена"), window, cx);
        }
    }

    pub(super) fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.not_yet(window, cx);
    }

    pub(super) fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.not_yet(window, cx);
    }

    pub(super) fn export_other(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.not_yet(window, cx);
    }

    pub(super) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.not_yet(window, cx);
    }
}

//! The text in other forms: HTML, PDF, paper, and whatever Pandoc knows.

mod choices;
mod dialog;
mod make;
mod pandoc;

use gpui_kit::ClipboardItem;

use gpui_kit::assets::IconName;

use self::{dialog::Dialog, make::Text};
use super::*;
use crate::{
    editor::clipboard::{alert_names, marks},
    win,
};

/// What a text becomes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Html,
    Pdf,
    Print,
    /// A format of Pandoc.
    Other,
}

impl Workspace {
    pub(super) fn export_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export(What::Html, window, cx);
    }

    pub(super) fn export_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export(What::Pdf, window, cx);
    }

    pub(super) fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export(What::Print, window, cx);
    }

    pub(super) fn export_other(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export(What::Other, window, cx);
    }

    /// The text that is open, as it stands now.
    fn outgoing(&self, cx: &App) -> Option<Text> {
        let tab = self.active_tab()?;
        let (title, editor) = (tab.title(cx), self.editor()?.read(cx));
        let settings = cx.global::<Settings>();
        let path = editor.file.path.clone();
        let stem = path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned());
        Some(Text {
            title: stem.unwrap_or_else(|| title.to_string()),
            text: editor.rope().to_string(),
            path,
            language: (!editor.is_markdown()).then(|| editor.language()),
            marks: marks(settings),
            alerts: alert_names(),
            css: own_css(&settings.export_css),
        })
    }

    fn export(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_filling(cx) {
            // The first pages would pass for the whole.
            return self.say(Tone::Note, t("The file is still being read.", "Файл ещё читается с диска."), window, cx);
        }
        let Some(text) = self.outgoing(cx) else {
            return self.say(Tone::Note, t("Open a text first", "Сначала откройте текст"), window, cx);
        };
        let pandoc = match what {
            What::Other => match pandoc::find(&cx.global::<Settings>().pandoc) {
                Some(found) => Some(found),
                None => return self.pandoc_is_missing(window, cx),
            },
            _ => None,
        };
        let (folder, workspace) = (cx.global::<desk::Desk>().folder().to_path_buf(), cx.entity().downgrade());
        let dialog = cx.new(|cx| Dialog::new(what, text, pandoc, folder, workspace, window, cx));
        dialog::show(dialog, window, cx);
    }

    fn pandoc_is_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = t("Pandoc is needed", "Нужен Pandoc").to_string();
        let copy: Act = Rc::new(|this, window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(pandoc::HOME.into()));
            this.say(Tone::Done, t("The address is copied", "Адрес скопирован"), window, cx);
        });
        let body = format!("{}\n\n{}", pandoc::missing(), pandoc::HOME);
        let answers = vec![Answer::main(t("Copy the address", "Скопировать адрес"), copy)];
        self.ask(Sign::Icon(IconName::FileOutput), title, body, answers, window, cx);
    }

    /// Says where the file is that has just been made.
    fn exported(&mut self, path: PathBuf, warning: String, window: &mut Window, cx: &mut Context<Self>) {
        let mut said = format!("{}: {}", t("Done", "Готово"), name_of(&path));
        if !warning.is_empty() {
            said = format!("{said}\n{warning}");
        }
        let tone = if warning.is_empty() { Tone::Done } else { Tone::Note };
        let notice = card::notice(tone, said, cx).action(move |_, _, cx| {
            let path = path.clone();
            card::small("show", t("Show in folder", "Показать в папке"), cx).on_click(cx.listener(
                move |notice, _, window, cx| {
                    cx.reveal_path(&path);
                    notice.dismiss(window, cx);
                },
            ))
        });
        window.push_notification(notice.autohide(true), cx);
    }

    // ---- the other way round -------------------------------------------------------------------

    pub(super) fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t("Import", "Импортировать").into()),
        };
        let answer = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = answer.await else { return };
            for path in paths {
                let _ = this.update_in(cx, |this, window, cx| this.import_file(path, window, cx));
            }
        })
        .detach();
    }

    /// Whether a file is no text itself, but Pandoc finds one in it. LaTeX and the like are texts and are opened.
    pub(super) fn is_only_imported(path: &Path) -> bool {
        matches!(pandoc::reads(path), Some("docx" | "odt" | "epub"))
    }

    /// Reads a file of another kind into a new tab as Markdown. The file itself is left alone.
    pub fn import_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let found = pandoc::find(&cx.global::<Settings>().pandoc);
        if found.is_none() && pandoc::reads(&path).is_some_and(|format| format != "html") {
            return self.pandoc_is_missing(window, cx);
        }
        // Two reports may have one name. The images of the first one stay what they are.
        let media = bolttext_core::folder::free(&cx.global::<desk::Desk>().folder().join("imported"), &name_of(&path));
        self.opening = Some(name_of(&path));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let name = name_of(&path);
            let read = cx.background_spawn(async move { pandoc::read(found.as_deref(), &path, &media) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opening = None;
                match read {
                    Ok(text) => {
                        this.new_page(window, cx);
                        if let Some(editor) = this.editor() {
                            editor.clone().update(cx, |editor, cx| editor.take_draft(&text, cx));
                        }
                    }
                    Err(why) => this.say(Tone::Failed, format!("{name}: {why}"), window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// The style in the settings: the style itself, or the path of a file with it.
fn own_css(css: &str) -> String {
    let line = css.trim().trim_matches('"');
    if !line.contains(['\n', '{']) && line.to_lowercase().ends_with(".css") {
        return std::fs::read_to_string(line).unwrap_or_default();
    }
    css.to_string()
}

/// Gives a page to the browser of the person. BoltText itself may be what opens `.html` files, so the browser is asked
/// by name. In checks nobody is to see anything: then it is only told where the page lies.
fn open_in_browser(page: &Path) -> Result<(), String> {
    if win::is_hidden() {
        println!("page for the printer: {}", page.display());
        return Ok(());
    }
    let missing = || t("There is no browser to print with", "Нет браузера, через который печатать").to_string();
    let browser = win::run::browser().ok_or_else(missing)?;
    browser.open(&html::file_address(page)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_style_may_lie_in_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("мой.css");
        std::fs::write(&file, "p { color: red }").unwrap();
        assert_eq!(own_css(&file.display().to_string()), "p { color: red }");
        assert_eq!(own_css("a { b: c }"), "a { b: c }");
        assert_eq!(own_css("nowhere.css"), "");
    }
}

//! The whole window as a person uses it: real keys go into a window that is drawn nowhere.

use std::path::Path;

use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, test::TestWindowExt as _};

use crate::{
    desk::{self, Order},
    editor::{self, Editor},
    settings::{Session, Settings},
    theme,
    workspace::{self, Request, Workspace},
};

pub(crate) struct Desk<'a> {
    pub(crate) window: AnyWindowHandle,
    workspace: Entity<Workspace>,
    pub(crate) cx: &'a mut TestAppContext,
}

/// A window with its settings and drafts in `data`, as it opens after the last time.
pub(crate) async fn open<'a>(data: &Path, files: &[&Path], cx: &'a mut TestAppContext) -> Desk<'a> {
    open_and(false, data, files, cx).await
}

/// `failing`: it looks to the next start as if this one had ended at once.
async fn open_and<'a>(failing: bool, data: &Path, files: &[&Path], cx: &'a mut TestAppContext) -> Desk<'a> {
    // Files are read and written on other threads.
    cx.executor().allow_parking();
    let folder = data.to_path_buf();
    cx.update(|cx| {
        if cx.has_global::<desk::Desk>() {
            // The one of the last time is gone, and its folder is free.
            cx.remove_global::<desk::Desk>();
        }
        cx.set_global(Settings::load(&folder));
        theme::init(cx);
        theme::apply(cx);
        editor::keys::bind(cx);
        workspace::bind(cx);
        crate::commands::bind(crate::commands::Keys::default(), cx);
        cx.set_global(desk::Desk::new(desk::Hold::take(&folder).expect("nobody else has it")));
        if !failing {
            desk::ends(cx);
        }
    });
    let order = Order { files: files.iter().map(|f| Request::new(f.to_path_buf())).collect(), ..Order::default() };
    let mut later = cx.to_async();
    let (window, workspace, _) = desk::begin(order, None, &mut later).await.expect("a window");
    let mut desk = Desk { window, workspace, cx };
    desk.settle();
    desk
}

/// The tests speak of keys as they are on Windows.
pub(crate) fn here(key: &str) -> String {
    if cfg!(target_os = "macos") { crate::commands::same_on_mac(key) } else { key.to_string() }
}

impl Desk<'_> {
    pub(crate) fn with<R>(
        &mut self,
        act: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>) -> R,
    ) -> R {
        let workspace = self.workspace.clone();
        self.cx
            .update_window(self.window, |_, window, cx| workspace.update(cx, |this, cx| act(this, window, cx)))
            .expect("the window")
    }

    pub(crate) fn settle(&mut self) {
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, window, cx| window.render_frame(cx)).expect("the window");
        self.cx.run_until_parked();
    }

    /// Gives an answer to the question that is asked.
    pub(crate) fn answer(&mut self, label: &str) {
        self.with(|workspace, window, cx| workspace.answer(label, window, cx));
        self.settle();
        self.settle();
    }

    pub(crate) fn new_page(&mut self, text: &str) -> &mut Self {
        self.with(|workspace, window, cx| workspace.new_page(window, cx));
        self.settle();
        self.edit(|editor, cx| editor.take_draft(text, cx));
        self.press("ctrl-end")
    }

    /// Keys one after another.
    pub(crate) fn press(&mut self, keys: &str) -> &mut Self {
        for key in keys.split(' ') {
            self.cx.update_window(self.window, |_, window, cx| window.press(&here(key), cx)).expect("the window");
            self.cx.run_until_parked();
        }
        self
    }

    fn dispatch(&mut self, action: impl gpui_kit::Action) {
        let action = Box::new(action);
        self.cx.update_window(self.window, |_, window, cx| window.dispatch_action(action, cx)).expect("the window");
        self.cx.run_until_parked();
    }

    pub(crate) fn write(&mut self, text: &str) -> &mut Self {
        self.cx.update_window(self.window, |_, window, cx| window.input(text, cx)).expect("the window");
        self.cx.run_until_parked();
        self
    }

    pub(crate) fn editor(&mut self) -> Entity<Editor> {
        self.with(|workspace, _, _| workspace.editor().cloned()).expect("a text")
    }

    pub(crate) fn edit<R>(&mut self, act: impl FnOnce(&mut Editor, &mut gpui_kit::Context<Editor>) -> R) -> R {
        let editor = self.editor();
        let done = self.cx.update(|cx| editor.update(cx, act));
        self.settle();
        done
    }

    /// The text with "|" where the caret is.
    pub(crate) fn text(&mut self) -> String {
        self.edit(|editor, _| {
            let mut text = editor.rope().to_string();
            text.insert(editor.caret(), '|');
            text
        })
    }

    fn close(&mut self) {
        assert!(self.with(|workspace, _, cx| workspace.finish(cx)), "everything is written down");
    }

    fn look_at_disk(&mut self) {
        self.with(|workspace, window, cx| workspace.look_at_disk(window, cx));
        self.settle();
    }

    /// Opens files as a second BoltText does that was started for them.
    fn bring(&mut self, files: &[&Path]) {
        let requests = files.iter().map(|f| Request { create: true, ..Request::new(f.to_path_buf()) }).collect();
        self.with(|workspace, window, cx| workspace.open(requests, window, cx));
        self.settle();
    }

    /// Another window comes, and what is done from now on is done in it. The one before is given back.
    async fn second_window(&mut self) -> (AnyWindowHandle, Entity<Workspace>) {
        let mut later = self.cx.to_async();
        let second = desk::open_window(Default::default(), Vec::new(), true, &mut later).await.expect("a window");
        (std::mem::replace(&mut self.window, second.0), std::mem::replace(&mut self.workspace, second.1))
    }

    /// Closes this window as its cross does, and goes on in the other one.
    fn close_for(&mut self, (window, workspace): (AnyWindowHandle, Entity<Workspace>)) {
        self.cx
            .update_window(self.window, |_, window, cx| assert!(desk::closing(window.window_handle(), window, cx)))
            .unwrap();
        (self.window, self.workspace) = (window, workspace);
        self.settle();
    }
}

/// The texts of all drafts.
fn drafts(data: &Path) -> Vec<String> {
    let files = std::fs::read_dir(data.join("drafts")).into_iter().flatten().flatten();
    let mut texts: Vec<_> = files.map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    texts.sort();
    texts
}

macro_rules! check {
    ($desk:expr, $before:expr, $keys:expr, $after:expr) => {{
        $desk.new_page($before).press($keys);
        assert_eq!($desk.text(), $after, "{:?} and then {}", $before, $keys);
    }};
}

#[gpui_kit::test]
async fn lists_go_on_by_themselves(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("- раз").press("enter").write("два");
    assert_eq!(desk.text(), "- раз\n- два|");
    // Enter on an empty item ends the list.
    desk.press("enter enter").write("дальше");
    assert_eq!(desk.text(), "- раз\n- два\n\nдальше|");
    check!(desk, "9. a", "enter", "9. a\n10. |");
    check!(desk, "- [x] a", "enter", "- [x] a\n- [ ] |");
    check!(desk, "> a", "enter", "> a\n>\n> |");
    check!(desk, "- a\n- b", "tab", "- a\n  - b|");
    check!(desk, "- a\n  - b", "shift-tab", "- a\n- b|");
}

#[gpui_kit::test]
async fn a_window_at_rest_draws_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (file, other) = (dir.path().join("a.md"), dir.path().join("b.md"));
    std::fs::write(&file, "# A\n\n## B\n\n- [ ] c\n\n## D\n").unwrap();
    std::fs::write(&other, "текст").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&other, &file], cx).await;
    desk.cx.update(|cx| crate::settings::change(cx, |s| (s.sidebar, s.toc) = (true, true)));
    desk.settle();
    // Something of everything that moves.
    desk.press("ctrl-f").write("B").press("escape ctrl-shift-p escape ctrl-end");
    let window = desk.window;
    let mut frame = |later: u64| {
        desk.cx.executor().advance_clock(std::time::Duration::from_millis(later));
        desk.cx.run_until_parked();
        desk.cx
            .update_window(window, |_, window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
                window.simulate_next_frame(cx)
            })
            .expect("the window")
    };
    assert!(frame(5) > 0, "something is on its way");
    // The clock of the program and that of the wall both have to pass.
    std::thread::sleep(std::time::Duration::from_millis(300));
    (0..10).for_each(|_| assert!(frame(50) < 100));
    std::thread::sleep(std::time::Duration::from_millis(300));
    (0..4).for_each(|_| assert!(frame(50) < 100));
    assert_eq!(frame(50), 0, "nobody asks for another picture");
}

#[gpui_kit::test]
async fn letters_are_dressed_and_undressed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    check!(desk, "слово", "ctrl-b", "**слово|**");
    check!(desk, "слово", "ctrl-b ctrl-b", "слово|");
    check!(desk, "слово", "ctrl-alt-1", "# слово|");
    check!(desk, "# слово", "ctrl-alt-1", "слово|");
    check!(desk, "слово", "ctrl-shift-8", "- слово|");
    desk.new_page("").write("(a)");
    assert_eq!(desk.text(), "(a)|", "the bracket that came by itself is typed over");
    desk.new_page("").write("(").press("backspace");
    assert_eq!(desk.text(), "|");
}

#[gpui_kit::test]
async fn everything_can_be_taken_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("начало").write(" и ещё").press("enter").write("конец");
    assert_eq!(desk.text(), "начало и ещё\n\nконец|");
    // Word after word.
    desk.press("ctrl-z ctrl-z ctrl-z");
    assert_eq!(desk.text(), "начало и |");
    desk.press("ctrl-z ctrl-z");
    assert_eq!(desk.text(), "начало|");
    desk.press("ctrl-y ctrl-y ctrl-y ctrl-y ctrl-y");
    assert_eq!(desk.text(), "начало и ещё\n\nконец|");
}

#[gpui_kit::test]
async fn tab_goes_through_a_table(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("| a | b |\n| - | - |\n| c | d |").press("ctrl-home tab").write("1");
    let text = desk.text();
    assert!(text.lines().next().unwrap().contains("1|") && text.lines().count() == 3, "{text}");
    // From the last cell on there is a new row.
    desk.press("ctrl-end tab").write("новая");
    assert_eq!(desk.text().lines().count(), 4);
}

#[gpui_kit::test]
async fn an_old_file_is_saved_as_it_was_written(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("письмо.txt");
    let old: &[u8] = b"\xC7\xE4\xF0\xE0\xE2\xF1\xF2\xE2\xF3\xE9\xF2\xE5, \xFD\xF2\xEE \xF1\xF2\xE0\xF0\xEE\xE5 \xEF\xE8\xF1\xFC\xEC\xEE.\r\n\xC4\xEE \xF1\xE2\xE8\xE4\xE0\xED\xE8\xFF.\r\n";
    std::fs::write(&file, old).unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    assert_eq!(desk.text(), "|Здравствуйте, это старое письмо.\nДо свидания.\n");
    desk.press("ctrl-end").write("Я").press("ctrl-s");
    desk.settle();
    assert_eq!(std::fs::read(&file).unwrap(), [old, b"\xDF"].concat());
    assert!(!desk.edit(|editor, _| editor.is_changed()));
}

#[gpui_kit::test]
async fn nothing_is_lost_when_the_window_closes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file, other) = (dir.path().join("data"), dir.path().join("a.md"), dir.path().join("b.txt"));
    std::fs::write(&file, "# Файл").unwrap();
    std::fs::write(&other, "другой").unwrap();
    {
        let mut desk = open(&data, &[&file, &other], cx).await;
        desk.press("ctrl-end").write(" правка");
        desk.new_page("").write("без имени");
        desk.close();
    }
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "другой", "closing saves nothing into the file itself");
    // The window is closed again before everything is read: the drafts stay.
    let opening = open(&data, &[], cx).await;
    let mut desk = opening;
    assert_eq!(desk.text(), "без имени|");
    desk.press("ctrl-shift-tab");
    assert_eq!(desk.text(), "другой правка|");
    assert!(desk.edit(|editor, _| editor.is_changed()));
    desk.close();
    // A file that is asked for by name comes to the front with what was written in it.
    let mut desk = open(&data, &[&other], cx).await;
    assert_eq!(desk.text(), "другой правка|");
}

#[gpui_kit::test]
async fn drafts_are_written_while_one_types(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("").write("раз");
    let drafts = |desk: &mut Desk| {
        desk.cx.executor().advance_clock(std::time::Duration::from_secs(3));
        desk.settle();
        let files = std::fs::read_dir(dir.path().join("drafts")).unwrap().flatten();
        files.map(|f| std::fs::read_to_string(f.path()).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(drafts(&mut desk), ["раз"]);
    desk.write(" два");
    assert_eq!(drafts(&mut desk), ["раз два"], "only the last one stays");
    assert_eq!(Session::load(dir.path()).windows[0].files.len(), 1);
    desk.press("ctrl-a").press("backspace");
    assert!(drafts(&mut desk).is_empty(), "nothing is written, nothing is kept");
}

#[gpui_kit::test]
async fn a_window_closed_at_once_forgets_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let mut desk = open(&data, &[], cx).await;
    desk.new_page("").write("первый");
    desk.new_page("").write("второй");
    desk.close();
    let before = std::fs::read_dir(data.join("drafts")).unwrap().count();
    // Before anything has been read again.
    let mut session = Session::load(&data);
    assert_eq!((before, session.windows[0].files.len()), (2, 2));
    desk.with(|workspace, window, cx| {
        workspace.let_go(session.windows.remove(0), cx);
        workspace.restore(Vec::new(), window, cx);
        workspace.finish(cx);
    });
    assert_eq!(std::fs::read_dir(data.join("drafts")).unwrap().count(), 2);
    assert_eq!(Session::load(&data).windows[0].files.len(), 2);
}

#[gpui_kit::test]
async fn a_changed_tab_asks_before_it_closes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "было").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    desk.write("ста").press("ctrl-w");
    desk.settle();
    // Escape changes nothing.
    desk.press("escape");
    desk.settle();
    assert_eq!(desk.text(), "ста|было");
    // Enter saves and closes.
    desk.press("ctrl-w");
    desk.settle();
    desk.press("enter");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "стабыло");
    assert!(desk.with(|workspace, _, _| workspace.editor().is_none()));
}

#[gpui_kit::test]
async fn a_file_changed_by_others_is_read_again(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "раз\nдва\n").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    desk.press("ctrl-end");
    std::fs::write(&file, "ноль\nраз\nдва\n").unwrap();
    desk.with(|workspace, window, cx| workspace.look_at_disk(window, cx));
    desk.settle();
    assert_eq!(desk.text(), "ноль\nраз\nдва\n|");
    // With changes of one's own it is left alone.
    desk.write("моё");
    std::fs::write(&file, "чужое").unwrap();
    desk.with(|workspace, window, cx| workspace.look_at_disk(window, cx));
    desk.settle();
    assert_eq!(desk.text(), "ноль\nраз\nдва\nмоё|");
    assert!(desk.with(|workspace, _, _| workspace.has_strip()), "but it is said");
    // One that is gone is kept here as if it had never been saved.
    std::fs::remove_file(&file).unwrap();
    desk.with(|workspace, window, cx| workspace.look_at_disk(window, cx));
    desk.settle();
    assert!(desk.edit(|editor, _| editor.is_changed()));
    desk.press("ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "ноль\nраз\nдва\nмоё");
}

#[gpui_kit::test]
async fn a_file_that_is_only_read_follows_the_disk_too(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "раз\n").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    desk.edit(|editor, cx| editor.set_reading(true, cx));
    std::fs::write(&file, "раз\nдва\n").unwrap();
    desk.with(|workspace, window, cx| workspace.look_at_disk(window, cx));
    desk.settle();
    // With the old text on the screen the next saving would throw away what others wrote.
    assert_eq!(desk.text().replace('|', ""), "раз\nдва\n");
    assert!(desk.edit(|editor, _| editor.reading && !editor.is_changed()));
    // Nothing is taken back while one reads.
    desk.press("ctrl-z");
    assert_eq!(desk.text().replace('|', ""), "раз\nдва\n");
}

#[gpui_kit::test]
async fn an_address_over_words_makes_a_link_that_holds(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("1) да] нет");
    on_clipboard(&mut desk, "https://a.b/c)", None);
    desk.edit(|editor, cx| editor.choose("1) ".len(), "1) да]".len(), cx));
    desk.press("ctrl-v");
    assert_eq!(desk.text(), "1) [да\\]](https://a.b/c%29)| нет");
}

#[gpui_kit::test]
async fn line_ends_of_every_kind_are_pasted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    on_clipboard(&mut desk, "a\r\nb\rc\nd", None);
    check!(desk, "", "ctrl-shift-v", "a\nb\nc\nd|");
}

#[gpui_kit::test]
async fn all_places_are_replaced(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for count in [3, 3000] {
        desk.new_page(&"кот и кот, ".repeat(count));
        desk.edit(|editor, cx| {
            editor.find(bolttext_core::search::Query { text: "кот".into(), ..Default::default() }, cx);
            assert_eq!(editor.found().1, count * 2);
            editor.replace_found("пёсик", true, cx);
            assert_eq!(editor.rope().to_string(), "пёсик и пёсик, ".repeat(count));
            // Shorter than before: the caret must not stay behind the end.
            editor.find(bolttext_core::search::Query { text: "пёсик и пёсик, ".into(), ..Default::default() }, cx);
            editor.replace_found("", true, cx);
            assert_eq!((editor.rope().len(), editor.caret()), (0, 0));
        });
        desk.press("ctrl-z ctrl-z");
        assert_eq!(desk.text().replace('|', ""), "кот и кот, ".repeat(count));
    }
}

/// What another program has put on the clipboard: plain text and the same as HTML.
fn on_clipboard(desk: &mut Desk, text: &str, html: Option<&str>) {
    editor::clipboard::fake::HTML.set(html.map(String::from));
    desk.cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.into()));
}

#[gpui_kit::test]
async fn html_is_pasted_as_markdown(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let page = "<h2>Глава</h2><p>Текст с <b>жирным</b>.</p>";
    on_clipboard(&mut desk, "Глава\nТекст с жирным.", Some(page));
    check!(desk, "", "ctrl-v", "## Глава\n\nТекст с **жирным**.|");
    // A heading does not grow into the line it is pasted into.
    check!(desk, "до", "ctrl-v", "до\n\n## Глава\n\nТекст с **жирным**.|");
    check!(desk, "", "ctrl-shift-v", "Глава\nТекст с жирным.|");
    // Code takes it as it is, and so does a table.
    check!(desk, "```\n\n```", "up ctrl-v", "```\nГлава\nТекст с жирным.|\n```");
    // Colours out of a code editor are no formatting.
    let code = "<div style=\"font-family: Consolas, monospace; white-space: pre;\"><span>**x**</span></div>";
    on_clipboard(&mut desk, "**x**", Some(code));
    check!(desk, "", "ctrl-v", "**x**|");
    // Words join the line.
    on_clipboard(&mut desk, "b", Some("<i>b</i>"));
    check!(desk, "a ", "ctrl-v", "a *b*|");
}

#[gpui_kit::test]
async fn a_text_is_copied_with_its_looks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let clipboard = |desk: &mut Desk| desk.cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
    on_clipboard(&mut desk, "", None);
    desk.new_page("- [x] **раз**\n- два").press("ctrl-a ctrl-a ctrl-shift-c");
    assert_eq!(clipboard(&mut desk), "- [x] **раз**\n- два");
    let html = editor::clipboard::fake::taken().unwrap();
    assert!(html.contains("<li>☑ <strong>раз</strong></li>"), "{html}");
    // Our own comes back as it was, not by way of HTML.
    desk.press("backspace ctrl-v");
    assert_eq!(desk.text(), "- [x] **раз**\n- два|");
    desk.press("ctrl-a ctrl-a");
    desk.dispatch(editor::keys::CopyHtml);
    assert!(clipboard(&mut desk).starts_with("<ul>\n<li><input"), "{}", clipboard(&mut desk));
    // Without a selection it is the block.
    desk.new_page("раз\n\n**два**");
    desk.dispatch(editor::keys::CopyHtml);
    assert_eq!(clipboard(&mut desk), "<p><strong>два</strong></p>\n");
    desk.dispatch(editor::keys::CopyMarkdown);
    assert_eq!(clipboard(&mut desk), "**два**");
}

#[gpui_kit::test]
async fn a_text_is_exported_out_of_the_dialog(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("отчёт.md");
    std::fs::write(&file, "# Отчёт\n\n==важно==").unwrap();
    let data = dir.path().join("data");
    let mut desk = open(&data, &[&file], cx).await;
    desk.dispatch(workspace::ExportHtml);
    desk.settle();
    assert!(!dir.path().join("отчёт.html").exists(), "first the dialog asks");
    desk.press("enter");
    desk.settle();
    let page = std::fs::read_to_string(dir.path().join("отчёт.html")).unwrap();
    assert!(page.contains("<title>отчёт</title>") && page.contains("<mark>важно</mark>"), "{page}");
    assert!(data.join("export.json").exists(), "the choices are remembered");
    // The keys go into the text again.
    desk.press("ctrl-end").write("!");
    assert_eq!(desk.text(), "# Отчёт\n\n==важно==!|");
}

#[gpui_kit::test]
async fn a_page_is_imported_into_a_new_tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.html");
    std::fs::write(&file, "<h1>Привет</h1><ul><li>раз</li></ul>").unwrap();
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    desk.with(|workspace, window, cx| workspace.import_file(file.clone(), window, cx));
    desk.settle();
    assert_eq!(desk.text().replace('|', ""), "# Привет\n\n- раз");
    assert!(desk.edit(|editor, _| editor.file.path.is_none()), "the page itself is left alone");
}

#[gpui_kit::test]
async fn the_settings_work_at_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("a");
    let main = desk.window;
    desk.dispatch(workspace::Preferences);
    desk.settle();
    let windows = desk.cx.update(|cx| cx.windows());
    let other = *windows.iter().find(|w| **w != main).expect("a window of its own");
    // Once more brings up the same one, at the page that is asked for.
    desk.dispatch(workspace::ShowKeys);
    desk.settle();
    assert_eq!(desk.cx.update(|cx| cx.windows()).len(), 2);
    // Looking for something and drawing all that is found.
    for text in ["шрифт", "ctrl+s", "а", "нет такого"] {
        desk.cx
            .update_window(other, |_, window, cx| {
                window.press(&here("ctrl-f"), cx);
                window.press(&here("ctrl-a"), cx);
                window.input(text, cx);
            })
            .unwrap();
        desk.cx.run_until_parked();
        desk.cx.update_window(other, |_, window, cx| window.render_frame(cx)).unwrap();
    }
    // Escape empties the field, and once more closes the window. The other one stays.
    for _ in 0..2 {
        desk.cx.update_window(other, |_, window, cx| window.press("escape", cx)).unwrap();
        desk.cx.run_until_parked();
    }
    assert_eq!(desk.cx.update(|cx| cx.windows()), [main]);
}

/// Tells what was pressed if the window falls.
pub(crate) struct History(pub(crate) u64, pub(crate) Vec<String>);

impl Drop for History {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("seed {}: {}", self.0, self.1.join(" "));
        }
    }
}

/// Keys pressed at random. Whatever happens to the text, the window must stay on its feet, and taking
/// everything back must lead to the beginning.
/// Which rounds of a random test are played: `SEEDS=40` the first forty, `SEEDS=100-200` those.
pub(crate) fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    let Ok(wanted) = std::env::var("SEEDS") else { return 1..=usual };
    let number = |text: &str| text.parse().expect("a number");
    match wanted.split_once('-') {
        Some((from, to)) => number(from)..=number(to),
        None => 1..=number(&wanted),
    }
}

#[gpui_kit::test]
async fn random_keys_break_nothing(cx: &mut TestAppContext) {
    const TEXTS: &[&str] = &[
        "# ",
        "**",
        "`",
        "```",
        "~~~",
        "- ",
        "1. ",
        "> ",
        "| a | b |",
        "| - |",
        "---",
        "[x](y)",
        "[x](",
        "[x](#",
        "[[",
        "]]",
        "[[a|b]]",
        "![",
        "\u{1F469}\u{200D}\u{1F4BB}",
        "é",
        "слово ",
        " ",
        "$$",
        "[^1]",
        "<b>",
        "\\",
        "*",
        "_",
        "https://a.b/в",
        ":tada:",
        "\t",
        "- [ ] ",
        "日本",
        "==",
        "^",
        "<br>",
        "</b>",
        "<p align=\"center\">",
        "<img src=\"a.png\">",
        "$x^2$",
        "[TOC]",
        "+++",
        "[^1]: ",
        " ##",
        "mermaid",
    ];
    const KEYS: &[&str] = &[
        "enter",
        "enter",
        "enter",
        "backspace",
        "backspace",
        "delete",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "shift-up",
        "shift-down",
        "shift-left",
        "ctrl-left",
        "ctrl-right",
        "ctrl-home",
        "ctrl-end",
        "tab",
        "shift-tab",
        "ctrl-b",
        "ctrl-i",
        "ctrl-u",
        "ctrl-`",
        "ctrl-l",
        "ctrl-d",
        "ctrl-shift-h",
        "ctrl-shift-m",
        "ctrl-shift-r",
        "ctrl-alt-1",
        "ctrl-alt-3",
        "ctrl-shift-0",
        "ctrl-=",
        "ctrl--",
        "ctrl-alt-=",
        "ctrl-alt--",
        "ctrl-shift-8",
        "ctrl-shift-7",
        "ctrl-shift-9",
        "ctrl-alt-l",
        "ctrl-shift-q",
        "ctrl-shift-k",
        "ctrl-alt-n",
        "ctrl-alt-h",
        "ctrl-alt-y",
        "ctrl-shift-u",
        "ctrl-shift-t",
        "ctrl-shift-i",
        "ctrl-space",
        "ctrl-alt-d",
        "ctrl-shift-n",
        "ctrl-shift-d",
        "alt-up",
        "alt-down",
        "shift-alt-down",
        "ctrl-/",
        "ctrl-a",
        "ctrl-x",
        "ctrl-c",
        "ctrl-v",
        "ctrl-z",
        "ctrl-z",
        "ctrl-y",
        "pageup",
        "pagedown",
        "ctrl-enter",
        "ctrl-shift-enter",
        "shift-enter",
        "ctrl-backspace",
        "ctrl-delete",
        "ctrl-e",
        "ctrl-alt-down",
        "ctrl-alt-down",
        "ctrl-alt-up",
        "alt-j",
        "alt-j",
        "ctrl-f2",
        "shift-alt-i",
        "escape",
    ];
    let start = "# Начало\n\nТекст с **жирным** и `кодом`.\n\n| a | b |\n| - | -: |\n| c | d |\n\n```rust\nfn main() {}\n```\n\n- [x] дело\n  - ещё\n\n> цитата\n\n$$\nx\n$$\n\n<p align=\"center\">\n<b>Ж</b>\n</p>\n\n[TOC]\n\nслово[^1]\n\n[^1]: сноска\n";
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for seed in seeds(6) {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = |sides: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % sides as u64) as usize
        };
        desk.new_page(start);
        let mut history = History(seed, Vec::new());
        // Every other time as in a large text: it is parsed on another thread, behind the keys.
        editor::PARSED_AT_ONCE.set(if seed % 2 == 0 { 0 } else { 300 * 1024 });
        for _ in 0..250 {
            let step = if dice(3) == 0 { Err(TEXTS[dice(TEXTS.len())]) } else { Ok(KEYS[dice(KEYS.len())]) };
            history.1.push(format!("{step:?}"));
            // Some keys come faster than what goes on behind them.
            if seed % 2 == 0 && dice(3) > 0 {
                desk.cx
                    .update_window(desk.window, |_, window, cx| match step {
                        Ok(key) => window.press(&here(key), cx),
                        Err(text) => window.input(text, cx),
                    })
                    .expect("the window");
                continue;
            }
            match step {
                Ok(key) => drop(desk.press(key)),
                Err(text) => drop(desk.write(text)),
            }
            let whole = desk.edit(|editor, _| {
                let rope = editor.rope();
                let mut all = editor.other_carets().into_iter().chain([editor.caret()]);
                all.all(|at| at <= rope.len() && rope.is_char_boundary(at))
            });
            assert!(whole, "the caret stands inside a letter");
        }
        // A window that asks for a picture may be open: the keys are in it.
        desk.settle();
        desk.press("escape escape").settle();
        for _ in 0..400 {
            desk.press("ctrl-z");
        }
        // Undo ends at the text the page began with.
        assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), start);
    }
    editor::PARSED_AT_ONCE.set(300 * 1024);
}

#[gpui_kit::test]
async fn the_folder_is_a_tree_of_files(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("папка");
    std::fs::create_dir_all(root.join("внутри")).unwrap();
    std::fs::write(root.join("а.md"), "# А").unwrap();
    std::fs::write(root.join("внутри/б.txt"), "б").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&root], cx).await;
    // An open file goes with it when its folder gets another name.
    desk.with(|workspace, window, cx| {
        workspace.open(vec![Request::new(root.join("внутри/б.txt"))], window, cx);
    });
    desk.settle();
    desk.write("аб");
    let (from, to) = (root.join("внутри"), root.join("глубже"));
    desk.with(|workspace, window, cx| workspace.move_on_disk(&from, &to, window, cx));
    desk.settle();
    desk.press("ctrl-s");
    desk.settle();
    assert_eq!(std::fs::read_to_string(to.join("б.txt")).unwrap(), "абб");
    assert!(!from.exists());
}

#[gpui_kit::test]
async fn the_panel_shows_the_folder_of_the_file(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("один"), dir.path().join("два"));
    for folder in [&one, &two] {
        std::fs::create_dir_all(folder.join("внутри")).unwrap();
        std::fs::write(folder.join("а.txt"), "а").unwrap();
        std::fs::write(folder.join("внутри/б.txt"), "б").unwrap();
    }
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    let show = |desk: &mut Desk, path: std::path::PathBuf| {
        desk.with(|workspace, window, cx| workspace.open(vec![Request::new(path)], window, cx));
        desk.settle();
        desk.with(|workspace, _, cx| workspace.shown_folders(cx))
    };
    // Nobody opened a folder: it is the one of the file.
    assert_eq!(show(&mut desk, one.join("а.txt")), std::slice::from_ref(&one));
    // A file further down is in it too.
    assert_eq!(show(&mut desk, one.join("внутри/б.txt")), std::slice::from_ref(&one));
    assert_eq!(show(&mut desk, two.join("внутри/б.txt")), [two.join("внутри")]);
    // One that was opened stays for its own files and gives way to those of others.
    desk.with(|workspace, window, cx| workspace.open_folder(one.clone(), false, window, cx));
    desk.settle();
    assert_eq!(desk.with(|workspace, _, cx| workspace.shown_folders(cx)), std::slice::from_ref(&one));
    assert_eq!(show(&mut desk, two.join("а.txt")), std::slice::from_ref(&two));
    assert_eq!(show(&mut desk, one.join("внутри/б.txt")), std::slice::from_ref(&one));
}

#[gpui_kit::test]
async fn a_theme_is_tried_on_and_taken_off(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let worn = |desk: &mut Desk| {
        desk.settle();
        desk.cx.update(|cx| (theme::look(cx).name, cx.global::<Settings>().light_theme.clone()))
    };
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.appearance = crate::settings::Appearance::Light));
    let before = worn(&mut desk);
    desk.dispatch(workspace::PickTheme);
    desk.settle();
    desk.press("right");
    desk.cx.executor().advance_clock(std::time::Duration::from_millis(200));
    assert_ne!(worn(&mut desk).0, before.0, "the window wears it");
    // What is changed meanwhile stays.
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.wrap = false));
    desk.press("escape");
    assert_eq!(worn(&mut desk), before);
    assert!(!desk.cx.update(|cx| cx.global::<Settings>().wrap));
    // Enter keeps it.
    desk.dispatch(workspace::PickTheme);
    desk.settle();
    desk.press("right");
    desk.cx.executor().advance_clock(std::time::Duration::from_millis(200));
    desk.settle();
    desk.press("enter");
    assert_ne!(worn(&mut desk).1, before.1);
}

#[gpui_kit::test]
async fn the_caret_does_not_lag_behind_a_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("раз два три");
    desk.settle();
    desk.press("home");
    desk.settle();
    assert!(desk.edit(|editor, _| editor.is_caret_moving()), "it slides to the beginning of the line");
    desk.press("shift-end");
    assert!(!desk.edit(|editor, _| editor.is_caret_moving()));
    assert_eq!(desk.edit(|editor, _| editor.stats().words), 3);
    desk.press("home shift-ctrl-right");
    desk.settle();
    assert_eq!(desk.edit(|editor, _| editor.stats().words), 1);
}

#[gpui_kit::test]
async fn files_only_looked_at_take_one_tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["1.txt", "2.txt", "3.txt"].iter().map(|n| dir.path().join(n)).collect();
    files.iter().for_each(|f| std::fs::write(f, "текст").unwrap());
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    let look = |desk: &mut Desk, at: usize| {
        let request = Request { preview: true, ..Request::new(files[at].clone()) };
        desk.with(|workspace, window, cx| workspace.open(vec![request], window, cx));
        desk.settle();
        desk.with(|workspace, _, _| workspace.tab_count())
    };
    assert_eq!((look(&mut desk, 0), look(&mut desk, 1)), (1, 1));
    // One that was written in stays.
    desk.write("мой ");
    assert_eq!((look(&mut desk, 2), look(&mut desk, 0)), (2, 2));
}

#[gpui_kit::test]
async fn a_text_saves_itself_when_told_to(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "было").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.auto_save = true));
    desk.write("ста");
    desk.cx.executor().advance_clock(std::time::Duration::from_secs(6));
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "стабыло");
}

#[gpui_kit::test]
async fn a_file_that_is_not_there_is_a_new_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("новый.md");
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    let request = Request { create: true, ..Request::new(file.clone()) };
    desk.with(|workspace, window, cx| workspace.open(vec![request], window, cx));
    desk.settle();
    assert!(!file.exists());
    desk.write("# Да").press("ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Да");
}

#[gpui_kit::test]
async fn what_a_closed_window_had_unsaved_moves_to_another(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    desk.new_page("").write("первое окно");
    let mut later = desk.cx.to_async();
    let second = desk::open_window(Default::default(), Vec::new(), true, &mut later).await.expect("a second window");
    let first = std::mem::replace(&mut desk.window, second.0);
    let workspace = std::mem::replace(&mut desk.workspace, second.1);
    desk.new_page("").write("второе окно");
    desk.cx
        .update_window(second.0, |_, window, cx| assert!(desk::closing(window.window_handle(), window, cx)))
        .unwrap();
    (desk.window, desk.workspace) = (first, workspace);
    desk.settle();
    assert_eq!(desk.with(|workspace, _, _| workspace.tab_count()), 2);
    assert_eq!(desk.text(), "второе окно|");
}

#[gpui_kit::test]
async fn quitting_right_after_the_last_letter_loses_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("").write("последнее слово").press("ctrl-q");
        desk.settle();
        assert_eq!(drafts(dir.path()), ["последнее слово"]);
    }
    let mut desk = open(dir.path(), &[], cx).await;
    assert_eq!(desk.text(), "последнее слово|");
}

#[gpui_kit::test]
async fn what_came_from_a_closed_window_is_there_the_next_time(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("").write("первое окно");
        let first = desk.second_window().await;
        desk.new_page("").write("второе окно");
        // The draft of it is on the disk already when the window is closed.
        desk.cx.executor().advance_clock(std::time::Duration::from_secs(3));
        desk.settle();
        desk.close_for(first);
        assert_eq!(drafts(dir.path()), ["второе окно", "первое окно"], "moving a tab costs no draft");
        desk.close();
    }
    let mut desk = open(dir.path(), &[], cx).await;
    assert_eq!(desk.with(|workspace, _, _| workspace.tab_count()), 2);
    assert_eq!(drafts(dir.path()), ["второе окно", "первое окно"]);
    assert_eq!(desk.text(), "второе окно|");
}

#[gpui_kit::test]
async fn a_window_closed_before_it_was_read_hands_on_its_drafts(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("").write("раз");
        desk.new_page("").write("два");
        desk.close();
    }
    let state = Session::load(dir.path()).windows.remove(0);
    let mut desk = open(dir.path(), &[], cx).await;
    desk.press("ctrl-a").press("backspace");
    let first = desk.second_window().await;
    // What the second window had open last time is still on its way when it is closed.
    desk.with(|workspace, window, cx| workspace.begin_again(state, Vec::new(), window, cx));
    desk.close_for(first);
    desk.settle();
    assert!(drafts(dir.path()).contains(&"два".to_string()), "{:?}", drafts(dir.path()));
}

/// After an update the new window is not shown before its text is there: the light would uncover an empty page.
#[gpui_kit::test]
async fn a_window_knows_that_its_text_is_still_on_its_way(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("").write("раз");
        desk.close();
    }
    let state = Session::load(dir.path()).windows.remove(0);
    let mut desk = open(dir.path(), &[], cx).await;
    desk.second_window().await;
    let waits = desk.with(|workspace, window, cx| {
        let before = workspace.waits_for_text();
        workspace.begin_again(state, Vec::new(), window, cx);
        (before, workspace.waits_for_text())
    });
    assert_eq!(waits, (false, true));
    desk.settle();
    assert!(desk.with(|workspace, _, _| !workspace.waits_for_text() && workspace.active_tab().is_some()));
}

#[gpui_kit::test]
async fn what_others_wrote_while_bolttext_was_closed_is_asked_about(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file) = (dir.path().join("data"), dir.path().join("a.txt"));
    std::fs::write(&file, "было").unwrap();
    {
        let mut desk = open(&data, &[&file], cx).await;
        desk.write("моё ");
        desk.close();
    }
    std::fs::write(&file, "чужая правка").unwrap();
    let mut desk = open(&data, &[], cx).await;
    assert_eq!(desk.text(), "моё |было");
    desk.look_at_disk();
    assert!(desk.with(|workspace, _, _| workspace.has_strip()), "it is said");
    desk.press("ctrl-s");
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "чужая правка", "nothing is written without an answer");
    desk.answer("Replace with mine");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "моё было");
}

#[gpui_kit::test]
async fn a_draft_that_was_saved_already_is_no_change(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file) = (dir.path().join("data"), dir.path().join("a.txt"));
    std::fs::write(&file, "было").unwrap();
    {
        let mut desk = open(&data, &[&file], cx).await;
        desk.press("ctrl-end").write(" и есть");
        desk.close();
    }
    // It was ended after the file was written and before that was noted.
    std::fs::write(&file, "было и есть").unwrap();
    let mut desk = open(&data, &[], cx).await;
    desk.look_at_disk();
    assert!(!desk.edit(|editor, _| editor.is_changed()));
    assert!(!desk.with(|workspace, _, _| workspace.has_strip()));
}

#[gpui_kit::test]
async fn a_file_that_is_gone_keeps_its_name(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file) = (dir.path().join("data"), dir.path().join("a.txt"));
    std::fs::write(&file, "было").unwrap();
    {
        let mut desk = open(&data, &[&file], cx).await;
        desk.press("ctrl-end").write("!");
        desk.close();
    }
    std::fs::remove_file(&file).unwrap();
    let mut desk = open(&data, &[], cx).await;
    assert_eq!(desk.text(), "было!|");
    desk.press("ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "было!");
}

#[gpui_kit::test]
async fn a_file_that_was_gone_and_is_back_is_not_written_over(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "было").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    std::fs::remove_file(&file).unwrap();
    desk.look_at_disk();
    assert!(desk.edit(|editor, _| editor.is_changed()));
    // Nothing was written here: what came in its place is simply read.
    std::fs::write(&file, "новое").unwrap();
    desk.look_at_disk();
    desk.settle();
    assert_eq!(desk.text().replace('|', ""), "новое");
    assert!(!desk.with(|workspace, _, _| workspace.has_strip()));
    // With words of one's own it is asked about.
    std::fs::remove_file(&file).unwrap();
    desk.look_at_disk();
    desk.write("моё ");
    std::fs::write(&file, "чужое").unwrap();
    desk.press("ctrl-s");
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "чужое");
}

#[gpui_kit::test]
async fn an_answer_is_about_the_text_that_was_asked_about(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("1.txt"), dir.path().join("2.txt"));
    std::fs::write(&one, "один").unwrap();
    std::fs::write(&two, "два").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&one], cx).await;
    desk.write("мой ").press("ctrl-w");
    desk.settle();
    // While the question is there a second BoltText brings another file.
    desk.bring(&[&two]);
    // Enter is still for the question.
    desk.press("enter");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "мой один", "saved before it is closed");
    assert_eq!(std::fs::read_to_string(&two).unwrap(), "два");
    assert_eq!(desk.with(|workspace, _, _| workspace.tab_count()), 1);
    assert_eq!(desk.text(), "|два");
}

#[gpui_kit::test]
async fn saving_all_asks_before_it_writes_over_others(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("1.txt"), dir.path().join("2.txt"));
    std::fs::write(&one, "один").unwrap();
    std::fs::write(&two, "два").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&one, &two], cx).await;
    desk.write("мой ").press("ctrl-shift-tab").write("мой ");
    std::fs::write(&two, "чужие два").unwrap();
    desk.dispatch(workspace::SaveAll);
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&one).unwrap(), "мой один");
    assert_eq!(std::fs::read_to_string(&two).unwrap(), "чужие два");
    desk.answer("Replace with mine");
    assert_eq!(std::fs::read_to_string(&two).unwrap(), "мой два");
}

#[gpui_kit::test]
async fn of_several_savings_at_once_the_last_text_stays(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "было").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    let (window, editor) = (desk.window, desk.editor());
    for text in ["раз", "раз два", "раз два три"] {
        // No other thread gets to work in between: all of them are on their way to the disk together.
        desk.cx.update(|cx| editor.update(cx, |editor, cx| editor.take_draft(text, cx)));
        let save = Box::new(workspace::Save);
        desk.cx.update_window(window, |_, window, cx| window.dispatch_action(save, cx)).unwrap();
    }
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "раз два три");
    assert!(!desk.edit(|editor, _| editor.is_changed()));
    assert!(!desk.with(|workspace, _, _| workspace.has_strip()));
}

#[gpui_kit::test]
async fn bytes_that_are_no_text_are_not_lost_without_a_question(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    // UTF-32, and one of its numbers is no letter.
    let letters = "\u{FEFF}строка".chars().map(u32::from).chain([0x11_0000, 10]);
    let bytes: Vec<u8> = letters.flat_map(u32::to_le_bytes).collect();
    std::fs::write(&file, &bytes).unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    assert!(desk.edit(|editor, _| editor.file.damaged), "the sample has bytes that cannot be kept");
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.auto_save = true));
    desk.write("я").press("ctrl-s");
    desk.settle();
    desk.cx.executor().advance_clock(std::time::Duration::from_secs(8));
    desk.settle();
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
}

#[gpui_kit::test]
async fn bytes_that_are_no_letters_outlive_a_draft_and_another_name(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file, copy) = (dir.path().join("data"), dir.path().join("a.log"), dir.path().join("b.log"));
    let bytes = [b"\xD0 cut\n".as_slice(), "строка\n".repeat(100).as_bytes()].concat();
    std::fs::write(&file, &bytes).unwrap();
    {
        let mut desk = open(&data, &[&file], cx).await;
        desk.write("я");
        desk.close();
    }
    let mut desk = open(&data, &[], cx).await;
    desk.dispatch(workspace::SaveAs);
    desk.cx.simulate_new_path_selection(|_| Some(copy.clone()));
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read(&copy).unwrap(), ["я".as_bytes(), &bytes].concat());
}

#[gpui_kit::test]
async fn closing_all_asks_about_each(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<_> = ["1.txt", "2.txt", "3.txt"].iter().map(|n| dir.path().join(n)).collect();
    files.iter().for_each(|f| std::fs::write(f, "текст").unwrap());
    let paths: Vec<&Path> = files.iter().map(|f| f.as_path()).collect();
    let mut desk = open(&dir.path().join("data"), &paths, cx).await;
    desk.write("мой ").press("ctrl-shift-tab").write("мой ");
    desk.dispatch(workspace::CloseAllTabs);
    for _ in 0..2 {
        desk.settle();
        desk.press("enter");
        desk.settle();
        desk.settle();
    }
    assert_eq!(desk.with(|workspace, _, _| workspace.tab_count()), 0);
    let texts: Vec<_> = files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    assert_eq!(texts, ["текст", "мой текст", "мой текст"]);
}

#[gpui_kit::test]
async fn settings_written_by_hand_are_in_force_when_they_are_saved(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.dispatch(workspace::OpenSettingsFile);
    desk.settle();
    desk.press("ctrl-a").write("{ \"text_size\": 23, \"wrap\": false }").press("ctrl-s");
    desk.settle();
    desk.settle();
    let size = |desk: &mut Desk| desk.cx.update(|cx| cx.global::<Settings>().text_size);
    assert_eq!(size(&mut desk), 23.0);
    // The next change does not take it back.
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.focus = true));
    desk.cx.executor().advance_clock(std::time::Duration::from_secs(1));
    let settings = Settings::load(dir.path());
    assert_eq!((settings.text_size, settings.wrap, settings.focus), (23.0, false, true));
}

/// The beginning of a large file is shown before the rest is there. Nothing may be done to it by then: what is saved would be
/// all that is left of the file.
#[gpui_kit::test]
async fn the_beginning_of_a_file_is_not_taken_for_the_whole(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.md");
    let whole = "# Title\r\n\r\nA **bold** word\r\n\r\n".repeat(150_000);
    std::fs::write(&path, &whole).unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let begin = bolttext_core::file::beginning(&path, None).expect("it is large enough");
    let length = begin.rope.len();
    let shown = path.clone();
    let editor =
        desk.with(|workspace, window, cx| workspace.begin(shown.clone(), begin, &Request::new(shown), window, cx));
    desk.settle();
    desk.press("ctrl-end left").write("x").press("ctrl-s enter backspace ctrl-v ctrl-shift-d");
    desk.look_at_disk();
    desk.with(|workspace, _, cx| assert!(workspace.is_filling(cx)));
    desk.edit(|editor, cx| {
        editor.set_written(None, Some(bolttext_core::LineEnding::Lf), cx);
        assert_eq!((editor.rope().len(), editor.is_changed()), (length, false));
        assert!(editor.is_live(), "it has its looks already");
    });
    assert!(std::fs::read_to_string(&path).unwrap() == whole, "the file is as it was");

    let before = desk.edit(|editor, _| (editor.caret(), editor.top_line(), editor.version()));
    let read = workspace::reading::whole(&path, &Default::default());
    desk.with(|workspace, window, cx| {
        let part = Ok(workspace::reading::Part::Whole(read));
        workspace.filled(&editor, path.clone(), part, &Request::new(path.clone()), window, cx);
    });
    desk.settle();
    desk.edit(|editor, _| {
        assert_eq!(editor.rope().len(), whole.len() - 4 * 150_000);
        assert_eq!((editor.caret(), editor.top_line()), (before.0, before.1), "one goes on where one was");
        assert!(editor.version() > before.2 && !editor.is_changed() && !editor.can_undo() && editor.is_live());
    });
    desk.press("ctrl-end").write("end").press("ctrl-s");
    desk.settle();
    assert!(std::fs::read_to_string(&path).unwrap() == whole + "end");
}

#[gpui_kit::test]
async fn an_encoding_is_guessed_only_if_that_is_wanted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("старый.txt");
    std::fs::write(
        &file,
        b"\xCF\xF0\xE8\xE2\xE5\xF2, \xEC\xE8\xF0! \xDD\xF2\xEE \xF1\xF2\xE0\xF0\xFB\xE9 \xF4\xE0\xE9\xEB.",
    )
    .unwrap();
    let mut desk = open(&dir.path().join("data"), &[], cx).await;
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.guess_charset = false));
    desk.bring(&[&file]);
    assert!(desk.edit(|editor, _| editor.file.charset.is_utf8()));
}

#[gpui_kit::test]
async fn a_text_ends_as_the_settings_say(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    use crate::settings::LastLine::{Keep, None, One};
    for (before, rule, after) in
        [("а\n\n\n", One, "а\n"), ("а", One, "а\n"), ("а\n\n", None, "а"), ("а\n\n", Keep, "а\n\n"), ("", One, "")]
    {
        desk.new_page(before);
        desk.edit(|editor, cx| editor.end_with(rule, cx));
        assert_eq!(desk.text().replace('|', ""), after, "{before:?} {rule:?}");
    }
    // Line ends of several kinds: the last one is like those that are there, and nothing of it stays behind.
    for (before, rule, after) in [
        ("а\nб\r\n\r\n", One, "а\nб\r\n"),
        ("а\nб\r\nв", One, "а\nб\r\nв\r\n"),
        ("а\r\nб\nв", One, "а\r\nб\nв\n"),
        ("а\nб\r\n", None, "а\nб"),
        ("а\nб\r", None, "а\nб"),
        ("а\nб\r\n\n", Keep, "а\nб\r\n\n"),
    ] {
        desk.new_page(before);
        desk.edit(|editor, cx| editor.end_with(rule, cx));
        assert_eq!(desk.text().replace('|', ""), after, "{before:?} {rule:?}");
    }
}

/// In a file with line ends of several kinds they stand in the text as they are.
#[gpui_kit::test]
async fn the_end_of_a_line_is_never_torn_apart(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for live in [true, false] {
        for (keys, after) in [
            ("home left", "раз|\r\nдва"),
            ("home ctrl-left", "раз|\r\nдва"),
            ("home ctrl-left ctrl-right", "раз\r\n|два"),
            ("up end", "раз|\r\nдва"),
            ("home backspace", "раз|два"),
            ("home ctrl-backspace", "раз|два"),
            ("up end delete", "раз|два"),
            ("up end ctrl-delete", "раз|два"),
            ("alt-up", "два|\r\nраз"),
            ("up end alt-down", "два\r\nраз|"),
            ("up end shift-alt-down", "раз\nраз|\r\nдва"),
        ] {
            desk.new_page("раз\r\nдва");
            desk.edit(|editor, cx| editor.set_live(live, cx));
            desk.press(keys);
            assert_eq!(desk.text(), after, "{keys}, live: {live}");
        }
        // Wherever the place comes from: a click, a search, another program.
        desk.new_page("раз\r\nдва");
        desk.edit(|editor, cx| {
            editor.set_live(live, cx);
            editor.choose("раз\r".len(), "раз\r".len(), cx);
        });
        desk.write("!");
        assert_eq!(desk.text(), "раз!|\r\nдва");
    }
}

#[gpui_kit::test]
async fn line_ends_of_several_kinds_become_alike(cx: &mut TestAppContext) {
    use bolttext_core::encoding::LineEnding::{CrLf, Lf, Mixed};
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let (before, after) = ("а\r\nб\nв\rг|\r\nд", "а\nб\nв\nг|\nд");
    for ending in [Lf, CrLf] {
        desk.new_page(&before.replace('|', ""));
        desk.edit(|editor, cx| {
            let at = before.find('|').unwrap();
            editor.file.ending = Mixed;
            editor.choose(at, at, cx);
            // Nothing may be written into it: then it stays what it is.
            editor.file.readonly = true;
            editor.set_written(None, Some(ending), cx);
            assert_eq!(editor.file.ending, Mixed);
            editor.file.readonly = false;
            let steps = editor.steps();
            editor.set_written(None, Some(ending), cx);
            assert_eq!(editor.steps(), steps + 1);
        });
        let ending_now = |desk: &mut Desk| desk.edit(|editor, _| editor.file.ending);
        assert_eq!((desk.text().as_str(), ending_now(&mut desk)), (after, ending));
        desk.press("ctrl-z");
        assert_eq!((desk.text().as_str(), ending_now(&mut desk)), (before, Mixed), "it is as it was");
        desk.press("ctrl-y");
        assert_eq!((desk.text().as_str(), ending_now(&mut desk)), (after, ending));
    }
}

#[gpui_kit::test]
async fn the_menu_knows_what_can_be_taken_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let can = |desk: &mut Desk| desk.edit(|editor, _| (editor.can_undo(), editor.can_redo()));
    desk.with(|workspace, window, cx| workspace.new_page(window, cx));
    desk.settle();
    assert_eq!(can(&mut desk), (false, false));
    desk.write("а");
    assert_eq!(can(&mut desk), (true, false));
    desk.press("ctrl-z");
    assert_eq!(can(&mut desk), (false, true));
    desk.press("ctrl-y ctrl-alt-r");
    assert_eq!(can(&mut desk), (false, false), "while one only reads");
}

#[gpui_kit::test]
async fn while_one_reads_nothing_is_written(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("# Раз\n\nтекст");
    desk.press("ctrl-alt-r");
    desk.write("нет").press("backspace enter delete ctrl-b");
    assert_eq!(desk.text().replace('|', ""), "# Раз\n\nтекст");
}

mod carets;
mod links;
mod markdown;
mod menus;

#[gpui_kit::test]
async fn undo_does_not_throw_away_what_was_written_the_last_time(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (data, file) = (dir.path().join("data"), dir.path().join("a.txt"));
    std::fs::write(&file, "было").unwrap();
    {
        let mut desk = open(&data, &[&file], cx).await;
        desk.press("ctrl-end").write(" и есть");
        desk.close();
    }
    let mut desk = open(&data, &[], cx).await;
    desk.press("ctrl-z ctrl-z");
    assert_eq!(desk.text(), "было и есть|");
    assert!(desk.edit(|editor, _| editor.is_changed()));
}

#[gpui_kit::test]
async fn undo_after_another_encoding_gives_the_old_one_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "Привет\r\nмир\r\n").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    let koi = bolttext_core::Charset::offered()
        .find(|c| c.name().eq_ignore_ascii_case("windows-1251"))
        .expect("it is offered");
    desk.with(|workspace, window, cx| workspace.read_again(koi, window, cx));
    desk.settle();
    desk.settle();
    assert_ne!(desk.edit(|editor, _| editor.rope().to_string()), "Привет\nмир\n");
    // And another program writes line ends of its own into it.
    std::fs::write(&file, "Привет\r\nмир\r\nещё\n").unwrap();
    desk.look_at_disk();
    desk.press("ctrl-z ctrl-z").press("ctrl-home").write("О, ").press("ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "О, Привет\r\nмир\r\n");
}

#[gpui_kit::test]
async fn a_renamed_file_takes_its_tab_along_whatever_its_letters(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README.md"), "было").unwrap();
    let asked = dir.path().join(if cfg!(target_os = "linux") { "README.md" } else { "readme.md" });
    let mut desk = open(&dir.path().join("data"), &[&asked], cx).await;
    desk.write("моё ");
    let (from, to) = (dir.path().join("README.md"), dir.path().join("другое.md"));
    desk.with(|workspace, window, cx| workspace.move_on_disk(&from, &to, window, cx));
    desk.settle();
    desk.settle();
    desk.press("ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "моё было");
    assert!(!from.exists(), "the old name does not come back");
}

#[gpui_kit::test]
async fn what_is_written_in_a_guide_is_kept_like_any_text(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.dispatch(workspace::ShowMarkdownHelp);
    desk.settle();
    assert!(!desk.with(|workspace, _, cx| workspace.has_unsaved(cx)));
    desk.dispatch(workspace::ToggleReading);
    desk.settle();
    desk.write("моё ");
    assert!(desk.with(|workspace, _, cx| workspace.has_unsaved(cx)));
}

#[gpui_kit::test]
async fn bytes_that_are_no_letters_can_be_moved(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.log");
    let lines = "строка\n".repeat(100);
    std::fs::write(&file, [b"\xFF cut\n".as_slice(), lines.as_bytes()].concat()).unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    // The first line goes to the end, by the clipboard.
    desk.press("ctrl-home ctrl-x ctrl-end ctrl-v ctrl-s");
    desk.settle();
    desk.settle();
    assert_eq!(std::fs::read(&file).unwrap(), [lines.as_bytes(), b"\xFF cut\n"].concat());
}

#[gpui_kit::test]
async fn a_name_that_is_taken_can_be_mended(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("1.txt"), dir.path().join("2.txt"));
    std::fs::write(&one, "один").unwrap();
    std::fs::write(&two, "два").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&one], cx).await;
    let asked = |desk: &mut Desk| {
        use gpui_kit::component::WindowExt as _;
        desk.with(|_, window, cx| window.has_active_dialog(cx))
    };
    desk.dispatch(workspace::RenameFile);
    desk.settle();
    desk.press("ctrl-a").write("2.txt").press("enter");
    desk.settle();
    desk.settle();
    assert!(asked(&mut desk) && one.exists(), "the field stays, with what was typed in it");
    desk.press("home").write("1").press("enter");
    desk.settle();
    desk.settle();
    assert!(!asked(&mut desk) && !one.exists());
    assert_eq!(std::fs::read_to_string(dir.path().join("12.txt")).unwrap(), "один");
}

#[gpui_kit::test]
async fn the_search_in_a_folder_is_walked_through_by_keys(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("папка");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "раз\nслово\n").unwrap();
    std::fs::write(root.join("b.txt"), "ещё слово").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&root.join("a.txt")], cx).await;
    desk.press("ctrl-shift-f").write("слово");
    for _ in 0..100 {
        desk.cx.executor().advance_clock(std::time::Duration::from_millis(300));
        desk.settle();
        if desk.with(|workspace, _, cx| workspace.sidebar.read(cx).found_places()) == 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The name of the first file, its place, the second file, its place.
    desk.press("down down down enter");
    desk.settle();
    desk.settle();
    assert_eq!(desk.text(), "ещё |слово");
    // The same key again leads into the field, and not a word of it into the text.
    desk.press("ctrl-shift-f").write("новое").press("escape");
    desk.settle();
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "ещё слово");
    desk.write("!");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "ещё !слово", "Escape leads back into the text");
}

#[gpui_kit::test]
async fn what_was_looked_for_is_found_again_without_the_field(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("мир раз мир два мир").press("ctrl-home ctrl-f").write("мир").press("escape");
    desk.settle();
    let place = |desk: &mut Desk| desk.edit(|editor, _| editor.caret());
    let first = place(&mut desk);
    desk.press("f3");
    desk.settle();
    let second = place(&mut desk);
    assert!(second > first, "{first} {second}");
    desk.press("f3");
    desk.settle();
    assert!(place(&mut desk) > second);
    // Replacing begins with what stands in the field, not with the place that was found.
    desk.press("ctrl-h tab").write("свет");
    desk.press("ctrl-enter");
    desk.settle();
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "свет раз свет два свет");
    assert_eq!(desk.edit(|editor, _| editor.replaced()), Some(3));
}

#[gpui_kit::test]
async fn a_text_that_ends_the_program_does_not_do_so_at_every_start(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut desk = open_and(true, dir.path(), &[], cx).await;
        desk.new_page("").write("беда");
        desk.close();
    }
    // The last start left its mark behind.
    let mut desk = open(dir.path(), &[], cx).await;
    assert!(desk.with(|workspace, _, _| workspace.editor().is_none()), "nothing is opened");
    desk.new_page("").write("новое");
    desk.close();
    let session = Session::load(dir.path());
    assert_eq!(session.drafts().len(), 2, "and nothing is forgotten");
    let mut desk = open(dir.path(), &[], cx).await;
    assert!(desk.with(|workspace, _, _| workspace.editor().is_some()), "the next time all is as usual");
}

//! Links between files: what is offered while one is written, and which of them lead nowhere. `|` is the caret.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::TestAppContext;

use super::{Desk, open};

/// A folder with these files in it, and the first of them.
fn folder(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join("notes").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let first = dir.path().join("notes").join(files[0].0);
    (dir, first)
}

fn data(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("data")
}

impl Desk<'_> {
    /// Letters one after another, as fingers write them.
    fn letters(&mut self, text: &str) -> &mut Self {
        for letter in text.chars() {
            self.write(&letter.to_string());
        }
        self
    }

    /// Sets the text and puts the caret where the bar stands.
    fn stand(&mut self, text: &str) -> &mut Self {
        let at = text.find('|').expect("a caret");
        self.edit(|editor, cx| {
            editor.take_draft(&text.replacen('|', "", 1), cx);
            editor.choose(at, at, cx);
        });
        self
    }

    /// Everything that goes on behind the window comes to its end.
    fn look_at_links(&mut self) -> Vec<String> {
        for _ in 0..4 {
            self.cx.executor().advance_clock(Duration::from_secs(1));
            self.settle();
        }
        assert!(!self.edit(|editor, _| editor.is_looking_at_links()));
        self.edit(|editor, _| editor.lost_links())
    }
}

const NOTES: &[(&str, &str)] = &[
    ("текст.md", "# Начало\n\n## Два слова\n"),
    ("План работ (1).md", "# Большой план\n\n## Зима\n\n## Лето\n\n## Лето\n"),
    ("люди/bob.md", "# Bob Johnson\n"),
    ("люди/рис унок.png", "x"),
    ("C# notes.md", "# Sharp"),
    ("отчёт.pdf", "x"),
];

#[gpui_kit::test]
async fn files_are_offered_for_an_address(cx: &mut TestAppContext) {
    let (dir, file) = folder(NOTES);
    let mut desk = open(&data(&dir), &[&file], cx).await;
    // The bracket that came by itself is stepped over, and one goes on writing after the link.
    desk.stand("|").letters("[см](план").press("enter").letters(" дальше");
    assert_eq!(desk.text(), "[см](План%20работ%20%281%29.md) дальше|");
    // It is one step to take back.
    desk.stand("[см](|)").letters("bo").press("enter");
    assert_eq!(desk.text(), "[см](люди/bob.md)|");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "[см](bo|)");
    // The whole of an address makes room for another one, and a missing bracket is written.
    desk.stand("[см](bo|b/x.md) и").letters("b").press("enter");
    assert_eq!(desk.text(), "[см](люди/bob.md)| и");
    desk.stand("[см](|").letters("bob").press("enter");
    assert_eq!(desk.text(), "[см](люди/bob.md)|");
    desk.stand("[см](| \"вот\")").letters("bob").press("enter");
    assert_eq!(desk.text(), "[см](люди/bob.md| \"вот\")");
    desk.stand("[см](<|>)").letters("план раб").press("enter");
    assert_eq!(desk.text(), "[см](План%20работ%20%281%29.md)|");
    // By the title of a note, and any other file by its name.
    desk.stand("[см](|)").letters("johnson").press("enter");
    assert_eq!(desk.text(), "[см](люди/bob.md)|");
    desk.stand("[см](|)").letters("отч").press("enter");
    assert_eq!(desk.text(), "[см](отчёт.pdf)|");
    // Pictures for a picture.
    desk.stand("![](|)").letters("рис").press("enter");
    assert_eq!(desk.text(), "![](люди/рис%20унок.png)|");
}

#[gpui_kit::test]
async fn nothing_is_offered_where_no_file_is_meant(cx: &mut TestAppContext) {
    let (dir, file) = folder(NOTES);
    let mut desk = open(&data(&dir), &[&file], cx).await;
    for (before, typed) in [
        ("`[a](|)`", "bob"),
        ("$[a](|)$", "bob"),
        ("```\n[a](|)\n```", "bob"),
        ("```\n[[|]]\n```", "bob"),
        ("[a](|)", "https://bob"),
        ("a[[|]]", "bob"),
        ("[a](b) |", "bob"),
    ] {
        desk.stand(before).letters(typed).press("enter");
        // Enter is a new line there, as always.
        let text = desk.text().replace("\n|", "|").replace("\n|", "|");
        assert_eq!(text, before.replace('|', &format!("{typed}|")), "{before}");
    }
    // Esc closes the list, and it does not come again there.
    desk.stand("[a](|)").letters("bo").press("escape").letters("b").press("enter");
    assert_eq!(desk.text(), "[a](bob\n\n|)");
    // A page that is no file yet has no folder to count from.
    desk.new_page("").letters("[a](bob").press("enter");
    assert_eq!(desk.text(), "[a](bob\n\n|)");
}

#[gpui_kit::test]
async fn headings_are_offered_after_the_sign(cx: &mut TestAppContext) {
    let (dir, file) = folder(NOTES);
    let mut desk = open(&data(&dir), &[&file], cx).await;
    desk.stand("# Начало\n\n## Два слова\n\n[вот](|)").letters("#сло").press("enter");
    assert_eq!(desk.text(), "# Начало\n\n## Два слова\n\n[вот](#два-слова)|");
    desk.stand("# Начало\n\n[[|]]").letters("#нач").press("enter");
    assert_eq!(desk.text(), "# Начало\n\n[Начало](#начало)|");
    // Those of another file, the second of one name too.
    desk.stand("[лето](План%20работ%20%281%29.md|)").letters("#лет").press("down enter");
    assert_eq!(desk.text(), "[лето](План%20работ%20%281%29.md#лето-1)|");
    // The sign takes the note that is chosen in the list.
    desk.stand("[лето](|)").letters("план#зим").press("enter");
    assert_eq!(desk.text(), "[лето](План%20работ%20%281%29.md#зима)|");
    desk.stand("|").letters("[[план#лето").press("enter");
    assert_eq!(desk.text(), "[Большой план](План%20работ%20%281%29.md#лето)|");
    // Unless it belongs to a name.
    desk.stand("[c](|)").letters("c# no").press("enter");
    assert_eq!(desk.text(), "[c](C%23%20notes.md)|");
    // A page that is no file yet has headings too.
    desk.new_page("# Раз").press("enter").letters("[a](#ра").press("enter");
    assert_eq!(desk.text(), "# Раз\n\n[a](#раз)|");
}

#[gpui_kit::test]
async fn a_name_becomes_an_ordinary_link(cx: &mut TestAppContext) {
    let (dir, file) = folder(NOTES);
    let mut desk = open(&data(&dir), &[&file], cx).await;
    // By its title and by its name.
    desk.stand("|").letters("см. [[большой").press("enter").letters(", да");
    assert_eq!(desk.text(), "см. [Большой план](План%20работ%20%281%29.md), да|");
    desk.stand("|").letters("[[bob").press("enter");
    assert_eq!(desk.text(), "[Bob Johnson](люди/bob.md)|");
    desk.press("ctrl-z");
    assert_eq!(desk.text(), "[[bob|]]");
    // The words that stand there already stay.
    desk.stand("[[bo||слова]]");
    desk.edit(|editor, cx| editor.choose(4, 4, cx));
    desk.letters("b").press("enter");
    assert_eq!(desk.text(), "[слова](люди/bob.md)|");
    // Nobody is called so: it stays as it is written.
    desk.stand("|").letters("[[новая заметка").press("enter");
    assert_eq!(desk.text(), "[[новая заметка\n\n|]]");
    // The title does not end the cell of a table.
    std::fs::write(file.with_file_name("x.md"), "# да | нет\n").unwrap();
    desk.edit(|editor, cx| editor.files_changed(cx));
    desk.look_at_links();
    desk.stand("| a |\n|-|\n| | |").press("left").letters("[[да").press("enter");
    let text = desk.text();
    assert!(text.contains("[да \\| нет](x.md)"), "{text}");
}

#[gpui_kit::test]
async fn a_note_in_another_folder_of_the_window_is_found(cx: &mut TestAppContext) {
    let (dir, file) = folder(&[("люди/анна.md", ""), ("план.md", "# План"), ("дела/дом.md", "")]);
    let root = dir.path().join("notes");
    let mut desk = open(&data(&dir), &[&root], cx).await;
    desk.bring(&[&file]);
    desk.letters("[[дом").press("enter");
    assert_eq!(desk.text(), "[дом](../дела/дом.md)|");
    desk.letters(" [[план]] [[дом]] [[нет]] [a](../план.md) [b](../нет.md)");
    assert_eq!(desk.look_at_links(), ["../нет.md", "[[нет]]"]);
}

#[gpui_kit::test]
async fn links_that_lead_nowhere_are_known(cx: &mut TestAppContext) {
    let text = "# Раз\n\n[1](есть.md) [2](нет.md) [3](#раз) [4](#два) [[есть]] [[нет]] <https://no.invalid/нет.md>\n";
    let (dir, file) = folder(&[("a.md", text), ("есть.md", ""), ("ещё.md", "")]);
    for at_once in [300 * 1024, 0] {
        crate::editor::PARSED_AT_ONCE.set(at_once);
        std::fs::write(&file, text).unwrap();
        let mut desk = open(&dir.path().join(at_once.to_string()), &[&file], cx).await;
        assert_eq!(desk.look_at_links(), ["#два", "[[нет]]", "нет.md"]);
        // What is written and what others do on the disk changes that.
        desk.press("ctrl-end").letters("## Два");
        std::fs::write(file.with_file_name("нет.md"), "").unwrap();
        std::fs::remove_file(file.with_file_name("есть.md")).unwrap();
        desk.edit(|editor, cx| editor.files_changed(cx));
        assert_eq!(desk.look_at_links(), ["[[есть]]", "есть.md"], "{at_once}, {}", desk.text());
        // Every few seconds the disk is asked, whoever has changed it.
        std::fs::write(file.with_file_name("есть.md"), "").unwrap();
        desk.edit(|editor, cx| editor.look_at_links(cx));
        assert!(desk.look_at_links().is_empty());
        // It is drawn in every way it can be.
        desk.press("ctrl-home ctrl-e ctrl-e ctrl-alt-r").settle();
        std::fs::remove_file(file.with_file_name("нет.md")).unwrap();
        desk.press("ctrl-alt-r");
        desk.edit(|editor, cx| editor.look_at_links(cx));
        assert_eq!(desk.look_at_links(), ["[[нет]]", "нет.md"]);
    }
    crate::editor::PARSED_AT_ONCE.set(300 * 1024);
}

#[gpui_kit::test]
async fn what_links_here_is_listed(cx: &mut TestAppContext) {
    let (dir, file) = folder(&[
        ("план.md", "# План\n"),
        ("a.md", "раз\n\n- два [сюда](план.md)\n"),
        ("дела/b.md", "[[план]]\n\nи ещё [раз](../план.md#x)\n"),
        ("c.md", "[мимо](планы.md)\n"),
    ]);
    let mut desk = open(&data(&dir), &[&file], cx).await;
    let path = |desk: &mut Desk| desk.with(|workspace, _, cx| workspace.active_path(cx)).unwrap();
    // The files stand in their order, and Enter goes to the line.
    desk.press("ctrl-alt-b").settle();
    desk.press("down down enter").settle();
    assert!(path(&mut desk).ends_with("дела/b.md"), "{:?}", path(&mut desk));
    let text = desk.text();
    assert_eq!(text.split('|').next().unwrap().matches('\n').count(), 2, "{text}");
    // Words narrow the list. What the second one links to has no links to itself.
    desk.with(|workspace, window, cx| workspace.open(vec![super::Request::new(file.clone())], window, cx));
    desk.settle();
    desk.press("ctrl-alt-b").settle();
    desk.letters("два").press("enter").settle();
    assert!(path(&mut desk).ends_with("a.md"));
    // Nothing links here: Enter closes the list, and the keys are in the text again.
    desk.press("ctrl-alt-b").settle();
    desk.press("enter").press("ctrl-end").letters("x");
    assert!(desk.text().ends_with("x|"));
    assert!(path(&mut desk).ends_with(Path::new("a.md")));
}

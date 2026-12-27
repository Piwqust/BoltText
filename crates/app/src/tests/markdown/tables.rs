//! Tables out of spreadsheets and plain text, and lists of tasks.

use gpui_kit::{ClipboardItem, TestAppContext};

use super::super::{Desk, on_clipboard, open};

const SHEET: &str = "Имя\tЦена\nЧай\t1 200,50\n";
/// What Excel puts beside it.
const EXCEL: &str =
    "<html><body><table><tr><td>Имя</td><td>Цена</td></tr><tr><td>Чай</td><td>1 200,50</td></tr></table></body></html>";

/// Pastes what lies on the clipboard, looks at the text, and takes it back again.
fn paste(desk: &mut Desk, before: &str, keys: &str) -> String {
    desk.page(before);
    let start = desk.edit(|editor, _| (editor.rope().to_string(), editor.steps()));
    desk.press(keys);
    let after = desk.marked();
    assert!(desk.edit(|editor, _| editor.steps()) <= start.1 + 1, "one step: {before:?}");
    if desk.edit(|editor, _| editor.steps()) > start.1 {
        desk.press("ctrl-z");
    }
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), start.0, "{before:?} and back");
    after
}

macro_rules! pasted {
    ($desk:expr, $keys:expr; $($before:expr => $after:expr;)*) => {$(
        assert_eq!(paste(&mut $desk, $before, $keys), $after, "into {:?}", $before);
    )*};
}

#[gpui_kit::test]
async fn a_piece_of_a_spreadsheet_becomes_a_table(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    on_clipboard(&mut desk, SHEET, None);
    pasted!(desk, "ctrl-v";
        "|" => "| Имя | Цена     |\n| --- | -------- |\n| Чай | 1 200,50¦ |";
        // Nothing around it grows into the table.
        "до\n|\nпосле" => "до\n\n| Имя | Цена     |\n| --- | -------- |\n| Чай | 1 200,50¦ |\n\nпосле";
        "> до\n>\n> |" => "> до\n>\n> | Имя | Цена     |\n> | --- | -------- |\n> | Чай | 1 200,50¦ |";
        "- |\n- b" => "- | Имя | Цена     |\n  | --- | -------- |\n  | Чай | 1 200,50¦ |\n\n- b";
        // In place of what is selected as a whole.
        "‹раз\nдва›\n\nтри" => "| Имя | Цена     |\n| --- | -------- |\n| Чай | 1 200,50¦ |\n\nтри";
        "‹# раз\n\n- два›" => "| Имя | Цена     |\n| --- | -------- |\n| Чай | 1 200,50¦ |";
        // Where something is written already it stays text.
        "раз |" => "раз Имя\tЦена\nЧай\t1 200,50\n|";
        "- [ ] |" => "- [ ] Имя\tЦена\nЧай\t1 200,50\n|";
        "```\n|\n```" => "```\nИмя\tЦена\nЧай\t1 200,50\n|\n```";
    );
    pasted!(desk, "ctrl-shift-v"; "|" => "Имя\tЦена\nЧай\t1 200,50\n|";);
    // The source is Markdown too.
    pasted!(desk, "ctrl-e ctrl-v"; "|" => "| Имя | Цена     |\n| --- | -------- |\n| Чай | 1 200,50¦ |";);
    desk.press("ctrl-e");
    // Bars, line breaks and empty edges.
    on_clipboard(&mut desk, "a|b\t\"c\nd\"\t\r\n\"e\"\t\t\r\n\t\t\r\n", None);
    pasted!(desk, "ctrl-v"; "|" => "| a\\|b | c<br/>d |\n| ---- | ------- |\n| \"e\"  | ¦        |";);
    // What only looks a little like a table.
    for text in ["раз, два\nтри, четыре", "a;b\nc;d", "\tif x:\n\t\ty", "\ta\n\tb", "a\tb", "a\tb\nc"] {
        on_clipboard(&mut desk, text, None);
        pasted!(desk, "ctrl-v"; "|" => format!("{text}|"););
    }
}

#[gpui_kit::test]
async fn a_table_with_its_looks_stays_in_its_quote(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    on_clipboard(&mut desk, SHEET, Some(EXCEL));
    pasted!(desk, "ctrl-v";
        "|" => "| Имя | Цена |\n| --- | --- |\n| Чай | 1 200,50¦ |";
        "> |\n\nx" => "> | Имя | Цена |\n> | --- | --- |\n> | Чай | 1 200,50¦ |\n\nx";
        "- |" => "- | Имя | Цена |\n  | --- | --- |\n  | Чай | 1 200,50¦ |";
        "> раз|" => "> раз\n> \n> | Имя | Цена |\n> | --- | --- |\n> | Чай | 1 200,50 |¦";
    );
}

#[gpui_kit::test]
async fn cells_are_filled_from_the_caret_on(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    on_clipboard(&mut desk, "x\ty|\nu\tv\n", None);
    pasted!(desk, "ctrl-v";
        "| a | b |\n| - | - |\n| 1¦ | 2 |\n| 3 | 4 |\n\nend" =>
            "| a   | b   |\n| --- | --- |\n| x   | y\\| |\n| u   | v¦   |\n\nend";
        // The table grows to the right and down.
        "| a | b |\n| - | :-: |\n| 1 | ¦ |" =>
            "| a   |  b  |     |\n| --- | :-: | --- |\n| 1   |  x  | y\\| |\n|     |  u  | v¦   |";
        "| a¦ |\n| - |" => "| x   | y\\| |\n| --- | --- |\n| u   | v¦   |";
        // A row may have fewer cells than the head, and more.
        "| a | b | c |\n| - | - | - |\n| 1¦ |" =>
            "| a   | b   | c   |\n| --- | --- | --- |\n| x   | y\\| |     |\n| u   | v¦   |     |";
        "> | a | b |\n> | - | - |\n> | 1¦ | 2 |" =>
            "> | a   | b   |\n> | --- | --- |\n> | x   | y\\| |\n> | u   | v¦   |";
        "- | a | b |\n  | - | - |\n  | 1¦ | 2 |" =>
            "- | a   | b   |\n  | --- | --- |\n  | x   | y\\| |\n  | u   | v¦   |";
        // Several cells are selected: it begins at the first of them.
        "| a | b |\n| - | - |\n| ‹1 | 2› |" => "| a   | b   |\n| --- | --- |\n| x   | y\\| |\n| u   | v¦   |";
    );
    // One row, without a line break; an empty cell empties what is there but brings no column of its own.
    on_clipboard(&mut desk, "x\t\t", None);
    pasted!(desk, "ctrl-v"; "| a | b |\n| - | - |\n| 1¦ | 2 |" => "| a   | b   |\n| --- | --- |\n| x   | ¦    |";);
    // Lines alone are the text of one cell, unless another program says that they are cells.
    on_clipboard(&mut desk, "x\ny\n", None);
    pasted!(desk, "ctrl-v"; "| a |\n| - |\n| ¦ |" => "| a |\n| - |\n| x<br/>y¦ |";);
    on_clipboard(&mut desk, "x\ny\n", Some("<table><tr><td>x</td></tr><tr><td>y</td></tr></table>"));
    pasted!(desk, "ctrl-v"; "| a |\n| - |\n| ¦ |" => "| a   |\n| --- |\n| x   |\n| y¦   |";);
    pasted!(desk, "ctrl-shift-v"; "| a |\n| - |\n| ¦ |" => "| a |\n| - |\n| x<br/>y¦ |";);
}

#[gpui_kit::test]
async fn text_becomes_a_table(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    commands!(desk;
        "name,price\nTea|,5" , TableFromText => "| name | price |\n| ---- | ----- |\n| Tea  | 5¦     |";
        "до\n\n‹имя;цена\nчай;1,5\nкофе›;2\nпосле", TableFromText =>
            "до\n\n| имя  | цена |\n| ---- | ---- |\n| чай  | 1,5  |\n| кофе | 2¦    |\n\nпосле";
        "до\n‹a, \"b, c\"\nd, e›", TableFromText => "до\n\n| a   | b, c |\n| --- | ---- |\n| d   | e¦    |";
        "> a\tb\n> c|", TableFromText => "> | a   | b   |\n> | --- | --- |\n> | c   | ¦    |";
        "просто текст|\nи ещё", TableFromText => "просто текст|\nи ещё";
        "# a,b|", TableFromText => "# a,b|";
        "```\na,b|\nc,d\n```", TableFromText => "```\na,b|\nc,d\n```";
    );
    desk.page("| **a** | `b\\|c` |\n| - | - |\n| 1,5 | [x](y)¦<br>z |\n| 2 |");
    desk.act(Box::new(crate::editor::keys::CopyTable));
    let copied = desk.cx.read_from_clipboard().and_then(|item: ClipboardItem| item.text());
    assert_eq!(copied.as_deref(), Some("a,b|c\n\"1,5\",\"x\nz\"\n2,\n"));
    // Outside of a table there is nothing to copy.
    desk.page("a|").act(Box::new(crate::editor::keys::CopyTable));
    assert_eq!(desk.cx.read_from_clipboard().and_then(|item| item.text()), copied);
}

#[gpui_kit::test]
async fn finished_tasks_go_down(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    commands!(desk;
        "- [x] a\n- [ ] b|\n- [x] c\n- [ ] d", FinishedDown => "- [ ] b|\n- [ ] d\n- [x] a\n- [x] c";
        // With all that is in them; the inner list is another one.
        "- [x] a|\n  - [ ] inside\n\n  text\n- [ ] b\n  - [x] c\n  - [ ] d", FinishedDown =>
            "- [ ] b\n  - [x] c\n  - [ ] d\n- [x] a|\n  - [ ] inside\n\n  text";
        "- [ ] a\n  - [x] b\n  - [ ] c|\n- [x] d", FinishedDown => "- [ ] a\n  - [ ] c|\n  - [x] b\n- [x] d";
        "- [x] a\n  - b|\n- [ ] c", FinishedDown => "- [ ] c\n- [x] a\n  - b|";
        // Empty lines stay where they are.
        "- [x] a\n\n- [ ] b|\n- [x] c\n\nend", FinishedDown => "- [ ] b|\n\n- [x] a\n- [x] c\n\nend";
        "> * [X] a|\n> * [ ] b\n\nend", FinishedDown => "> * [ ] b\n> * [X] a|\n\nend";
        // Numbers stay with their places, all alike stay alike.
        "3. [x] a|\n4. [ ] b\n5. [ ] c", FinishedDown => "3. [ ] b\n4. [ ] c\n5. [x] a|";
        "1. [x] a|\n1. [ ] b", FinishedDown => "1. [ ] b\n1. [x] a|";
        "1. - [x] a|\n   - [ ] b\n2. c", FinishedDown => "1. - [ ] b\n   - [x] a|\n2. c";
        // Nothing to do.
        "- [ ] a|\n- [x] b", FinishedDown => "- [ ] a|\n- [x] b";
        "- [x] a|", FinishedDown => "- [x] a|";
        "- a|\n- b", FinishedDown => "- a|\n- b";
        "a|", FinishedDown => "a|";
    );
    // Line ends of several kinds stay between the lines they were between.
    desk.page("- [x] a|\r\n- [ ] b\n- [ ] c");
    desk.act(Box::new(crate::editor::keys::FinishedDown));
    assert_eq!(desk.marked(), "- [ ] b\r\n- [ ] c\n- [x] a|");
}

#[gpui_kit::test]
async fn tasks_are_counted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.page("- [x] a\n- [ ] b|\n  - [x] c\n\ntext");
    assert_eq!(desk.edit(|editor, _| editor.tasks()), Some((2, 3)));
    desk.press("ctrl-space");
    assert_eq!(desk.edit(|editor, _| editor.tasks()), Some((3, 3)));
    // Of what is selected.
    desk.page("‹- [x] a\n- [ ] b›\n- [ ] c");
    assert_eq!(desk.edit(|editor, _| editor.tasks()), Some((1, 2)));
    desk.press("ctrl-a ctrl-a");
    assert_eq!(desk.edit(|editor, _| editor.tasks()), Some((1, 3)));
    desk.page("- a|");
    assert_eq!(desk.edit(|editor, _| editor.tasks()), None);
}

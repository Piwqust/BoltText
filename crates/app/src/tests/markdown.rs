//! Commands and typing in a Markdown text. `|` is the caret, or `¦` where there are tables; `‹` and `›` stand around what
//! is selected.

use gpui_kit::{AppContext as _, TestAppContext};

use super::{Desk, open};

impl Desk<'_> {
    /// A page with this text, the caret or the selection where the signs say.
    fn page(&mut self, text: &str) -> &mut Self {
        let table = text.contains(['¦', '‹']);
        let is_sign = |c: char| matches!(c, '‹' | '›' | '¦') || c == '|' && !table;
        let plain = text.replace(is_sign, "");
        let places: Vec<usize> =
            text.match_indices(is_sign).map(|(at, _)| text[..at].replace(is_sign, "").len()).collect();
        let (from, to) = match places[..] {
            [at] => (at, at),
            [from, to] => (from, to),
            _ => (plain.len(), plain.len()),
        };
        self.new_page(&plain);
        self.edit(|editor, cx| editor.choose(from, to, cx));
        self
    }

    /// The text with the same signs in it.
    fn marked(&mut self) -> String {
        self.edit(|editor, _| {
            let mut text = editor.rope().to_string();
            let range = editor.chosen();
            if range.is_empty() {
                text.insert(range.start, if text.contains('|') { '¦' } else { '|' });
            } else {
                text.insert(range.end, '›');
                text.insert(range.start, '‹');
            }
            text
        })
    }
}

/// Presses the keys, looks at the text, and takes everything back again.
macro_rules! keys {
    ($desk:expr; $($before:expr, $keys:expr => $after:expr;)*) => {$({
        $desk.page($before);
        let start = $desk.edit(|editor, _| (editor.rope().to_string(), editor.steps()));
        for key in $keys.split(' ') {
            // What stands behind a quote is typed, `·` is a space.
            match key.strip_prefix('\'') {
                Some(text) => drop($desk.write(&text.replace('·', " "))),
                None => drop($desk.press(key)),
            }
        }
        assert_eq!($desk.marked(), $after, "{:?} and then {}", $before, $keys);
        let steps = $desk.edit(|editor, _| editor.steps()) - start.1;
        assert!(steps < 100, "{:?} {}: {steps}", $before, $keys);
        for _ in 0..steps {
            $desk.press("ctrl-z");
        }
        assert_eq!($desk.edit(|editor, _| editor.rope().to_string()), start.0, "{:?}, {} and back", $before, $keys);
    })*};
}

/// Commands without a key of their own.
macro_rules! commands {
    ($desk:expr; $($before:expr, $action:ident => $after:expr;)*) => {$({
        $desk.page($before);
        let start = $desk.edit(|editor, _| (editor.rope().to_string(), editor.steps()));
        $desk.act(Box::new(crate::editor::keys::$action));
        assert_eq!($desk.marked(), $after, "{:?} and then {}", $before, stringify!($action));
        assert!($desk.edit(|editor, _| editor.steps()) <= start.1 + 1, "one step: {:?} {}", $before, stringify!($action));
        if $desk.edit(|editor, _| editor.steps()) > start.1 {
            $desk.press("ctrl-z");
        }
        assert_eq!($desk.edit(|editor, _| editor.rope().to_string()), start.0, "{:?}, {} and back", $before, stringify!($action));
    })*};
}

impl Desk<'_> {
    fn act(&mut self, action: Box<dyn gpui_kit::Action>) {
        self.cx.update_window(self.window, |_, window, cx| window.dispatch_action(action, cx)).expect("the window");
        self.settle();
    }

    fn set(&mut self, change: impl FnOnce(&mut crate::settings::Settings)) {
        self.cx.update(|cx| crate::settings::change(cx, change));
        self.settle();
    }
}

#[gpui_kit::test]
async fn headings(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a|b", "ctrl-alt-2" => "## a|b";
        "## a|b", "ctrl-alt-2" => "a|b";
        "## a|b", "ctrl-alt-3" => "### a|b";
        "- a|b", "ctrl-alt-1" => "- # a|b";
        "ab|\n===\nc", "ctrl-alt-2" => "## ab|\nc";
        "ab|\n===\nc", "ctrl-alt-1" => "ab|\nc";
        "a|b", "ctrl-alt-=" => "###### a|b";
        "## a|b", "ctrl-alt-=" => "# a|b";
        "# a|b", "ctrl-alt-=" => "# a|b";
        "a|b\n---", "ctrl-alt--" => "### a|b";
        "###### a|b", "ctrl-alt--" => "a|b";
        "a|b", "ctrl-alt--" => "a|b";
        "‹a\n\nb›", "ctrl-alt-1" => "‹# a\n\n# b›";
        "# a|b", "ctrl-shift-0" => "a|b";
    );
    commands!(desk;
        "a|b", Promote => "###### a|b";
        "## a|b", Promote => "# a|b";
        "# a|b", Promote => "# a|b";
        "a|b\n---", Demote => "### a|b";
        "###### a|b", Demote => "a|b";
        "a|b", Demote => "a|b";
    );
}

#[gpui_kit::test]
async fn quotes_and_alerts(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a|b", "ctrl-shift-q" => "> a|b";
        "> a|b", "ctrl-shift-q" => "a|b";
        "x\n\na|b\nc\n\ny", "ctrl-shift-q" => "x\n\n> a|b\n> c\n\ny";
        "- a|\n- b", "ctrl-shift-q" => "> - a|\n> - b";
        "‹a\n\nb›\n\nc", "ctrl-shift-q" => "‹> a\n>\n> b›\n\nc";
        "> > a|", "ctrl-shift-q" => "> a|";
        "> a|b", "ctrl-shift-0" => "a|b";
        "> [!NOTE]\n> a|", "ctrl-shift-q" => "> a|";
    );
    commands!(desk;
        "a|b", AlertNote => "> [!NOTE]\n> a|b";
        "> a|b\n> c", AlertTip => "> [!TIP]\n> a|b\n> c";
        "> [!NOTE]\n> a|b", AlertWarning => "> [!WARNING]\n> a|b";
        "> [!CAUTION]\n> a|b", AlertCaution => "a|b";
        "x\n> [!NOTE]\n> a|b\n# y", AlertNote => "x\n\na|b\n\n# y";
    );
}

#[gpui_kit::test]
async fn lists_are_made_and_unmade(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a|b", "ctrl-shift-8" => "- a|b";
        "|", "ctrl-shift-7" => "1. |";
        "a|b", "ctrl-shift-9" => "- [ ] a|b";
        "- a|\n- b", "ctrl-shift-8" => "a|\n\nb";
        "- a|\n- b\n\nc", "ctrl-shift-8" => "a|\n\nb\n\nc";
        // The whole list becomes another one, with what stands in its items.
        "- a\n- b|\n  c\n  - d\n- e", "ctrl-shift-7" => "1. a\n2. b|\n   c\n   - d\n3. e";
        "3. a\n4. b|\n   c", "ctrl-shift-8" => "- a\n- b|\n  c";
        "- [x] a|\n- [ ] b", "ctrl-shift-8" => "- a|\n- b";
        "- a|\n- b", "ctrl-shift-9" => "- [ ] a|\n- [ ] b";
        "- [x] a|", "ctrl-shift-7" => "1. a|";
        "- a\n  - b|\n  - c\n- d", "ctrl-shift-8" => "- a\n\n  b|\n\n  c\n\n- d";
        "‹a\n\nb\nc›", "ctrl-shift-7" => "‹1. a\n2. b\n3. c›";
        "x\n\na|\ny", "ctrl-shift-8" => "x\n\n- a|\n\ny";
        "# a|", "ctrl-shift-8" => "- a|";
        "- a\n- b|\n- c", "ctrl-shift-0" => "- a\n\nb|\n\n- c";
        "> a|", "ctrl-shift-8" => "> - a|";
        "```\na|\n```", "ctrl-shift-8" => "- ```\n  a|\n  ```";
        // Empty lines between the items.
        "- a|\n- b\n- c", "ctrl-alt-l" => "- a|\n\n- b\n\n- c";
        "- a|\n\n- b\n- c", "ctrl-alt-l" => "- a|\n- b\n- c";
        "> 1. a|\n> 2. b", "ctrl-alt-l" => "> 1. a|\n>\n> 2. b";
    );
    desk.set(|s| {
        s.bullet = "*".into();
        s.number_mark = ")".into();
        s.loose_lists = true;
    });
    keys!(desk;
        "a|", "ctrl-shift-8" => "* a|";
        "‹a\nb›", "ctrl-shift-7" => "‹1) a\n\n2) b›";
        "a|", "ctrl-shift-7 enter" => "1) a\n\n2) |";
    );
}

#[gpui_kit::test]
async fn code_formulas_and_other_blocks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "|", "ctrl-shift-k" => "```|\n\n```";
        "a|b\nc", "ctrl-shift-k" => "```|\nab\nc\n```";
        "```rust\na|\n```", "ctrl-shift-k" => "a|";
        "x\n```\na|\n\nb\n```\ny", "ctrl-shift-k" => "x\n\na|\n\nb\n\ny";
        "    a|\n    b", "ctrl-shift-k" => "a|\nb";
        "> a|", "ctrl-shift-k" => "> ```|\n> a\n> ```";
        "- a|\n- b", "ctrl-shift-k" => "- ```|\n  a\n  ```\n- b";
        "‹a\n\n- b›", "ctrl-shift-k" => "```|\na\n\n- b\n```";
        "```\n‹a›\n```", "ctrl-shift-0" => "‹a›";
        "|", "ctrl-alt-n" => "$$\n|\n$$";
        "a|b\n\nc", "ctrl-alt-n" => "ab\n\n$$\n|\n$$\n\nc";
        "‹x^2›", "ctrl-alt-n" => "$$\n|x^2\n$$";
        "$$\nx|\n$$", "ctrl-alt-n" => "x|";
        "|", "ctrl-alt-n ctrl-alt-n" => "|";
        "|", "ctrl-alt-h" => "<div>\n|\n</div>";
        "<div>\na|\n</div>", "ctrl-alt-h" => "a|";
        "- a|\n- b", "ctrl-alt-n" => "- a\n\n  $$\n  |\n  $$\n\n- b";
        "a|\nb", "ctrl-shift-u" => "a\nb\n\n---\n\n|";
        "|", "ctrl-shift-u" => "---\n\n|";
        "a\n\n---|", "ctrl-shift-u" => "a\n\n|";
        "a|\n\nb", "ctrl-shift-u" => "a\n\n---\n\n|\n\nb";
        "a|b", "ctrl-alt-y" => "---\n|\n---\n\nab";
        "---\na: 1\n---\n\nb|", "ctrl-alt-y" => "---\n|a: 1\n---\n\nb";
        "---\na: 1|\n---\n\nb", "ctrl-alt-y" => "a: 1|\n\nb";
    );
    desk.set(|s| s.front_matter = "+++".into());
    keys!(desk; "|", "ctrl-alt-y" => "+++\n|\n+++\n";);
}

#[gpui_kit::test]
async fn blocks_are_copied_added_and_taken_away(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a|b\nc\n\nd", "ctrl-alt-d" => "ab\nc\n\na|b\nc\n\nd";
        "a|\n# b", "ctrl-alt-d" => "a\n\na|\n\n# b";
        "- a\n- b|", "ctrl-alt-d" => "- a\n- b\n\n* a\n* b|";
        "1. a|", "ctrl-alt-d" => "1. a\n\n1) a|";
        "---\na: |1\n---\n", "ctrl-alt-d" => "---\na: |1\n---\n";
        "a|b\n\nc", "ctrl-shift-n" => "ab\n\n|\n\nc";
        "- a|\n- b\n", "ctrl-shift-n" => "- a\n- b\n\n|\n";
        "a|b\n# c", "ctrl-shift-n" => "ab\n\n|\n\n# c";
        "a\n\nb|b\n\nc", "ctrl-shift-d" => "a\n\n|c";
        "a\n\nb|b\n", "ctrl-shift-d" => "a|\n";
        "- a\n- b|\n\nc", "ctrl-shift-d" => "|c";
        "a|", "ctrl-shift-d" => "|";
        "‹a\n\nb›\n\nc", "ctrl-shift-d" => "|c";
    );
    commands!(desk;
        "- a|\n- b", ParagraphBefore => "- |\n\n  a\n- b";
        "> a|b", ParagraphAfter => "> ab\n>\n> |";
        "a\n\nb|", ParagraphBefore => "a\n\n|\n\nb";
        "- a|\n- b", ParagraphAfter => "- a\n\n  |\n\n- b";
    );
}

#[gpui_kit::test]
async fn formats_go_on_and_off(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "раз сло|во", "ctrl-b" => "раз **сло|во**";
        "раз |слово", "ctrl-b" => "раз **|слово**";
        "раз **сло|во**", "ctrl-b" => "раз сло|во";
        "раз |", "ctrl-b" => "раз **|**";
        "раз |", "ctrl-b ctrl-b" => "раз |";
        "раз |", "ctrl-i ctrl-b ctrl-b" => "раз *|*";
        "раз |", "ctrl-u ctrl-u" => "раз |";
        "a‹ b ›c", "ctrl-i" => "a‹ *b* ›c";
        "‹ab›", "ctrl-u" => "<u>‹ab›</u>";
        "<u>‹ab›</u>", "ctrl-u" => "‹ab›";
        "‹ab›", "ctrl-shift-h" => "<mark>‹ab›</mark>";
        "==‹ab›==", "ctrl-shift-h" => "‹ab›";
        "‹ab›", "ctrl-d" => "~~‹ab›~~";
        "‹ab›", "ctrl-`" => "`‹ab›`";
        "‹a **b** c›", "ctrl-`" => "`‹a b c›`";
        "‹a`b›", "ctrl-`" => "`` ‹a`b› ``";
        "‹ab›", "ctrl-shift-m" => "$‹ab›$";
        // A part of a dressed piece.
        "**раз ‹два› три**", "ctrl-b" => "**раз** ‹два› **три**";
        "**‹раз› два**", "ctrl-b" => "‹раз› **два**";
        "**раз** ‹два›", "ctrl-b" => "**раз** **‹два›**";
        "‹раз **два** три›", "ctrl-b" => "**‹раз два три›**";
        // Nothing crosses what is there.
        "‹раз **два› три**", "ctrl-i" => "*‹раз* ***два›* три**";
        "‹раз `два› три`", "ctrl-b" => "**‹раз `два› три`**";
        "‹раз [два› три](x)", "ctrl-b" => "**‹раз** [**два›** три](x)";
        // Line by line, cell by cell, without the marks of blocks.
        "# ‹раз\n\n- два\n\n> три›", "ctrl-b" => "# **‹раз**\n\n- **два**\n\n> **три›**";
        "# **‹раз**\n\n- **два›**", "ctrl-b" => "# ‹раз\n\n- два›";
        "| ‹a | b› |\n|---|---|", "ctrl-b" => "| **‹a** | **b›** |\n|---|---|";
        "```\n‹ab›\n```", "ctrl-b" => "```\n‹ab›\n```";
        // Clean again.
        "‹a **b *c*** <u>d</u> [e](f) `g`›", "ctrl-shift-r" => "‹a b c d e g›";
        "**a *b‹c›d* e**", "ctrl-shift-r" => "**a *b***‹c›***d* e**";
        "a ***b|c*** d", "ctrl-shift-r" => "a b|c d";
        // Links.
        "‹ab›", "ctrl-l" => "[ab](|)";
        "|", "ctrl-l" => "[|]()";
        "[a|b](c)", "ctrl-l" => "a|b";
        "‹https://a.b›", "ctrl-l" => "[|](https://a.b)";
    );
    commands!(desk;
        "x‹2›", Superscript => "x<sup>‹2›</sup>";
        "H<sub>‹2›</sub>O", Subscript => "H‹2›O";
    );
}

#[gpui_kit::test]
async fn colours(cx: &mut TestAppContext) {
    use crate::editor::formats::Paint::{Ground, Ink};
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for (before, paint, value, after) in [
        ("‹ab›", Ink, Some("#f00"), "<span style=\"color: #f00\">‹ab›</span>"),
        ("<span style=\"color: #f00\">‹ab›</span>", Ink, Some("#f00"), "‹ab›"),
        ("<span style=\"color: #f00\">‹ab›</span>", Ink, Some("#0f0"), "<span style=\"color: #0f0\">‹ab›</span>"),
        (
            "<span style=\"color: #f00\">‹ab›</span>",
            Ground,
            Some("#0f0"),
            "<span style=\"color: #f00; background-color: #0f0\">‹ab›</span>",
        ),
        (
            "<span style=\"color: #f00; background-color: #0f0\">a|b</span>",
            Ink,
            None,
            "<span style=\"background-color: #0f0\">a|b</span>",
        ),
        (
            "<span style=\"color: #f00\">a ‹b› c</span>",
            Ink,
            None,
            "<span style=\"color: #f00\">a</span> ‹b› <span style=\"color: #f00\">c</span>",
        ),
        ("‹a <span style=\"color: #f00\">b</span>›", Ink, Some("#0f0"), "<span style=\"color: #0f0\">‹a b›</span>"),
        ("a|b", Ground, Some("#0f0"), "<span style=\"background-color: #0f0\">a|b</span>"),
    ] {
        desk.page(before);
        desk.edit(|editor, cx| editor.paint_text(paint, value, cx));
        assert_eq!(desk.marked(), after, "{before}");
    }
}

#[gpui_kit::test]
async fn the_state_at_the_caret(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let mut on = |text: &str| {
        desk.page(text);
        let state = desk.edit(|editor, _| editor.format_state());
        let ids = crate::commands::COMMANDS.iter().map(|c| c.id).filter(|id| state.is_on(id) == Some(true));
        ids.map(|id| id.split_once('.').unwrap().1).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(on("a|b"), "plain");
    assert_eq!(on("## **a|b**"), "heading-2 strong");
    assert_eq!(on("> - [ ] <u>*a|b*</u>"), "quote task-list emphasis underline");
    assert_eq!(on("> [!TIP]\n> [a|b](c)"), "tip link");
    assert_eq!(on("1. a|\n\n2. b"), "ordered-list loose-list");
    assert_eq!(on("```\na|\n```"), "code");
    assert_eq!(on("**‹a** b›"), "plain");
    assert_eq!(on("| `a¦` |\n|---|"), "table code");
    assert_eq!(on("---\na: 1|\n---"), "front-matter");
}

#[gpui_kit::test]
async fn enter(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a|", "enter" => "a\n\n|";
        "a| b", "enter" => "a\n\n|b";
        "|a", "enter" => "\n\n|a";
        "a|\n\nb", "enter" => "a\n\n|\n\nb";
        "a|", "enter enter" => "a\n\n\n|";
        "a|", "shift-enter" => "a\n|";
        "a|", "shift-enter shift-enter" => "a\n\n|";
        "‹a\n\nb›c", "enter" => "\n\n|c";
        // Headings.
        "# a|b", "enter" => "# a\n\n|b";
        "# |ab", "enter" => "\n\n# |ab";
        "# a|", "enter" => "# a\n\n|";
        "# |", "enter" => "|";
        "a|\n===", "enter" => "a\n===\n\n|";
        "# a|b", "shift-enter" => "# a<br/>|b";
        // Lists.
        "- a|b\n- c", "enter" => "- a\n- |b\n- c";
        "- |a", "enter" => "- \n- |a";
        "1. a|\n2. b\n3. c", "enter" => "1. a\n2. |\n3. b\n4. c";
        "1. a|\n1. b", "enter" => "1. a\n1. |\n1. b";
        "9. a|\n10. b\n    c", "enter" => "9. a\n10. |\n11. b\n    c";
        "8. a|\n9. b\n   c", "enter" => "8. a\n9. |\n10. b\n    c";
        "3) a|", "enter" => "3) a\n4) |";
        "* a|", "enter" => "* a\n* |";
        "- a|\n\n- b", "enter" => "- a\n\n- |\n\n- b";
        "- [x] a|", "enter" => "- [x] a\n- [ ] |";
        "- a\n- |", "enter" => "- a\n\n|";
        "- a\n- |\n- b", "enter" => "- a\n\n|\n\n- b";
        "- a\n  - b\n  - |", "enter" => "- a\n  - b\n- |";
        "1. a\n   - b\n   - |\n2. c", "enter" => "1. a\n   - b\n2. |\n3. c";
        "- |", "enter" => "|";
        "- a|", "shift-enter" => "- a\n  |";
        "- a\n\n  b|", "enter" => "- a\n\n  b\n\n  |";
        "- a\n\n  b|", "enter enter" => "- a\n\n  b\n- |";
        "- a\n  b|", "enter" => "- a\n  b\n- |";
        // Quotes.
        "> a|", "enter" => "> a\n>\n> |";
        "> a|", "enter enter" => "> a\n\n|";
        "> a|\n>\n> b", "enter enter" => "> a\n\n|\n\n> b";
        "> |", "enter" => "|";
        "> a|", "shift-enter" => "> a\n> |";
        "> [!NOTE]|", "enter" => "> [!NOTE]\n> |";
        "> - a|", "enter" => "> - a\n> - |";
        "> - a\n> - |", "enter" => "> - a\n>\n> |";
        // What completes itself.
        "$$|", "enter" => "$$\n|\n$$";
        "```rust|", "enter" => "```rust\n|\n```";
        "- ~~~|", "enter" => "- ~~~\n  |\n  ~~~";
        "```|\n\n```js\na\n```", "enter" => "```\n|\n```\n\n```js\na\n```";
        "```js|\na\n```", "enter" => "```js\n|a\n```";
        "<div>|", "enter" => "<div>\n|\n</div>";
        "<br>|", "enter" => "<br>\n|";
        // Code.
        "```\n  a|\n```", "enter" => "```\n  a\n  |\n```";
        "```\n{|}\n```", "enter" => "```\n{\n    |\n}\n```";
        "```\na|\n```", "shift-enter" => "```\na\n```\n\n|";
        "```\na\n```|\nb", "enter" => "```\na\n```\n\n|\n\nb";
        "> ```\n> a|\n> ```", "enter" => "> ```\n> a\n> |\n> ```";
        "$$\na|\n$$", "enter" => "$$\na\n|\n$$";
    );
    keys!(desk;
        "|a|b|¦", "enter" => "|a|b|\n| --- | --- |\n| ¦ |  |";
        "| a¦ | b |\n|---|---|\n| c | d |", "enter" => "| a | b |\n|---|---|\n| c¦ | d |";
        "| a | b |\n|---|---|\n| c¦ | d |", "enter" => "| a | b |\n|---|---|\n| c | d |\n\n¦";
        "| a¦ |\n|---|\n\nb", "enter" => "| a |\n|---|\n\n¦b";
        "| a¦b |\n|---|", "shift-enter" => "| a<br/>¦b |\n|---|";
        "| a¦ |\n|---|", "ctrl-enter" => "| a |\n|---|\n| ¦  |";
    );
    // The source is written line by line.
    desk.press("ctrl-e");
    keys!(desk;
        "a|", "enter" => "a\n|";
        "- a|", "enter" => "- a\n- |";
    );
}

#[gpui_kit::test]
async fn tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "- a\n- |b\n  c\n- d", "tab" => "- a\n  - |b\n    c\n- d";
        "- |a\n- b", "tab" => "- |a\n- b";
        "1. a\n2. b|\n3. c", "tab" => "1. a\n   1. b|\n2. c";
        "1. a\n   1. x\n2. b|\n3. c", "tab" => "1. a\n   1. x\n   2. b|\n2. c";
        "- a\n  - b|\n  - c", "shift-tab" => "- a\n- b|\n  - c";
        "1. a\n   - b|\n   - c\n2. d", "shift-tab" => "1. a\n2. b|\n   - c\n3. d";
        "- a\n  1. b|\n  2. c", "shift-tab" => "- a\n- b|\n  1. c";
        "- a|", "shift-tab" => "- a|";
        "- a\n‹- b\n- c›\n- d", "tab" => "- a\n‹  - b\n  - c›\n- d";
        "**ab|**", "tab" => "**ab**|";
        "[ab|](c)", "tab" => "[ab](|c)";
        "[ab](c|)", "tab" => "[ab](c)|";
        "`ab|`", "tab" => "`ab`|";
        "a|", "tab" => "a   |";
        "a|", "ctrl-] ctrl-[" => "a|";
        "> a|", "ctrl-]" => ">     a|";
        "```\n‹a\nb›\n```", "tab" => "```\n‹    a\n    b›\n```";
        "> ```\n> ‹a›\n> ```", "tab shift-tab" => "> ```\n> ‹a›\n> ```";
        "```html\ndiv#a.b|\n```", "tab" => "```html\n<div id=\"a\" class=\"b\">|</div>\n```";
    );
    desk.set(|s| s.real_tabs = true);
    keys!(desk; "a|", "tab" => "a\t|";);
}

#[gpui_kit::test]
async fn the_caret_goes_from_cell_to_cell(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "| a¦ | b |\n|---|---|", "right" => "| a | ¦b |\n|---|---|";
        "| a | ¦b |\n|---|---|", "left" => "| a¦ | b |\n|---|---|";
        "| a | b¦ |\n|---|---|\n| c | d |", "right" => "| a | b |\n|---|---|\n| ¦c | d |";
        "| a | b |\n|---|---|\n| ¦c | d |", "left" => "| a | b¦ |\n|---|---|\n| c | d |";
        "| a | b¦ |\n|---|---|", "right" => "| a | b¦ |\n|---|---|";
        "x\n\n| ¦a |\n|---|", "left" => "x\n¦\n| a |\n|---|";
        "| ab | ¦c |\n|---|---|", "ctrl-left" => "| ab¦ | c |\n|---|---|";
        // Whatever is written stays in a cell that can be seen.
        "| a | b¦ |\n|---|---|", "home 'x" => "| a | x¦b |\n|---|---|";
        "| ¦a | b |\n|---|---|", "home end 'x" => "| ax¦ | b |\n|---|---|";
        "x¦\n\n| a |\n|---|\n| b |", "ctrl-end 'x" => "x\n\n| a |\n|---|\n| bx¦ |";
        "| a¦ |\n|---|", "ctrl-home 'x" => "| x¦a |\n|---|";
        "¦| a |\n|---|", "'x" => "| x¦a |\n|---|";
        "| a |¦\n|---|", "'x" => "| ax¦ |\n|---|";
        // A bar is a letter there.
        "| a¦ |\n|---|", "'|" => "| a\\|¦ |\n|---|";
        "| a\\¦ |\n|---|", "'|" => "| a\\|¦ |\n|---|";
        // Over several cells.
        "| ‹a | b› |\n|---|---|", "'x" => "| x¦ |  |\n|---|---|";
        "| a‹b | c |\n|---|---|\n| d |› e |", "'x" => "| ax¦ |  |\n|---|---|\n|  | e |";
        // Word by word, but not over the bars.
        "| a b¦ | c |\n|---|---|", "ctrl-backspace" => "| a ¦ | c |\n|---|---|";
        "| a | ¦c |\n|---|---|", "ctrl-backspace" => "| a¦ | c |\n|---|---|";
        "| a¦ | c |\n|---|---|", "ctrl-delete" => "| a¦ | c |\n|---|---|";
        "| ¦a | c |\n|---|---|", "ctrl-delete" => "| ¦ | c |\n|---|---|";
        // A row above; before the head stands an empty line.
        "| a |\n|---|\n| b¦ |", "ctrl-shift-enter" => "| a |\n|---|\n| ¦  |\n| b |";
        "| a¦ |\n|---|", "ctrl-shift-enter" => "¦\n| a |\n|---|";
    );
    super::on_clipboard(&mut desk, "1 | 2\n3", None);
    keys!(desk; "| a¦ |\n|---|", "ctrl-v" => "| a1 \\| 2<br/>3¦ |\n|---|";);
}

#[gpui_kit::test]
async fn words_go_without_halves_of_marks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a b|", "ctrl-backspace" => "a |";
        "a |b", "ctrl-delete" => "a |";
        "- [ ] |a", "ctrl-backspace" => "|a";
        "- [ ] a|", "ctrl-backspace" => "- [ ] |";
        "a\n\n|b", "ctrl-backspace" => "a|b";
        "a|\n\nb", "ctrl-delete" => "a|b";
        "**ab|** c", "ctrl-backspace" => "| c";
        "> a\n> b|", "ctrl-shift-enter" => "> a\n> |\n> b";
        "a\nb|", "ctrl-shift-enter" => "a\n|\nb";
    );
}

#[gpui_kit::test]
async fn comments_stand_before_blanks_of_any_length(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    // A blank of one byte above one of two: the second line may not be cut inside of its blank.
    keys!(desk; "‹ a\n\u{A0}b›", "ctrl-/" => "‹ <!-- a -->\n<!-- \u{A0}b -->›";);
}

#[gpui_kit::test]
async fn backspace_and_delete(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "a\n\n|b", "backspace" => "a|b";
        "a\n\n\n|b", "backspace" => "a\n\n|b";
        "a\n|b", "backspace" => "a|b";
        "a\n\n|", "backspace" => "a|";
        "# |a", "backspace" => "|a";
        "a\n\n# |b", "backspace backspace" => "a|b";
        "> |a\n> b", "backspace" => "|a\nb";
        "> a\n>\n> |b", "backspace" => "> a|b";
        "> [!NOTE]\n> |a", "backspace" => "> |a";
        "- |a\n- b", "backspace" => "|a\n\n- b";
        "- a\n- |b", "backspace" => "- a\n\n  |b";
        "- a\n- |b", "backspace backspace" => "- a|b";
        "1. a\n2. |\n3. b", "backspace backspace" => "1. a|\n2. b";
        "- a\n  - |b", "backspace" => "- a\n\n  |b";
        "- [ ] |a", "backspace" => "|a";
        "[^1]: |a", "backspace" => "|a";
        "```\n|a\nb\n```", "backspace" => "|a\nb";
        "```\na\n|b\n```", "backspace" => "```\na|b\n```";
        "```\na\n```\n\n|", "backspace" => "```\na|\n```";
        "```\na\n```\n\n|b", "backspace" => "```\na|\n```\n\nb";
        "$$\n|\n$$", "backspace" => "|";
        "a\n\n---\n\n|b", "backspace" => "a\n\n|b";
        "![a](b)|", "backspace" => "‹![a](b)›";
        "![a](b)|", "backspace backspace" => "|";
        "**‹ab›** c", "backspace" => "| c";
        "(|)", "backspace" => "|";
        "**|**", "backspace" => "*|*";
        "(|)", "delete" => "|";
        "a|\n\nb", "delete" => "a|b";
        "a|\n\n## b", "delete" => "a|b";
        "a|\n\n- b\n- c", "delete" => "a|b\n- c";
        "a|\n\n```\nb\n```", "delete" => "a|\n\n```\nb\n```";
        "a\n\n|\n\n# b", "delete" => "a\n\n|# b";
        "> a|\n> b", "delete" => "> a|b";
        "```\na|\n```", "delete" => "```\na|\n```";
        "‹1. a\n›2. b\n3. c", "delete" => "|1. b\n2. c";
        "1. a\n‹2. b\n›3. c", "delete" => "1. a\n|2. c";
    );
    keys!(desk;
        "| a | ¦b |\n|---|---|", "backspace" => "| a¦ | b |\n|---|---|";
        "| ¦  |\n|---|\n|  |", "backspace" => "|";
        "| a¦ |\n|---|", "delete" => "| a¦ |\n|---|";
        "| ‹a | b› |\n|---|---|", "delete" => "| ‹ | › |\n|---|---|";
        "| a |\n|---|\n‹| b |›\n| c |", "delete delete" => "| a¦ |\n|---|\n| c |";
    );
}

#[gpui_kit::test]
async fn pairs(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "|", "'(" => "(|)";
        "|", "'(a)" => "(a)|";
        "|", "'\"" => "\"|\"";
        "|", "'don't" => "don't|";
        "|", "'*" => "*|*";
        "|", "'*·a" => "* a|";
        "|", "'**a**" => "**a**|";
        "|", "'***" => "***|";
        "a |", "'***a***" => "a ***a***|";
        "|", "'~~a~~" => "~~a~~|";
        "|", "'~~~" => "~~~|";
        "|", "'```" => "```|";
        "|", "'$$" => "$$|";
        "a|", "'*" => "a*|";
        "\\|", "'*" => "\\*|";
        "snake|", "'_" => "snake_|";
        "`a |`", "'*" => "`a *|`";
        "```\n|\n```", "'*(" => "```\n*(|)\n```";
        "‹ab›", "'(" => "(‹ab›)";
        "‹ab›", "'**" => "**‹ab›**";
        "‹ab›", "'«" => "«‹ab›»";
        "‹a\n\nb›", "'*" => "*|";
        "|b", "'(" => "(|b";
    );
    desk.set(|s| (s.pair_marks, s.pair_quotes) = (false, false));
    keys!(desk;
        "|", "'*\"(" => "*\"(|)";
    );
    desk.set(|s| s.pair_brackets = false);
    keys!(desk; "|", "'(" => "(|";);
}

#[gpui_kit::test]
async fn everything_is_selected_in_steps(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "# a|b\n\nc", "ctrl-a" => "# ‹ab›\n\nc";
        "# a|b\n\nc", "ctrl-a ctrl-a" => "‹# ab\n\nc›";
        "```\na|\nb\n```\n\nc", "ctrl-a" => "```\n‹a\nb›\n```\n\nc";
        "| a¦ | b |\n|---|---|\n\nc", "ctrl-a" => "| ‹a› | b |\n|---|---|\n\nc";
        "| a¦ | b |\n|---|---|\n\nc", "ctrl-a ctrl-a" => "‹| a | b |\n|---|---|›\n\nc";
        "| a¦ | b |\n|---|---|\n\nc", "ctrl-a ctrl-a ctrl-a" => "‹| a | b |\n|---|---|\n\nc›";
    );
}

#[gpui_kit::test]
async fn tasks_hang_together(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk; "- [ ] a|\n  - [ ] b", "ctrl-space" => "- [x] a|\n  - [ ] b";);
    desk.set(|s| s.link_tasks = true);
    keys!(desk;
        "- [ ] a|\n  - [ ] b\n  - [ ] c", "ctrl-space" => "- [x] a|\n  - [x] b\n  - [x] c";
        "- [ ] a\n  - [ ] b|\n  - [x] c", "ctrl-space" => "- [x] a\n  - [x] b|\n  - [x] c";
        "- [x] a\n  - [x] b|\n  - [x] c", "ctrl-space" => "- [ ] a\n  - [ ] b|\n  - [x] c";
    );
}

#[gpui_kit::test]
async fn lists_under_what_is_typed(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "|", "'/ 'спис enter" => "- |";
        "а\n\n|\n\nб", "'/ 'h2 enter" => "а\n\n## |\n\nб";
        "|", "'/ 'заг down enter" => "## |";
        "|", "'/ 'спис down up enter" => "- |";
        "|", "'/ 'цит backspace backspace backspace 'цит enter" => "> |";
        "|", "'/ 'задач enter 'a" => "- [ ] a|";
        "|", "'/ 'spsk enter" => "/spsk\n\n|";
        // Esc closes the list, and it stays closed.
        "|", "'/ escape 'x enter" => "/x\n\n|";
        // Only in an empty paragraph.
        "a |", "'/ enter" => "a /\n\n|";
        "a |", "':tac enter" => "a :taco:|";
        "|", "'/ 'спис tab enter" => "1. |";
        "a|", "':tac enter" => "a:tac\n\n|";
        "в 12|", "':3 enter" => "в 12:3\n\n|";
        "|", "'``` 'rus enter 'a" => "```rust\na|\n```";
        "|", "'~~~ 'pyth enter 'a" => "~~~python\na|\n~~~";
        "a|", "ctrl-shift-t '2x2 enter 'b" => "a\n\n| b¦    |     |\n| --- | --- |\n|     |     |";
        "|", "ctrl-shift-t down left tab right enter" => "| ¦    |     |     |\n| --- | --- | --- |\n|     |     |     |\n|     |     |     |\n|     |     |     |\n|     |     |     |";
        "a|", "ctrl-shift-t escape 'b" => "ab|";
    );
}

#[gpui_kit::test]
async fn sections_change_places(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    keys!(desk;
        "# A\n\none\n\n# B\n\ntw|o\n", "ctrl-shift-up" => "# B\n\ntw|o\n\n# A\n\none\n";
        "# A\n\n|one\n\n# B\n\ntwo", "ctrl-shift-down" => "# B\n\ntwo\n\n# A\n\n|one";
        "# A\none|\n# B\ntwo", "ctrl-shift-down" => "# B\ntwo\n\n# A\none|";
        "# |A\n\n## a\n\n# B\n", "ctrl-shift-down ctrl-shift-up" => "# |A\n\n## a\n\n# B\n";
        "# A\n\n## |a\n\n# B\n\n## b\n", "ctrl-shift-down" => "# A\n\n## |a\n\n# B\n\n## b\n";
        "|no heading\n\n# A\n", "ctrl-shift-down" => "|no heading\n\n# A\n";
    );
    // What was folded stays so.
    desk.page("# A|\n\none\n\n# B\n\ntwo\n").press("ctrl-shift-[ ctrl-shift-down");
    assert_eq!(desk.edit(|editor, _| editor.folded()), [4]);
    desk.press("ctrl-shift-up");
    assert_eq!(desk.edit(|editor, _| editor.folded()), [0]);
}
mod tables;

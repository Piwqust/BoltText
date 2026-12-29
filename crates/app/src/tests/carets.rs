//! Several carets at once.

use gpui_kit::{
    ClipboardItem, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, point, px,
};

use super::*;

/// The text with "|" where the carets are, the one that is followed as "¦".
fn seen(desk: &mut Desk<'_>) -> String {
    desk.edit(|editor, _| {
        let mut text = editor.rope().to_string();
        let mut all: Vec<(usize, char)> = editor.other_carets().into_iter().map(|at| (at, '|')).collect();
        all.push((editor.caret(), '¦'));
        all.sort_unstable();
        all.into_iter().rev().for_each(|(at, sign)| text.insert(at, sign));
        text
    })
}

impl Desk<'_> {
    pub(super) fn mouse(&mut self, event: impl InputEvent) {
        let event = event.to_platform_input();
        self.cx.update_window(self.window, |_, window, cx| window.dispatch_event(event, cx)).expect("the window");
        self.settle();
    }

    pub(super) fn mouse_down(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.mouse(MouseMoveEvent { position, pressed_button: None, modifiers });
        let button = MouseButton::Left;
        self.mouse(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
    }

    pub(super) fn mouse_move(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.mouse(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), modifiers });
    }

    pub(super) fn mouse_up(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.mouse(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 });
    }

    /// Where this place of the text is in the window.
    fn place(&mut self, at: usize) -> Point<Pixels> {
        let editor = self.editor();
        let window = self.window;
        let spot = self
            .cx
            .update_window(window, |_, window, cx| editor.update(cx, |editor, cx| editor.spot_of(at, window, cx)));
        let spot = spot.expect("the window").expect("it is on the screen");
        point(spot.left() + px(1.0), spot.center().y)
    }
}

async fn code<'a>(dir: &tempfile::TempDir, text: &str, cx: &'a mut TestAppContext) -> Desk<'a> {
    let path = dir.path().join("a.rs");
    std::fs::write(&path, text).unwrap();
    open(dir.path(), &[&path], cx).await
}

#[gpui_kit::test]
async fn letters_are_written_at_every_caret(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "one\ntwo\nthree\n", cx).await;
    desk.press("ctrl-alt-down ctrl-alt-down");
    assert_eq!(seen(&mut desk), "|one\n|two\n¦three\n");
    desk.write("a").write("b");
    assert_eq!(seen(&mut desk), "ab|one\nab|two\nab¦three\n");
    desk.press("end").write(";").press("home delete right backspace");
    assert_eq!(seen(&mut desk), "|one;\n|two;\n¦three;\n");
    desk.press("enter");
    assert_eq!(seen(&mut desk), "\n|one;\n\n|two;\n\n¦three;\n");
    desk.press("escape").write("x");
    assert_eq!(seen(&mut desk), "\none;\n\ntwo;\n\nx¦three;\n", "only one is left");
}

#[gpui_kit::test]
async fn what_was_written_at_every_caret_is_taken_back_at_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "one\ntwo\n", cx).await;
    desk.press("ctrl-alt-down").write("a").write("b").write("c");
    assert_eq!(seen(&mut desk), "abc|one\nabc¦two\n");
    desk.press("ctrl-z");
    assert_eq!(seen(&mut desk), "|one\n¦two\n", "a word is one step, and the carets come back with it");
    assert!(desk.edit(|editor, _| !editor.is_changed()));
    desk.press("ctrl-y");
    assert_eq!(seen(&mut desk), "abc|one\nabc¦two\n");
    desk.write("d");
    assert_eq!(seen(&mut desk), "abcd|one\nabcd¦two\n");
}

#[gpui_kit::test]
async fn the_same_words_are_changed_together(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "let имя = 1;\nprint(имя, имя);\n", cx).await;
    desk.press("ctrl-right ctrl-d ctrl-d");
    assert_eq!(desk.edit(|editor, _| editor.caret_count()), 2);
    desk.press("ctrl-d ctrl-d");
    assert_eq!(desk.edit(|editor, _| editor.caret_count()), 3, "there are no more of them");
    desk.write("x");
    assert_eq!(seen(&mut desk), "let x| = 1;\nprint(x|, x¦);\n");
    desk.press("ctrl-z escape ctrl-home ctrl-right ctrl-f2").write("name");
    assert_eq!(seen(&mut desk), "let name¦ = 1;\nprint(name|, name|);\n");
}

#[gpui_kit::test]
async fn carets_that_meet_become_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "ab\ncd\n", cx).await;
    desk.press("ctrl-alt-down ctrl-shift-k");
    assert_eq!(seen(&mut desk), "¦");
    desk.press("ctrl-z");
    assert_eq!(seen(&mut desk), "|ab\n¦cd\n");
    desk.press("backspace");
    assert_eq!(seen(&mut desk), "|ab¦cd\n");
    desk.press("shift-left shift-left shift-left").write("x");
    assert_eq!(seen(&mut desk), "x¦cd\n");
}

#[gpui_kit::test]
async fn lines_are_copied_and_dealt_out(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "one 1\ntwo 2\nsix 6\n", cx).await;
    desk.press("ctrl-shift-end shift-alt-i");
    // The last line is empty and was not selected as a whole.
    assert_eq!(seen(&mut desk), "one 1|\ntwo 2|\nsix 6¦\n");
    desk.press("shift-left ctrl-x backspace home ctrl-v").write("=");
    assert_eq!(seen(&mut desk), "1=|one\n2=|two\n6=¦six\n");
    desk.cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string("a".into())));
    desk.press("ctrl-v");
    assert_eq!(seen(&mut desk), "1=a|one\n2=a|two\n6=a¦six\n");
}

#[gpui_kit::test]
async fn lines_with_two_carets_are_changed_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "a a\nb\n", cx).await;
    desk.press("ctrl-d ctrl-d");
    assert_eq!(desk.edit(|editor, _| editor.caret_count()), 2);
    desk.press("ctrl-/");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "// a a\nb\n");
    desk.press("ctrl-/ ctrl-]");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "    a a\nb\n");
    desk.press("ctrl-[ tab");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "    a a\nb\n");
}

#[gpui_kit::test]
async fn markdown_is_dressed_at_every_caret(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("- кот и кот\n- кот").press("ctrl-home ctrl-right alt-j ctrl-f2 ctrl-b");
    let text = desk.edit(|editor, _| editor.rope().to_string());
    assert_eq!(text, "- **кот** и **кот**\n- **кот**");
    desk.press("ctrl-z right enter").write("да");
    let text = desk.edit(|editor, _| editor.rope().to_string());
    assert_eq!(text, "- кот\n- даи кот\n- да\n- кот\n- да");
    desk.press("ctrl-z ctrl-z");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "- кот и кот\n- кот");
}

#[gpui_kit::test]
async fn nothing_is_written_at_several_carets_where_nothing_may_be(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "one\ntwo\n", cx).await;
    desk.edit(|editor, _| editor.file.readonly = true);
    desk.press("ctrl-alt-down").write("a").press("backspace enter ctrl-x ctrl-shift-k tab");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "one\ntwo\n");
}

/// The mouse with Alt: one more caret, one less, and a rectangle.
#[gpui_kit::test]
async fn the_mouse_puts_carets_and_selects_a_rectangle(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = code(&dir, "abcdef\nab\nabcdef\n", cx).await;
    let (one, two, three) = (desk.place(1), desk.place(8), desk.place(14));
    let alt = Modifiers { alt: true, ..Modifiers::default() };
    let click = |desk: &mut Desk<'_>, at| {
        desk.mouse_down(at, alt);
        desk.mouse_up(at, alt);
    };
    desk.mouse_down(one, Default::default());
    desk.mouse_up(one, Default::default());
    click(&mut desk, two);
    click(&mut desk, three);
    assert_eq!(seen(&mut desk), "a|bcdef\na|b\nabcd¦ef\n");
    click(&mut desk, two);
    assert_eq!(seen(&mut desk), "a|bcdef\nab\nabcd¦ef\n");
    let both = Modifiers { shift: true, ..alt };
    desk.mouse_down(one, both);
    desk.mouse_move(three, both);
    desk.mouse_up(three, both);
    desk.write("-");
    assert_eq!(seen(&mut desk), "a-|ef\na-|\na-¦ef\n", "a short line gives what it has");
}

#[gpui_kit::test]
async fn what_is_selected_is_pulled_by_its_ends(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("один два три четыре\n\nпять шесть");
    let balls = |desk: &mut Desk<'_>| desk.edit(|editor, _| editor.balls());
    assert_eq!(balls(&mut desk), [None, None], "nothing is selected");
    desk.press("ctrl-home ctrl-right shift-ctrl-right shift-ctrl-right");
    desk.settle();
    let text = |desk: &mut Desk<'_>| desk.edit(|editor, _| (editor.selected_text(), editor.caret()));
    let before = text(&mut desk);
    assert_eq!(before.0.trim_end(), "два три");
    let none = Modifiers::default();
    let [Some(start), Some(end)] = balls(&mut desk) else { panic!("two handles") };
    assert!(start.x < end.x && start.y < end.y, "one stands above the line, the other one below it");

    // To take one of them changes nothing yet.
    desk.mouse_down(end, none);
    assert_eq!(text(&mut desk), before);
    desk.mouse_move(point(end.x + px(400.0), end.y), none);
    assert_eq!(text(&mut desk).0, "два три четыре");
    desk.mouse_up(point(end.x + px(400.0), end.y), none);

    // The other end stays now, and the caret goes along with the hand.
    let [Some(start), _] = balls(&mut desk) else { panic!("two handles") };
    desk.mouse_down(start, none);
    desk.mouse_move(point(start.x - px(400.0), start.y), none);
    desk.mouse_up(point(start.x - px(400.0), start.y), none);
    assert_eq!(text(&mut desk), ("один два три четыре".to_string(), 0));

    // Past the other end it goes on from there.
    let [Some(start), Some(end)] = balls(&mut desk) else { panic!("two handles") };
    desk.mouse_down(start, none);
    desk.mouse_move(point(end.x + px(200.0), end.y + px(60.0)), none);
    desk.mouse_up(point(end.x + px(200.0), end.y + px(60.0)), none);
    assert!(text(&mut desk).0.contains("пять"));

    // A click beside them begins anew, as ever, and without the setting there are none.
    desk.press("ctrl-a");
    desk.settle();
    assert!(balls(&mut desk).iter().all(Option::is_some));
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.selection_ends = false));
    desk.settle();
    assert_eq!(balls(&mut desk), [None, None]);
}

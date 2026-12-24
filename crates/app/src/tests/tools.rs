//! What floats over the text, with real keys and a real mouse.

use gpui_kit::TestAppContext;

use super::open;

#[gpui_kit::test]
async fn a_window_with_fields_gives_the_keys_back(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("слово ").press("ctrl-shift-i").write("a.png").press("escape");
    assert_eq!(desk.write("и").text(), "слово и|");
    desk.press("ctrl-shift-i").write("a.png").press("enter");
    assert_eq!(desk.write("!").text(), "слово и![](a.png)!|");
    // The text is shown as its source: there is no place for the window.
    desk.press("ctrl-shift-i ctrl-e");
    desk.settle();
    assert_eq!(desk.write("?").text(), "слово и![](a.png)!?|");
    assert_eq!(desk.press("ctrl-shift-i").text(), "слово и![](a.png)!?![](|)");
}

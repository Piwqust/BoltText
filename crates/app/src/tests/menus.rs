//! The menu behind the button at the top left, as a hand walks through it, and the icons in the line at the bottom.

#![cfg_attr(target_os = "macos", allow(dead_code))]

use std::time::Duration;

use gpui_kit::{Bounds, Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, TestAppContext, point, px};

use super::*;
use crate::settings::Rail;

/// The menus that are open, the large one first: what each is called and where it is.
fn menus(desk: &mut Desk<'_>) -> Vec<(String, Bounds<Pixels>)> {
    let all = desk.cx.update_window(desk.window, |_, window, _| window.find_all("popup-menu")).expect("the window");
    all.iter().map(|menu| (menu.label().unwrap_or_default().to_string(), menu.bounds())).collect()
}

/// What the submenu that is open is called.
fn open_one(desk: &mut Desk<'_>) -> Option<String> {
    menus(desk).get(1).map(|menu| menu.0.clone())
}

impl Desk<'_> {
    /// The pointer goes there, nothing is pressed.
    fn point_to(&mut self, position: Point<Pixels>) {
        self.mouse(MouseMoveEvent { position, pressed_button: None::<MouseButton>, modifiers: Modifiers::default() });
    }

    /// It goes there in a straight line, as a hand does.
    fn walk(&mut self, from: Point<Pixels>, to: Point<Pixels>, steps: usize) {
        for step in 1..=steps {
            self.point_to(from + (to - from) * (step as f32 / steps as f32));
        }
    }

    fn rest(&mut self, milliseconds: u64) {
        self.cx.executor().advance_clock(Duration::from_millis(milliseconds));
        self.settle();
    }

    fn tap(&mut self, position: Point<Pixels>) {
        self.mouse_down(position, Modifiers::default());
        self.mouse_up(position, Modifiers::default());
    }
}

/// The middle of a row of the large menu.
fn row(menu: Bounds<Pixels>, n: usize) -> Point<Pixels> {
    menu.origin + point(px(70.0), px(4.0 + 13.0 + 28.0 * n as f32))
}

const BUTTON: Point<Pixels> = point(px(21.0), px(17.0));

// The menus of a Mac stand at the top of the screen.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
async fn the_button_of_the_menu_closes_it_too(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("текст");
    for _ in 0..2 {
        desk.tap(BUTTON);
        assert_eq!(menus(&mut desk).len(), 1, "it opens");
        desk.tap(BUTTON);
        desk.rest(400);
        assert_eq!(menus(&mut desk).len(), 0, "and does not come back by itself");
    }
    // A press beside it closes it, and the button opens it anew.
    desk.tap(BUTTON);
    desk.tap(point(px(500.0), px(400.0)));
    desk.rest(400);
    assert_eq!(menus(&mut desk).len(), 0);
    desk.tap(BUTTON);
    assert_eq!(menus(&mut desk).len(), 1);
}

// The menus of a Mac stand at the top of the screen.
#[cfg(not(target_os = "macos"))]
#[gpui_kit::test]
async fn a_submenu_waits_for_a_hand_that_comes_across(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("текст");
    desk.tap(BUTTON);
    let large = menus(&mut desk)[0].1;
    desk.walk(point(px(60.0), px(20.0)), row(large, 0), 6);
    desk.rest(300);
    let file = crate::commands::group_title("file");
    assert_eq!(open_one(&mut desk).as_deref(), Some(file));
    let inside = menus(&mut desk)[1].1;

    // Down to the right, over three other rows and a line between the two menus.
    let to = point(inside.left() + px(30.0), row(large, 0).y + px(130.0));
    desk.walk(row(large, 0), to, 24);
    assert_eq!(open_one(&mut desk).as_deref(), Some(file), "it is still the one that was aimed at");
    desk.rest(400);
    assert_eq!(open_one(&mut desk).as_deref(), Some(file));

    // Straight down it is the next row at once.
    desk.point_to(row(large, 0));
    desk.walk(row(large, 0), row(large, 1), 6);
    let edit = crate::commands::group_title("edit");
    assert_eq!(open_one(&mut desk).as_deref(), Some(edit));

    // Whoever stops on the way means the row that is under the pointer.
    let from = row(large, 1);
    desk.walk(from, from + point(px(40.0), px(28.0 * 3.0)), 10);
    assert_eq!(open_one(&mut desk).as_deref(), Some(edit));
    desk.rest(400);
    assert_eq!(open_one(&mut desk).as_deref(), Some(crate::commands::group_title("window")));

    // Back to the left nobody goes to the submenu.
    let from = row(large, 4) + point(px(60.0), px(0.0));
    desk.walk(from, row(large, 5) - point(px(40.0), px(0.0)), 8);
    assert_eq!(open_one(&mut desk).as_deref(), Some(crate::commands::group_title("theme")));
}

#[gpui_kit::test]
async fn the_icons_at_the_bottom_open_the_panel_and_close_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("текст");
    desk.settle();
    let high = desk.with(|_, window, _| crate::frame::room(window).height);
    let files = point(px(20.0), high - px(12.0));
    let is_open = |desk: &mut Desk<'_>| desk.cx.update(|cx| cx.global::<Settings>().sidebar);
    assert!(!is_open(&mut desk));
    desk.tap(files);
    desk.rest(400);
    assert!(is_open(&mut desk));
    // The same place again.
    desk.tap(files);
    desk.rest(400);
    assert!(!is_open(&mut desk));

    // The command takes them away and brings them back.
    let rail = |desk: &mut Desk<'_>| desk.cx.update(|cx| cx.global::<Settings>().rail);
    desk.dispatch(workspace::ToggleIcons);
    desk.settle();
    assert_eq!(rail(&mut desk), Rail::Hidden);
    desk.tap(files);
    assert!(!is_open(&mut desk), "nothing is there any more");
    desk.dispatch(workspace::ToggleIcons);
    assert_eq!(rail(&mut desk), Rail::Bottom);
}

#[gpui_kit::test]
async fn a_text_becomes_markdown_from_the_menu(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "слово").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&path], cx).await;
    assert!(!desk.edit(|editor, _| editor.is_markdown()));
    desk.dispatch(workspace::TurnIntoMarkdown);
    desk.settle();
    assert!(desk.edit(|editor, _| editor.is_markdown()));
    desk.press("ctrl-a ctrl-b");
    assert_eq!(desk.edit(|editor, _| editor.rope().to_string()), "**слово**");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "слово", "the file is as it was until it is saved");
}

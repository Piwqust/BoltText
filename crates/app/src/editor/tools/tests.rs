//! The tools with a real mouse, in a window that is drawn nowhere.

use std::path::Path;

use gpui_kit::{
    AppContext as _, ClipboardItem, FileDropEvent, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, TestAppContext,
};

use super::*;
use crate::tests::{Desk, open};

impl Desk<'_> {
    fn tell(&mut self, event: impl InputEvent) {
        let event = event.to_platform_input();
        self.cx.update_window(self.window, |_, window, cx| window.dispatch_event(event, cx)).expect("the window");
        self.settle();
    }

    fn hover(&mut self, at: Point<Pixels>) {
        self.tell(MouseMoveEvent { position: at, pressed_button: None, modifiers: Modifiers::default() });
    }

    fn hold(&mut self, at: Point<Pixels>) {
        self.hover(at);
        self.tell(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        });
    }

    fn pull(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                let event = gpui_kit::ModifiersChangedEvent { modifiers, capslock: Default::default() };
                window.dispatch_event(event.to_platform_input(), cx)
            })
            .expect("the window");
        self.tell(MouseMoveEvent { position: at, pressed_button: Some(MouseButton::Left), modifiers });
    }

    fn let_go(&mut self, at: Point<Pixels>, modifiers: Modifiers) {
        self.tell(MouseUpEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1 });
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.hold(at);
        self.let_go(at, Modifiers::default());
    }

    /// Clicks quickly one after another.
    fn clicks(&mut self, at: Point<Pixels>, count: usize) {
        for click_count in 1..=count {
            let (position, modifiers, button) = (at, Modifiers::default(), MouseButton::Left);
            self.tell(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
            self.tell(MouseUpEvent { button, position, modifiers, click_count });
        }
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.hold(from);
        self.pull(point(from.x + px(8.0), from.y + px(8.0)), Modifiers::default());
        self.pull(to, Modifiers::default());
        self.let_go(to, Modifiers::default());
    }

    fn ask<R>(&mut self, act: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> R) -> R {
        self.settle();
        let editor = self.editor();
        let window = self.window;
        self.cx
            .update_window(window, |_, window, cx| editor.update(cx, |e, cx| act(e, window, cx)))
            .expect("the window")
    }

    /// The middle of the letter at this place in the text.
    fn spot(&mut self, at: usize) -> Point<Pixels> {
        let spot = self.ask(|e, window, cx| e.window_spot(at, window, cx)).expect("on the screen");
        point(spot.left() + px(1.0), spot.center().y)
    }

    /// What was drawn last of all.
    fn card(&mut self) -> Bounds<Pixels> {
        self.settle();
        self.ask(|e, _, _| e.tools.cards.last().copied()).expect("something that floats")
    }

    fn plain(&mut self) -> String {
        self.edit(|editor, _| editor.rope().to_string())
    }

    /// Goes over a block and gives back the place of its handle.
    fn handle(&mut self, line: usize) -> Point<Pixels> {
        let at = self.ask(|e, _, _| e.box_of(&(line..line + 1))).expect("on the screen");
        self.hover(point(at.left() + px(30.0), at.center().y));
        self.ask(|e, _, _| e.handle_box(line)).expect("a handle").center()
    }

    fn undo(&mut self) -> String {
        self.press("ctrl-z");
        self.plain()
    }
}

/// The button of a bar with this number, if `lines` thin lines stand before it.
fn of_bar(bar: Bounds<Pixels>, number: usize, lines: usize) -> Point<Pixels> {
    point(bar.left() + px(4.0 + 28.0 * number as f32 + 7.0 * lines as f32 + 14.0), bar.center().y)
}

fn picture(path: &Path, width: u32, height: u32) {
    image::RgbaImage::from_pixel(width, height, image::Rgba([90, 120, 160, 255])).save(path).unwrap();
}

#[gpui_kit::test]
async fn blocks_are_moved_and_turned(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "один\n\n- два\n- три\n\nчетыре";
    desk.new_page(text);
    let (from, last) = (desk.handle(0), desk.spot(text.len()));
    desk.drag(from, point(last.x, last.y + px(30.0)));
    assert_eq!(desk.plain(), "- два\n- три\n\nчетыре\n\nодин");
    assert_eq!(desk.undo(), text);
    let (from, first) = (desk.handle(5), desk.spot(0));
    desk.drag(from, point(first.x, first.y - px(20.0)));
    assert_eq!(desk.plain(), "четыре\n\nодин\n\n- два\n- три");
    assert_eq!(desk.undo(), text);
    // A press alone opens the menu: the third picture in its first row is a heading of the second level.
    let handle = desk.handle(5);
    desk.click(handle);
    let menu = desk.card();
    desk.click(point(menu.left() + px(6.0 + 30.0 * 2.5), menu.top() + px(21.0)));
    assert_eq!(desk.plain(), "один\n\n- два\n- три\n\n## четыре");
    assert_eq!(desk.undo(), text);
    // The last line of the menu deletes.
    let handle = desk.handle(2);
    desk.click(handle);
    let menu = desk.card();
    desk.click(point(menu.center().x, menu.bottom() - px(20.0)));
    assert_eq!(desk.plain(), "один\n\nчетыре");
    assert_eq!(desk.undo(), text);
    // Esc closes it, and lets go of what is in hand.
    let handle = desk.handle(5);
    desk.click(handle);
    desk.press("escape");
    assert!(desk.ask(|e, _, _| e.tools.open.is_none()));
    desk.hold(handle);
    desk.pull(point(first.x, first.y - px(20.0)), Modifiers::default());
    desk.press("escape");
    desk.let_go(first, Modifiers::default());
    assert_eq!(desk.plain(), text);
}

#[gpui_kit::test]
async fn a_folded_section_goes_as_a_whole(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "# А\n\nпод\n\n# Б\n\nконец";
    desk.new_page(text);
    desk.edit(|editor, cx| editor.toggle_fold(0, cx));
    let (from, last) = (desk.handle(0), desk.spot(text.len()));
    desk.drag(from, point(last.x, last.y + px(30.0)));
    assert_eq!(desk.plain(), "# Б\n\nконец\n\n# А\n\nпод");
}

const TABLE: &str = "| а | б | в |\n| --- | --- | --- |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |";

#[gpui_kit::test]
async fn tables_are_changed_with_the_mouse(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = format!("{TABLE}\n\nконец");
    desk.new_page(&text);
    let cell = |desk: &mut Desk<'_>, row: usize, column: usize| {
        let part = table::Part { line: 0, row: Some(row), column: Some(column) };
        desk.ask(|e, window, cx| e.part_box(&part, window, cx)).expect("a cell")
    };
    let (last, first) = (cell(&mut desk, 1, 2), cell(&mut desk, 1, 0));
    let bottom = cell(&mut desk, 2, 2).bottom();
    // The handle at the bottom moves the column.
    desk.hover(last.center());
    desk.drag(point(last.center().x, bottom), point(first.left(), bottom));
    assert!(
        desk.plain().starts_with("| в   | а   | б   |\n| --- | --- | --- |\n| 3   | 1   | 2   |"),
        "{}",
        desk.plain()
    );
    assert_eq!(desk.undo(), text);
    // The one at the right moves the row, to the head too.
    desk.hover(last.center());
    desk.drag(point(last.right(), last.center().y), point(last.right(), last.top() - last.size.height));
    assert!(desk.plain().starts_with("| 1   | 2   | 3   |\n| --- | --- | --- |\n| а"), "{}", desk.plain());
    assert_eq!(desk.undo(), text);
    // The bar over a column.
    let head = cell(&mut desk, 0, 1);
    desk.hover(head.center());
    let bar = desk.card();
    assert!(bar.bottom() <= head.top(), "{bar:?} {head:?}");
    desk.click(of_bar(bar, 1, 0));
    assert!(desk.plain().contains("| --- | :-: | --- |"), "{}", desk.plain());
    assert_eq!(desk.undo(), text);
    desk.hover(head.center());
    let bar = desk.card();
    desk.click(of_bar(bar, 7, 3));
    assert!(desk.plain().starts_with("| а   | в   |\n"), "{}", desk.plain());
    assert_eq!(desk.undo(), text);
    // The menu of a row.
    desk.hover(last.center());
    desk.click(point(last.right(), last.center().y));
    let menu = desk.card();
    desk.click(point(menu.center().x, menu.bottom() - px(20.0)));
    assert_eq!(desk.plain(), "| а   | б   | в   |\n| --- | --- | --- |\n| 4   | 5   | 6   |\n\nконец");
    assert_eq!(desk.undo(), text);
}

#[gpui_kit::test]
async fn a_table_is_sorted_by_a_column(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "до\n\n> | что | цена |\n> | :-- | --: |\n> | **чай** | 1 200,50 ₽ |\n> | [Еда](x) | `900` ₽ |\n> | ёлка |\n> | вода \\| сок | -3 |";
    let sorted = |rows: [&str; 4]| {
        let head = "до\n\n> | что         |       цена |\n> | :---------- | ---------: |\n> ";
        format!("{head}{}", rows.join("\n> "))
    };
    let (tea, tree, food, water) = (
        "| **чай**     | 1 200,50 ₽ |",
        "| ёлка        |            |",
        "| [Еда](x)    |    `900` ₽ |",
        "| вода \\| сок |         -3 |",
    );
    let head = |desk: &mut Desk<'_>, column: usize| {
        let part = table::Part { line: 2, row: Some(0), column: Some(column) };
        desk.ask(|e, window, cx| e.part_box(&part, window, cx)).expect("a cell").center()
    };
    for (column, button, rows) in [
        (1, 3, [water, food, tea, tree]),
        (1, 4, [tea, food, water, tree]),
        (0, 3, [water, food, tree, tea]),
        (0, 4, [tea, tree, food, water]),
    ] {
        desk.new_page(text);
        // The caret goes with its row.
        let caret = text.find("чай").unwrap();
        desk.edit(|e, cx| e.choose(caret, caret, cx));
        let at = head(&mut desk, column);
        desk.hover(at);
        let bar = desk.card();
        let steps = desk.edit(|e, _| e.steps());
        desk.click(of_bar(bar, button, 1));
        assert_eq!(desk.plain(), sorted(rows), "column {column}, button {button}");
        assert!(desk.edit(|e, _| e.rope().to_string()[..e.caret()].ends_with("**чай**")));
        // Once more there is nothing to do.
        let bar = desk.card();
        desk.click(of_bar(bar, button, 1));
        assert_eq!(desk.edit(|e, _| e.steps()), steps + 1);
        assert_eq!(desk.undo(), text);
    }
    // A caret somewhere else stays there. The menu of a column has the same.
    desk.new_page(&format!("{text}\n\nконец"));
    let at = head(&mut desk, 1);
    let bottom = desk.ask(|e, window, cx| {
        e.part_box(&table::Part { line: 2, row: None, column: Some(1) }, window, cx).expect("a column").bottom()
    });
    desk.hover(at);
    desk.click(point(at.x, bottom));
    let menu = desk.card();
    desk.click(point(menu.center().x, menu.top() + px(6.0 + 30.0 * 1.5)));
    desk.write("!");
    assert_eq!(desk.plain(), format!("{}\n\nконец!", sorted([tea, food, water, tree])));
}

/// The bar of a column lies over the text, so that the mouse is not in the text while it is there.
#[gpui_kit::test]
async fn a_bar_goes_with_the_mouse_that_leaves_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("text\n\n| a | b |\n| - | - |\n| 1 | 2 |");
    let part = table::Part { line: 2, row: Some(0), column: Some(1) };
    let at = desk.ask(|e, window, cx| e.part_box(&part, window, cx)).expect("a cell").center();
    desk.hover(at);
    let bar = desk.card();
    desk.hover(bar.center());
    assert!(!desk.ask(|e, _, _| e.tools.cards.is_empty()));
    let title = desk.ask(|e, _, _| e.frame.bounds.origin) - point(px(0.0), px(5.0));
    desk.hover(title);
    assert!(desk.ask(|e, _, _| e.tools.cards.is_empty()));
}

/// While only the beginning of a file is there, or where one may only read, nothing of this writes.
#[gpui_kit::test]
async fn a_text_that_cannot_be_written_stays_as_it_is(cx: &mut TestAppContext) {
    use crate::editor::tables::Change;
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "| a |\n| - |\n| 2 |\n| 1 |\n\n- [x] a\n- [ ] b\n\na,b\nc,d\n\n";
    for way in 0..3 {
        desk.new_page(text);
        let act = |desk: &mut Desk<'_>| {
            desk.edit(|e, cx| {
                e.change_table(0, Change::Sort(0, false), cx);
                e.sink_finished(5, cx);
                for at in [text.find("1").unwrap(), text.len()] {
                    e.choose(at, at, cx);
                    e.paste_item(ClipboardItem::new_string("x\ty\nz\tw".into()), false, cx);
                }
                let at = text.find("a,b").unwrap();
                e.choose(at, at, cx);
                e.table_from_text(cx);
            });
        };
        let set = |desk: &mut Desk<'_>, on: bool| {
            desk.edit(|e, _| match way {
                0 => e.filling = on,
                1 => e.reading = on,
                _ => e.file.readonly = on,
            });
        };
        set(&mut desk, true);
        act(&mut desk);
        assert_eq!(desk.plain(), text, "way {way}");
        set(&mut desk, false);
        act(&mut desk);
        assert_ne!(desk.plain(), text);
    }
}

#[gpui_kit::test]
async fn a_click_stays_in_its_cell(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for (row, column, after) in [(2, 2, "| 4 | 5 | 6x |"), (2, 1, "| 4 | 5x | 6 |")] {
        desk.new_page(TABLE);
        let part = table::Part { line: 0, row: Some(row), column: Some(column) };
        let cell = desk.ask(|e, window, cx| e.part_box(&part, window, cx)).expect("a cell");
        desk.click(point(cell.right() - px(14.0), cell.center().y));
        desk.write("x");
        assert!(desk.plain().ends_with(after), "{}", desk.plain());
    }
}

#[gpui_kit::test]
async fn what_stands_behind_the_last_column_is_not_lost(cx: &mut TestAppContext) {
    use crate::editor::tables::{Change, Stand};
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "| а | б |\n| - | - |\n| 1 | 2 | три |";
    desk.new_page(text);
    desk.edit(|e, cx| e.change_table(0, Change::Stand(0, Stand::Right), cx));
    assert_eq!(desk.plain(), "|   а | б   |     |\n| --: | --- | --- |\n|   1 | 2   | три |");
    assert_eq!(desk.undo(), text);
}

#[gpui_kit::test]
async fn two_and_three_clicks_take_no_marks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for (text, word, count, after) in [
        ("# Раз два\n\nещё", "два", 3, "# x\n\nещё"),
        ("Раз два\n\nещё", "два", 3, "x\n\nещё"),
        ("- раз\n- [ ] два\n- три", "два", 3, "- раз\n- [ ] x\n- три"),
        ("| раз | два |\n|---|---|", "два", 3, "| раз | x |\n|---|---|"),
        ("_раз_ два", "раз", 2, "_x_ два"),
        ("раз_два три", "два", 2, "x три"),
    ] {
        desk.new_page(text);
        let at = desk.spot(text.find(word).unwrap() + "д".len());
        desk.clicks(at, count);
        desk.write("x");
        assert_eq!(desk.plain(), after, "{text:?}");
    }
}

#[gpui_kit::test]
async fn selected_text_is_moved_and_copied(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "раз **два** три\n\nконец";
    desk.new_page(text);
    let two = text.find("два").unwrap();
    let choose = |desk: &mut Desk<'_>| desk.edit(|e, cx| e.choose(two, two + "два".len(), cx));
    choose(&mut desk);
    let (from, to) = (desk.spot(two + 2), desk.spot(text.len()));
    desk.drag(from, to);
    assert_eq!(desk.plain(), "раз  три\n\nконец**два**");
    assert_eq!(desk.undo(), text);
    choose(&mut desk);
    desk.hold(from);
    let copying = if cfg!(target_os = "macos") { Modifiers::alt() } else { Modifiers::control() };
    desk.pull(point(from.x + px(9.0), from.y + px(9.0)), copying);
    desk.pull(to, copying);
    desk.let_go(to, copying);
    assert_eq!(desk.plain(), "раз **два** три\n\nконец**два**");
    assert_eq!(desk.undo(), text);
    // A cell has no lines: they go into it as its own.
    let table = "раз\nдва\n\n| а |\n|---|";
    desk.new_page(table);
    desk.edit(|e, cx| e.choose(0, "раз\nдва".len(), cx));
    let (first, cell) = (desk.spot(2), desk.spot(table.find("а |").unwrap() + "а".len()));
    desk.drag(first, cell);
    assert_eq!(desk.plain(), "\n\n| араз<br/>два |\n|---|");
    assert_eq!(desk.undo(), table);
    // A click alone puts the caret there.
    desk.new_page(text);
    choose(&mut desk);
    desk.click(from);
    assert!(desk.edit(|e, _| e.chosen().is_empty()));
}

#[gpui_kit::test]
async fn the_text_may_change_under_a_held_button(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "раз два три\n\nещё";
    // While something is being selected.
    desk.new_page(text);
    let (from, to) = (desk.spot(text.len()), desk.spot(0));
    desk.hold(from);
    desk.press("ctrl-a ctrl-a").write("я");
    desk.pull(to, Modifiers::default());
    desk.let_go(to, Modifiers::default());
    assert_eq!((desk.plain(), desk.edit(|e, _| e.chosen())), ("я".into(), 0.."я".len()));
    // While a block is in hand that is not there any more.
    desk.new_page(text);
    let handle = desk.handle(2);
    desk.hold(handle);
    desk.pull(point(handle.x, handle.y - px(30.0)), Modifiers::default());
    desk.press("ctrl-a ctrl-a delete");
    desk.pull(to, Modifiers::default());
    desk.let_go(to, Modifiers::default());
    assert_eq!(desk.plain(), "");
    assert_eq!(desk.undo(), text);
}

#[gpui_kit::test]
async fn the_bar_over_a_selection(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "раз два три\n\nещё\n\nещё";
    desk.new_page(text);
    let (from, to) = (desk.spot(0), desk.spot("раз".len()));
    desk.drag(from, to);
    assert_eq!(desk.edit(|e, _| e.chosen()), 0..6);
    let bar = desk.card();
    desk.click(of_bar(bar, 0, 0));
    assert!(desk.plain().starts_with("**раз** два"), "{}", desk.plain());
    // It is still there, and the same button takes it back.
    let bar = desk.card();
    desk.click(of_bar(bar, 0, 0));
    assert_eq!(desk.plain(), text);
    // The colours: the second letter of the first row is grey.
    let bar = desk.card();
    desk.click(of_bar(bar, 5, 0));
    let palette = desk.card();
    assert!(palette.top() >= bar.bottom());
    desk.click(point(palette.left() + px(9.0 + 30.0 + 13.0), palette.top() + px(9.0 + 22.0 + 4.0 + 13.0)));
    assert!(desk.plain().starts_with("<span style=\"color:"), "{}", desk.plain());
    desk.undo();
    // Keys: it waits until they rest.
    desk.press("ctrl-home shift-right shift-right");
    assert!(!desk.ask(|e, _, _| e.tools.bar));
    desk.cx.executor().advance_clock(Duration::from_millis(500));
    assert!(desk.ask(|e, _, _| e.tools.bar));
    desk.press("escape");
    assert!(!desk.ask(|e, _, _| e.tools.bar));
}

#[gpui_kit::test]
async fn the_bar_of_a_table_makes_room_for_the_formats(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("начало\n\nещё\n\n| Поезд | Вагон |\n| --- | --- |\n| 118 | 7 |\n");
    let head = desk.spot("начало\n\nещё\n\n| Пое".len());
    desk.hover(head);
    let before = desk.ask(|e, _, _| e.tools.cards.len());
    desk.clicks(head, 2);
    desk.hover(head);
    assert!(desk.ask(|e, _, _| e.has_bar()));
    let cards = desk.ask(|e, _, _| e.tools.cards.clone());
    assert_eq!(cards.len(), before, "the formats came, and the bar of the table went");
    for (at, one) in cards.iter().enumerate() {
        assert!(cards[at + 1..].iter().all(|other| !one.intersects(other)), "{cards:?}");
    }
    // Without a selection it is there again.
    desk.press("escape");
    desk.press("right");
    desk.hover(point(head.x + px(3.0), head.y));
    assert!(!desk.ask(|e, _, _| e.has_bar()));
    assert_eq!(desk.ask(|e, _, _| e.tools.cards.len()), before);
}

/// What was open is seen going, and cannot be pressed any more. A text that has changed has no use for it.
#[gpui_kit::test]
async fn a_card_goes_softly(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("начало\n\nещё слово");
    let word = desk.spot("начало\n\nещё сло".len());
    desk.ask(|e, _, _| e.tools.ghost.wanted = true);
    desk.clicks(word, 2);
    assert!(desk.ask(|e, _, _| e.has_bar()));
    let cards = desk.ask(|e, _, _| e.tools.cards.clone());
    crate::motion::slow_down(30);
    desk.click(desk_corner(word));
    assert!(!desk.ask(|e, _, _| e.has_bar()));
    let gone = desk.ask(|e, _, _| (e.tools.cards.clone(), e.tools.ghost.part));
    assert!(gone.0.contains(&cards[0]) && gone.1.is_none(), "it is where it was: {gone:?}");
    let before = desk.text();
    desk.click(cards[0].center());
    assert_eq!(desk.text().replace('|', ""), before.replace('|', ""), "nothing of it can be pressed");
    desk.write("а");
    assert!(!desk.ask(|e, _, _| e.tools.cards.contains(&cards[0])));
    crate::motion::slow_down(1);
}

/// Beside the text, where nothing is.
fn desk_corner(word: Point<Pixels>) -> Point<Pixels> {
    point(word.x, word.y + px(300.0))
}

#[gpui_kit::test]
async fn links_and_notes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "раз [два](https://a.b) три[^1] и[^2]\n\nдальше\n\n[^1]: сама сноска";
    desk.new_page(text);
    let link = desk.spot(text.find("два").unwrap() + 2);
    desk.hover(link);
    assert!(desk.ask(|e, _, _| e.tools.link.as_ref().is_some_and(|l| !l.is_shown())));
    desk.cx.executor().advance_clock(Duration::from_millis(400));
    let bar = desk.card();
    // The last button takes the link away.
    desk.hover(bar.center());
    desk.click(point(bar.right() - px(18.0), bar.center().y));
    assert!(desk.plain().starts_with("раз два три"), "{}", desk.plain());
    assert_eq!(desk.undo(), text);
    // It goes with the mouse.
    desk.hover(link);
    desk.cx.executor().advance_clock(Duration::from_millis(400));
    desk.settle();
    let away = desk.spot(text.find("дальше").unwrap() + 4);
    desk.hover(away);
    desk.cx.executor().advance_clock(Duration::from_millis(500));
    assert!(desk.ask(|e, _, _| e.tools.link.is_none()));
    // A note that is there, and one that is not.
    let note = desk.spot(text.find("[^1]").unwrap() + 2);
    desk.click(note);
    let bubble = desk.card();
    desk.click(point(bubble.right() - px(24.0), bubble.center().y));
    assert_eq!(desk.edit(|e, _| e.caret()), text.find("сама").unwrap());
    let note = desk.spot(text.find("[^2]").unwrap() + 2);
    desk.click(note);
    let bubble = desk.card();
    desk.click(point(bubble.right() - px(24.0), bubble.center().y));
    assert_eq!(desk.text(), format!("{text}\n\n[^2]: |"));
    assert_eq!(desk.undo(), text);
}

#[gpui_kit::test]
async fn pictures_in_the_text(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    picture(&dir.path().join("hill.png"), 200, 100);
    let file = dir.path().join("a.md");
    let text = "начало\n\n![холм](hill.png)\n\n![нет](none.png)\n\nконец";
    std::fs::write(&file, text).unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    let at = text.find("![холм").unwrap();
    for _ in 0..50 {
        desk.settle();
        if desk.ask(|e, _, _| e.picture_of(at + 1).is_some_and(|p| !p.is_frame)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let place = |desk: &mut Desk<'_>| desk.ask(|e, _, _| e.picture_of(at + 1)).expect("a picture").bounds;
    let bounds = place(&mut desk);
    assert_eq!(bounds.size, size(px(200.0), px(100.0)));
    desk.click(bounds.center());
    // By its right edge.
    let edge = point(bounds.right() + px(2.0), bounds.center().y);
    desk.hold(edge);
    desk.pull(point(edge.x + px(10.0), edge.y), Modifiers::default());
    desk.pull(point(edge.x + px(60.0), edge.y), Modifiers::default());
    desk.let_go(point(edge.x + px(60.0), edge.y), Modifiers::default());
    assert!(desk.plain().contains("<img src=\"hill.png\" alt=\"холм\" width=\"260\">"), "{}", desk.plain());
    assert_eq!(place(&mut desk).size.width, px(260.0));
    // In the middle; the bar comes before the two edges.
    let bar = desk.ask(|e, _, _| e.tools.cards[e.tools.cards.len() - 3]);
    desk.click(of_bar(bar, 2, 1));
    assert!(desk.plain().contains("width=\"260\" data-align=\"center\">"), "{}", desk.plain());
    let middle = place(&mut desk);
    assert!(middle.left() > bounds.left() + px(20.0), "{middle:?} {bounds:?}");
    desk.undo();
    assert_eq!(desk.undo(), text);
    // Chosen, it goes with Delete.
    desk.click(bounds.center());
    desk.press("delete");
    assert!(!desk.plain().contains("hill"));
    assert_eq!(desk.undo(), text);
    // One that is not there asks for its address.
    let lost = text.find("![нет").unwrap();
    let frame = desk.ask(|e, _, _| e.picture_of(lost + 1)).expect("a frame");
    assert!(frame.is_frame);
    desk.click(frame.bounds.center());
    desk.write("hill.png").press("escape");
    assert_eq!(desk.plain(), text);
    desk.click(frame.bounds.center());
    desk.write("hill.png").press("enter");
    assert_eq!(desk.plain(), text.replace("none.png", "hill.png"));
    assert_eq!(desk.undo(), text);
}

#[gpui_kit::test]
async fn files_are_dropped_between_blocks(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    picture(&dir.path().join("hill.png"), 20, 10);
    std::fs::write(dir.path().join("b.md"), "другой").unwrap();
    let file = dir.path().join("a.md");
    let text = "начало\n\nконец";
    std::fs::write(&file, text).unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    let position = desk.spot(text.find("конец").unwrap());
    let position = point(position.x, position.y - px(20.0));
    let drop = |desk: &mut Desk<'_>, name: &str| {
        let paths = ExternalPaths(vec![dir.path().join(name)].into());
        desk.tell(FileDropEvent::Entered { position, paths });
        desk.tell(FileDropEvent::Pending { position });
        let line = desk.ask(|e, _, _| e.tools.coming.is_some());
        desk.tell(FileDropEvent::Submit { position });
        line
    };
    assert!(drop(&mut desk, "hill.png"));
    for _ in 0..50 {
        desk.settle();
        if desk.plain() != text {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(desk.plain(), "начало\n\n![](hill.png)\n\nконец");
    // Any other file is opened.
    assert!(!drop(&mut desk, "b.md"));
    for _ in 0..50 {
        desk.settle();
        if desk.plain() == "другой" {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the file is not opened: {}", desk.plain());
}

#[gpui_kit::test]
async fn what_is_pasted(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    picture(&dir.path().join("hill.png"), 20, 10);
    let elsewhere = tempfile::tempdir().unwrap();
    picture(&elsewhere.path().join("far.png"), 20, 10);
    let file = dir.path().join("a.md");
    std::fs::write(&file, "слово").unwrap();
    let mut desk = open(&dir.path().join("data"), &[&file], cx).await;
    let paste = |desk: &mut Desk<'_>, item: ClipboardItem| {
        desk.cx.update(|cx| cx.write_to_clipboard(item));
        desk.press("ctrl-v");
        for _ in 0..50 {
            desk.settle();
            if desk.plain() != "слово" {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let text = desk.plain();
        assert_eq!(desk.undo(), "слово");
        text
    };
    // An address over words becomes a link, and any other text takes their place.
    desk.edit(|e, cx| e.choose(0, "слово".len(), cx));
    assert_eq!(paste(&mut desk, ClipboardItem::new_string("https://a.b/c".into())), "[слово](https://a.b/c)");
    desk.edit(|e, cx| e.choose(0, "слово".len(), cx));
    assert_eq!(paste(&mut desk, ClipboardItem::new_string("a b".into())), "a b");
    desk.edit(|e, cx| e.choose("слово".len(), "слово".len(), cx));
    let files = |path: std::path::PathBuf| ClipboardItem {
        entries: vec![gpui_kit::ClipboardEntry::ExternalPaths(ExternalPaths(vec![path].into()))],
    };
    assert_eq!(paste(&mut desk, files(dir.path().join("hill.png"))), "слово![](hill.png)");
    let far = elsewhere.path().join("far.png");
    let text = paste(&mut desk, files(far.clone()));
    assert!(text.ends_with("/far.png)") && !text.contains("(assets"), "it stays where it is: {text}");
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.picture_to = crate::settings::PictureTo::Folder));
    assert_eq!(paste(&mut desk, files(far.clone())), "слово![](assets/far.png)");
    assert!(dir.path().join("assets/far.png").is_file() && far.is_file());
    // A picture without a file always becomes one.
    desk.cx.update(|cx| crate::settings::change(cx, |s| s.picture_to = crate::settings::PictureTo::Stay));
    let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, std::fs::read(&far).unwrap());
    let text = paste(&mut desk, ClipboardItem { entries: vec![gpui_kit::ClipboardEntry::Image(image)] });
    assert!(text.starts_with("слово![](assets/image-") && text.ends_with(".png)"), "{text}");
}

#[gpui_kit::test]
async fn the_language_of_code(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let text = "```rust\nа\n```\n\nконец";
    desk.new_page(text);
    let top = desk.ask(|e, _, _| e.box_of(&(0..1))).unwrap();
    let mut at = point(top.right() - px(24.0), top.top() + px(12.0));
    while desk.ask(|e, _, _| e.code_name_at(at).is_none()) {
        at.x -= px(2.0);
        assert!(at.x > top.left(), "no name of the language");
    }
    desk.click(at);
    desk.write("pyth").press("enter");
    assert_eq!(desk.plain(), text.replace("rust", "python"));
    assert_eq!(desk.undo(), text);
}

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

#[gpui_kit::test]
async fn nothing_floats_over_a_text_that_is_only_read(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    desk.new_page("слово\n\nещё");
    desk.handle(0);
    assert!(!desk.ask(|e, _, _| e.tools.cards.is_empty()));
    desk.edit(|editor, cx| editor.set_reading(true, cx));
    let at = desk.ask(|e, _, _| e.box_of(&(0..1))).unwrap();
    desk.hover(point(at.left() + px(40.0), at.center().y));
    assert!(desk.ask(|e, _, _| e.tools.cards.is_empty()));
}

/// Whatever hands can do, in any order: keys and mouse, tables, folding, sizes and looks, several texts. The window
/// stays on its feet, and at any moment going back to the beginning and forth again leads to the same text.
#[gpui_kit::test]
async fn random_hands_break_nothing(cx: &mut TestAppContext) {
    use crate::{
        editor::tables::{Change, Stand},
        settings::{self, Appearance},
    };
    use bolttext_core::markdown::LineKind;
    const TEXTS: &[&str] = &[
        "x",
        "слово ",
        "|",
        "- ",
        "1. ",
        "# ",
        "**",
        "_",
        "(",
        "```",
        "é",
        "\u{1F469}\u{200D}\u{1F4BB}",
        "$x$",
        "<br>",
        "/",
    ];
    const KEYS: &[&str] = &[
        "enter",
        "enter",
        "shift-enter",
        "backspace",
        "backspace",
        "delete",
        "ctrl-backspace",
        "ctrl-delete",
        "tab",
        "shift-tab",
        "left",
        "right",
        "up",
        "down",
        "home",
        "end",
        "pageup",
        "pagedown",
        "ctrl-left",
        "ctrl-right",
        "shift-right",
        "shift-up",
        "shift-end",
        "ctrl-home",
        "ctrl-end",
        "ctrl-a",
        "ctrl-x",
        "ctrl-v",
        "ctrl-z",
        "ctrl-z",
        "ctrl-y",
        "ctrl-b",
        "ctrl-enter",
        "ctrl-shift-enter",
        "alt-up",
        "alt-down",
        "escape",
    ];
    let start = "# Начало\n\nТекст с **жирным** и `кодом`.\n\n| a | b |\n| - | -: |\n| c | d | e |\n\n## Дальше\n\n- [x] дело\n  - ещё\n\n> цитата\n\n```rust\nfn main() {}\n```\n\n![нет](a.png)\n\n$$\nx\n$$\n";
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    let another = "другой\n\n| а |\n|---|\n\n# текст";
    for seed in crate::tests::seeds(4) {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = |sides: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % sides as u64) as usize
        };
        // Every other time as in a large text, which is parsed on another thread.
        let at_once = if seed % 2 == 0 { 0 } else { 300 * 1024 };
        crate::editor::PARSED_AT_ONCE.set(at_once);
        desk.new_page(start);
        let mut history = crate::tests::History(seed, Vec::new());
        for _ in 0..150 {
            let bounds = desk.ask(|e, _, _| e.frame.bounds);
            let mut place = || {
                let share = |n: usize| n as f32 / 1000.0;
                point(
                    bounds.left() + bounds.size.width * share(dice(1000)),
                    bounds.top() + bounds.size.height * share(dice(1000)),
                )
            };
            let (one, other) = (place(), place());
            match dice(13) {
                0..=2 => {
                    let text = TEXTS[dice(TEXTS.len())];
                    history.1.push(format!("{text:?}"));
                    desk.write(text);
                }
                3..=6 => {
                    let key = KEYS[dice(KEYS.len())];
                    history.1.push(key.into());
                    desk.press(key);
                }
                7 => {
                    let count = 1 + dice(3);
                    history.1.push(format!("{count} clicks at {one:?}"));
                    desk.clicks(one, count);
                }
                8 => {
                    history.1.push(format!("from {one:?} to {other:?}"));
                    desk.drag(one, other);
                }
                9 => {
                    let (row, column, what, table) = (dice(5), dice(5), dice(8), dice(20));
                    let change = match what {
                        0 => Change::Stand(column, Stand::Center),
                        1 => Change::NewRow(row),
                        2 => Change::NewColumn(column),
                        3 => Change::DeleteRow(row),
                        4 => Change::DeleteColumn(column),
                        5 => Change::MoveRow(row, column),
                        6 => Change::Sort(column, row % 2 == 0),
                        _ => Change::MoveColumn(column, row),
                    };
                    history.1.push(format!("{change:?} {table}"));
                    desk.edit(|e, cx| {
                        let Some(doc) = e.doc().cloned() else { return };
                        let is_table = |n: &usize| matches!(doc.line(*n).kind, LineKind::Table { .. });
                        let lines: Vec<usize> = (0..e.rope().line_count()).filter(is_table).collect();
                        if !lines.is_empty() {
                            e.change_table(lines[table % lines.len()], change, cx);
                        }
                    });
                }
                10 => {
                    let number = dice(4);
                    history.1.push(format!("fold {number}"));
                    desk.edit(|e, cx| {
                        let line = e.doc().and_then(|d| d.headings.get(number).map(|h| h.line));
                        line.into_iter().for_each(|line| e.toggle_fold(line, cx));
                    });
                }
                11 => {
                    let what = dice(5);
                    history.1.push(format!("columns {what}"));
                    desk.edit(|e, cx| match what {
                        0 => e.paste_item(ClipboardItem::new_string("x\t5\n\"a\nb\"\t\n|\tж\n".into()), false, cx),
                        1 => e.paste_item(ClipboardItem::new_string("1\t2".into()), false, cx),
                        2 => e.sink_finished(e.caret_line(), cx),
                        3 => e.table_from_text(cx),
                        _ => e.copy_table(cx),
                    });
                }
                _ => {
                    let what = dice(10);
                    history.1.push(format!("change {what}"));
                    match what {
                        0 => desk.edit(|e, cx| e.set_live(!e.is_live(), cx)),
                        1 => drop(desk.new_page(another)),
                        2 | 3 => drop(desk.press("ctrl-shift-tab")),
                        _ => desk.cx.update(|cx| {
                            settings::change(cx, |s| match what {
                                4 => s.interface_zoom = if s.interface_zoom > 1.2 { 0.75 } else { 1.5 },
                                5 => s.right_to_left = !s.right_to_left,
                                6 => s.wrap_code = !s.wrap_code,
                                7 => s.code_numbers = !s.code_numbers,
                                8 => (s.focus, s.typewriter) = (!s.focus, !s.focus),
                                _ => {
                                    let dark = s.appearance == Appearance::Dark;
                                    s.appearance = if dark { Appearance::Light } else { Appearance::Dark };
                                }
                            });
                        }),
                    }
                }
            }
            let check = dice(3) == 0;
            desk.ask(|e, _, _| {
                let (rope, selection) = (e.rope(), e.selection);
                for at in [selection.anchor, selection.head] {
                    assert!(at <= rope.len() && rope.is_char_boundary(at), "the caret stands nowhere: {selection:?}");
                }
                if let Some(doc) = e.doc.as_ref().filter(|_| e.parsing.is_none()) {
                    assert_eq!(doc.lines.len(), rope.line_count(), "every line is known");
                }
                if !check {
                    return;
                }
                let text = rope.to_string();
                let steps = e.buffer.steps();
                (0..steps).for_each(|_| _ = e.buffer.undo());
                assert!([start, another].contains(&&*e.rope().to_string()), "everything is taken back");
                (0..steps).for_each(|_| _ = e.buffer.redo());
                assert_eq!(e.rope().to_string(), text, "and made again");
            });
        }
    }
    crate::editor::PARSED_AT_ONCE.set(300 * 1024);
}

/// What is known about a large text is not copied for a line break: that would take longer than all the rest of it.
#[gpui_kit::test]
async fn enter_does_not_copy_what_is_known_about_the_text(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut desk = open(dir.path(), &[], cx).await;
    for text in ["раз два\n\nтри", "- раз\n- два", "# раз"] {
        desk.new_page(text);
        crate::editor::PARSED_AT_ONCE.set(0);
        desk.press("end left");
        let same = desk.edit(|e, cx| {
            let before = e.doc().map(std::sync::Arc::as_ptr);
            e.enter(cx);
            before == e.doc().map(std::sync::Arc::as_ptr)
        });
        crate::editor::PARSED_AT_ONCE.set(300 * 1024);
        assert!(same, "{text}");
    }
}

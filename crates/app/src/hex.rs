//! A file that is no text, byte by byte. It is read from the disk as it is looked at, so its size does not
//! matter.

use std::{cell::Cell, ops::RangeInclusive, path::PathBuf, rc::Rc};

use gpui_kit::{
    Bounds, ClipboardItem, Context, CursorStyle, FocusHandle, Focusable, HighlightStyle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Render,
    ScrollEvent, SharedString, Styled as _, StyledText, Window, canvas,
    component::{WindowExt as _, notification::Notification},
    div,
    prelude::FluentBuilder as _,
    px,
};
use letterpin_core::file::Bytes;

use crate::{
    i18n::t,
    settings::Settings,
    theme::{MONO, look},
};

/// Above the first row.
const TOP: f32 = 36.0;
/// Between the three columns.
const GAP: f32 = 28.0;
/// More bytes than this are not copied: other programs choke on so much text.
const MOST_COPIED: u64 = 4 << 20;

pub struct HexView {
    pub focus: FocusHandle,
    pub path: PathBuf,
    bytes: Option<Bytes>,
    /// So many bytes are in a row: fewer in a narrow window.
    row: usize,
    /// The first row in the window. Counted in rows: a height in points would lose its precision.
    top: u64,
    rest: f32,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The bytes that are chosen, from the first one that was pressed to the last.
    chosen: Option<(u64, u64)>,
    /// They were chosen among the letters, not among the numbers.
    letters: bool,
    held: Held,
}

/// What the mouse holds.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    Nothing,
    Bytes,
    /// The bar at the side, so far from its upper end.
    Bar(f32),
}

/// Where the columns are, in points from the left edge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Columns {
    row: usize,
    /// The width of a letter.
    letter: f32,
    place: f32,
    numbers: f32,
    letters: f32,
}

impl Columns {
    /// As many bytes in a row as there is room for.
    fn new(width: f32, size: f32, digits: usize) -> Self {
        // As wide as JetBrains Mono is.
        let letter = size * 0.6;
        let whole = |row: usize| (digits + number_at(row, row) - 1 + row) as f32 * letter + 2.0 * GAP;
        // The bar at the side needs some room too.
        let row = [16, 8].into_iter().find(|row| whole(*row) + 40.0 <= width).unwrap_or(4);
        let place = ((width - whole(row)) / 2.0).max(8.0);
        let numbers = place + digits as f32 * letter + GAP;
        let letters = numbers + (number_at(row, row) - 1) as f32 * letter + GAP;
        Self { row, letter, place, numbers, letters }
    }

    /// Which byte of its row is here, and whether this is among the letters.
    fn at(&self, x: f32) -> (usize, bool) {
        let last = self.row - 1;
        if x >= self.letters - GAP / 2.0 {
            return ((((x - self.letters) / self.letter).max(0.0) as usize).min(last), true);
        }
        let letter = ((x - self.numbers) / self.letter + 0.5).max(0.0) as usize;
        ((0..=last).rev().find(|n| number_at(*n, self.row) <= letter).unwrap_or(0), false)
    }
}

/// Where the number of a byte begins in its row. Between the two halves of sixteen is a wider gap.
fn number_at(n: usize, row: usize) -> usize {
    n * 3 + usize::from(row > 8 && n >= 8)
}

/// The numbers of a row, its letters, and where the chosen ones are in both.
fn written(bytes: &[u8], row: usize, chosen: Option<RangeInclusive<usize>>) -> [(String, Option<std::ops::Range<usize>>); 2] {
    let (mut numbers, mut letters) = (String::with_capacity(row * 3 + 1), String::with_capacity(row * 2));
    let mut ends = Vec::with_capacity(row + 1);
    for (n, byte) in bytes.iter().enumerate() {
        while numbers.len() < number_at(n, row) {
            numbers.push(' ');
        }
        numbers.push_str(&format!("{byte:02x}"));
        ends.push(letters.len());
        letters.push(letter_of(*byte));
    }
    ends.push(letters.len());
    let chosen = chosen.map(|range| (*range.start(), (*range.end()).min(bytes.len().saturating_sub(1))));
    let chosen = chosen.filter(|(from, to)| from <= to && !bytes.is_empty());
    let among_numbers = chosen.map(|(from, to)| number_at(from, row)..number_at(to, row) + 2);
    let among_letters = chosen.map(|(from, to)| ends[from]..ends[to + 1]);
    [(numbers, among_numbers), (letters, among_letters)]
}

fn letter_of(byte: u8) -> char {
    if (0x20..0x7F).contains(&byte) { byte as char } else { '·' }
}

/// As the bytes stand in the window. A zero among letters would end the text for most programs.
fn to_copy(bytes: &[u8], letters: bool) -> String {
    if letters {
        return bytes.iter().map(|byte| letter_of(*byte)).collect();
    }
    let mut out = String::with_capacity(bytes.len() * 3);
    for (n, byte) in bytes.iter().enumerate() {
        if n > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

impl HexView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let bytes = Bytes::open(&path).ok();
        Self {
            focus: cx.focus_handle(),
            path,
            bytes,
            row: 16,
            top: 0,
            rest: 0.0,
            bounds: Rc::default(),
            chosen: None,
            letters: false,
            held: Held::Nothing,
        }
    }

    pub fn len(&self) -> u64 {
        self.bytes.as_ref().map_or(0, |b| b.len)
    }

    fn rows(&self) -> u64 {
        self.len().div_ceil(self.row as u64)
    }

    fn letter_size(cx: &gpui_kit::App) -> f32 {
        let settings = cx.global::<Settings>();
        settings.code_size * settings.interface_zoom
    }

    fn row_height(cx: &gpui_kit::App) -> f32 {
        (Self::letter_size(cx) * 1.7).round()
    }

    fn seen(&self, cx: &gpui_kit::App) -> u64 {
        ((f32::from(self.bounds.get().size.height) - 2.0 * TOP) / Self::row_height(cx)).max(1.0) as u64
    }

    /// How many figures the largest place has.
    fn digits(&self) -> usize {
        format!("{:x}", self.len()).len().max(8)
    }

    fn columns(&self, cx: &gpui_kit::App) -> Columns {
        Columns::new(self.bounds.get().size.width.into(), Self::letter_size(cx), self.digits())
    }

    /// The last row that may be the first one in the window.
    fn most(&self, cx: &gpui_kit::App) -> u64 {
        (self.rows() + 2).saturating_sub(self.seen(cx))
    }

    fn go(&mut self, row: i64, cx: &mut Context<Self>) {
        self.top = (row.max(0) as u64).min(self.most(cx));
        cx.notify();
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let height = Self::row_height(cx);
        self.rest -= f32::from(event.delta.pixel_delta(px(height)).y);
        let rows = (self.rest / height).trunc();
        self.rest -= rows * height;
        self.go(self.top as i64 + rows as i64, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (top, page) = (self.top as i64, self.seen(cx) as i64 - 1);
        let control = event.keystroke.modifiers.secondary(cx);
        match event.keystroke.key.as_str() {
            "c" | "insert" if control => self.copy(window, cx),
            "a" if control => {
                self.chosen = self.len().checked_sub(1).map(|last| (0, last));
                cx.notify();
            }
            "up" => self.go(top - 1, cx),
            "down" => self.go(top + 1, cx),
            "pageup" => self.go(top - page.max(1), cx),
            "pagedown" => self.go(top + page.max(1), cx),
            "home" => self.go(0, cx),
            "end" => self.go(i64::MAX, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((from, to)), Some(bytes)) = (self.chosen, &self.bytes) else { return };
        let (from, count) = (from.min(to), from.abs_diff(to) + 1);
        let said = if count > MOST_COPIED {
            t("That is too much to copy: 4 MB at most", "Столько не скопировать: не больше 4 МБ")
        } else if let Ok(read) = bytes.read(from, count as usize) {
            return cx.write_to_clipboard(ClipboardItem::new_string(to_copy(&read, self.letters)));
        } else {
            t("The file can’t be read any more", "Файл больше не читается")
        };
        window.push_notification(Notification::new().message(said), cx);
    }

    /// The byte under a point of the window, or the one nearest to it, and whether it is among the letters.
    fn byte_at(&self, at: Point<Pixels>, cx: &gpui_kit::App) -> Option<(u64, bool)> {
        let from = at - self.bounds.get().origin;
        let (n, letters) = self.columns(cx).at(from.x.into());
        let row = ((f32::from(from.y) - TOP) / Self::row_height(cx)).max(0.0) as u64;
        let byte = (self.top + row) * self.row as u64 + n as u64;
        Some((byte.min(self.len().checked_sub(1)?), letters))
    }

    fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((byte, letters)) = self.byte_at(event.position, cx) else { return };
        match &mut self.chosen {
            Some((_, to)) if event.modifiers.shift => *to = byte,
            chosen => (*chosen, self.letters) = (Some((byte, byte)), letters),
        }
        self.held = Held::Bytes;
        cx.notify();
    }

    fn pull(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.held = Held::Nothing;
        }
        match self.held {
            Held::Nothing => {}
            Held::Bar(from) => self.slide(event.position.y, from, cx),
            Held::Bytes => {
                let bounds = self.bounds.get();
                if event.position.y < bounds.top() {
                    self.go(self.top as i64 - 1, cx);
                } else if event.position.y > bounds.bottom() {
                    self.go(self.top as i64 + 1, cx);
                }
                if let (Some((byte, _)), Some((_, to))) = (self.byte_at(event.position, cx), &mut self.chosen) {
                    *to = byte;
                    cx.notify();
                }
            }
        }
    }

    /// Where the bar begins and how long it is.
    fn bar(&self, cx: &gpui_kit::App) -> (f32, f32) {
        let (whole, most) = (f32::from(self.bounds.get().size.height), self.most(cx));
        let long = (whole * self.seen(cx) as f32 / self.rows().max(1) as f32).clamp(36.0, whole.max(36.0));
        (if most > 0 { (self.top as f64 / most as f64) as f32 * (whole - long) } else { 0.0 }, long)
    }

    /// The pointer holds the bar `from` points below its upper end.
    fn slide(&mut self, y: Pixels, from: f32, cx: &mut Context<Self>) {
        let bounds = self.bounds.get();
        let room = (f32::from(bounds.size.height) - self.bar(cx).1).max(1.0);
        let share = ((f32::from(y - bounds.top()) - from) / room).clamp(0.0, 1.0);
        self.go((share as f64 * self.most(cx) as f64).round() as i64, cx);
    }
}

impl Focusable for HexView {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for HexView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let columns = self.columns(cx);
        if columns.row != self.row {
            // The same bytes stay in the window.
            self.top = self.top * self.row as u64 / columns.row as u64;
            self.row = columns.row;
        }
        let (height, digits) = (Self::row_height(cx), self.digits());
        let count = (self.seen(cx) as usize + 2 + (2.0 * TOP / height) as usize) * self.row;
        let read = self.bytes.as_ref().map(|bytes| bytes.read(self.top * self.row as u64, count));
        let lost = !matches!(read, Some(Ok(_)));
        let bytes = read.and_then(Result::ok).unwrap_or_default();
        let chosen = self.chosen.map(|(a, b)| (a.min(b), a.max(b)));
        let mark = HighlightStyle { background_color: Some(look.selection), ..Default::default() };
        let rows = bytes.chunks(self.row).enumerate().map(|(at, row)| {
            let place = (self.top + at as u64) * self.row as u64;
            let here = chosen.filter(|(from, to)| *to >= place && *from < place + row.len() as u64);
            let here = here.map(|(from, to)| {
                from.saturating_sub(place) as usize..=(to - place).min(row.len() as u64 - 1) as usize
            });
            let [numbers, letters] = written(row, self.row, here).map(|(text, chosen)| {
                StyledText::new(SharedString::from(text)).with_highlights(chosen.map(|range| (range, mark)))
            });
            let cell = |left: f32| div().absolute().top_0().left(px(left)).whitespace_nowrap();
            div()
                .relative()
                .h(px(height))
                .line_height(px(height))
                .child(
                    cell(columns.place)
                        .text_color(look.faint)
                        .child(SharedString::from(format!("{place:0digits$x}"))),
                )
                .child(cell(columns.numbers).child(numbers))
                .child(cell(columns.letters).text_color(look.soft).child(letters))
        });
        let (place, long) = self.bar(cx);
        let keep = self.bounds.clone();
        let view = cx.entity_id();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .key_context("Bytes")
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_move(cx.listener(Self::pull))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| this.held = Held::Nothing))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if keep.replace(bounds) != bounds {
                            // While a frame is being made nobody hears that another one is needed.
                            cx.defer(move |cx| cx.notify(view));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .size_full()
                    .pt(px(TOP))
                    .font_family(MONO)
                    .text_size(px(Self::letter_size(cx)))
                    .text_color(look.ink)
                    .children(rows),
            )
            .when(lost, |all| {
                let said = t("This file can’t be read", "Этот файл не получается прочитать");
                all.child(
                    div()
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(look.soft)
                        .child(said),
                )
            })
            .when(self.most(cx) > 0, |all| {
                all.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .h_full()
                        .w(px(14.0))
                        .cursor(CursorStyle::Arrow)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                window.focus(&this.focus, cx);
                                let (place, long) = this.bar(cx);
                                let from = f32::from(event.position.y - this.bounds.get().top()) - place;
                                // Beside the bar: its middle comes to the pointer.
                                let from = if (0.0..=long).contains(&from) { from } else { long / 2.0 };
                                this.held = Held::Bar(from);
                                this.slide(event.position.y, from, cx);
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(3.0))
                                .top(px(place))
                                .w(px(6.0))
                                .h(px(long))
                                .rounded(px(3.0))
                                .bg(look.ink.opacity(0.18)),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_window_gets_fewer_bytes_in_a_row() {
        for (width, row) in [(1200.0, 16), (720.0, 16), (640.0, 8), (430.0, 8), (300.0, 4), (0.0, 4)] {
            let columns = Columns::new(width, 14.0, 8);
            assert_eq!(columns.row, row, "{width}");
            if width > 300.0 {
                let end = columns.letters + row as f32 * columns.letter;
                assert!(columns.place >= 8.0 && end <= width - 14.0, "{width}: {columns:?}");
            }
        }
    }

    #[test]
    fn every_byte_is_found_where_it_is_drawn() {
        for width in [1000.0, 500.0, 300.0] {
            let columns = Columns::new(width, 14.0, 8);
            for n in 0..columns.row {
                let number = columns.numbers + (number_at(n, columns.row) as f32 + 1.0) * columns.letter;
                assert_eq!(columns.at(number), (n, false));
                assert_eq!(columns.at(columns.letters + (n as f32 + 0.5) * columns.letter), (n, true));
            }
            assert_eq!(columns.at(-50.0), (0, false));
            assert_eq!(columns.at(1e6), (columns.row - 1, true));
        }
    }

    #[test]
    fn a_row_as_it_is_written() {
        let bytes: Vec<u8> = (0x3E..0x4E).collect();
        let [(numbers, chosen), (letters, among)] = written(&bytes, 16, Some(7..=8));
        assert_eq!(numbers, "3e 3f 40 41 42 43 44 45  46 47 48 49 4a 4b 4c 4d");
        assert_eq!(letters, ">?@ABCDEFGHIJKLM");
        assert_eq!((&numbers[chosen.unwrap()], &letters[among.unwrap()]), ("45  46", "EF"));
        // The letters that stand for others are longer than they look.
        let [(_, chosen), (letters, among)] = written(&[0, 0x41, 0xFF], 16, Some(1..=9));
        assert_eq!((chosen, &letters[among.unwrap()]), (Some(3..8), "A·"));
        assert_eq!(written(&[], 16, Some(0..=3))[0], (String::new(), None));
    }

    #[test]
    fn what_is_copied() {
        assert_eq!(to_copy(b"Hi\0\xFF", false), "48 69 00 ff");
        assert_eq!(to_copy(b"Hi\0\xFF", true), "Hi··");
    }
}

//! A file that is no text, byte by byte. It is read from the disk as it is looked at, so its size does not
//! matter.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use gpui_kit::{
    Bounds, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollEvent, SharedString, Styled as _, Window,
    canvas, div, px,
};
use letterpin_core::file::Bytes;

use crate::{
    settings::Settings,
    theme::{MONO, look, u},
};

const ROW: usize = 16;

pub struct HexView {
    pub focus: FocusHandle,
    pub path: PathBuf,
    bytes: Option<Bytes>,
    /// The first row in the window. Counted in rows: a height in points would lose its precision.
    top: u64,
    rest: f32,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    held: bool,
}

impl HexView {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let bytes = Bytes::open(&path).ok();
        Self { focus: cx.focus_handle(), path, bytes, top: 0, rest: 0.0, bounds: Rc::default(), held: false }
    }

    pub fn len(&self) -> u64 {
        self.bytes.as_ref().map_or(0, |b| b.len)
    }

    fn rows(&self) -> u64 {
        self.len().div_ceil(ROW as u64)
    }

    fn row_height(cx: &gpui_kit::App) -> f32 {
        let settings = cx.global::<Settings>();
        (settings.code_size * settings.interface_zoom * 1.7).round()
    }

    fn seen(&self, cx: &gpui_kit::App) -> u64 {
        ((f32::from(self.bounds.get().size.height) - 72.0) / Self::row_height(cx)).max(1.0) as u64
    }

    fn go(&mut self, row: i64, cx: &mut Context<Self>) {
        let most = (self.rows() + 2).saturating_sub(self.seen(cx));
        self.top = (row.max(0) as u64).min(most);
        cx.notify();
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let height = Self::row_height(cx);
        self.rest -= f32::from(event.delta.pixel_delta(px(height)).y);
        let rows = (self.rest / height).trunc();
        self.rest -= rows * height;
        self.go(self.top as i64 + rows as i64, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (top, page) = (self.top as i64, self.seen(cx) as i64 - 1);
        match event.keystroke.key.as_str() {
            "up" => self.go(top - 1, cx),
            "down" => self.go(top + 1, cx),
            "pageup" => self.go(top - page, cx),
            "pagedown" => self.go(top + page, cx),
            "home" => self.go(0, cx),
            "end" => self.go(i64::MAX, cx),
            _ => {}
        }
    }

    fn slide(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let bounds = self.bounds.get();
        let share = (f32::from(y - bounds.top()) / f32::from(bounds.size.height).max(1.0)).clamp(0.0, 1.0);
        let most = (self.rows() + 2).saturating_sub(self.seen(cx));
        self.go((share as f64 * most as f64) as i64, cx);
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
        let height = Self::row_height(cx);
        let count = self.seen(cx) as usize + 2;
        let bytes =
            self.bytes.as_ref().and_then(|b| b.read(self.top * ROW as u64, count * ROW).ok()).unwrap_or_default();
        let size = {
            let settings = cx.global::<Settings>();
            settings.code_size * settings.interface_zoom
        };
        let digits = format!("{:x}", self.len()).len().max(8);
        let rows = bytes.chunks(ROW).enumerate().map(|(at, row)| {
            let place = (self.top + at as u64) * ROW as u64;
            let mut hex = String::with_capacity(ROW * 3 + 1);
            for (n, byte) in row.iter().enumerate() {
                hex.push_str(&format!("{byte:02x} "));
                if n == 7 {
                    hex.push(' ');
                }
            }
            let letters: String = row.iter().map(|b| if (0x20..0x7F).contains(b) { *b as char } else { '·' }).collect();
            div()
                .flex()
                .h(px(height))
                .items_center()
                .gap(u(28.0))
                .child(div().text_color(look.faint).child(SharedString::from(format!("{place:0digits$x}"))))
                .child(div().w(px(size * 0.6 * 50.0)).child(SharedString::from(hex)))
                .child(div().text_color(look.soft).child(SharedString::from(letters)))
        });
        let most = (self.rows() + 2).saturating_sub(self.seen(cx));
        let whole = f32::from(self.bounds.get().size.height);
        let length = (whole * self.seen(cx) as f32 / self.rows().max(1) as f32).clamp(36.0, whole.max(36.0));
        let place = if most > 0 { self.top as f32 / most as f32 * (whole - length) } else { 0.0 };
        let keep = self.bounds.clone();
        let view = cx.entity_id();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .key_context("Bytes")
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.held && event.pressed_button == Some(MouseButton::Left) {
                    this.slide(event.position.y, cx);
                } else {
                    this.held = false;
                }
            }))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if keep.replace(bounds) != bounds {
                            cx.notify(view);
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
                    .pt(px(36.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .font_family(MONO)
                    .text_size(px(size))
                    .text_color(look.ink)
                    .child(div().flex().flex_col().children(rows)),
            )
            .when_some(most.checked_sub(1), |root, _| {
                root.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .h_full()
                        .w(px(14.0))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, _, cx| {
                                this.held = true;
                                this.slide(event.position.y, cx);
                            }),
                        )
                        .child(
                            div()
                                .absolute()
                                .right(px(3.0))
                                .top(px(place))
                                .w(px(6.0))
                                .h(px(length))
                                .rounded(px(3.0))
                                .bg(look.ink.opacity(0.18)),
                        ),
                )
            })
    }
}

use gpui_kit::prelude::FluentBuilder as _;

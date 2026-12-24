//! A picture on its own: the wheel makes it larger or smaller where the pointer is, dragging moves it.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{
    App, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, ImgResourceLoader, InteractiveElement as _,
    IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Render,
    RenderImage, Resource, ScrollEvent, SharedString, Styled as _, Window, actions,
    assets::IconName,
    canvas,
    component::{
        Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    div, img,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    i18n::t,
    theme::{look, u},
};

actions!(picture, [Larger, Smaller, Fit, Actual, Left, Right, Up, Down, CopyPicture, Close]);

pub fn bind(cx: &mut App) {
    let here = Some("Picture");
    cx.bind_keys([
        KeyBinding::new("+", Larger, here),
        KeyBinding::new("=", Larger, here),
        KeyBinding::new("-", Smaller, here),
        KeyBinding::new("0", Fit, here),
        KeyBinding::new("1", Actual, here),
        KeyBinding::new("left", Left, here),
        KeyBinding::new("right", Right, here),
        KeyBinding::new("up", Up, here),
        KeyBinding::new("down", Down, here),
        KeyBinding::new(&crate::commands::here("ctrl-c"), CopyPicture, here),
        KeyBinding::new("escape", Close, here),
    ]);
}

pub struct Closed;

impl EventEmitter<Closed> for PictureView {}

/// Where the picture comes from.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    /// Drawn by Letterpin itself: a diagram, and its width and height in points.
    Drawn(Arc<RenderImage>, (f32, f32)),
}

pub struct PictureView {
    pub source: Source,
    pub focus: FocusHandle,
    /// Lies over a text and can be closed.
    over_text: bool,
    /// How large, against the picture itself. Nothing: as large as the window allows.
    zoom: Option<f32>,
    /// How far its middle is from the middle of the window.
    shift: Point<Pixels>,
    held: Option<Point<Pixels>>,
    /// Where it is drawn in the window, and how much room there is.
    place: Point<Pixels>,
    room: (f32, f32),
    size: Option<(f32, f32)>,
}

const STEP: f32 = 1.25;

impl PictureView {
    pub fn new(source: Source, over_text: bool, cx: &mut Context<Self>) -> Self {
        Self {
            source,
            focus: cx.focus_handle(),
            over_text,
            zoom: None,
            shift: Point::default(),
            held: None,
            place: Point::default(),
            room: (0.0, 0.0),
            size: None,
        }
    }

    pub fn path(&self) -> Option<&PathBuf> {
        match &self.source {
            Source::File(path) => Some(path),
            Source::Drawn(..) => None,
        }
    }

    /// The size of the picture in points of its own.
    pub fn size(&self) -> Option<(f32, f32)> {
        self.size
    }

    fn fitting(&self) -> f32 {
        let Some((w, h)) = self.size else { return 1.0 };
        let (rw, rh) = ((self.room.0 - 48.0).max(40.0), (self.room.1 - 48.0).max(40.0));
        (rw / w).min(rh / h).min(1.0)
    }

    fn now(&self) -> f32 {
        self.zoom.unwrap_or_else(|| self.fitting())
    }

    /// `at`: the place that stays where it is, from the middle of the window.
    fn scale(&mut self, by: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let before = self.now();
        let after = (before * by).clamp(0.05, 32.0);
        let part = after / before;
        self.shift = Point { x: at.x - (at.x - self.shift.x) * part, y: at.y - (at.y - self.shift.y) * part };
        self.zoom = Some(after);
        cx.notify();
    }

    fn set(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        (self.zoom, self.shift) = (zoom, Point::default());
        cx.notify();
    }

    fn push(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.shift += Point { x: px(x), y: px(y) };
        cx.notify();
    }

    fn image(&mut self, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        let image = match &self.source {
            Source::Drawn(image, size) => {
                self.size = Some(*size);
                return Some(image.clone());
            }
            Source::File(path) => {
                let resource = Resource::Path(path.as_path().into());
                window.use_asset::<ImgResourceLoader>(&resource, cx)?.ok()?
            }
        };
        let size = image.size(0);
        self.size = Some((size.width.0.max(1) as f32, size.height.0.max(1) as f32));
        Some(image)
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(image) = self.image(window, cx) else { return };
        let size = image.size(0);
        let Some(pixels) = image.as_bytes(0) else { return };
        if let Some(png) = png_of(pixels, size.width.0 as u32, size.height.0 as u32) {
            let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png);
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&image));
        }
    }
}

/// GPUI keeps blue first.
fn png_of(bgra: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut rgba = bgra.to_vec();
    rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
    Some(out)
}

impl Focusable for PictureView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let image = self.image(window, cx);
        let (zoom, view) = (self.now(), cx.entity().downgrade());
        let picture = image.zip(self.size).map(|(image, (w, h))| {
            let (w, h) = (w * zoom, h * zoom);
            let left = px((self.room.0 - w) / 2.0) + self.shift.x;
            let top = px((self.room.1 - h) / 2.0) + self.shift.y;
            img(image).absolute().left(left).top(top).w(px(w)).h(px(h))
        });
        let missing = picture.is_none() && matches!(self.source, Source::File(ref path) if !path.exists());
        let tool = |id: &'static str, name: IconName, title: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::empty().path(name.path()))
                .tooltip(title)
                .accessibility_label(title)
        };
        let percent: SharedString = format!("{:.0} %", zoom * 100.0).into();
        let bar = div().absolute().bottom(u(16.0)).left_0().right_0().flex().justify_center().child(
            div()
                .occlude()
                .px(u(5.0))
                .h(u(36.0))
                .flex()
                .items_center()
                .gap(u(2.0))
                .rounded(u(9.0))
                .bg(look.raised)
                .border_1()
                .border_color(look.line)
                .shadow(look.shadow())
                .child(
                    tool("smaller", IconName::ZoomOut, t("Smaller", "Мельче"))
                        .on_click(cx.listener(|this, _, _, cx| this.scale(1.0 / STEP, Point::default(), cx))),
                )
                .child(
                    Button::new("actual")
                        .ghost()
                        .small()
                        .label(percent)
                        .tooltip(t("As it is", "Настоящий размер"))
                        .on_click(cx.listener(|this, _, _, cx| this.set(Some(1.0), cx))),
                )
                .child(
                    tool("larger", IconName::ZoomIn, t("Larger", "Крупнее"))
                        .on_click(cx.listener(|this, _, _, cx| this.scale(STEP, Point::default(), cx))),
                )
                .child(
                    tool("fit", IconName::Maximize, t("Fit into the window", "Вписать в окно"))
                        .on_click(cx.listener(|this, _, _, cx| this.set(None, cx))),
                )
                .child(
                    tool("copy", IconName::Copy, t("Copy the picture", "Скопировать картинку"))
                        .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
                )
                .when(self.over_text, |bar| {
                    bar.child(
                        tool("close", IconName::X, t("Close", "Закрыть"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Closed))),
                    )
                }),
        );
        div()
            .id("picture")
            .size_full()
            .relative()
            .overflow_hidden()
            .key_context("Picture")
            .track_focus(&self.focus)
            .when(self.over_text, |all| all.occlude().bg(look.paper.opacity(0.97)))
            .cursor(if self.held.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            .on_action(cx.listener(|this, _: &Larger, _, cx| this.scale(STEP, Point::default(), cx)))
            .on_action(cx.listener(|this, _: &Smaller, _, cx| this.scale(1.0 / STEP, Point::default(), cx)))
            .on_action(cx.listener(|this, _: &Fit, _, cx| this.set(None, cx)))
            .on_action(cx.listener(|this, _: &Actual, _, cx| this.set(Some(1.0), cx)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.push(40.0, 0.0, cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.push(-40.0, 0.0, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.push(0.0, 40.0, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.push(0.0, -40.0, cx)))
            .on_action(cx.listener(|this, _: &CopyPicture, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(
                |this, _: &Close, _, cx| {
                    if this.over_text { cx.emit(Closed) } else { cx.propagate() }
                },
            ))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let up = f32::from(event.delta.pixel_delta(px(20.0)).y);
                // Counted from the middle of what is drawn here: the picture may not fill the whole window.
                let origin = this.place;
                let at = Point {
                    x: event.position.x - origin.x - px(this.room.0 / 2.0),
                    y: event.position.y - origin.y - px(this.room.1 / 2.0),
                };
                this.scale(1.0015_f32.powf(up * 3.0).clamp(0.5, 2.0), at, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    if event.click_count == 2 {
                        let fits = this.zoom.is_none();
                        return this.set(fits.then_some(1.0), cx);
                    }
                    this.held = Some(event.position - this.shift);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some(held) = this.held {
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.held = None;
                    } else {
                        this.zoom = Some(this.now());
                        this.shift = event.position - held;
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.held = None;
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let room = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                        let _ = view.update(cx, |this, cx| {
                            this.place = bounds.origin;
                            if this.room != room {
                                this.room = room;
                                // While a frame is being made nobody hears that another one is needed.
                                let view = cx.entity().downgrade();
                                cx.defer(move |cx| drop(view.update(cx, |_, cx| cx.notify())));
                            }
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .children(picture.filter(|_| self.room.0 > 0.0))
            .when(missing, |all| {
                all.flex()
                    .items_center()
                    .justify_center()
                    .text_color(look.soft)
                    .child(t("There is no such picture any more", "Такой картинки больше нет"))
            })
            .child(bar)
    }
}

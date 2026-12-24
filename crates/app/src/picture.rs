//! A picture on its own: the wheel makes it larger or smaller where the pointer is, dragging moves it. It can be copied
//! and saved from here.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use gpui_kit::{
    App, AppContext as _, Asset, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, ImgResourceLoader,
    InteractiveElement as _, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _,
    Pixels, Point, Render, RenderImage, Resource, ScrollEvent, SharedString, Styled as _, Window, actions,
    assets::IconName,
    canvas,
    component::{
        Icon, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        notification::Notification,
    },
    div, img,
    prelude::FluentBuilder as _,
    px,
};
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg::{self, fontdb},
};

use crate::{
    i18n::t,
    theme::{self, look, u},
    ui::{home_folder, name_of},
};

actions!(picture, [Larger, Smaller, Fit, Actual, Left, Right, Up, Down, CopyPicture, SavePicture, Close]);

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
        KeyBinding::new(crate::commands::here_for_good("ctrl-c"), CopyPicture, here),
        KeyBinding::new(crate::commands::here_for_good("ctrl-s"), SavePicture, here),
        KeyBinding::new("escape", Close, here),
    ]);
}

pub struct Closed;

impl EventEmitter<Closed> for PictureView {}

/// Where the picture comes from.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    /// Drawn by BoltText itself, its width and height in points, and what it was painted from: it can be saved as SVG
    /// too.
    Diagram {
        image: Arc<RenderImage>,
        size: (f32, f32),
        svg: Arc<str>,
    },
}

/// What there is to see.
enum Shown {
    /// It is still being read.
    Coming,
    /// Why there is nothing.
    Nothing(SharedString),
    Ready(Arc<RenderImage>),
}

/// How a picture is saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    Svg,
    Png,
    /// As it is.
    Copy,
}

/// What goes into the new file.
enum Content {
    Svg(Arc<str>),
    Png(Arc<RenderImage>),
    File(PathBuf),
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
    /// An SVG as it was painted last, and how sharp.
    painted: Option<(u32, Arc<RenderImage>)>,
}

const STEP: f32 = 1.25;
/// The sides of the largest picture that graphics cards take.
const LARGEST: i32 = 16_384;

/// Where a diagram was saved last.
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

impl PictureView {
    pub fn new(source: Source, over_text: bool, cx: &mut Context<Self>) -> Self {
        cx.on_release(Self::let_go).detach();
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
            painted: None,
        }
    }

    pub fn path(&self) -> Option<&PathBuf> {
        match &self.source {
            Source::File(path) => Some(path),
            Source::Diagram { .. } => None,
        }
    }

    /// Gives the memory back: a photograph takes a hundred megabytes. What lies over a text is shown in the text too.
    fn let_go(&mut self, cx: &mut App) {
        match &self.source {
            Source::File(path) if is_svg(path) => {
                // One that could not be read is read again the next time.
                (0..=SHARPEST).for_each(|step| cx.remove_asset::<Vectors>(&(path.clone(), step)));
                if let Some((_, image)) = self.painted.take() {
                    cx.drop_image(image, None);
                }
            }
            Source::File(path) if !self.over_text => {
                let resource = Resource::Path(path.as_path().into());
                // It has been read if its size is known.
                if self.size.is_some()
                    && let Some(Ok(image)) = cx.fetch_asset::<ImgResourceLoader>(&resource)
                {
                    cx.drop_image(image, None);
                }
                cx.remove_asset::<ImgResourceLoader>(&resource);
            }
            Source::File(_) => {}
            Source::Diagram { image, .. } => cx.drop_image(image.clone(), None),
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
        if self.size.is_none() {
            return;
        }
        let before = self.now();
        let after = (before * by).clamp(smallest(self.fitting()), 32.0);
        let part = after / before;
        self.shift = Point { x: at.x - (at.x - self.shift.x) * part, y: at.y - (at.y - self.shift.y) * part };
        self.zoom = Some(after);
        self.keep();
        cx.notify();
    }

    /// A corner of the picture stays in the window, however far it is pushed.
    fn keep(&mut self) {
        let Some((w, h)) = self.size else { return };
        let zoom = self.now();
        let most = |long: f32, room: f32| px(((long * zoom + room) / 2.0 - 40.0).max(0.0));
        let (x, y) = (most(w, self.room.0), most(h, self.room.1));
        self.shift = Point { x: self.shift.x.clamp(-x, x), y: self.shift.y.clamp(-y, y) };
    }

    fn set(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        (self.zoom, self.shift) = (zoom, Point::default());
        cx.notify();
    }

    fn push(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        self.shift += Point { x: px(x), y: px(y) };
        self.keep();
        cx.notify();
    }

    fn image(&mut self, window: &mut Window, cx: &mut App) -> Shown {
        let path = match &self.source {
            Source::Diagram { image, size, .. } => {
                self.size = Some(*size);
                return Shown::Ready(image.clone());
            }
            Source::File(path) if is_svg(path) => {
                let path = path.clone();
                return self.vector(path, window, cx);
            }
            Source::File(path) => path,
        };
        let image = match window.use_asset::<ImgResourceLoader>(&Resource::Path(path.as_path().into()), cx) {
            None => return Shown::Coming,
            Some(Ok(image)) if image.frame_count() > 0 => image,
            Some(_) => return Shown::Nothing(what_is_wrong(path)),
        };
        let (w, h) = (image.size(0).width.0, image.size(0).height.0);
        if w > LARGEST || h > LARGEST {
            let said = t("This image is too large to be shown", "Картинка слишком велика, чтобы её показать");
            return Shown::Nothing(format!("{said}: {w} × {h}").into());
        }
        self.size = Some((w.max(1) as f32, h.max(1) as f32));
        Shown::Ready(image)
    }

    /// An SVG has no pixels of its own: it is painted anew when somebody comes closer, and stays as it was until then.
    fn vector(&mut self, path: PathBuf, window: &mut Window, cx: &mut App) -> Shown {
        let step = step(self.now() * window.scale_factor(), self.size);
        if let Some((painted, image)) = &self.painted
            && *painted == step
        {
            return Shown::Ready(image.clone());
        }
        let key = (path, step);
        match (window.use_asset::<Vectors>(&key, cx), &self.painted) {
            (None, None) => Shown::Coming,
            // What could be read once is still worth looking at.
            (None | Some(None), Some((_, image))) => Shown::Ready(image.clone()),
            (Some(None), None) => Shown::Nothing(what_is_wrong(&key.0)),
            (Some(Some((image, size))), _) => {
                self.size = Some(size);
                if let Some((_, old)) = self.painted.replace((step, image.clone())) {
                    cx.drop_image(old, Some(window));
                }
                cx.remove_asset::<Vectors>(&key);
                Shown::Ready(image)
            }
        }
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Shown::Ready(image) = self.image(window, cx) else { return };
        // A photograph takes a second.
        let made = cx.background_spawn(async move { png_of(&image) });
        cx.spawn_in(window, async move |_, cx| {
            let Some(png) = made.await else { return };
            let _ = cx.update(|window, cx| {
                let image = gpui_kit::Image::from_bytes(gpui_kit::ImageFormat::Png, png);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&image));
                window.push_notification(Notification::new().message(t("Image copied", "Картинка скопирована")), cx);
            });
        })
        .detach();
    }

    /// Asks where, and writes it there.
    fn save(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        let content = match (&self.source, form) {
            (Source::File(path), _) => Content::File(path.clone()),
            (Source::Diagram { svg, .. }, Form::Svg) => Content::Svg(svg.clone()),
            (Source::Diagram { image, .. }, _) => Content::Png(image.clone()),
        };
        let (folder, name) = match &content {
            Content::File(path) => (path.parent().map(Path::to_path_buf), copy_name(path)),
            Content::Svg(_) => (last_folder(), format!("{}.svg", t("diagram", "схема"))),
            Content::Png(_) => (last_folder(), format!("{}.png", t("diagram", "схема"))),
        };
        let answer = cx.prompt_for_new_path(&folder.unwrap_or_default(), Some(&name));
        // Somebody may write `.png` where `.svg` was offered.
        let other = match &self.source {
            Source::Diagram { image, svg, .. } => Some((image.clone(), svg.clone())),
            _ => None,
        };
        cx.spawn_in(window, async move |_, cx| {
            let Ok(Ok(Some(chosen))) = answer.await else { return };
            let (path, form) = ending(&chosen, form);
            let content = match (other, form) {
                (Some((_, svg)), Form::Svg) => Content::Svg(svg),
                (Some((image, _)), Form::Png) => Content::Png(image),
                _ => content,
            };
            if !matches!(content, Content::File(_)) {
                *FOLDER.lock().unwrap_or_else(|broken| broken.into_inner()) = path.parent().map(Path::to_path_buf);
            }
            let name = name_of(&path);
            // The system has asked about the name that was chosen, not about the one with an ending.
            let taken = path != chosen;
            let done = cx.background_spawn(async move { content.write(&path, taken) }).await;
            let said = match done {
                Ok(()) => format!("{}: {name}", t("Saved", "Сохранено")),
                Err(error) => format!("{}: {error}", t("Couldn’t save", "Не удалось сохранить")),
            };
            let _ = cx.update(|window, cx| window.push_notification(Notification::new().message(said), cx));
        })
        .detach();
    }

    /// What Ctrl+S does.
    fn usual_form(&self) -> Form {
        match self.source {
            Source::File(_) => Form::Copy,
            Source::Diagram { .. } => Form::Svg,
        }
    }
}

fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("svg"))
}

fn what_is_wrong(path: &Path) -> SharedString {
    let gone = !path.exists();
    if gone {
        t("This image no longer exists", "Такой картинки больше нет")
    } else {
        t("This image can’t be read", "Эту картинку не получается прочитать")
    }
    .into()
}

/// An SVG file, and how sharp it is painted: each step is twice as sharp as the one before.
enum Vectors {}

/// The last step.
const SHARPEST: u32 = 10;
/// So many pixels has the longer side of an SVG at most, and all the layers it is painted in together.
const PIXELS: (f32, f32) = (6000.0, 150e6);

impl Asset for Vectors {
    type Source = (PathBuf, u32);
    type Output = Option<(Arc<RenderImage>, (f32, f32))>;

    // An `async fn` would hold on to the App.
    #[allow(clippy::manual_async_fn)]
    fn load((path, step): Self::Source, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { read_svg(path, (1 << step) as f32) }
    }
}

/// An SVG file painted with so many pixels to a point, and its width and height in points.
pub fn read_svg(path: PathBuf, sharp: f32) -> Option<(Arc<RenderImage>, (f32, f32))> {
    const LARGEST_FILE: u64 = 40 << 20;
    let read = move || {
        std::fs::metadata(&path).ok().filter(|file| file.len() < LARGEST_FILE)?;
        let tree = usvg::Tree::from_data(&std::fs::read(path).ok()?, svg_options()).ok()?;
        let size = (tree.size().width(), tree.size().height());
        Some((paint(&tree, sharp, None)?, size))
    };
    // Groups in groups go a thousand deep before they are refused, and that takes more stack than usual.
    std::thread::Builder::new().stack_size(64 << 20).spawn(read).ok()?.join().ok()?
}

/// The step at which nothing is blurred, or the last one that makes a difference for a picture of this size.
fn step(sharp: f32, size: Option<(f32, f32)>) -> u32 {
    let most = size.map_or(f32::MAX, |(w, h)| PIXELS.0 / w.max(h));
    let step = sharp.min(most).max(1.0).log2().ceil();
    (step as u32).min(SHARPEST)
}

/// Paints an SVG with so many pixels to a point, or fewer if it is huge.
pub fn paint(tree: &usvg::Tree, sharp: f32, paper: Option<[u8; 3]>) -> Option<Arc<RenderImage>> {
    let (width, height) = (tree.size().width(), tree.size().height());
    // Every group that is half transparent, clipped or blurred gets a sheet of its own while what is in it is painted.
    let side = (PIXELS.1 / (1 + layers(tree.root())) as f32).sqrt().min(PIXELS.0);
    let sharp = sharp.min(side / width.max(height));
    let pixels = |points: f32| ((points * sharp).ceil() as u32).max(1);
    let mut pixmap = Pixmap::new(pixels(width), pixels(height))?;
    if let Some([r, g, b]) = paper {
        pixmap.fill(Color::from_rgba8(r, g, b, 255));
    }
    resvg::render(tree, Transform::from_scale(sharp, sharp), &mut pixmap.as_mut());
    let (w, h) = (pixmap.width(), pixmap.height());
    let mut data = pixmap.take();
    // GPUI wants blue first and colours that know nothing of how much of them there is.
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha > 0 && alpha < 255 {
            for part in &mut pixel[..3] {
                *part = ((*part as u32 * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(w, h, data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// How many sheets lie over each other at most.
fn layers(group: &usvg::Group) -> usize {
    let inside =
        group.children().iter().map(|node| if let usvg::Node::Group(group) = node { layers(group) } else { 0 });
    inside.max().unwrap_or(0) + usize::from(group.should_isolate())
}

/// Our own fonts; those of the system are read when a letter is in none of them, for that takes seconds.
pub fn svg_options() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut fonts = fontdb::Database::new();
        for font in theme::FONTS {
            fonts.load_font_source(fontdb::Source::Binary(Arc::new(font)));
        }
        fonts.set_sans_serif_family(theme::UI);
        fonts.set_serif_family(theme::SERIF);
        fonts.set_monospace_family(theme::MONO);
        let own = usvg::FontResolver::default_font_selector();
        let other = usvg::FontResolver::default_fallback_selector();
        let resolver = usvg::FontResolver {
            select_font: Box::new(move |font, fonts| {
                let sans = fontdb::Query { families: &[fontdb::Family::SansSerif], ..Default::default() };
                own(font, fonts).or_else(|| fonts.query(&sans))
            }),
            select_fallback: Box::new(move |letter, tried, fonts| {
                other(letter, tried, fonts).or_else(|| {
                    static ALL: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
                    let mine = fonts.clone();
                    *fonts = ALL
                        .get_or_init(|| {
                            let mut all = (*mine).clone();
                            all.load_system_fonts();
                            Arc::new(all)
                        })
                        .clone();
                    other(letter, tried, fonts)
                })
            }),
        };
        usvg::Options {
            fontdb: Arc::new(fonts),
            font_family: theme::UI.into(),
            font_resolver: resolver,
            // Pictures inside a picture may only be in it. An address there may be that of a server, and Windows greets a
            // server with the name of the person.
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
                resolve_string: Box::new(|_, _| None),
            },
            ..Default::default()
        }
    })
}

/// How small a picture gets that fits into the window at `fitting`: a huge one starts below any fixed bound.
fn smallest(fitting: f32) -> f32 {
    (fitting * 0.5).min(0.05)
}

fn last_folder() -> Option<PathBuf> {
    let last = FOLDER.lock().unwrap_or_else(|broken| broken.into_inner()).clone();
    last.filter(|folder| folder.is_dir()).or_else(|| {
        let home = home_folder()?;
        Some(home.join("Documents")).filter(|folder| folder.is_dir()).or(Some(home))
    })
}

/// `hill.png` as `hill – copy.png`.
fn copy_name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ending = path.extension().map(|ending| format!(".{}", ending.to_string_lossy())).unwrap_or_default();
    format!("{stem} – {}{ending}", t("copy", "копия"))
}

/// The path with the ending that belongs to what is written there, and what that is: an ending somebody wrote counts.
fn ending(chosen: &Path, form: Form) -> (PathBuf, Form) {
    let own = chosen.extension().and_then(OsStr::to_str).map(str::to_ascii_lowercase);
    match (form, own.as_deref()) {
        (Form::Copy, _) => (chosen.to_path_buf(), form),
        (_, Some("svg")) => (chosen.to_path_buf(), Form::Svg),
        (_, Some("png")) => (chosen.to_path_buf(), Form::Png),
        _ => {
            let mut path = chosen.as_os_str().to_os_string();
            path.push(if form == Form::Svg { ".svg" } else { ".png" });
            (path.into(), form)
        }
    }
}

impl Content {
    /// `new`: nothing may be written over, for nobody was asked.
    fn write(self, path: &Path, new: bool) -> Result<(), String> {
        if new && path.exists() {
            return Err(t("a file with this name already exists", "файл с таким именем уже есть").into());
        }
        let done = match self {
            Self::Svg(svg) => std::fs::write(path, svg.as_bytes()),
            Self::Png(image) => match png_of(&image) {
                Some(png) => std::fs::write(path, png),
                None => return Err(t("the image can’t be written", "картинка не записывается").into()),
            },
            Self::File(from) => {
                // Copied onto itself a file would be emptied first.
                let same = |a: &Path, b: &Path| Some(a.canonicalize().ok()? == b.canonicalize().ok()?);
                if same(&from, path) == Some(true) {
                    return Err(t("this is the image itself", "это сама картинка").into());
                }
                std::fs::copy(&from, path).map(drop)
            }
        };
        done.map_err(|error| error.to_string())
    }
}

/// GPUI keeps blue first.
fn png_of(image: &RenderImage) -> Option<Vec<u8>> {
    let (width, height) = (image.size(0).width.0 as u32, image.size(0).height.0 as u32);
    let mut rgba = image.as_bytes(0)?.to_vec();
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
        let (image, nothing) = match self.image(window, cx) {
            Shown::Ready(image) => (Some(image), None),
            Shown::Nothing(why) => (None, Some(why)),
            Shown::Coming => (None, None),
        };
        let ready = image.is_some();
        let (zoom, view) = (self.now(), cx.entity().downgrade());
        let picture = image.zip(self.size).map(|(image, (w, h))| {
            let (w, h) = (w * zoom, h * zoom);
            let left = px((self.room.0 - w) / 2.0) + self.shift.x;
            let top = px((self.room.1 - h) / 2.0) + self.shift.y;
            // Only what has a name moves, if it is one that moves.
            img(image).id("image").absolute().left(left).top(top).w(px(w)).h(px(h))
        });
        let tool = |id: &'static str, name: IconName, title: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::empty().path(name.path()))
                .tooltip(title)
                .accessibility_label(title)
        };
        let percent: SharedString = format!("{:.0}{}", zoom * 100.0, t("%", " %")).into();
        let form = |id: &'static str, form: Form, name: &'static str, title: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .label(name)
                .tooltip(title)
                .on_click(cx.listener(move |this, _, window, cx| this.save(form, window, cx)))
        };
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
                    tool("smaller", IconName::ZoomOut, t("Zoom out", "Уменьшить"))
                        .on_click(cx.listener(|this, _, _, cx| this.scale(1.0 / STEP, Point::default(), cx))),
                )
                .child(
                    Button::new("actual")
                        .ghost()
                        .small()
                        .label(percent)
                        .tooltip(t("Actual size", "Настоящий размер"))
                        .on_click(cx.listener(|this, _, _, cx| this.set(Some(1.0), cx))),
                )
                .child(
                    tool("larger", IconName::ZoomIn, t("Zoom in", "Увеличить"))
                        .on_click(cx.listener(|this, _, _, cx| this.scale(STEP, Point::default(), cx))),
                )
                .child(
                    tool("fit", IconName::Maximize, t("Fit to window", "Вписать в окно"))
                        .on_click(cx.listener(|this, _, _, cx| this.set(None, cx))),
                )
                .child(
                    tool("copy", IconName::Copy, t("Copy image", "Скопировать картинку"))
                        .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
                )
                .when(matches!(self.source, Source::File(_)), |bar| {
                    bar.child(
                        tool("save", IconName::Download, t("Save a copy…", "Сохранить копию…"))
                            .on_click(cx.listener(|this, _, window, cx| this.save(Form::Copy, window, cx))),
                    )
                })
                .when(matches!(self.source, Source::Diagram { .. }), |bar| {
                    bar.child(form("svg", Form::Svg, "SVG", t("Save as SVG…", "Сохранить как SVG…")))
                })
                .when(!matches!(self.source, Source::File(_)), |bar| {
                    bar.child(form("png", Form::Png, "PNG", t("Save as PNG…", "Сохранить как PNG…")))
                })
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
            .when(ready, |all| {
                all.cursor(if self.held.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
            })
            .on_action(cx.listener(|this, _: &Larger, _, cx| this.scale(STEP, Point::default(), cx)))
            .on_action(cx.listener(|this, _: &Smaller, _, cx| this.scale(1.0 / STEP, Point::default(), cx)))
            .on_action(cx.listener(|this, _: &Fit, _, cx| this.set(None, cx)))
            .on_action(cx.listener(|this, _: &Actual, _, cx| this.set(Some(1.0), cx)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.push(40.0, 0.0, cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.push(-40.0, 0.0, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.push(0.0, 40.0, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.push(0.0, -40.0, cx)))
            .on_action(cx.listener(|this, _: &CopyPicture, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(|this, _: &SavePicture, window, cx| this.save(this.usual_form(), window, cx)))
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
                        this.keep();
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
            .when_some(nothing, |all, why| all.flex().items_center().justify_center().text_color(look.soft).child(why))
            .child(bar)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    fn dots(width: u32, height: u32) -> Arc<RenderImage> {
        let pixels = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
        Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
    }

    #[test]
    fn an_ending_somebody_writes_counts() {
        let of = |name: &str, form: Form| {
            let (path, form) = ending(Path::new(name), form);
            (path.to_string_lossy().into_owned(), form)
        };
        assert_eq!(of("a.svg", Form::Svg), ("a.svg".into(), Form::Svg));
        assert_eq!(of("a.PNG", Form::Svg), ("a.PNG".into(), Form::Png));
        assert_eq!(of("v1.2", Form::Png), ("v1.2.png".into(), Form::Png));
        assert_eq!(of("a", Form::Svg), ("a.svg".into(), Form::Svg));
        assert_eq!(of("a.jpg", Form::Copy), ("a.jpg".into(), Form::Copy));
    }

    #[test]
    fn a_copy_harms_no_other_file() {
        let folder = tempfile::tempdir().unwrap();
        let (one, two) = (folder.path().join("one.png"), folder.path().join("two.png"));
        std::fs::write(&one, "picture").unwrap();
        assert!(Content::File(one.clone()).write(&one, false).is_err(), "onto itself");
        assert_eq!(std::fs::read(&one).unwrap(), b"picture");
        Content::File(one.clone()).write(&two, false).unwrap();
        assert_eq!(std::fs::read(&two).unwrap(), b"picture");
        // An ending was added, so nobody was asked whether this file may go.
        assert!(Content::Svg("<svg/>".into()).write(&two, true).is_err());
        assert_eq!(std::fs::read(&two).unwrap(), b"picture");
        Content::Png(dots(2, 1)).write(&two, false).unwrap();
        let png = png::Decoder::new(std::io::Cursor::new(std::fs::read(&two).unwrap())).read_info().unwrap();
        assert_eq!(png.info().size(), (2, 1));
    }

    #[test]
    fn an_svg_loads_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let red = folder.path().join("red.svg");
        std::fs::write(
            &red,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><path d="M0 0h9v9h-9z"/></svg>"#,
        )
        .unwrap();
        let svg =
            |inside: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9">{inside}</svg>"#);
        let paints = |svg: &str| {
            let image = paint(&usvg::Tree::from_str(svg, svg_options()).unwrap(), 1.0, None).unwrap();
            image.as_bytes(0).unwrap().iter().any(|part| *part != 0)
        };
        assert!(paints(&svg(r#"<path d="M0 0h9v9h-9z"/>"#)));
        assert!(!paints(&svg(&format!(r#"<image width="9" height="9" href="{}"/>"#, red.display()))));
    }

    /// Half transparent groups in each other, each of which wants a sheet as large as the picture.
    #[test]
    fn many_layers_get_smaller_sheets() {
        let (open, close) = (r#"<g opacity="0.99">"#.repeat(100), "</g>".repeat(100));
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="6000" height="6000">{open}<path d="M0 0h6000v6000h-6000z"/>{close}</svg>"#
        );
        let tree = usvg::Tree::from_str(&svg, svg_options()).unwrap();
        assert_eq!(layers(tree.root()), 100);
        assert!(paint(&tree, 1.0, None).unwrap().size(0).width.0 < 1300);
    }

    #[test]
    fn an_svg_gets_sharper_as_one_comes_closer() {
        let icon = Some((24.0, 24.0));
        assert_eq!([0.02, 1.0, 1.5, 2.0, 9.0].map(|sharp| step(sharp, icon)), [0, 0, 1, 1, 4]);
        // More pixels than this there are not.
        assert_eq!(step(32.0, Some((3000.0, 10.0))), 1);
        assert_eq!(step(32.0, Some((90_000.0, 10.0))), 0);
        assert_eq!(step(1e9, None), SHARPEST);
    }

    #[gpui_kit::test]
    fn it_never_leaves_the_window(cx: &mut TestAppContext) {
        let source = Source::Diagram { image: dots(4, 4), size: (40_000.0, 200.0), svg: "".into() };
        let view = cx.new(|cx| PictureView::new(source, false, cx));
        view.update(cx, |view, cx| {
            (view.size, view.room) = (Some((40_000.0, 200.0)), (800.0, 600.0));
            // Smaller is smaller, for a huge picture too.
            let fits = view.now();
            view.scale(1.0 / STEP, Point::default(), cx);
            assert!(view.now() < fits, "{} after {fits}", view.now());
            view.push(1e9, -1e9, cx);
            let (x, y) = (f32::from(view.shift.x), f32::from(view.shift.y));
            let half = 40_000.0 * view.now() / 2.0;
            assert!(x - half < 400.0 && y + 100.0 * view.now() > -300.0, "{x} {y}");
            // What is under the pointer stays under it.
            view.set(Some(1.0), cx);
            let at = Point { x: px(100.0), y: px(-50.0) };
            view.scale(2.0, at, cx);
            assert_eq!(view.shift, Point { x: px(-100.0), y: px(50.0) });
        });
    }
}

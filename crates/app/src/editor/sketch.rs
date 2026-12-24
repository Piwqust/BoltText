//! Diagrams of code blocks as pictures. They are drawn on another thread, a moment after the writing stops;
//! until then the picture from before stays.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Duration,
};

use gpui_kit::{App, AppContext as _, Asset, Hsla, RenderImage, SharedString, Task};
use letterpin_diagrams::{Kind, Style};
use resvg::{
    tiny_skia::{Color, Pixmap, Transform},
    usvg::{self, fontdb},
};

use super::{Editor, drawn::Sketch, layout::Type};
use crate::{
    picture::Source,
    theme::{self, Look},
};

/// The time without a key after which a diagram is drawn anew.
const PAUSE: Duration = Duration::from_millis(280);
/// So many are kept.
const MOST: usize = 64;
/// More pixels than this in one direction no picture gets.
const LARGEST: f32 = 6000.0;

/// What there is to show for a block: the last picture that came out well, and what is wrong now.
#[derive(Clone, Default)]
pub struct Drawn {
    pub sketch: Option<Rc<Sketch>>,
    pub note: Option<SharedString>,
    /// What it was drawn from, and the ground it was drawn for.
    source: u64,
    paper: [u8; 3],
}

pub type Done = Result<Rc<Sketch>, SharedString>;

#[derive(Default)]
pub struct Sketches {
    made: HashMap<u64, Done>,
    /// By the first line of the block: what was shown for it last.
    last: HashMap<usize, Drawn>,
    /// What is being drawn for the block that begins in this line.
    asked: HashMap<usize, (u64, Task<()>)>,
}

#[cfg(test)]
impl Sketches {
    /// Answers for the thread that draws.
    pub fn answer(&mut self, done: Done) {
        let keys: Vec<u64> = self.asked.values().map(|(key, _)| *key).chain(self.made.keys().copied()).collect();
        self.last.clear();
        self.made.extend(keys.into_iter().map(|key| (key, done.clone())));
    }
}

impl Editor {
    /// What is shown now for the block that begins in this line.
    pub(super) fn sketch_of(&self, line: usize) -> Option<Rc<Sketch>> {
        self.sketches.last.get(&line)?.sketch.clone()
    }

    /// The picture of a diagram, or the one from before while the new one is drawn.
    pub(super) fn sketch(
        &mut self,
        line: usize,
        kind: Kind,
        source: &str,
        (ty, look, room, scale): (&Type, &Look, f32, f32),
        cx: &mut App,
    ) -> Drawn {
        let style = Style {
            dark: look.dark,
            paper: bytes(look.paper),
            panel: bytes(look.panel),
            ink: bytes(look.ink),
            soft: bytes(look.soft),
            line: bytes(look.line),
            accent: bytes(look.accent),
            font: theme::UI.into(),
            font_size: (ty.text_size * 0.82).round(),
        };
        let mut hash = DefaultHasher::new();
        (kind, source).hash(&mut hash);
        let written = hash.finish();
        (style.dark, style.paper, style.panel, style.ink, style.accent).hash(&mut hash);
        (style.font_size.to_bits(), room.to_bits(), scale.to_bits()).hash(&mut hash);
        let key = hash.finish();
        let sketches = &mut self.sketches;
        let last = sketches.last.entry(line).or_default();
        if let Some(done) = sketches.made.get(&key) {
            sketches.asked.remove(&line);
            last.source = written;
            last.note = done.as_ref().err().cloned();
            if let Ok(sketch) = done {
                (last.sketch, last.paper) = (Some(sketch.clone()), style.paper);
            } else if last.paper != style.paper {
                // The old picture has the colours of another theme.
                last.sketch = None;
            }
            return last.clone();
        }
        let before = last.clone();
        if sketches.asked.get(&line).is_some_and(|(asked, _)| *asked == key) {
            return before;
        }
        // Only while one writes there is something to wait for.
        let writing = before.source != written && (before.source != 0 || sketches.asked.contains_key(&line));
        let pause = if writing { PAUSE } else { Duration::ZERO };
        let (source, me) = (source.to_string(), self.me.clone());
        let task = cx.spawn(async move |cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let done = cx.background_spawn(async move { draw(kind, &source, &style, room, scale) }).await;
            let _ = me.update(cx, |this, cx| {
                if this.sketches.made.len() >= MOST {
                    this.sketches.made.clear();
                }
                this.sketches.made.insert(key, done.map(Rc::new).map_err(SharedString::from));
                this.epoch += 1;
                cx.notify();
            });
        });
        self.sketches.asked.insert(line, (key, task));
        before
    }

    /// Lines have come or gone: the pictures move along with their blocks.
    pub(super) fn move_sketches(&mut self, change: &letterpin_core::Change) {
        if change.lines_inserted == change.lines_removed || self.sketches.last.is_empty() {
            return;
        }
        let last = std::mem::take(&mut self.sketches.last);
        let moved = |line: usize| {
            if line > change.line { (line + change.lines_inserted).saturating_sub(change.lines_removed) } else { line }
        };
        self.sketches.last = last.into_iter().map(|(line, drawn)| (moved(line), drawn)).collect();
    }
}

fn bytes(colour: Hsla) -> [u8; 3] {
    let c = colour.to_rgb();
    [c.r, c.g, c.b].map(|part| (part * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn draw(kind: Kind, source: &str, style: &Style, room: f32, scale: f32) -> Result<Sketch, String> {
    let drawn = std::panic::catch_unwind(|| letterpin_diagrams::draw(kind, source, style)).unwrap_or_else(|_| {
        Err(letterpin_diagrams::Mistake {
            text: crate::i18n::t("cannot be drawn", "не получается нарисовать").into(),
            line: None,
        })
    });
    let drawing = drawn.map_err(|mistake| match mistake.line {
        Some(line) => format!("{} {}: {}", crate::i18n::t("Line", "Строка"), line + 1, mistake.text),
        None => mistake.text,
    })?;
    picture(&drawing.svg, room, scale, style.paper)
}

/// A file with an SVG picture and how much larger than it is it will be shown. GPUI could read it too, but
/// looks through all fonts of the system first, and that takes seconds.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SvgFile(pub PathBuf, u32);

impl SvgFile {
    pub fn new(path: PathBuf, scale: f32) -> Self {
        Self(path, scale.max(1.0).to_bits())
    }
}

pub enum SvgFiles {}

/// A picture and its own width and height in points.
type Opened = (Arc<RenderImage>, (f32, f32));

impl Asset for SvgFiles {
    type Source = SvgFile;
    type Output = Option<Opened>;

    fn load(source: SvgFile, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        const LARGEST_FILE: u64 = 40 << 20;
        async move {
            let SvgFile(path, scale) = source;
            std::fs::metadata(&path).ok().filter(|m| m.len() < LARGEST_FILE)?;
            let tree = usvg::Tree::from_data(&std::fs::read(path).ok()?, options()).ok()?;
            let picture = raster(&tree, f32::MAX, f32::from_bits(scale), None).ok()?;
            Some((picture.image, (picture.width, picture.height)))
        }
    }
}

/// An SVG as a picture no wider than `room` points.
fn picture(svg: &str, room: f32, scale: f32, paper: [u8; 3]) -> Result<Sketch, String> {
    let tree = usvg::Tree::from_str(svg, options()).map_err(|error| error.to_string())?;
    // On its paper at once: over nothing the edges of white boxes come out grey when the picture is scaled.
    Ok(Sketch { svg: svg.into(), paper, ..raster(&tree, room, scale, Some(paper))? })
}

/// A diagram to look at closely.
pub(super) fn large(sketch: &Sketch, scale: f32) -> Source {
    match picture(&sketch.svg, f32::MAX, scale, sketch.paper) {
        Ok(large) => Source::Drawn(large.image, (large.width, large.height)),
        Err(_) => Source::Drawn(sketch.image.clone(), (sketch.width, sketch.height)),
    }
}

fn raster(tree: &usvg::Tree, room: f32, scale: f32, paper: Option<[u8; 3]>) -> Result<Sketch, String> {
    let (width, height) = (tree.size().width(), tree.size().height());
    let share = (room / width).min(1.0);
    let sharp = (share * scale).min(LARGEST / width.max(height));
    let pixels = |points: f32| ((points * sharp).ceil() as u32).max(1);
    let mut pixmap = Pixmap::new(pixels(width), pixels(height)).ok_or("too large")?;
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
    let buffer = image::RgbaImage::from_raw(w, h, data).ok_or("too large")?;
    let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
    Ok(Sketch {
        image,
        svg: Arc::default(),
        paper: paper.unwrap_or_default(),
        width: width * share,
        height: height * share,
    })
}

/// Our own fonts; those of the system are read when a letter is in none of them.
fn options() -> &'static usvg::Options<'static> {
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
            // A picture inside of the picture may be written into it, but no other file is read for it: the address
            // could lead to another computer.
            image_href_resolver: usvg::ImageHrefResolver { resolve_string: Box::new(|_, _| None), ..Default::default() },
            ..Default::default()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_reads_no_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("a.svg");
        std::fs::write(&other, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>").unwrap();
        let resolver = &options().image_href_resolver;
        assert!((resolver.resolve_string)(other.to_str().unwrap(), options()).is_none());
    }

    #[test]
    fn a_drawing_becomes_a_picture_that_fits() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100"><rect width="400" height="100" fill="#ff0000"/><text x="10" y="50" font-family="Inter" font-size="20">Привет</text></svg>"##;
        let sketch = picture(svg, 200.0, 2.0, [255; 3]).unwrap();
        assert_eq!((sketch.width, sketch.height), (200.0, 50.0));
        assert_eq!(sketch.image.size(0).width.0, 400);
        assert_eq!(sketch.image.as_bytes(0).unwrap()[..4], [0, 0, 255, 255], "blue, green, red, all of it");
        assert!(sketch.image.as_bytes(0).unwrap().chunks(4).any(|p| p[2] < 128), "the letters are there");
        assert!(picture("<svg", 200.0, 1.0, [255; 3]).is_err());
    }
}

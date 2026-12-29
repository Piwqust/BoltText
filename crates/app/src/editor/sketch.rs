//! Diagrams of code blocks as pictures. They are drawn on another thread, a moment after the writing stops;
//! until then the picture from before stays.

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttext_diagrams::{Kind, Style};
use gpui_kit::{App, AppContext as _, Asset, Hsla, RenderImage, SharedString, Task};
use resvg::usvg;

use super::{Editor, drawn::Sketch, layout::Type};
use crate::{
    i18n::t,
    picture::{self, Source},
    theme::{self, Look},
};

/// The time without a key after which a diagram is drawn anew.
const PAUSE: Duration = Duration::from_millis(280);
/// So many are kept.
const MOST: usize = 64;
/// What did not come out is tried again after this time, and then each time after twice as long: the system may only have
/// been busy, but a diagram that is too much for it is not to keep it at work.
const AGAIN: Duration = Duration::from_secs(10);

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

struct Made {
    done: Done,
    /// From when on it is tried again, and how long the wait was.
    again: Instant,
    wait: Duration,
}

impl Made {
    fn new(done: Done, now: Instant, wait: Duration) -> Self {
        Self { done, again: now + wait, wait }
    }
}

#[derive(Default)]
pub struct Sketches {
    made: HashMap<u64, Made>,
    /// By the first line of the block: what was shown for it last.
    last: HashMap<usize, Drawn>,
    /// What is being drawn for the block that begins in this line.
    asked: HashMap<usize, (u64, Task<()>)>,
}

#[cfg(test)]
impl Sketches {
    /// Answers for the thread that draws.
    pub fn answer(&mut self, done: Done, now: Instant) {
        let keys: Vec<u64> = self.asked.values().map(|(key, _)| *key).chain(self.made.keys().copied()).collect();
        self.last.clear();
        self.made.extend(keys.into_iter().map(|key| (key, Made::new(done.clone(), now, AGAIN))));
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
        let look = look.goal();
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
        let now = cx.background_executor().now();
        let sketches = &mut self.sketches;
        let mut wait = AGAIN;
        if let Some(failed) = sketches.made.get(&key).filter(|made| made.done.is_err() && made.again <= now) {
            wait = failed.wait * 2;
            sketches.made.remove(&key);
            sketches.asked.remove(&line);
        }
        let last = sketches.last.entry(line).or_default();
        if let Some(Made { done, .. }) = sketches.made.get(&key) {
            sketches.asked.remove(&line);
            last.source = written;
            last.note = done.as_ref().err().cloned();
            if let Ok(sketch) = done {
                self.arrivals.is_here(&format!("line {line}"), sketch.image.id);
                (last.sketch, last.paper) = (Some(sketch.clone()), style.paper);
            } else if last.paper != style.paper {
                // The old picture has the colours of another theme.
                last.sketch = None;
            }
            return last.clone();
        }
        let before = last.clone();
        if before.sketch.is_none() {
            self.arrivals.wait_for(&format!("line {line}"));
        }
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
                let done = done.map(Rc::new).map_err(SharedString::from);
                this.sketches.made.insert(key, Made::new(done, cx.background_executor().now(), wait));
                this.epoch += 1;
                cx.notify();
            });
        });
        self.sketches.asked.insert(line, (key, task));
        before
    }

    /// Lines have come or gone: the pictures move along with their blocks.
    pub(super) fn move_sketches(&mut self, change: &bolttext_core::Change) {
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
    let drawing = bolttext_diagrams::draw(kind, source, style).map_err(|mistake| match mistake.line {
        Some(line) => format!("{} {}: {}", t("Line", "Строка"), line + 1, mistake.text),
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

    // An `async fn` would hold on to the App.
    #[allow(clippy::manual_async_fn)]
    fn load(source: SvgFile, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move { picture::read_svg(source.0, f32::from_bits(source.1)) }
    }
}

/// An SVG as a picture no wider than `room` points.
fn picture(svg: &str, room: f32, scale: f32, paper: [u8; 3]) -> Result<Sketch, String> {
    let tree = usvg::Tree::from_str(svg, picture::svg_options()).map_err(|error| error.to_string())?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let share = (room / width).min(1.0);
    // On its paper at once: over nothing the edges of white boxes come out grey when the picture is scaled.
    let too_large = t("this diagram is too large for one picture", "эта схема слишком велика для одной картинки");
    let image = picture::paint(&tree, share * scale, Some(paper)).ok_or(too_large)?;
    Ok(Sketch { image, svg: svg.into(), paper, width: width * share, height: height * share })
}

/// A diagram to look at closely.
pub(super) fn large(sketch: &Sketch, scale: f32) -> Source {
    let (image, size) = match picture(&sketch.svg, f32::MAX, scale, sketch.paper) {
        Ok(large) => (large.image, (large.width, large.height)),
        Err(_) => (sketch.image.clone(), (sketch.width, sketch.height)),
    };
    Source::Diagram { image, size, svg: sketch.svg.clone() }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::tests::{Desk, open};

    #[gpui_kit::test]
    async fn what_did_not_come_out_is_tried_again(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("```mermaid\nflowchart\n  A --> B\n```\n\nконец");
        // Lays the lines out again, and says what is shown for the block.
        let look = |desk: &mut Desk| {
            desk.edit(|editor, cx| {
                editor.epoch += 1;
                cx.notify();
            });
            desk.settle();
            let last =
                desk.edit(|editor, _| editor.sketches.last.get(&0).cloned()).expect("the block is on the screen");
            (last.sketch.is_some(), last.note)
        };
        desk.edit(|editor, cx| editor.sketches.answer(Err("busy".into()), cx.background_executor().now()));
        assert_eq!(look(&mut desk), (false, Some("busy".into())));
        desk.cx.executor().advance_clock(AGAIN / 2);
        assert_eq!(look(&mut desk), (false, Some("busy".into())), "not at once");
        desk.cx.executor().advance_clock(AGAIN);
        look(&mut desk);
        assert_eq!(look(&mut desk), (true, None));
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

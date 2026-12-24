//! Diagrams written as text, drawn as SVG: Mermaid, flowchart.js, js-sequence, PlantUML and Vega-Lite.

mod flow;
mod graph;
mod guard;
mod mermaid;
mod paint;
mod pie;
mod plantuml;
mod sequence;
mod svg;
#[cfg(test)]
mod tests;
mod text;
mod vega;
mod widths;

use std::{
    hash::{DefaultHasher, Hash as _, Hasher as _},
    sync::atomic::{AtomicBool, Ordering},
};

/// The language of a code block that is a diagram.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Mermaid,
    Flowchart,
    Sequence,
    PlantUml,
    VegaLite,
}

impl Kind {
    /// By the word after ``` in Markdown.
    pub fn of(language: &str) -> Option<Self> {
        Some(match language.trim().to_ascii_lowercase().as_str() {
            "mermaid" | "mmd" => Self::Mermaid,
            "flowchart" | "flow" => Self::Flowchart,
            "sequence" => Self::Sequence,
            "plantuml" | "puml" => Self::PlantUml,
            "vega-lite" | "vegalite" => Self::VegaLite,
            _ => return None,
        })
    }
}

/// The colours of the page the diagram stands on, as red, green and blue.
#[derive(Clone, PartialEq, Debug)]
pub struct Style {
    pub dark: bool,
    pub paper: [u8; 3],
    /// Ground of boxes.
    pub panel: [u8; 3],
    pub ink: [u8; 3],
    pub soft: [u8; 3],
    pub line: [u8; 3],
    pub accent: [u8; 3],
    /// A font family that is there.
    pub font: String,
    pub font_size: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Drawing {
    pub svg: String,
    pub width: f32,
    pub height: f32,
}

/// Why nothing could be drawn, in a few words, and the line of the source it is about (from zero).
#[derive(Clone, PartialEq, Debug)]
pub struct Mistake {
    pub text: String,
    pub line: Option<usize>,
}

static RUSSIAN: AtomicBool = AtomicBool::new(false);

/// In which language mistakes are told from now on.
pub fn speak_russian(on: bool) {
    RUSSIAN.store(on, Ordering::Relaxed);
}

/// The one of two texts that is in the language of the person.
fn t<'a>(english: &'a str, russian: &'a str) -> &'a str {
    if RUSSIAN.load(Ordering::Relaxed) { russian } else { english }
}

impl Mistake {
    fn new(english: &str, russian: &str) -> Self {
        Self { text: t(english, russian).to_string(), line: None }
    }

    fn at(line: usize, english: &str, russian: &str) -> Self {
        Self { line: Some(line), ..Self::new(english, russian) }
    }

    fn empty() -> Self {
        Self::new("there is nothing to draw yet", "пока нечего рисовать")
    }

    fn too_long() -> Self {
        Self::new("this diagram is too long", "эта схема слишком длинная")
    }

    fn too_large() -> Self {
        Self::new("this diagram is too large for one picture", "эта схема слишком велика для одной картинки")
    }

    fn too_deep(line: usize) -> Self {
        Self::at(line, "this is nested too deeply", "слишком глубокая вложенность")
    }

    fn failed() -> Self {
        Self::new("this diagram cannot be drawn", "эту схему не получается нарисовать")
    }
}

/// So many bytes a source may have. The data of a chart may be longer, see there.
const LONGEST: usize = 100_000;
/// So long a finished drawing may be, and so many points wide or high.
const HEAVIEST: usize = 8 << 20;
const WIDEST: f32 = 1e6;

/// Blocks until it is drawn, five seconds at most. A panic inside is a `Mistake` too, in a build that unwinds.
pub fn draw(kind: Kind, source: &str, style: &Style) -> Result<Drawing, Mistake> {
    if source.trim().is_empty() {
        return Err(Mistake::empty());
    }
    if kind != Kind::VegaLite && source.len() > LONGEST {
        return Err(Mistake::too_long());
    }
    // Letters without a meaning of their own: some of them stand for boxes and figures while a drawing is made.
    let source: String = source.replace("\r\n", "\n").chars().filter(|letter| !is_private(*letter)).collect();
    let style = style.clone();
    guard::run(move || paint_one(kind, &source, &style))
}

fn is_private(letter: char) -> bool {
    matches!(letter, '\u{E000}'..='\u{F8FF}')
}

fn paint_one(kind: Kind, source: &str, style: &Style) -> Result<Drawing, Mistake> {
    let drawn = match kind {
        Kind::Mermaid => mermaid::draw(source, style),
        Kind::Flowchart => flow::draw(source, style),
        Kind::Sequence => sequence::js::draw(source, style),
        Kind::PlantUml => plantuml::draw(source, style),
        Kind::VegaLite => vega::draw(source, style),
    };
    // An end that is missing is missed one line after the last.
    let last = source.lines().count().saturating_sub(1);
    let drawing = drawn.map_err(|mistake| Mistake { line: mistake.line.map(|line| line.min(last)), ..mistake })?;
    let fits = |side: f32| (1.0..=WIDEST).contains(&side);
    if drawing.svg.len() > HEAVIEST || !fits(drawing.width) || !fits(drawing.height) {
        return Err(Mistake::too_large());
    }
    Ok(own_names(drawing, kind, source))
}

/// Drawings stand together in one exported page, and there a second gradient called `ramp` would never be seen: what
/// has a name in a drawing gets one that belongs to this source.
fn own_names(drawing: Drawing, kind: Kind, source: &str) -> Drawing {
    if !drawing.svg.contains(" id=\"") {
        return drawing;
    }
    let mut hash = DefaultHasher::new();
    (kind, source).hash(&mut hash);
    let mark = format!("d{:08x}-", hash.finish() as u32);
    // In a text the quotes are written in another way.
    let svg = drawing.svg.replace(" id=\"", &format!(" id=\"{mark}")).replace("\"url(#", &format!("\"url(#{mark}"));
    Drawing { svg, ..drawing }
}

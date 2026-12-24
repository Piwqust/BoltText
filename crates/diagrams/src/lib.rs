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

impl Mistake {
    fn new(text: &str) -> Self {
        Self { text: text.to_string(), line: None }
    }

    fn at(line: usize, text: &str) -> Self {
        Self { text: text.to_string(), line: Some(line) }
    }

    fn empty() -> Self {
        Self::new("there is nothing to draw yet")
    }
}

/// Blocks until it is drawn, five seconds at most. A panic inside is a `Mistake` too, in a build that unwinds.
pub fn draw(kind: Kind, source: &str, style: &Style) -> Result<Drawing, Mistake> {
    if source.trim().is_empty() {
        return Err(Mistake::empty());
    }
    let (source, style) = (source.replace("\r\n", "\n"), style.clone());
    guard::run(move || paint_one(kind, &source, &style))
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
    drawn.map_err(|mistake| Mistake { line: mistake.line.map(|line| line.min(last)), ..mistake })
}

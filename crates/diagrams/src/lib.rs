//! Diagrams written as text, drawn as SVG: Mermaid, flowchart.js, js-sequence, PlantUML and Vega-Lite.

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

pub fn draw(_kind: Kind, _source: &str, _style: &Style) -> Result<Drawing, Mistake> {
    Err(Mistake { text: "not yet".into(), line: None })
}

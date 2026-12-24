//! The finished SVG of the crate, gone through element by element: colours it has of its own become the page's, lines
//! get thinner, arrows smaller, links and invisible letters go, and what is only drawn here takes its place.

use super::{
    cell::{Cells, Set},
    figure,
    fit::{NOTE, ROOM},
    uml::Uml,
};
use crate::{
    paint::{Paint, Rgb, hex, mix, on, read},
    svg::{Canvas, Shape, Tools, Type, num},
    text::lines,
};

/// Colours somebody chose himself, and those already right, are handed to the crate with this at their end: that way they
/// are told from its own.
const SURE: &str = "ff";

pub fn sure(colour: Rgb) -> String {
    hex(colour) + SURE
}

/// What a drawing consists of. A drawing may stand in an exported page, so nothing else gets through, whatever the text
/// of a diagram has talked the crate into: no script, no address.
const TAGS: [&str; 16] = [
    "circle",
    "clipPath",
    "defs",
    "ellipse",
    "g",
    "line",
    "linearGradient",
    "marker",
    "path",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "text",
    "tspan",
];
const PARTS: [&str; 52] = [
    "clip-path",
    "cx",
    "cy",
    "d",
    "dominant-baseline",
    "dx",
    "dy",
    "fill",
    "fill-opacity",
    "fill-rule",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "gradientUnits",
    "height",
    "id",
    "marker-end",
    "marker-start",
    "markerHeight",
    "markerUnits",
    "markerWidth",
    "offset",
    "opacity",
    "orient",
    "paint-order",
    "points",
    "r",
    "refX",
    "refY",
    "rx",
    "ry",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "text-decoration",
    "transform",
    "viewBox",
    "width",
    "x",
    "x1",
    "x2",
    "xml:space",
    "y",
    "y1",
    "y2",
];

/// Only something else in the same drawing may be pointed to.
fn is_ours((key, value): &(&str, String)) -> bool {
    PARTS.contains(key) && (!value.to_ascii_lowercase().contains("url(") || value.starts_with("url(#"))
}

struct Tag<'a> {
    name: &'a str,
    parts: Vec<(&'a str, String)>,
    /// `/>`
    single: bool,
}

impl<'a> Tag<'a> {
    fn read(text: &'a str) -> Self {
        let single = text.ends_with('/');
        let text = text.trim_end_matches('/');
        let (name, mut rest) = text.split_once(' ').unwrap_or((text, ""));
        let mut parts = Vec::new();
        while let Some((key, after)) = rest.split_once("=\"") {
            let Some((value, after)) = after.split_once('"') else { break };
            parts.push((key.trim(), value.to_string()));
            rest = after;
        }
        Self { name, parts, single }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.parts.iter().find(|(name, _)| *name == key).map(|(_, value)| value.as_str())
    }

    fn number(&self, key: &str) -> Option<f32> {
        self.get(key)?.parse().ok()
    }

    fn set(&mut self, key: &'a str, value: String) {
        match self.parts.iter_mut().find(|(name, _)| *name == key) {
            Some(part) => part.1 = value,
            None => self.parts.push((key, value)),
        }
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(self.name);
        for (key, value) in &self.parts {
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            out.push_str(value);
            out.push('"');
        }
        out.push_str(if self.single { "/>" } else { ">" });
    }
}

/// What a kind of diagram needs besides its colours.
#[derive(Default)]
pub struct Care {
    pub uml: Option<Uml>,
    /// Text lies on lines and gets a rim in the colour of the page.
    pub rim: bool,
    pub cells: Option<Cells>,
    /// Empty paper to the right of the last bar goes.
    pub tight: bool,
    /// Notes of several lines. In the drawing one letter stands for each.
    pub notes: Vec<Vec<String>>,
}

pub fn recolour(body: &str, care: &Care, tools: &Tools) -> String {
    let paint = &tools.paint;
    let rim = care.rim;
    let mut out = String::with_capacity(body.len() + body.len() / 8);
    let mut rest = body;
    let mut ground = paint.paper;
    let mut marker = false;
    // Where the last rectangle stands in what is written, and in the picture.
    let mut rect: Option<(usize, (f32, f32, f32, f32))> = None;
    let mut late = Canvas::default();
    // The baseline inside of a text of several lines.
    let mut base = 0.0;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find('>') else { break };
        let inside = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        if let Some(ends) = inside.strip_prefix('/') {
            marker &= ends != "marker";
            if TAGS.contains(&ends.trim()) {
                out.push('<');
                out.push_str(inside);
                out.push('>');
            }
            continue;
        }
        let mut tag = Tag::read(inside);
        match tag.name {
            // Shadows, what a pointer would be told, and what does something.
            "filter" | "title" | "desc" | "style" | "script" | "foreignObject" => {
                if !tag.single {
                    let close = format!("</{}>", tag.name);
                    rest = rest.find(&close).map_or("", |at| &rest[at + close.len()..]);
                }
                continue;
            }
            "marker" => {
                marker = true;
                let share = if tag.get("id").is_some_and(|id| id.contains("arrow") || id.contains("axis")) {
                    if tag.number("markerWidth").is_some_and(|wide| wide > 9.0) { 0.85 } else { 1.3 }
                } else {
                    1.1
                };
                for key in ["markerWidth", "markerHeight"] {
                    if let Some(size) = tag.number(key) {
                        tag.set(key, num(size * share));
                    }
                }
                tag.set("markerUnits", "userSpaceOnUse".into());
            }
            // What is inside of a link stays.
            name if !TAGS.contains(&name) => continue,
            _ => {}
        }
        tag.parts.retain(is_ours);
        for (_, value) in &mut tag.parts {
            // Empty parts of a chart have no place, and a drawing with such a number cannot be read.
            for odd in ["NaN", "inf"] {
                if value.contains(odd) {
                    *value = value.replace(odd, "0");
                }
            }
        }
        let is_text = matches!(tag.name, "text" | "tspan");
        for (key, value) in &mut tag.parts {
            match *key {
                "fill" | "stroke" | "flood-color" | "stop-color" => {
                    let line = *key == "stroke";
                    if let Some(own) = value.strip_suffix(SURE).filter(|own| own.len() == 7) {
                        *value = own.to_string();
                    } else if let Some(new) = swap(value, line, is_text, marker, ground, paint) {
                        *value = hex(new);
                    }
                }
                "stroke-width" if value == "1.5" || value == "2" && !is_text => *value = "1.2".into(),
                // Marks of one day in a plan.
                "stroke-width" if value == "4" && !rim => *value = "1.5".into(),
                "stroke-width" if value == "3" || value == "2.5" => *value = "2".into(),
                _ => {}
            }
        }
        if rim
            && tag.name == "text"
            && tag.get("fill").and_then(read).is_some_and(|ink| ink == paint.soft || ink == paint.ink)
        {
            for (key, value) in [("stroke", hex(paint.paper)), ("stroke-width", "3".into())] {
                tag.set(key, value);
            }
            tag.set("paint-order", "stroke".into());
        }
        if !is_text
            && !marker
            && let Some(fill) = tag.get("fill").and_then(read)
        {
            ground = fill;
        }
        if let Some(uml) = &care.uml {
            if tag.name == "path"
                && let (Some(d), Some(colour)) = (tag.get("d"), tag.get("stroke"))
                && let Some(drawn) = uml.wire(colour, d, &mut late, tools)
            {
                out.push_str(&drawn);
                continue;
            }
            if tag.name == "text"
                && let Some(end) = rest.find("</text>")
                && let Some((start, place)) = rect
                && let Some(drawn) = uml.plate(&rest[..end], place, tools)
            {
                out.truncate(start);
                out.push_str(&drawn);
                rest = &rest[end + "</text>".len()..];
                continue;
            }
        }
        if tag.name == "text"
            && let Some(end) = rest.find("</text>")
            && let Some((start, place)) = rect
        {
            let inside = &rest[..end];
            if let Some(drawn) = care.note(inside, place, tools) {
                out.truncate(start);
                out.push_str(&drawn);
                rest = &rest[end + "</text>".len()..];
                continue;
            }
            // The ground of a label is one line high, or as wide as the invisible letters make it.
            if out[start..].starts_with("<rect") && !out[start + 1..].contains('<') && ground == paint.paper {
                let parts = spans(inside);
                if parts.len() > 1 {
                    let wide = tools.face.widest(&parts, 12.0, false) + 10.0;
                    let high = parts.len() as f32 * 18.0;
                    let (x, y) = (place.0 + place.2 / 2.0, tag.number("y").unwrap_or(0.0) - 5.0);
                    let mut canvas = Canvas::default();
                    canvas.rect(x - wide / 2.0, y - high / 2.0, wide, high, 0.0, Shape::fill(paint.paper));
                    out.truncate(start);
                    out.push_str(&canvas.body);
                }
            }
            if let Some(cells) = care.cells {
                let number = |key: &str| tag.number(key).unwrap_or(0.0);
                let set = Set {
                    x: number("x"),
                    y: number("y"),
                    size: tag.number("font-size").unwrap_or(14.0),
                    bold: tag.get("font-weight") == Some("bold"),
                    anchor: tag.get("text-anchor").unwrap_or_default().into(),
                    ink: tag.get("fill").and_then(read).unwrap_or(paint.ink),
                };
                if let Some(drawn) = cells.fit(&set, inside, place, tools) {
                    out.push_str(&drawn);
                    rest = &rest[end + "</text>".len()..];
                    continue;
                }
            }
        }
        if tag.name == "rect" {
            let of = |key: &str| tag.number(key).unwrap_or(0.0);
            rect = Some((out.len(), (of("x"), of("y"), of("width"), of("height"))));
        }
        match tag.name {
            "text" => base = tag.number("y").unwrap_or(0.0),
            "tspan" => {
                base += tag.number("dy").unwrap_or(0.0);
                let end = rest.find('<').unwrap_or(0);
                if figure::draw(&mut late, &rest[..end], tag.number("x").unwrap_or(0.0), base, tools) {
                    rest = &rest[end..];
                }
            }
            _ => {}
        }
        tag.write(&mut out);
    }
    out.push_str(rest);
    // On top of the boxes.
    out.push_str(&late.body);
    out.retain(|letter| letter != ROOM);
    out
}

/// The lines of a text that consists of parts; a part with a place of its own begins a line.
fn spans(inside: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in inside.split("</tspan>") {
        let Some((tag, text)) = part.rsplit_once('>') else { continue };
        let text = lines(&text.replace(ROOM, "")).join(" ");
        match out.last_mut() {
            Some(last) if !tag.contains(" x=") => last.push_str(&text),
            _ => out.push(text),
        }
    }
    out
}

impl Care {
    /// A note in the middle of the box that was kept for it.
    fn note(&self, text: &str, (x, y, wide, high): (f32, f32, f32, f32), tools: &Tools) -> Option<String> {
        let at = u32::from(text.chars().next()?).checked_sub(NOTE)?;
        let lines = self.notes.get(at as usize)?;
        let set = Type::new(12.0, tools.paint.ink).middle();
        let (w, h) = (tools.face.widest(lines, 12.0, false) + 20.0, lines.len() as f32 * set.step() + 12.0);
        let (x, y) = (x + wide / 2.0, y + high / 2.0);
        let mut canvas = Canvas::default();
        let shape = Shape::fill(tools.paint.note).stroke(tools.paint.note_edge);
        canvas.rect(x - w / 2.0, y - h / 2.0, w, h, 0.0, shape);
        canvas.block(x, y, lines, set);
        Some(canvas.body)
    }
}

/// What stands for one of the crate's own colours.
fn swap(value: &str, line: bool, text: bool, marker: bool, ground: Rgb, paint: &Paint) -> Option<Rgb> {
    let accent = |share| Some(mix(paint.accent, paint.paper, share));
    let grey = |share| Some(mix(paint.soft, paint.paper, share));
    let value = value.to_ascii_lowercase();
    if text {
        return match value.as_str() {
            "#fff" | "#ffffff" | "white" | "#0b2b4a" | "#d9e5f2" | "#3a5a7a" => Some(on(ground)),
            "#333" | "#333333" | "#000" | "black" | "#000080" | "#444444" => Some(paint.ink),
            "#666" => Some(paint.soft),
            _ => None,
        };
    }
    const SANKEY: [&str; 10] =
        ["#4e79a7", "#f28e2c", "#e15759", "#76b7b2", "#59a14f", "#edc949", "#af7aa1", "#ff9da7", "#9c755f", "#bab0ac"];
    if let Some(at) = SANKEY.iter().position(|colour| *colour == value) {
        return Some(paint.hue(at));
    }
    match value.as_str() {
        // The icons on the tiles of an architecture.
        "#ffffff" if ground == paint.note => Some(paint.accent),
        "#4a72d6" => Some(paint.note),
        "#fff" | "#ffffff" | "white" | "#fff400" | "#e8e8e8" => Some(paint.paper),
        "#333" | "#333333" | "#444444" | "#3a5a7a" if marker || line => Some(paint.wire),
        "#333" | "#333333" => Some(paint.ink),
        "#999" | "#666" | "#808080" | "black" => Some(paint.edge),
        "#d3d3d3" if line => Some(paint.grid),
        "#fff5ad" => Some(paint.note),
        "#aaaa33" => Some(paint.note_edge),
        "#efefef" => Some(paint.panel),
        // Gantt: the ground of sections, then tasks to come, under way and done.
        "#6666ff" => Some(paint.soft),
        "#8a90dd" => accent(0.3),
        "#bfc7ff" => accent(0.62),
        "#534fbc" => accent(0.7),
        "#d3d3d3" => grey(0.22),
        "#000080" => Some(paint.accent),
        "red" => Some(mix([0xe0, 0x3b, 0x3b], paint.paper, 0.45)),
        "#ff8888" => Some(mix([0xe0, 0x3b, 0x3b], paint.paper, 0.8)),
        // C4: persons, systems, containers and components, what is outside, and their borders.
        "#08427b" => accent(0.36),
        "#1168bd" => accent(0.22),
        "#438dd5" => accent(0.14),
        "#85bbf0" => accent(0.07),
        "#999999" => Some(paint.panel),
        "#d9e5f2" => Some(paint.group),
        "#073b6f" | "#0d5ba8" | "#3a7dbe" | "#6fa8dc" => Some(paint.note_edge),
        "#6b6b6b" | "#2e2e2e" => Some(paint.edge),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::light;

    #[test]
    fn links_and_own_colours_go() {
        let tools = Tools::new(&light());
        let svg = "<a href=\"http://x\"><rect x=\"1\" fill=\"#FFF5AD\" onclick=\"boo()\"/></a><text fill=\"#112233ff\">a</text>";
        let note = hex(tools.paint.note);
        assert_eq!(
            recolour(svg, &Care::default(), &tools),
            format!("<rect x=\"1\" fill=\"{note}\"/><text fill=\"#112233\">a</text>")
        );
    }

    #[test]
    fn only_what_is_drawn_gets_through() {
        let tools = Tools::new(&light());
        let clean = |svg: &str| recolour(svg, &Care::default(), &tools);
        assert_eq!(
            clean("<script>boo()</script><g onload=\"boo()\"><path d=\"M0 0\"/></g>"),
            "<g><path d=\"M0 0\"/></g>"
        );
        assert_eq!(
            clean("<image href=\"file:///c:/x.png\"/><rect x=\"1\" fill=\"url(http://x)\"/>"),
            "<rect x=\"1\"/>"
        );
        assert_eq!(clean("<rect fill=\"url(#grad)\"/>"), "<rect fill=\"url(#grad)\"/>");
    }

    #[test]
    fn parts_make_lines() {
        let text = "<tspan x=\"1\" dy=\"-9\">\u{200B}один <tspan font-weight=\"bold\">два</tspan></tspan><tspan x=\"1\" dy=\"18\">три</tspan>";
        assert_eq!(spans(text).len(), 2);
        assert_eq!(spans("text"), [""; 0]);
    }

    #[test]
    fn half_an_element_does_no_harm() {
        let tools = Tools::new(&light());
        for svg in ["<", "<a", "<filter id=\"x\">", "<text font-size=\"11\"", "<path d=\"M", "</", ">"] {
            recolour(svg, &Care::default(), &tools);
        }
    }
}

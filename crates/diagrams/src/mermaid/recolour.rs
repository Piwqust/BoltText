//! The finished SVG of the crate, gone through element by element: colours it has of its own become the page's, lines
//! get thinner, arrows smaller, links and invisible letters go, and the numbers at the ends of class relations move out
//! of the boxes.

use super::fit::ROOM;
use crate::{
    paint::{Paint, Rgb, hex, mix, on, read},
    svg::{Tools, num},
};

/// Colours somebody chose himself, and those already right, are handed to the crate with this at their end: that way they
/// are told from its own.
const SURE: &str = "ff";

pub fn sure(colour: Rgb) -> String {
    hex(colour) + SURE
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

pub fn recolour(body: &str, tools: &Tools) -> String {
    let paint = &tools.paint;
    let mut out = String::with_capacity(body.len() + body.len() / 8);
    let mut rest = body;
    let mut ground = paint.paper;
    let mut marker = false;
    // The line that was drawn last, for the numbers at its ends.
    let mut wire: Option<String> = None;
    let mut late = String::new();
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find('>') else { break };
        let inside = &rest[at + 1..at + end];
        rest = &rest[at + end + 1..];
        if inside.starts_with('/') {
            marker &= inside != "/marker";
            if inside != "/a" {
                out.push('<');
                out.push_str(inside);
                out.push('>');
            }
            continue;
        }
        let mut tag = Tag::read(inside);
        match tag.name {
            "a" => continue,
            // Shadows, and what a pointer would be told.
            "filter" | "title" | "desc" | "style" => {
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
            _ => {}
        }
        tag.parts.retain(|(key, _)| !matches!(*key, "filter" | "onclick" | "class" | "style" | "cursor"));
        let is_text = matches!(tag.name, "text" | "tspan");
        for (key, value) in &mut tag.parts {
            match *key {
                "fill" | "stroke" | "flood-color" => {
                    let line = *key == "stroke";
                    if let Some(own) = value.strip_suffix(SURE).filter(|own| own.len() == 7) {
                        *value = own.to_string();
                    } else if let Some(new) = swap(value, line, is_text, marker, ground, paint) {
                        *value = hex(new);
                    }
                }
                "stroke-width" if value == "1.5" || value == "2" && !is_text => *value = "1.2".into(),
                "stroke-width" if value == "3" || value == "2.5" => *value = "2".into(),
                _ => {}
            }
        }
        if !is_text && !marker {
            if let Some(fill) = tag.get("fill").and_then(read) {
                ground = fill;
            }
            if tag.name == "path" {
                wire = tag.get("d").filter(|_| tag.get("fill") == Some("none")).map(str::to_string);
            } else if tag.name != "text" {
                wire = None;
            }
        }
        if tag.name == "text"
            && tag.get("font-size") == Some("11")
            && let Some(d) = &wire
            && let Some(end) = rest.find("</text>")
        {
            let text = &rest[..end];
            let wide = tools.face.width(text, 11.0, false);
            if let Some((x, y, middle)) = beside(d, &tag, wide) {
                tag.set("x", num(x));
                tag.set("y", num(y));
                tag.set("text-anchor", if middle { "middle" } else { "start" }.into());
                tag.write(&mut late);
                late.push_str(text);
                late.push_str("</text>");
                rest = &rest[end + "</text>".len()..];
                continue;
            }
        }
        tag.write(&mut out);
    }
    out.push_str(rest);
    // On top of the boxes.
    out.push_str(&late);
    out.retain(|letter| letter != ROOM);
    out
}

/// The place for the number at the end of a line `d` that `text` stands at: a little way along the line and next to it.
/// Tells whether it is the middle of the text that goes there.
fn beside(d: &str, text: &Tag, wide: f32) -> Option<(f32, f32, bool)> {
    let (x, y) = (text.number("x")?, text.number("y")?);
    let numbers: Vec<f32> = d
        .split(|letter: char| letter.is_ascii_alphabetic() || letter == ' ' || letter == ',')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0.0))
        .collect();
    let points: Vec<(f32, f32)> = numbers.chunks_exact(2).map(|pair| (pair[0], pair[1])).collect();
    let (&first, &last) = (points.first()?, points.last()?);
    let far = |point: (f32, f32)| (point.0 - x).hypot(point.1 - y);
    let away = |end: (f32, f32), next: Option<&(f32, f32)>| next.map(|next| (end, (next.0 - end.0, next.1 - end.1)));
    let apart = |end: (f32, f32)| move |point: &&(f32, f32)| (point.0 - end.0).hypot(point.1 - end.1) > 0.5;
    let (end, (dx, dy)) = if far(first) <= far(last) {
        away(first, points.iter().find(apart(first)))?
    } else {
        away(last, points.iter().rev().find(apart(last)))?
    };
    let long = dx.hypot(dy);
    let (dx, dy) = (dx / long, dy / long);
    if dy.abs() < 0.5 {
        return Some((end.0 + dx * (wide / 2.0 + 10.0), end.1 + dy * 20.0 - 7.0, true));
    }
    // To the right of the line, and further away the more it leans that way.
    Some((end.0 + dx * 18.0 + 9.0, end.1 + dy * 18.0 + 4.0, false))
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
    const SANKEY: [&str; 10] = [
        "#4e79a7", "#f28e2c", "#e15759", "#76b7b2", "#59a14f", "#edc949", "#af7aa1", "#ff9da7", "#9c755f", "#bab0ac",
    ];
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
        "#000080" => Some(paint.ink),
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
        assert_eq!(recolour(svg, &tools), format!("<rect x=\"1\" fill=\"{note}\"/><text fill=\"#112233\">a</text>"));
    }

    #[test]
    fn half_an_element_does_no_harm() {
        let tools = Tools::new(&light());
        for svg in ["<", "<a", "<filter id=\"x\">", "<text font-size=\"11\"", "<path d=\"M", "</", ">"] {
            recolour(svg, &tools);
        }
    }
}

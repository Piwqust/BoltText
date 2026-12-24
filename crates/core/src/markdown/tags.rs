//! The few tags of HTML that a Markdown text is written with, and what they do to it.

use std::ops::Range;

use super::{Align, InlineKind};

/// One tag as it is written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Tag {
    pub range: Range<usize>,
    /// In small letters. Empty: a comment.
    pub name: String,
    /// `</b>`
    pub close: bool,
    attributes: Vec<(String, String)>,
}

impl Tag {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }

    /// Where it wants what is inside to stand.
    pub fn align(&self) -> Option<Align> {
        if self.name == "center" {
            return Some(Align::Center);
        }
        let wanted = self.get("align").or(self.get("data-align")).map(str::to_ascii_lowercase);
        let style = self.style("text-align").map(|s| s.to_ascii_lowercase());
        match wanted.or(style)?.as_str() {
            "center" | "middle" => Some(Align::Center),
            "right" => Some(Align::Right),
            "left" => Some(Align::Left),
            _ => None,
        }
    }

    fn style(&self, wanted: &str) -> Option<&str> {
        let one = |part: &'_ str| part.split_once(':').is_some_and(|(n, _)| n.trim().eq_ignore_ascii_case(wanted));
        self.get("style")?.split(';').rfind(|part| one(part))?.split_once(':').map(|(_, value)| value.trim())
    }

    /// A length in points: `width="200"`, `200px`. Shares of the page are negative: `50%` is -0.5.
    pub fn length(&self, name: &str) -> Option<f32> {
        let text = self.get(name).or_else(|| self.style(name))?.trim();
        let number = |t: &str| t.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.0);
        match text.strip_suffix('%') {
            Some(share) => number(share).map(|n| -(n / 100.0).min(1.0)),
            None => number(text.strip_suffix("px").unwrap_or(text)).map(|n| n.min(10_000.0)),
        }
    }

    /// What it does to the text up to its closing tag.
    pub fn kind(&self) -> Option<InlineKind> {
        Some(match self.name.as_str() {
            "b" | "strong" => InlineKind::Strong,
            "i" | "em" | "var" | "cite" | "dfn" => InlineKind::Emphasis,
            "s" | "del" | "strike" => InlineKind::Strike,
            "code" | "samp" | "tt" => InlineKind::Code,
            "u" | "ins" => InlineKind::Underline,
            "mark" => InlineKind::Highlight,
            "sub" => InlineKind::Sub,
            "sup" => InlineKind::Super,
            "kbd" => InlineKind::Key,
            "small" => InlineKind::Small,
            "span" | "font" => {
                let ink = self.style("color").or(self.get("color")).and_then(colour);
                let ground = self.style("background-color").or(self.style("background")).and_then(colour);
                InlineKind::Span { ink, ground }
            }
            "a" => InlineKind::Plain,
            _ => return None,
        })
    }

    /// It begins or ends a paragraph.
    pub fn is_block(&self) -> bool {
        self.level().is_some() || matches!(self.name.as_str(), "p" | "div" | "center")
    }

    /// `<h1>`
    pub fn level(&self) -> Option<u8> {
        match self.name.as_bytes() {
            [b'h', level @ b'1'..=b'6'] => Some(level - b'0'),
            _ => None,
        }
    }

    /// Whether a block with this tag can be shown as it is meant.
    pub fn is_known(&self) -> bool {
        self.is_block() || self.kind().is_some() || matches!(self.name.as_str(), "img" | "br" | "picture" | "source")
    }
}

/// All tags and comments of a text. A sign `<` that begins neither is passed over.
pub(crate) fn tags(text: &str) -> Vec<Tag> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = memchr::memchr(b'<', &text.as_bytes()[from..]).map(|at| from + at) {
        match tag(text, at) {
            Some(tag) => {
                from = tag.range.end;
                out.push(tag);
            }
            None => from = at + 1,
        }
    }
    out
}

fn tag(text: &str, start: usize) -> Option<Tag> {
    let rest = &text[start + 1..];
    if let Some(comment) = rest.strip_prefix("!--") {
        let end = comment.find("-->").map_or(text.len(), |at| start + 4 + at + 3);
        return Some(Tag { range: start..end, name: String::new(), close: false, attributes: Vec::new() });
    }
    let close = rest.starts_with('/');
    let mut at = start + 1 + close as usize;
    let word = |at: usize| {
        let fits = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':');
        at + text.as_bytes()[at..].iter().take_while(|b| fits(b)).count()
    };
    let space = |at: usize| at + text.as_bytes()[at..].iter().take_while(|b| b.is_ascii_whitespace()).count();
    let end = word(at);
    let name = text[at..end].to_ascii_lowercase();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    at = end;
    let mut attributes = Vec::new();
    loop {
        // Every `<` of a text without a single `>` would be read to the end of it.
        if attributes.len() > 100 {
            return None;
        }
        at = space(at);
        match text.as_bytes().get(at)? {
            b'>' => {
                return Some(Tag { range: start..at + 1, name, close, attributes });
            }
            b'/' => at += 1,
            _ => {
                let end = word(at);
                if end == at {
                    return None;
                }
                let name = text[at..end].to_ascii_lowercase();
                at = space(end);
                let mut value = String::new();
                if text.as_bytes().get(at) == Some(&b'=') {
                    at = space(at + 1);
                    let sign = *text.as_bytes().get(at)?;
                    if matches!(sign, b'"' | b'\'') {
                        let end = at + 1 + memchr::memchr(sign, &text.as_bytes()[at + 1..])?;
                        value = unescaped(&text[at + 1..end]);
                        at = end + 1;
                    } else {
                        let ends = |c: char| c.is_ascii_whitespace() || c == '>';
                        let end = at + text[at..].find(ends)?;
                        value = unescaped(&text[at..end]);
                        at = end;
                    }
                }
                attributes.push((name, value));
            }
        }
    }
}

fn unescaped(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// A colour of CSS as red, green, blue and how much of it there is.
fn colour(text: &str) -> Option<[u8; 4]> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        let digits: Vec<u8> = hex.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
        return match digits[..] {
            [r, g, b] => Some([r * 17, g * 17, b * 17, 255]),
            [r, g, b, a] => Some([r * 17, g * 17, b * 17, a * 17]),
            [r, s, g, h, b, c] => Some([r * 16 + s, g * 16 + h, b * 16 + c, 255]),
            [r, s, g, h, b, c, a, d] => Some([r * 16 + s, g * 16 + h, b * 16 + c, a * 16 + d]),
            _ => None,
        };
    }
    if let Some(inside) = text.strip_prefix("rgb").and_then(|t| t.trim_start_matches('a').strip_prefix('(')) {
        let mut parts = inside.trim_end_matches(')').split([',', ' ', '/']).filter(|p| !p.is_empty());
        let mut part = |whole: f32| {
            let text = parts.next()?;
            let number = match text.strip_suffix('%') {
                Some(share) => share.parse::<f32>().ok()? * 2.55,
                None => text.parse::<f32>().ok()? * whole,
            };
            Some(number.clamp(0.0, 255.0).round() as u8)
        };
        return Some([part(1.0)?, part(1.0)?, part(1.0)?, part(255.0).unwrap_or(255)]);
    }
    let (_, colour) = NAMES.iter().find(|(name, _)| *name == text)?;
    let [_, r, g, b] = u32::to_be_bytes(*colour);
    Some([r, g, b, 255])
}

const NAMES: [(&str, u32); 36] = [
    ("black", 0x000000),
    ("white", 0xFFFFFF),
    ("gray", 0x808080),
    ("grey", 0x808080),
    ("silver", 0xC0C0C0),
    ("lightgray", 0xD3D3D3),
    ("lightgrey", 0xD3D3D3),
    ("darkgray", 0xA9A9A9),
    ("red", 0xFF0000),
    ("darkred", 0x8B0000),
    ("crimson", 0xDC143C),
    ("tomato", 0xFF6347),
    ("coral", 0xFF7F50),
    ("orange", 0xFFA500),
    ("darkorange", 0xFF8C00),
    ("gold", 0xFFD700),
    ("yellow", 0xFFFF00),
    ("olive", 0x808000),
    ("green", 0x008000),
    ("darkgreen", 0x006400),
    ("lime", 0x00FF00),
    ("lightgreen", 0x90EE90),
    ("teal", 0x008080),
    ("cyan", 0x00FFFF),
    ("aqua", 0x00FFFF),
    ("blue", 0x0000FF),
    ("lightblue", 0xADD8E6),
    ("skyblue", 0x87CEEB),
    ("navy", 0x000080),
    ("darkblue", 0x00008B),
    ("purple", 0x800080),
    ("violet", 0xEE82EE),
    ("magenta", 0xFF00FF),
    ("pink", 0xFFC0CB),
    ("maroon", 0x800000),
    ("brown", 0xA52A2A),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_read_as_people_write_them() {
        let text = "a <b>x</b> 1 < 2 <IMG src='a b.png' Width=20 height=\"50%\"/> <!-- no <b> --> <span style=\"color: #fa0; background-color:rgb(1, 2, 3)\">";
        let all = tags(text);
        let names: Vec<&str> = all.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["b", "b", "img", "", "span"]);
        assert!(!all[0].close && all[1].close);
        assert_eq!((all[2].get("src"), all[2].length("width")), (Some("a b.png"), Some(20.0)));
        assert_eq!(all[2].length("height"), Some(-0.5));
        let span = InlineKind::Span { ink: Some([255, 170, 0, 255]), ground: Some([1, 2, 3, 255]) };
        assert_eq!(all[4].kind(), Some(span));
    }

    #[test]
    fn places_and_colours() {
        let one = |text: &str| tags(text).remove(0);
        assert_eq!(one("<p align=center>").align(), Some(Align::Center));
        assert_eq!(one("<div style='text-align: right'>").align(), Some(Align::Right));
        assert_eq!(one("<h2>").level(), Some(2));
        assert_eq!((colour("Tomato"), colour("rgba(0,0,0,.5)")), (Some([255, 99, 71, 255]), Some([0, 0, 0, 128])));
        assert_eq!((colour("#12"), colour("url(x)")), (None, None));
        assert!(!one("<video src=x>").is_known());
    }

    #[test]
    fn half_written_tags_do_no_harm() {
        let text = "<a href=\"x\" b='я' c=1 / ><!-- ж --><h1 style=\"color:#fff\">";
        for end in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
            for tag in tags(&text[..end]) {
                assert!(text[..end].get(tag.range.clone()).is_some());
                let _ = (tag.kind(), tag.align(), tag.length("width"));
            }
        }
    }
}

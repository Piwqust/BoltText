//! Formulas: drawn as SVG with the letters of KaTeX, which go along with the page.

use std::{collections::BTreeSet, fmt::Write as _};

use base64::Engine as _;
use katex_native::{FONTS, Font, FontFile, Item, Layout, katex};

use super::escape;

/// KaTeX sets its letters a little larger than the text around them.
const SIZE: f64 = 1.21;
/// How wide a formula with a number at the right is, in its own letters.
const NUMBERED: f64 = 34.0;

#[derive(Default)]
pub struct Math {
    /// Its tables are only made for a text that has formulas.
    context: Option<katex::KatexContext>,
    /// So many formulas have been drawn.
    count: usize,
    numbers: u32,
    /// Places in `FONTS`.
    fonts: BTreeSet<usize>,
}

impl Math {
    pub fn draw(&mut self, source: &str, display: bool, out: &mut String) {
        let context = self.context.get_or_insert_with(Default::default);
        let settings = katex::Settings::builder().display_mode(display).build();
        let made = katex_native::layout_numbered(context, source.trim(), &settings, self.numbers + 1);
        let layout = match made {
            Ok(layout) => layout,
            Err(error) => {
                out.push_str("<code class=\"bad\" title=\"");
                escape(&error.to_string(), out);
                out.push_str("\">");
                escape(source.trim(), out);
                out.push_str("</code>");
                return;
            }
        };
        self.count += 1;
        self.numbers += layout.equation_numbers;
        self.note_fonts(&layout);

        let svg = match layout.tag {
            Some(_) => katex_native::svg::to_svg_display(&layout, 1.0, "currentColor", NUMBERED),
            None => katex_native::svg::to_svg(&layout, 1.0, "currentColor"),
        };
        let (Some(from), Some(end)) = (svg.find("viewBox=\""), svg.find('>')) else { return };
        let part = |t: &Layout| (t.height, t.depth);
        let (mut height, mut depth) = part(&layout);
        if let Some(tag) = &layout.tag {
            (height, depth) = (height.max(tag.height), depth.max(tag.depth));
        }
        let width = if layout.tag.is_some() { layout.width.max(NUMBERED) } else { layout.width };
        out.push_str("<svg class=\"math\" role=\"img\" aria-label=\"");
        escape(source.trim(), out);
        let _ = write!(
            out,
            "\" style=\"width: {:.4}em; height: {:.4}em; vertical-align: {:.4}em\" ",
            width * SIZE,
            (height + depth) * SIZE,
            -depth * SIZE
        );
        out.push_str(&svg[from..=end]);
        // Every formula calls its parts c1, c2, and there may be many on a page.
        let own = format!("m{}c", self.count);
        out.push_str(
            &svg[end + 1..].replace("id=\"c", &format!("id=\"{own}")).replace("url(#c", &format!("url(#{own}")),
        );
    }

    fn note_fonts(&mut self, layout: &Layout) {
        for item in &layout.items {
            if let Item::Text { font, .. } = item {
                self.fonts.extend(file_of(*font));
            }
        }
        if let Some(tag) = &layout.tag {
            self.note_fonts(tag);
        }
    }

    /// The fonts the formulas so far are written with, as a style sheet.
    pub fn style(&self) -> String {
        let mut out = String::new();
        for file in self.fonts.iter().map(|n| &FONTS[*n]) {
            let FontFile { font: Font { family, bold, italic }, data } = file;
            let _ = writeln!(
                out,
                "@font-face {{ font-family: {}; font-weight: {}; font-style: {}; src: url(data:font/ttf;base64,{}); }}",
                family.name(),
                if *bold { "bold" } else { "normal" },
                if *italic { "italic" } else { "normal" },
                base64::engine::general_purpose::STANDARD.encode(data)
            );
        }
        out
    }
}

/// The browser slants and thickens letters KaTeX has no file for.
fn file_of(font: Font) -> Option<usize> {
    let find = |wanted: Font| FONTS.iter().position(|f| f.font == wanted);
    find(font)
        .or_else(|| find(Font { italic: false, ..font }))
        .or_else(|| find(Font { italic: false, bold: false, ..font }))
        .or_else(|| FONTS.iter().position(|f| f.font.family == font.family))
}

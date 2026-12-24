//! Formulas. KaTeX says where every sign stands, the letters are painted like all others, so that they
//! are sharp at any size and take the colour of the theme.
//!
//! Nothing here is loaded before the first formula.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use gpui_kit::{
    App, Bounds, ContentMask, FillOptions, FillRule, FontId, FontStyle, FontWeight, Global, GlyphId, Hsla, PathBuilder,
    PathStyle, Pixels, Point, Rgba, SharedString, TextRenderingMode, TextRun, Window, WindowTextSystem, fill, point,
    px, size,
};
use katex_native::{
    Color, FONTS, Family, Font as Face, Item, PathCommand,
    katex::{KatexContext, Settings, get_character_metrics, types::Mode},
};

use super::layout::Rect;
use crate::theme;

/// So many formulas are kept; then all are forgotten, and those on the screen are made again.
const MOST: usize = 4000;
/// A longer text between two `$$` is no formula a person has written.
const LONGEST: usize = 20_000;

/// A letter where it stands, in points from the left end of the line the formula stands on.
struct Glyph {
    x: f32,
    y: f32,
    font: FontId,
    id: GlyphId,
    size: f32,
    colour: Option<Hsla>,
}

struct Shape {
    commands: Vec<PathCommand>,
    clip: Rect,
    colour: Option<Hsla>,
}

/// A formula ready to be painted.
pub struct Formula {
    pub width: f32,
    pub up: f32,
    pub down: f32,
    size: f32,
    glyphs: Vec<Glyph>,
    boxes: Vec<(Rect, Option<Hsla>)>,
    shapes: Vec<Shape>,
    /// The number of an equation, which goes to the right end of the page.
    pub tag: Option<Rc<Formula>>,
}

/// A formula, or what is wrong with it.
pub type Made = Result<Rc<Formula>, SharedString>;

/// All formulas that were made, by their source, size and whether they stand alone.
#[derive(Clone, Default)]
pub struct Maths(Rc<Inner>);

#[derive(Default)]
struct Inner {
    made: RefCell<HashMap<(SharedString, u32, bool), Made>>,
    /// Glyphs of single signs, which nearly all pieces of a formula are.
    signs: RefCell<HashMap<(Face, char), (FontId, GlyphId)>>,
    loaded: Cell<bool>,
}

impl Global for Maths {}

thread_local! {
    /// The tables of KaTeX take a few milliseconds to build.
    static KATEX: KatexContext = KatexContext::default();
}

impl Maths {
    pub fn get(&self, system: &WindowTextSystem, source: &str, size: f32, alone: bool) -> Made {
        let key = (SharedString::new(source.trim()), size.to_bits(), alone);
        if let Some(made) = self.0.made.borrow().get(&key) {
            return made.clone();
        }
        let made = self.make(system, &key.0, size, alone);
        let mut all = self.0.made.borrow_mut();
        if all.len() > MOST {
            all.clear();
        }
        all.insert(key, made.clone());
        made
    }

    fn make(&self, system: &WindowTextSystem, source: &str, size: f32, alone: bool) -> Made {
        if source.is_empty() || source.len() > LONGEST {
            return Err(SharedString::default());
        }
        if !self.0.loaded.replace(true)
            && let Err(error) = system.add_fonts(FONTS.iter().map(|f| in_its_style(f.data, f.font)).collect())
        {
            eprintln!("Could not load the fonts of formulas: {error:#}");
        }
        let settings = Settings::builder().display_mode(alone).max_expand(300).build();
        // A formula half written must not be the end of the program.
        let laid = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            KATEX.with(|katex| katex_native::layout_with(katex, source, &settings))
        }));
        match laid {
            Ok(Ok(layout)) => Ok(Rc::new(self.formula(system, &layout, size))),
            Ok(Err(error)) => Err(short(&error.to_string()).into()),
            Err(_) => Err(SharedString::default()),
        }
    }

    fn formula(&self, system: &WindowTextSystem, layout: &katex_native::Layout, size: f32) -> Formula {
        let to = |ems: f64| ems as f32 * size;
        let mut out = Formula {
            width: to(layout.width),
            up: to(layout.height),
            down: to(layout.depth),
            size,
            glyphs: Vec::new(),
            boxes: Vec::new(),
            shapes: Vec::new(),
            tag: layout.tag.as_ref().map(|tag| Rc::new(self.formula(system, tag, size))),
        };
        for item in &layout.items {
            match item {
                Item::Text { x, y, text, font, size: ems, color } => {
                    let (x, y, colour) = (to(*x), to(*y), color.map(colour));
                    self.letters(system, text, *font, to(*ems), (x, y), colour, &mut out.glyphs);
                }
                Item::Rect { x, y, width, height, color } => {
                    let rect = Rect { x: to(*x), y: to(*y), w: to(*width), h: to(*height) };
                    out.boxes.push((rect, color.map(colour)));
                }
                Item::Path { commands, clip, color } => out.shapes.push(Shape {
                    commands: commands.clone(),
                    clip: Rect { x: to(clip.x), y: to(clip.y), w: to(clip.width), h: to(clip.height) },
                    colour: color.map(colour),
                }),
                Item::Line { from, to: end, thickness, color } => {
                    // Strokes across something: a thin box with slanted ends.
                    let (dx, dy) = (end.0 - from.0, end.1 - from.1);
                    let half = thickness / 2.0 / dx.hypot(dy).max(1e-6);
                    let (ax, ay) = (-dy * half, dx * half);
                    let clip = Rect { x: -1e4, y: -1e4, w: 2e4, h: 2e4 };
                    let commands = vec![
                        PathCommand::MoveTo(from.0 + ax, from.1 + ay),
                        PathCommand::LineTo(end.0 + ax, end.1 + ay),
                        PathCommand::LineTo(end.0 - ax, end.1 - ay),
                        PathCommand::LineTo(from.0 - ax, from.1 - ay),
                        PathCommand::Close,
                    ];
                    out.shapes.push(Shape { commands, clip, colour: color.map(colour) });
                }
                _ => {}
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn letters(
        &self,
        system: &WindowTextSystem,
        text: &str,
        face: Face,
        size: f32,
        (x, y): (f32, f32),
        colour: Option<Hsla>,
        out: &mut Vec<Glyph>,
    ) {
        let mut letters = text.chars();
        let one = letters.next().filter(|_| letters.next().is_none());
        if let Some((font, id)) = one.and_then(|letter| self.0.signs.borrow().get(&(face, letter)).copied()) {
            return out.push(Glyph { x, y, font, id, size, colour });
        }
        // Letters KaTeX has no pictures of, such as Cyrillic, come from a font with serifs like its own.
        let foreign = text.chars().any(is_foreign);
        let (family, share) = if foreign { (theme::SERIF, 0.86) } else { (face.family.name(), 1.0) };
        let face = shipped(face);
        let mut font = gpui_kit::font(family);
        font.weight = if face.bold { FontWeight::BOLD } else { FontWeight::NORMAL };
        font.style = if face.italic { FontStyle::Italic } else { FontStyle::Normal };
        let run = TextRun {
            len: text.len(),
            font,
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let room = if foreign { text.chars().map(guess).sum::<f32>() * size } else { 0.0 };
        let shape = |size: f32| system.shape_line(SharedString::new(text), px(size), std::slice::from_ref(&run), None);
        let (mut size, mut line) = (size * share, shape(size * share));
        // KaTeX has guessed how wide they are: they are spread over that room, or made to fit.
        let mut spread = 1.0;
        if foreign && line.width() > px(0.0) {
            spread = room / f32::from(line.width());
            if spread < 0.97 {
                size *= spread.max(0.8);
                line = shape(size);
                spread = room / f32::from(line.width());
            }
        }
        for run in &line.runs {
            for glyph in run.glyphs.iter() {
                let x = x + f32::from(glyph.position.x) * spread;
                out.push(Glyph { x, y, font: run.font_id, id: glyph.id, size, colour });
                if let Some(letter) = one.filter(|_| !foreign) {
                    self.0.signs.borrow_mut().insert((face, letter), (run.font_id, glyph.id));
                }
            }
        }
    }
}

/// The letters the fonts of KaTeX do not have.
fn is_foreign(letter: char) -> bool {
    matches!(letter, '\u{180}'..='\u{36F}' | '\u{400}'..='\u{1FFF}' | '\u{2E80}'..='\u{FFFF}')
}

/// The room KaTeX leaves for such a letter, in ems.
fn guess(letter: char) -> f32 {
    KATEX.with(|katex| {
        let known = get_character_metrics(katex, letter, "Main-Regular", Mode::Text).ok().flatten();
        known.map_or(0.6, |m| m.width as f32)
    })
}

/// The face KaTeX has for one it does not: the same family without the slant, then without the weight.
fn shipped(face: Face) -> Face {
    let has = |face: &Face| FONTS.iter().any(|f| f.font == *face);
    let upright = Face { italic: false, ..face };
    let slanted = Face { bold: false, italic: true, ..face };
    let fits = if face.family == Family::Math { [face, slanted] } else { [face, upright] };
    fits.into_iter().find(has).unwrap_or(Face { family: face.family, bold: false, italic: false })
}

/// The files of KaTeX all say that they are upright: here the slanted ones are told what they are.
fn in_its_style(data: &'static [u8], face: Face) -> Cow<'static, [u8]> {
    if !face.italic {
        return Cow::Borrowed(data);
    }
    let mut data = data.to_vec();
    let short = |data: &[u8], at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let count = short(&data, 4) as usize;
    let table = |data: &[u8], tag: &[u8; 4]| {
        let record = (0..count).map(|n| 12 + 16 * n).find(|at| data[*at..*at + 4] == tag[..])?;
        Some(u32::from_be_bytes([data[record + 8], data[record + 9], data[record + 10], data[record + 11]]) as usize)
    };
    if let Some(at) = table(&data, b"OS/2").map(|at| at + 62) {
        let flags = short(&data, at) & !0x40 | 1 | (face.bold as u16) << 5;
        data[at..at + 2].copy_from_slice(&flags.to_be_bytes());
    }
    if let Some(at) = table(&data, b"head").map(|at| at + 44) {
        let flags = short(&data, at) | 2 | face.bold as u16;
        data[at..at + 2].copy_from_slice(&flags.to_be_bytes());
    }
    Cow::Owned(data)
}

/// The words of KaTeX about a mistake: in one line, without what stands before and after every one of them,
/// and those that are met most in the language of the person.
fn short(error: &str) -> String {
    let text = error.trim();
    let text = text.strip_prefix("KaTeX parse error:").unwrap_or(text);
    let text = text.strip_prefix("ParseError:").unwrap_or(text).trim();
    let line = text.lines().next().unwrap_or_default();
    let end = [" at position ", " at end of input"].iter().filter_map(|sign| line.rfind(sign)).min();
    let line = &line[..end.unwrap_or(line.len())];
    let after = |start: &str| line.strip_prefix(start);
    let known = if let Some(name) = after("Undefined control sequence: ") {
        t(format!("no such command: {name}"), format!("нет такой команды: {name}"))
    } else if let Some(name) = after("No such environment: ") {
        t(format!("no such environment: {name}"), format!("нет такого окружения: {name}"))
    } else if line.contains("got 'EOF'") || line.starts_with("Unexpected end of input") {
        t("a bracket is not closed".into(), "не закрыта скобка".into())
    } else if line.starts_with("Extra }") || line.ends_with("got '}'") {
        t("one bracket too many: }".into(), "лишняя скобка }".into())
    } else if line.starts_with("Double superscript") {
        t("two powers in a row".into(), "две степени подряд".into())
    } else if line.starts_with("Double subscript") {
        t("two indices in a row".into(), "два индекса подряд".into())
    } else if let Some(name) = after("Got function '").and_then(|rest| rest.split('\'').next()) {
        t(format!("{name} lacks an argument"), format!("у {name} не хватает аргумента"))
    } else if line.starts_with("Expected group") {
        t("an argument is missing".into(), "не хватает аргумента".into())
    } else {
        line.to_string()
    };
    match known.char_indices().nth(110) {
        Some((at, _)) => format!("{}…", &known[..at]),
        None => known,
    }
}

fn t(english: String, russian: String) -> String {
    if crate::i18n::is_russian() { russian } else { english }
}

fn colour(colour: Color) -> Hsla {
    let part = |x: u8| x as f32 / 255.0;
    Rgba { r: part(colour.r), g: part(colour.g), b: part(colour.b), a: part(colour.a) }.into()
}

impl Formula {
    /// `origin` is the left end of the line it stands on.
    pub fn paint(&self, origin: Point<Pixels>, ink: Hsla, window: &mut Window, cx: &mut App) {
        // Its strokes are as thin as a point: with a colour for each third of it they would look coloured.
        let usual = cx.text_rendering_mode();
        cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
        let thin = 1.0 / window.scale_factor();
        for (r, colour) in &self.boxes {
            let place = point(origin.x + px(r.x), origin.y + px(r.y));
            let bounds = Bounds::new(place, size(px(r.w.max(thin)), px(r.h.max(thin))));
            window.paint_quad(fill(bounds, colour.unwrap_or(ink)));
        }
        for glyph in &self.glyphs {
            let place = point(origin.x + px(glyph.x), origin.y + px(glyph.y));
            let _ = window.paint_glyph(place, glyph.font, glyph.id, px(glyph.size), glyph.colour.unwrap_or(ink));
        }
        for shape in &self.shapes {
            let at = |x: f64, y: f64| point(origin.x + px(x as f32 * self.size), origin.y + px(y as f32 * self.size));
            let options = FillOptions { fill_rule: FillRule::NonZero };
            let mut path = PathBuilder::fill().with_style(PathStyle::Fill(options));
            for command in &shape.commands {
                match *command {
                    PathCommand::MoveTo(x, y) => path.move_to(at(x, y)),
                    PathCommand::LineTo(x, y) => path.line_to(at(x, y)),
                    PathCommand::CubicTo(a, b, c, d, x, y) => path.cubic_bezier_to(at(x, y), at(a, b), at(c, d)),
                    PathCommand::Close => path.close(),
                }
            }
            let Ok(path) = path.build() else { continue };
            let c = &shape.clip;
            let bounds = Bounds::new(point(origin.x + px(c.x), origin.y + px(c.y)), size(px(c.w), px(c.h)));
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                window.paint_path(path, shape.colour.unwrap_or(ink));
            });
        }
        cx.set_text_rendering_mode(usual);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slanted_faces_say_so() {
        for file in FONTS {
            let data = in_its_style(file.data, file.font);
            assert_eq!(data.len(), file.data.len());
            assert_eq!(data[..] != file.data[..], file.font.italic, "{:?}", file.font);
        }
        let odd = Face { family: Family::Ams, bold: true, italic: true };
        assert_eq!(shipped(odd), Face { family: Family::Ams, bold: false, italic: false });
    }

    #[test]
    fn mistakes_are_told_in_one_line() {
        assert_eq!(short("KaTeX parse error: Invalid size: 'x' at position 3: \\a{x}\nmore"), "Invalid size: 'x'");
        assert!(short("KaTeX parse error: Undefined control sequence: \\sq at position 1: \\sq").ends_with(": \\sq"));
        assert!(short(&"ж".repeat(500)).chars().count() <= 111);
    }
}

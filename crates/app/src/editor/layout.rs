//! One line of the text as it is drawn.
//!
//! What stands on the screen is not always what stands in the file: marks are hidden, `:smile:` is one
//! picture, a tab is several spaces. So every piece of text keeps a map between the two.

use std::{ops::Range, rc::Rc, sync::Arc};

use bolttext_core::{encoding::is_no_letter, markdown::Align, syntax::Span};
use gpui_kit::{
    Font, FontStyle, FontWeight, Hsla, RenderImage, ShapedLine, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle, WindowTextSystem, assets::IconName, px,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::math::{Formula, Maths};
use crate::theme::{self, Look};

/// The fonts and sizes of a document.
#[derive(Clone, PartialEq, Debug)]
pub struct Type {
    pub text: SharedString,
    pub display: SharedString,
    pub code: SharedString,
    pub text_size: f32,
    /// The size of code in a file of its own.
    pub code_size: f32,
    pub tab: usize,
    /// The height of a row of text against its letters.
    pub line: f32,
    /// How much larger than usual everything is.
    pub zoom: f32,
}

impl Type {
    pub fn text_line(&self) -> f32 {
        (self.text_size * self.line).round()
    }

    pub fn code_line(&self) -> f32 {
        (self.code_size * 1.62).round()
    }

    /// Code inside a text is a little smaller: letters of one width look larger.
    pub fn small_code(&self) -> f32 {
        (self.text_size * 0.87 * 2.0).round() / 2.0
    }

    pub fn small_code_line(&self) -> f32 {
        (self.small_code() * 1.65).round()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Text,
    Display,
    Code,
}

/// What lies under some letters of a row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plate {
    /// Code inside a sentence.
    Code,
    /// A key of the keyboard.
    Key,
    /// A marker pen.
    Marker(Hsla),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub face: Face,
    pub size: f32,
    pub weight: f32,
    pub italic: bool,
    pub colour: Hsla,
    pub underline: Option<Hsla>,
    pub strike: bool,
    pub plate: Option<Plate>,
    /// How far above the line of the others the letters stand, in points.
    pub rise: f32,
}

impl Style {
    pub fn new(face: Face, size: f32, colour: Hsla) -> Self {
        Self {
            face,
            size,
            weight: 400.0,
            italic: false,
            colour,
            underline: None,
            strike: false,
            plate: None,
            rise: 0.0,
        }
    }

    /// Smaller or larger, and never between two halves of a point.
    pub fn sized(self, share: f32) -> Self {
        Self { size: (self.size * share * 2.0).round() / 2.0, ..self }
    }
}

/// Something that stands in a row like one large letter.
pub struct Object {
    pub width: f32,
    /// How far it goes above and below the line the letters stand on.
    pub up: f32,
    pub down: f32,
    pub kind: Thing,
}

pub enum Thing {
    Formula(Rc<Formula>, Hsla),
    /// With the radius of its corners.
    Picture(Arc<RenderImage>, f32),
    /// A diagram, on paper of its own.
    Sketch(Arc<RenderImage>),
    /// A frame in place of a picture that is not there.
    Frame {
        line: Box<ShapedLine>,
        colour: Hsla,
    },
    /// The row ends here.
    Break,
    /// Nothing, but as tall as what stood here before the caret came: the row keeps its height.
    Strut,
}

impl Object {
    pub fn formula(formula: Rc<Formula>, colour: Hsla) -> Self {
        Self { width: formula.width, up: formula.up, down: formula.down, kind: Thing::Formula(formula, colour) }
    }

    pub fn strut(up: f32, down: f32) -> Self {
        Self { width: 0.0, up, down, kind: Thing::Strut }
    }

    pub fn line_break() -> Self {
        Self { width: 0.0, up: 0.0, down: 0.0, kind: Thing::Break }
    }

    /// The letter it is for the search of places where a row may end.
    fn sign(&self) -> &'static str {
        match self.kind {
            Thing::Formula(..) => "x",
            Thing::Picture(..) | Thing::Sketch(..) | Thing::Frame { .. } => "\u{FFFC}",
            Thing::Break => "\u{2028}",
            Thing::Strut => "\u{2060}",
        }
    }
}

/// A piece of the map: bytes of the line and bytes on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seg {
    src: usize,
    len: usize,
    at: usize,
    shown: usize,
    /// Letter for letter; otherwise the piece is one whole.
    same: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Text(Style),
    /// Its number among the objects.
    Object(usize),
}

/// Text being put together for a [`Block`].
#[derive(Default)]
pub struct Flow {
    text: String,
    map: Vec<Seg>,
    parts: Vec<(Range<usize>, Part)>,
    objects: Vec<Rc<Object>>,
}

impl Flow {
    fn add(&mut self, src: usize, len: usize, shown: &str, same: bool, part: Option<Part>) {
        let at = self.text.len();
        self.text.push_str(shown);
        match self.map.last_mut() {
            Some(last) if same && last.same && last.src + last.len == src => {
                last.len += len;
                last.shown += len;
            }
            _ => self.map.push(Seg { src, len, at, shown: shown.len(), same }),
        }
        let Some(part) = part.filter(|_| !shown.is_empty()) else { return };
        match self.parts.last_mut() {
            Some((range, last)) if *last == part => range.end = self.text.len(),
            _ => self.parts.push((at..self.text.len(), part)),
        }
    }

    /// Puts something drawn in place of a piece of the line.
    pub fn object(&mut self, src: Range<usize>, object: Object) {
        let sign = object.sign();
        self.objects.push(Rc::new(object));
        self.add(src.start, src.len(), sign, false, Some(Part::Object(self.objects.len() - 1)));
    }

    /// Text of HTML: any number of spaces and line ends is one space.
    pub fn show_words(&mut self, src: usize, text: &str, style: Style) {
        let mut at = 0;
        while at < text.len() {
            let space = text[at..].starts_with(char::is_whitespace);
            let end = text[at..].find(|c: char| c.is_whitespace() != space).map_or(text.len(), |n| at + n);
            if !space {
                self.show(src + at, &text[at..end], style);
            } else if self.text.is_empty() || self.text.ends_with(char::is_whitespace) {
                self.hide(src + at..src + end);
            } else {
                self.replace(src + at..src + end, " ", style);
            }
            at = end;
        }
    }

    /// There is nothing to be seen in it.
    pub fn is_empty(&self) -> bool {
        self.objects.iter().all(|o| matches!(o.kind, Thing::Break)) && self.text.trim().is_empty()
    }

    /// Shows a piece of the line that begins at `src` as it is. What cannot be seen gets a sign, and so does every byte of
    /// the file that is no letter.
    pub fn show(&mut self, src: usize, text: &str, style: Style) {
        let mut from = 0;
        for (at, letter) in text.char_indices().filter(|(_, c)| c.is_control() || is_unseen(*c) || is_no_letter(*c)) {
            if from < at {
                self.add(src + from, at - from, &text[from..at], true, Some(Part::Text(style)));
            }
            from = at + letter.len_utf8();
            let sign: Option<char> = match letter {
                '\u{0}'..='\u{1F}' => char::from_u32(0x2400 + letter as u32),
                '\u{7F}' => Some('\u{2421}'),
                _ if is_no_letter(letter) => Some(char::REPLACEMENT_CHARACTER),
                _ => Some('·'),
            };
            let faint = Style { colour: style.colour.opacity(if is_no_letter(letter) { 1.0 } else { 0.4 }), ..style };
            self.add(
                src + at,
                letter.len_utf8(),
                sign.unwrap_or('·').encode_utf8(&mut [0; 4]),
                false,
                Some(Part::Text(faint)),
            );
        }
        if from < text.len() || text.is_empty() {
            self.add(src + from, text.len() - from, &text[from..], true, Some(Part::Text(style)));
        }
    }

    /// Shows something else in place of a piece of the line.
    pub fn replace(&mut self, src: Range<usize>, shown: &str, style: Style) {
        self.add(src.start, src.len(), shown, false, Some(Part::Text(style)));
    }

    pub fn hide(&mut self, src: Range<usize>) {
        if !src.is_empty() {
            self.add(src.start, src.len(), "", false, None);
        }
    }

    fn src_range(&self) -> Range<usize> {
        match (self.map.first(), self.map.last()) {
            (Some(first), Some(last)) => first.src..last.src + last.len,
            _ => 0..0,
        }
    }
}

fn is_unseen(letter: char) -> bool {
    matches!(letter, '\u{200B}' | '\u{2060}' | '\u{FEFF}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub struct Piece {
    x: f32,
    /// Moves it up or down so that letters of different sizes stand on one line.
    y: f32,
    pub line: ShapedLine,
}

pub struct Row {
    pub y: f32,
    pub x: f32,
    /// With everything that stands out above and below.
    pub height: f32,
    /// Where the letters are in it: how far down, and how tall a row without anything else is.
    pub top: f32,
    pub line: f32,
    /// Bytes on the screen.
    range: Range<usize>,
    pieces: Vec<Piece>,
    /// What is drawn among the letters: from the left end of the row, and the line the letters stand on.
    objects: Vec<(f32, f32, Rc<Object>)>,
    /// From where to where the plates go.
    pub plates: Vec<(f32, f32, Plate)>,
}

impl Row {
    pub fn pieces(&self) -> impl Iterator<Item = (f32, f32, &ShapedLine)> {
        self.pieces.iter().map(|p| (self.x + p.x, self.y + self.top + p.y, &p.line))
    }

    pub fn objects(&self) -> impl Iterator<Item = (f32, f32, &Object)> {
        self.objects.iter().map(|(x, y, object)| (self.x + x, self.y + y, &**object))
    }
}

/// A run of text broken into rows: a paragraph, or a cell of a table.
pub struct Block {
    /// The bytes of the line it answers for.
    pub src: Range<usize>,
    /// The first and the last place where one writes in it. In a cell there are spaces and bars around them.
    pub ends: Range<usize>,
    pub x: f32,
    pub y: f32,
    /// From where to where a click means it, counted from `x`; its text may be narrower.
    across: (f32, f32),
    pub rows: Vec<Row>,
    text: String,
    map: Vec<Seg>,
    /// Where every byte on the screen would stand if all of it were one row.
    xs: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Along {
    Start,
    Center,
    End,
}

impl From<Align> for Along {
    fn from(align: Align) -> Self {
        match align {
            Align::Left => Self::Start,
            Align::Center => Self::Center,
            Align::Right => Self::End,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Rows {
    /// `None`: one row, however long.
    pub width: Option<f32>,
    pub height: f32,
    /// The rows after the first are moved to the right as far as the text of the line is, for code.
    pub hang: bool,
    pub along: Along,
}

/// A place in a line where the caret can stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    /// What both of them take up together.
    pub fn with(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = ((self.x + self.w).max(other.x + other.w), (self.y + self.h).max(other.y + other.h));
        Self { x, y, w: right - x, h: bottom - y }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}

/// What is drawn besides the text.
pub enum Mark {
    Plate {
        rect: Rect,
        colour: Hsla,
        radii: [f32; 4],
    },
    Ring {
        rect: Rect,
        colour: Hsla,
        radius: f32,
    },
    /// A task to be ticked with the mouse.
    Tick {
        rect: Rect,
        done: bool,
    },
    Label {
        x: f32,
        y: f32,
        height: f32,
        line: Box<ShapedLine>,
    },
    /// `y` is the line it stands on.
    Object {
        x: f32,
        y: f32,
        object: Object,
    },
    Icon {
        rect: Rect,
        icon: IconName,
        colour: Hsla,
    },
    /// Leads to another line when it is clicked.
    Entry {
        rect: Rect,
        line: usize,
    },
}

/// A line so long that only the rows on the screen are ever laid out, each with the same number of letters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub columns: usize,
    pub rows: usize,
    pub row: f32,
    /// The number of its first letter in the whole text.
    pub first: usize,
}

#[derive(Default)]
pub struct LineLayout {
    pub height: f32,
    pub blocks: Vec<Block>,
    pub marks: Vec<Mark>,
    pub grid: Option<Grid>,
    /// Several lines together: it answers for so many of them, the ones after it are not drawn.
    pub drawn: Option<Drawing>,
    /// Text and marks are cut off outside of this strip.
    pub clip: Option<(f32, f32)>,
    pub bubble: Option<Bubble>,
    /// How far the text begins from the left, for the lines that show the indent of code.
    pub indent: usize,
}

/// What a formula in a sentence looks like while it is written. It floats under its row.
pub struct Bubble {
    pub x: f32,
    pub y: f32,
    pub object: Result<Object, ShapedLine>,
}

/// What stands in place of a block while the caret is elsewhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub lines: Range<usize>,
    /// How many bytes the lines have.
    pub len: usize,
    pub rect: Rect,
    /// The first and the last place in the text of the block, from the beginning of the first line. The caret
    /// goes to the last one when the drawing is clicked.
    pub start: usize,
    pub enter: usize,
}

pub struct Env<'a> {
    pub system: &'a WindowTextSystem,
    pub maths: &'a Maths,
    pub look: &'a Look,
    pub ty: &'a Type,
    /// The column the text stands in.
    pub width: f32,
    /// How much room there is before it: the signs of headings hang there.
    pub margin: f32,
}

impl Env<'_> {
    pub fn font(&self, style: &Style) -> Font {
        let family = match style.face {
            Face::Text => &self.ty.text,
            Face::Display => &self.ty.display,
            Face::Code => &self.ty.code,
        };
        let mut font = gpui_kit::font(family.clone());
        font.weight = FontWeight(style.weight);
        font.style = if style.italic { FontStyle::Italic } else { FontStyle::Normal };
        font
    }

    fn run(&self, len: usize, style: &Style) -> TextRun {
        let line = |colour: Hsla| UnderlineStyle {
            thickness: px((style.size / 16.0).max(1.0)),
            color: Some(colour),
            wavy: false,
        };
        TextRun {
            len,
            font: self.font(style),
            color: style.colour,
            background_color: None,
            underline: style.underline.map(line),
            strikethrough: style.strike.then(|| StrikethroughStyle { thickness: px(1.0), color: Some(style.colour) }),
        }
    }

    /// One short piece of text, for labels. What stands in two lines in the file is in one here, and as long.
    pub fn word(&self, text: &str, style: &Style) -> ShapedLine {
        let text = text.replace(['\n', '\r'], " ");
        let run = self.run(text.len(), style);
        self.system.shape_line(SharedString::from(text), px(style.size), &[run], None)
    }

    pub fn letter_width(&self, style: &Style) -> f32 {
        let font = self.system.resolve_font(&self.font(style));
        self.system.layout_width(font, px(style.size), '0').into()
    }

    pub fn block(&self, flow: Flow, x: f32, y: f32, rows: Rows) -> Block {
        let src = flow.src_range();
        let Flow { text, map, parts, objects } = flow;
        let mut xs = vec![0.0_f32; text.len() + 1];
        // Letters of one size are shaped together.
        let mut shaped: Vec<(Range<usize>, f32, ShapedLine, f32)> = Vec::new();
        let mut standing: Vec<(Range<usize>, Rc<Object>)> = Vec::new();
        let (mut at, mut left) = (0, 0.0_f32);
        while at < parts.len() {
            let (first, style) = match &parts[at] {
                (range, Part::Text(style)) => (range.start, *style),
                (range, Part::Object(number)) => {
                    let object = objects[*number].clone();
                    xs[range.clone()].fill(left);
                    left += object.width;
                    xs[range.end] = left;
                    standing.push((range.clone(), object));
                    at += 1;
                    continue;
                }
            };
            let alike = parts[at..].iter().map_while(|(range, part)| match part {
                Part::Text(other) if (other.size, other.rise) == (style.size, style.rise) => Some((range, other)),
                _ => None,
            });
            let runs: Vec<TextRun> = alike.map(|(range, style)| self.run(range.len(), style)).collect();
            let end = at + runs.len();
            let range = first..parts[end - 1].0.end;
            let line = self.system.shape_line(SharedString::new(&text[range.clone()]), px(style.size), &runs, None);
            let places = &mut xs[range.start..=range.end];
            places.fill(f32::NAN);
            for glyph in line.runs.iter().flat_map(|run| run.glyphs.iter()) {
                let x = left + f32::from(glyph.position.x);
                // Several glyphs of one letter: it begins at the leftmost.
                let place = &mut places[glyph.index];
                *place = if place.is_nan() { x } else { place.min(x) };
            }
            let mut last = left;
            for place in places.iter_mut() {
                if place.is_nan() {
                    *place = last;
                } else {
                    last = *place;
                }
            }
            left += f32::from(line.width());
            xs[range.end] = left;
            shaped.push((range, xs[first], line, style.rise));
            at = end;
        }

        let hang = match rows.width {
            Some(width) if rows.hang => {
                let spaces = text.len() - text.trim_start_matches(' ').len();
                (xs[spaces] + 2.0 * self.ty.code_size * 0.6).min(width * 0.5)
            }
            _ => 0.0,
        };
        let broken = standing.iter().any(|(_, object)| matches!(object.kind, Thing::Break));
        let width = rows.width.unwrap_or(f32::MAX);
        let ends = if xs[text.len()] > width || broken { breaks(&text, &xs, width, hang) } else { vec![text.len()] };
        // The first font of the row says where its letters stand.
        let stand = |line: &ShapedLine| (f32::from(line.ascent) - f32::from(line.descent)) / 2.0;
        let mut out: Vec<Row> = Vec::with_capacity(ends.len());
        let (mut start, mut down) = (0, 0.0);
        let mut cursors: Vec<_> =
            shaped.iter().map(|(range, x, line, rise)| (range.clone(), *x, line.cursor(), *rise)).collect();
        for (number, end) in ends.iter().copied().enumerate() {
            let width = xs[start + text[start..end].trim_end().len()] - xs[start];
            let indent = if number > 0 { hang } else { 0.0 };
            let room = rows.width.unwrap_or(width) - width;
            let moved = match rows.along {
                Along::Start => indent,
                Along::Center => (room / 2.0).max(0.0),
                Along::End => room.max(0.0),
            };
            let mut first: Option<f32> = None;
            let mut pieces: Vec<Piece> = Vec::new();
            for (range, _, cursor, rise) in &mut cursors {
                let (from, to) = (range.start.max(start), range.end.min(end));
                if from < to {
                    let line = if range.start == from && range.end == to && ends.len() == 1 {
                        shaped.iter().find(|s| s.0 == *range).map(|s| s.2.clone()).unwrap_or_default()
                    } else {
                        cursor.take_until(to - range.start)
                    };
                    let first = *first.get_or_insert(stand(&line));
                    pieces.push(Piece { x: xs[from] - xs[start], y: (first - stand(&line) - *rise).round(), line });
                }
            }
            let mut row = Row {
                y: down,
                x: moved,
                height: rows.height,
                top: 0.0,
                line: rows.height,
                range: start..end,
                pieces,
                objects: Vec::new(),
                plates: Vec::new(),
            };
            let inside = standing.iter().filter(|(range, _)| start <= range.start && range.end <= end);
            let inside: Vec<_> = inside.filter(|(_, object)| object.up + object.down > 0.0).collect();
            if !inside.is_empty() {
                let most = |side: fn(&Object) -> f32| inside.iter().map(|(_, o)| side(o)).fold(0.0, f32::max);
                let (up, below) = (most(|o| o.up), most(|o| o.down));
                let only_pictures = !row.pieces.iter().any(|p| !p.line.text.trim().is_empty())
                    && inside
                        .iter()
                        .all(|(_, o)| matches!(o.kind, Thing::Picture(..) | Thing::Sketch(..) | Thing::Frame { .. }));
                let stands = rows.height / 2.0 + first.unwrap_or_else(|| self.stand_of_text());
                let base = if only_pictures {
                    // Nobody needs the room of the letters where there are none. All stand on the same line.
                    row.height = most(|o| o.up + o.down) + 6.0;
                    row.line = row.height;
                    row.height - 3.0
                } else {
                    row.top = (up + 2.0 - stands).max(0.0).ceil();
                    let bottom = (below + 2.0 - (rows.height - stands)).max(0.0).ceil();
                    row.height = row.top + rows.height + bottom;
                    row.top + stands
                };
                let place = |object: &Object| (base - if only_pictures { object.down } else { 0.0 }).round();
                row.objects = inside.iter().map(|(r, o)| (xs[r.start] - xs[start], place(o), o.clone())).collect();
            }
            for (range, part) in &parts {
                let Part::Text(Style { plate: Some(plate), .. }) = part else { continue };
                let (from, to) = (range.start.max(start), range.end.min(end));
                if from >= to {
                    continue;
                }
                let (from, to) = (xs[from] - xs[start], xs[to] - xs[start]);
                match row.plates.last_mut() {
                    Some(last) if last.2 == *plate && last.1 == from => last.1 = to,
                    _ => row.plates.push((from, to, *plate)),
                }
            }
            down += row.height;
            out.push(row);
            start = end;
        }
        drop(cursors);
        let mut block = Block { ends: src.clone(), src, x, y, across: (0.0, 0.0), rows: out, text, map, xs };
        block.across.1 = rows.width.unwrap_or_else(|| block.width());
        block
    }

    /// Where the letters of the text stand below the middle of their row.
    fn stand_of_text(&self) -> f32 {
        let font = self.system.resolve_font(&self.font(&Style::new(Face::Text, self.ty.text_size, self.look.ink)));
        let size = px(self.ty.text_size);
        (f32::from(self.system.ascent(font, size)) - f32::from(self.system.descent(font, size)).abs()) / 2.0
    }
}

/// Where the rows end: at the last place a line may be broken that still fits, or in the middle of a word
/// that is longer than a row.
fn breaks(text: &str, xs: &[f32], width: f32, hang: f32) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut start = 0;
    let mut last = 0;
    let places = unicode_linebreak::linebreaks(text)
        .map(|(at, kind)| (at, kind == unicode_linebreak::BreakOpportunity::Mandatory))
        .chain(Some((text.len(), true)));
    for (place, must) in places {
        loop {
            let room = if ends.is_empty() { width } else { width - hang };
            let word_end = start + text[start..place.max(start)].trim_end().len();
            if xs[word_end] - xs[start] <= room {
                last = place;
                break;
            }
            let end = if last > start {
                last
            } else {
                let fits = |at: usize| xs[at] - xs[start] <= room;
                let mut end = start + text[start..].chars().next().map_or(1, char::len_utf8);
                for (at, letter) in text[start..place].char_indices() {
                    let next = start + at + letter.len_utf8();
                    if !fits(next) {
                        break;
                    }
                    end = next.max(end);
                }
                end
            };
            ends.push(end);
            start = end;
            last = end;
            if start >= place {
                break;
            }
        }
        if must && place < text.len() && start < place {
            ends.push(place);
            start = place;
            last = place;
        }
    }
    if ends.last() != Some(&text.len()) {
        ends.push(text.len());
    }
    ends
}

impl Block {
    /// See [`LineLayout::mirror`]: every row ends where it would have begun.
    pub fn mirror(&mut self, width: f32) {
        for number in 0..self.rows.len() {
            let row = &self.rows[number];
            let words = self.text[row.range.clone()].trim_end().len();
            let wide = self.xs[row.range.start + words] - self.xs[row.range.start];
            self.rows[number].x = width - 2.0 * self.x - self.rows[number].x - wide;
        }
        let flipped = |at: f32| width - 2.0 * self.x - at;
        self.across = (flipped(self.across.1), flipped(self.across.0));
    }

    pub fn height(&self) -> f32 {
        self.rows.iter().map(|r| r.height).sum()
    }

    pub fn width(&self) -> f32 {
        self.rows.iter().map(|r| r.x + self.xs[r.range.end] - self.xs[r.range.start]).fold(0.0, f32::max)
    }

    /// How wide its longest word is: narrower than that it cannot be without a word being cut.
    pub fn longest_word(&self) -> f32 {
        let (mut from, mut most) = (0, 0.0_f32);
        for (at, sign) in self.text.char_indices().filter(|(_, sign)| sign.is_whitespace()) {
            most = most.max(self.xs[at] - self.xs[from]);
            from = at + sign.len_utf8();
        }
        most.max(self.xs[self.text.len()] - self.xs[from])
    }

    /// The place on the screen of a byte of the line.
    fn shown(&self, src: usize) -> usize {
        let at = self.map.partition_point(|seg| seg.src + seg.len <= src);
        match self.map.get(at) {
            Some(seg) if seg.same => seg.at + src.saturating_sub(seg.src),
            Some(seg) => seg.at,
            None => self.text.len(),
        }
    }

    /// The byte of the line that stands at this place on the screen.
    fn source(&self, shown: usize) -> usize {
        if shown >= self.text.len() {
            return self.ends.end;
        }
        let at = self.map.partition_point(|seg| seg.at + seg.shown <= shown);
        match self.map.get(at) {
            Some(seg) if seg.same => seg.src + (shown - seg.at),
            // The nearer end of what stands for something else.
            Some(seg) if shown > seg.at && (shown - seg.at) * 2 > seg.shown => seg.src + seg.len,
            Some(seg) => seg.src,
            None => self.ends.end,
        }
    }

    fn row_of(&self, shown: usize) -> usize {
        let last = self.rows.len() - 1;
        self.rows.iter().position(|row| shown < row.range.end).unwrap_or(last)
    }

    fn x_in(&self, row: &Row, shown: usize) -> f32 {
        self.x + row.x + self.xs[shown] - self.xs[row.range.start]
    }

    pub fn spot(&self, src: usize) -> Spot {
        let shown = self.shown(src);
        let row = &self.rows[self.row_of(shown)];
        Spot { x: self.x_in(row, shown), y: self.y + row.y + row.top, height: row.line }
    }

    /// The byte of the line nearest to `x` in a row, and whether it is the end of a row that is broken there: then it is the
    /// beginning of the next one too.
    fn nearest(&self, row: usize, x: f32) -> (usize, bool) {
        let last = row + 1 == self.rows.len();
        let row = &self.rows[row];
        let wanted = x - self.x - row.x + self.xs[row.range.start];
        // The place after the space a row ends with belongs to the next row.
        let words = &self.text[row.range.clone()];
        let least = words.chars().next().map_or(0, char::len_utf8);
        let end = if last { row.range.end } else { row.range.start + words.trim_end().len().max(least) };
        // Far to the right means the end; so large a number would swallow the places themselves.
        let wanted = wanted.min(self.xs[end] + 1.0);
        let mut best = (row.range.start, f32::MAX);
        let mut before = f32::NAN;
        // A sign may be made of several letters, and nobody can stand between them.
        let signs = self.text[row.range.start..end].grapheme_indices(true);
        for at in signs.map(|(at, _)| row.range.start + at).chain(Some(end)) {
            let place = self.xs[at];
            let far = (place - wanted).abs();
            if place != before && far < best.1 {
                best = (at, far);
            }
            before = place;
        }
        (self.source(best.0), !last && best.0 == row.range.end)
    }

    pub fn locate(&self, x: f32, y: f32) -> (usize, bool) {
        let row = self.rows.iter().position(|row| y - self.y < row.y + row.height).unwrap_or(self.rows.len() - 1);
        self.nearest(row, x)
    }

    /// The parts of rows between two bytes of the line.
    fn strips(&self, src: &Range<usize>, out: &mut Vec<Rect>) {
        let (from, to) = (self.shown(src.start.max(self.src.start)), self.shown(src.end.min(self.src.end)));
        for row in &self.rows {
            let (from, to) = (from.max(row.range.start), to.min(row.range.end));
            if from < to {
                let left = self.x_in(row, from);
                out.push(Rect { x: left, y: self.y + row.y, w: self.x_in(row, to) - left, h: row.height });
            }
        }
    }
}

/// How wide the end of a line is where it is selected.
pub const TAIL: f32 = 7.0;

impl LineLayout {
    fn block_at(&self, src: usize) -> Option<&Block> {
        self.blocks.iter().find(|b| src < b.src.end).or(self.blocks.last())
    }

    pub fn spot(&self, src: usize) -> Spot {
        // The end of a cell is still in the cell, not in the next one.
        let cell = self.blocks.iter().find(|b| src == b.src.end && self.blocks.len() > 1 && src > b.src.start);
        match cell.or_else(|| self.block_at(src)) {
            Some(block) => block.spot(src),
            None => Spot { x: 0.0, y: 0.0, height: self.height },
        }
    }

    /// The place of a byte that a row ends at, in that row: usually it is shown at the beginning of the next one.
    pub fn spot_behind(&self, src: usize) -> Option<Spot> {
        let block = self.block_at(src)?;
        let shown = block.shown(src);
        let row = block.rows[..block.rows.len() - 1].iter().find(|row| row.range.end == shown)?;
        Some(Spot { x: block.x_in(row, shown), y: block.y + row.y + row.top, height: row.line })
    }

    /// The byte of the line nearest to a point in it.
    pub fn locate(&self, x: f32, y: f32) -> usize {
        self.place(x, y).0
    }

    /// The same, and whether it is the end of a row that is broken there.
    fn place(&self, x: f32, y: f32) -> (usize, bool) {
        if let Some(drawing) = self.drawn.as_ref().filter(|_| self.blocks.is_empty()) {
            return (drawing.enter, false);
        }
        let far = |b: &Block| {
            let across = (b.x + b.across.0 - x).max(x - b.x - b.across.1).max(0.0);
            let down = (b.y - y).max(y - (b.y + b.height())).max(0.0);
            across + down * 4.0
        };
        let block = self.blocks.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        block.map_or((0, false), |b| b.locate(x, y))
    }

    pub fn strips(&self, src: Range<usize>) -> Vec<Rect> {
        let mut out = Vec::new();
        if let Some(drawing) = self.drawn.as_ref().filter(|d| self.blocks.is_empty() && src.start < d.len) {
            out.push(drawing.rect);
        }
        for block in self.blocks.iter().filter(|b| b.src.start < src.end && src.start < b.src.end) {
            block.strips(&src, &mut out);
        }
        out
    }

    fn has_entries(&self) -> bool {
        self.marks.iter().any(|mark| matches!(mark, Mark::Entry { .. }))
    }

    /// The rows of what is selected between two bytes. `further`: the end of the line is selected too, and is seen as a
    /// little more than its letters. Of a table with several cells in it all of the row is.
    pub fn rows(&self, src: Range<usize>, further: bool) -> Vec<Rect> {
        let mut rows = self.strips(src.clone());
        if self.drawn.is_some() || self.height == 0.0 {
            rows.retain(|_| self.height > 0.0);
            return rows;
        }
        // The contents of the text are one thing with all their entries.
        let entries = self.marks.iter().filter_map(|mark| match mark {
            Mark::Entry { rect, .. } => Some(*rect),
            _ => None,
        });
        if let Some(all) = rows.iter().copied().chain(entries).reduce(Rect::with).filter(|_| self.has_entries()) {
            return vec![all];
        }
        let cells = self.blocks.iter().filter(|b| b.src.start < src.end && src.start < b.src.end).count();
        if cells > 1 && !rows.is_empty() {
            let all = rows.iter().copied().reduce(Rect::with);
            rows = all.map(|all| Rect { y: 0.0, h: self.height, ..all }).into_iter().collect();
        }
        if further {
            let end = self.spot(src.end);
            let middle = end.y + end.height / 2.0;
            match rows.last_mut().filter(|row| (row.y..row.y + row.h).contains(&middle)) {
                Some(row) => row.w = row.w.max(end.x + TAIL - row.x),
                None => {
                    // An empty line may be lower than its caret.
                    let (top, bottom) = (end.y.max(0.0), (end.y + end.height).min(self.height));
                    rows.push(Rect { x: end.x, y: top, w: TAIL, h: bottom - top });
                }
            }
        }
        rows
    }

    /// The place one row up or down inside this line, if there is such a row, and whether that row is broken there. `behind`:
    /// `src` is meant as the end of its row.
    pub fn beside(&self, src: usize, x: f32, down: bool, behind: bool) -> Option<(usize, bool)> {
        let block = self.block_at(src)?;
        let row = block.row_of(block.shown(src)).saturating_sub(behind as usize);
        let next = if down { row + 1 } else { row.checked_sub(1)? };
        (next < block.rows.len()).then(|| block.nearest(next, x))
    }

    /// The place in the first or the last row, and whether that row is broken there.
    pub fn edge(&self, x: f32, last: bool) -> (usize, bool) {
        if let Some(drawing) = self.drawn.as_ref().filter(|_| self.blocks.is_empty()) {
            return (if last { drawing.enter } else { drawing.start }, false);
        }
        let y = if last {
            self.blocks.iter().map(|b| b.y + b.height()).fold(0.0, f32::max) - 1.0
        } else {
            self.blocks.first().map_or(0.0, |b| b.y)
        };
        self.place(x, y)
    }

    /// The first and the last place of the row a byte stands in, and whether the row is broken at that last one.
    pub fn row_ends(&self, src: usize, behind: bool) -> (Range<usize>, bool) {
        let Some(block) = self.block_at(src) else { return (src..src, false) };
        let row = block.row_of(block.shown(src)).saturating_sub(behind as usize);
        let start = if row == 0 { block.ends.start } else { block.source(block.rows[row].range.start) };
        let (end, broken) = block.nearest(row, f32::MAX);
        (start..end, broken)
    }
}

impl Env<'_> {
    /// A line of code or of plain text.
    pub fn code(&self, text: &str, spans: &[Span], width: Option<f32>) -> LineLayout {
        let base = Style::new(Face::Code, self.ty.code_size, self.look.ink);
        let mut flow = Flow::default();
        self.coloured(&mut flow, text, 0, spans, base);
        let spaces = flow.text.len() - flow.text.trim_start_matches(' ').len();
        let blank = spaces == flow.text.len();
        let height = self.ty.code_line();
        let block = self.block(flow, 0.0, 0.0, Rows { width, height, hang: true, along: Along::Start });
        LineLayout {
            height: block.height(),
            blocks: vec![block],
            indent: if blank { usize::MAX } else { spaces },
            ..Default::default()
        }
    }

    /// Puts code with its colours into `flow`. Tabs become as many spaces as reach the next stop.
    pub fn coloured(&self, flow: &mut Flow, text: &str, from: usize, spans: &[Span], base: Style) {
        let mut column = 0;
        let mut piece = |range: Range<usize>, style: Style| {
            let mut start = range.start;
            for at in range.clone().filter(|at| text.as_bytes()[*at] == b'\t') {
                if start < at {
                    flow.show(from + start, &text[start..at], style);
                    column += text[start..at].chars().count();
                }
                let count = self.ty.tab - column % self.ty.tab;
                flow.replace(from + at..from + at + 1, &" ".repeat(count), style);
                column += count;
                start = at + 1;
            }
            if start < range.end {
                flow.show(from + start, &text[start..range.end], style);
                column += text[start..range.end].chars().count();
            }
        };
        let mut at = 0;
        for span in spans {
            let (start, end) = (span.start as usize, (span.end as usize).min(text.len()));
            // Colours of the text as it was before an edit may not fit the letters any more.
            if start < at || end <= start || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
                continue;
            }
            piece(at..start, base);
            let token = span.token;
            let mut style = Style { colour: self.look.token(token), ..base };
            use bolttext_core::syntax::Token;
            match token {
                Token::Comment | Token::Emphasis => style.italic = true,
                Token::Strong | Token::Heading => style.weight = 700.0,
                _ => {}
            }
            piece(start..end, style);
            at = end;
        }
        piece(at..text.len(), base);
        if text.is_empty() {
            flow.show(from, "", base);
        }
    }

    /// Some rows of a very long line. `text` are their letters, `src` the first of them.
    pub fn grid_rows(&self, text: &str, src: usize, y: f32) -> Block {
        let base = Style::new(Face::Code, self.ty.code_size, self.look.ink);
        let mut flow = Flow::default();
        self.coloured(&mut flow, text, src, &[], base);
        self.block(flow, 0.0, y, Rows { width: None, height: self.ty.code_line(), hang: false, along: Along::Start })
    }
}

/// The family that goes with the text font for large letters.
pub fn display_of(text: &str) -> SharedString {
    if text == theme::UI { theme::DISPLAY.into() } else { SharedString::new(text) }
}

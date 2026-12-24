//! One line of the text as it is drawn.
//!
//! What stands on the screen is not always what stands in the file: marks are hidden, `:smile:` is one
//! picture, a tab is several spaces. So every piece of text keeps a map between the two.

use std::{ops::Range, sync::Arc};

use folio_core::syntax::Span;
use gpui_kit::{
    Font, FontStyle, FontWeight, Hsla, RenderImage, ShapedLine, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle, WindowTextSystem, px,
};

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

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub face: Face,
    pub size: f32,
    pub weight: f32,
    pub italic: bool,
    pub colour: Hsla,
    pub underline: Option<Hsla>,
    pub strike: bool,
    /// Code inside a sentence lies on a plate.
    pub plate: bool,
}

impl Style {
    pub fn new(face: Face, size: f32, colour: Hsla) -> Self {
        Self { face, size, weight: 400.0, italic: false, colour, underline: None, strike: false, plate: false }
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

/// Text being put together for a [`Block`].
#[derive(Default)]
pub struct Flow {
    text: String,
    map: Vec<Seg>,
    parts: Vec<(Range<usize>, Style)>,
}

impl Flow {
    fn add(&mut self, src: usize, len: usize, shown: &str, same: bool, style: Option<Style>) {
        let at = self.text.len();
        self.text.push_str(shown);
        match self.map.last_mut() {
            Some(last) if same && last.same && last.src + last.len == src => {
                last.len += len;
                last.shown += len;
            }
            _ => self.map.push(Seg { src, len, at, shown: shown.len(), same }),
        }
        let Some(style) = style.filter(|_| !shown.is_empty()) else { return };
        match self.parts.last_mut() {
            Some((range, last)) if *last == style => range.end = self.text.len(),
            _ => self.parts.push((at..self.text.len(), style)),
        }
    }

    /// Shows a piece of the line that begins at `src` as it is. What cannot be seen gets a sign.
    pub fn show(&mut self, src: usize, text: &str, style: Style) {
        let mut from = 0;
        for (at, letter) in text.char_indices().filter(|(_, c)| c.is_control() || is_unseen(*c)) {
            if from < at {
                self.add(src + from, at - from, &text[from..at], true, Some(style));
            }
            from = at + letter.len_utf8();
            let sign: Option<char> = match letter {
                '\u{0}'..='\u{1F}' => char::from_u32(0x2400 + letter as u32),
                '\u{7F}' => Some('\u{2421}'),
                _ => Some('·'),
            };
            let faint = Style { colour: style.colour.opacity(0.4), ..style };
            self.add(src + at, letter.len_utf8(), sign.unwrap_or('·').encode_utf8(&mut [0; 4]), false, Some(faint));
        }
        if from < text.len() || text.is_empty() {
            self.add(src + from, text.len() - from, &text[from..], true, Some(style));
        }
    }

    /// Shows something else in place of a piece of the line.
    pub fn replace(&mut self, src: Range<usize>, shown: &str, style: Style) {
        self.add(src.start, src.len(), shown, false, Some(style));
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
    pub height: f32,
    /// Bytes on the screen.
    range: Range<usize>,
    pub pieces: Vec<Piece>,
    /// From where to where the plates of code go.
    pub plates: Vec<(f32, f32)>,
}

impl Row {
    pub fn pieces(&self) -> impl Iterator<Item = (f32, f32, &ShapedLine)> {
        self.pieces.iter().map(|p| (self.x + p.x, self.y + p.y, &p.line))
    }
}

/// A run of text broken into rows: a paragraph, or a cell of a table.
pub struct Block {
    /// The bytes of the line it answers for.
    pub src: Range<usize>,
    pub x: f32,
    pub y: f32,
    pub rows: Vec<Row>,
    text: String,
    map: Vec<Seg>,
    /// Where every byte on the screen would stand if all of it were one row.
    xs: Vec<f32>,
}

pub enum Along {
    Start,
    Center,
    End,
}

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
    Picture {
        rect: Rect,
        image: Arc<RenderImage>,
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
    /// How far the text begins from the left, for the lines that show the indent of code.
    pub indent: usize,
}

pub struct Env<'a> {
    pub system: &'a WindowTextSystem,
    pub look: &'a Look,
    pub ty: &'a Type,
    /// The column the text stands in.
    pub width: f32,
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

    /// One short piece of text, for labels.
    pub fn word(&self, text: &str, style: &Style) -> ShapedLine {
        self.system.shape_line(SharedString::new(text), px(style.size), &[self.run(text.len(), style)], None)
    }

    pub fn letter_width(&self, style: &Style) -> f32 {
        let font = self.system.resolve_font(&self.font(style));
        self.system.layout_width(font, px(style.size), '0').into()
    }

    pub fn block(&self, flow: Flow, x: f32, y: f32, rows: Rows) -> Block {
        let src = flow.src_range();
        let Flow { text, map, parts } = flow;
        let mut xs = vec![0.0_f32; text.len() + 1];
        // Letters of one size are shaped together.
        let mut shaped: Vec<(Range<usize>, f32, ShapedLine)> = Vec::new();
        let (mut at, mut left) = (0, 0.0_f32);
        while at < parts.len() {
            let size = parts[at].1.size;
            let end = at + parts[at..].iter().take_while(|(_, style)| style.size == size).count();
            let range = parts[at].0.start..parts[end - 1].0.end;
            let runs: Vec<TextRun> = parts[at..end].iter().map(|(r, style)| self.run(r.len(), style)).collect();
            let line = self.system.shape_line(SharedString::new(&text[range.clone()]), px(size), &runs, None);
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
            shaped.push((range, xs[parts[at].0.start], line));
            at = end;
        }

        let hang = match rows.width {
            Some(width) if rows.hang => {
                let spaces = text.len() - text.trim_start_matches(' ').len();
                (xs[spaces] + 2.0 * self.ty.code_size * 0.6).min(width * 0.5)
            }
            _ => 0.0,
        };
        let ends = match rows.width {
            Some(width) if xs[text.len()] > width => breaks(&text, &xs, width, hang),
            _ => vec![text.len()],
        };
        // The first font of the row says where its letters stand.
        let stand = |line: &ShapedLine| (f32::from(line.ascent) - f32::from(line.descent)) / 2.0;
        let mut out = Vec::with_capacity(ends.len());
        let mut start = 0;
        let mut cursors: Vec<_> = shaped.iter().map(|(range, x, line)| (range.clone(), *x, line.cursor())).collect();
        for (number, end) in ends.iter().copied().enumerate() {
            let width = xs[start + text[start..end].trim_end().len()] - xs[start];
            let indent = if number > 0 { hang } else { 0.0 };
            let room = rows.width.unwrap_or(width) - width;
            let moved = match rows.along {
                Along::Start => indent,
                Along::Center => (room / 2.0).max(0.0),
                Along::End => room.max(0.0),
            };
            let mut pieces: Vec<Piece> = Vec::new();
            for (range, _, cursor) in &mut cursors {
                let (from, to) = (range.start.max(start), range.end.min(end));
                if from < to {
                    let line = if range.start == from && range.end == to && ends.len() == 1 {
                        shaped.iter().find(|s| s.0 == *range).map(|s| s.2.clone()).unwrap_or_default()
                    } else {
                        cursor.take_until(to - range.start)
                    };
                    let y = pieces.first().map_or(0.0, |first| (stand(&first.line) - stand(&line)).round());
                    pieces.push(Piece { x: xs[from] - xs[start], y, line });
                }
            }
            let plates = parts.iter().filter(|(_, style)| style.plate).filter_map(|(range, _)| {
                let (from, to) = (range.start.max(start), range.end.min(end));
                (from < to).then(|| (xs[from] - xs[start], xs[to] - xs[start]))
            });
            let plates = plates.collect();
            out.push(Row {
                y: number as f32 * rows.height,
                x: moved,
                height: rows.height,
                range: start..end,
                pieces,
                plates,
            });
            start = end;
        }
        drop(cursors);
        Block { src, x, y, rows: out, text, map, xs }
    }
}

/// Where the rows end: at the last place a line may be broken that still fits, or in the middle of a word
/// that is longer than a row.
fn breaks(text: &str, xs: &[f32], width: f32, hang: f32) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut start = 0;
    let mut last = 0;
    let places = unicode_linebreak::linebreaks(text).map(|(at, _)| at).chain(Some(text.len()));
    for place in places {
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
    }
    if ends.last() != Some(&text.len()) {
        ends.push(text.len());
    }
    ends
}

impl Block {
    pub fn height(&self) -> f32 {
        self.rows.iter().map(|r| r.height).sum()
    }

    pub fn width(&self) -> f32 {
        self.rows.iter().map(|r| r.x + self.xs[r.range.end] - self.xs[r.range.start]).fold(0.0, f32::max)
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
            return self.src.end;
        }
        let at = self.map.partition_point(|seg| seg.at + seg.shown <= shown);
        match self.map.get(at) {
            Some(seg) if seg.same => seg.src + (shown - seg.at),
            // The nearer end of what stands for something else.
            Some(seg) if shown > seg.at && (shown - seg.at) * 2 > seg.shown => seg.src + seg.len,
            Some(seg) => seg.src,
            None => self.src.end,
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
        Spot { x: self.x_in(row, shown), y: self.y + row.y, height: row.height }
    }

    /// The byte of the line nearest to `x` in a row.
    fn nearest(&self, row: usize, x: f32) -> usize {
        let last = row + 1 == self.rows.len();
        let row = &self.rows[row];
        let wanted = x - self.x - row.x + self.xs[row.range.start];
        // The place after the space a row ends with belongs to the next row.
        let words = &self.text[row.range.clone()];
        let end = if last { row.range.end } else { row.range.start + words.trim_end().len().max(1).min(words.len()) };
        let mut best = (row.range.start, f32::MAX);
        let mut before = f32::NAN;
        let places =
            self.text[row.range.start..end].char_indices().map(|(at, _)| row.range.start + at).chain(Some(end));
        for at in places.filter(|at| self.text.is_char_boundary(*at)) {
            let place = self.xs[at];
            let far = (place - wanted).abs();
            if place != before && far < best.1 {
                best = (at, far);
            }
            before = place;
        }
        self.source(best.0)
    }

    pub fn locate(&self, x: f32, y: f32) -> usize {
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

    /// The byte of the line nearest to a point in it.
    pub fn locate(&self, x: f32, y: f32) -> usize {
        let far = |b: &Block| {
            let across = (b.x - x).max(x - (b.x + b.width())).max(0.0);
            let down = (b.y - y).max(y - (b.y + b.height())).max(0.0);
            across + down * 4.0
        };
        let block = self.blocks.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        block.map_or(0, |b| b.locate(x, y))
    }

    pub fn strips(&self, src: Range<usize>) -> Vec<Rect> {
        let mut out = Vec::new();
        for block in self.blocks.iter().filter(|b| b.src.start < src.end && src.start < b.src.end) {
            block.strips(&src, &mut out);
        }
        out
    }

    /// The place one row up or down inside this line, if there is such a row.
    pub fn beside(&self, src: usize, x: f32, down: bool) -> Option<usize> {
        let block = self.block_at(src)?;
        let row = block.row_of(block.shown(src));
        let next = if down { row + 1 } else { row.checked_sub(1)? };
        (next < block.rows.len()).then(|| block.nearest(next, x))
    }

    /// The place in the first or the last row.
    pub fn edge(&self, x: f32, last: bool) -> usize {
        let y = if last {
            self.blocks.iter().map(|b| b.y + b.height()).fold(0.0, f32::max) - 1.0
        } else {
            self.blocks.first().map_or(0.0, |b| b.y)
        };
        self.locate(x, y)
    }

    /// The first and the last place of the row a byte stands in.
    pub fn row_ends(&self, src: usize) -> Range<usize> {
        let Some(block) = self.block_at(src) else { return src..src };
        let row = block.row_of(block.shown(src));
        let start = if row == 0 { block.src.start } else { block.source(block.rows[row].range.start) };
        start..block.nearest(row, f32::MAX)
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
            use folio_core::syntax::Token;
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

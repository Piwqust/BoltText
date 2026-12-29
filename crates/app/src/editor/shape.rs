//! What is selected, as one figure over all its rows. Its colour lets through what lies under it, so nothing may be painted
//! twice, and rows that belong together have no gap between them.
//!
//! The figure is calmer than the text in it: its left side is straight, there is a little air round the letters, and rows that are
//! nearly of a length are of one. Only where the selection begins and ends does it say exactly how far it goes. How long a row is
//! depends on the lines beside it and on nothing else, so that nothing moves while one scrolls.

use gpui_kit::{Path, PathBuilder, Pixels, Point, point, px};

use super::layout::{Rect, TAIL};

/// How round the corners are: of several rows, and of a word.
const ROUND: f32 = 10.0;
const ROUND_WORD: f32 = 6.0;
/// The air before whole rows, and beside letters.
const AIR: f32 = 8.0;
const CLOSE: f32 = 2.0;
/// Rows whose ends are nearer to each other than this are of one length.
const NEAR: f32 = 46.0;
/// Two rows share at least so much of their width, or they are two figures.
const SHARED: f32 = 1.0;

/// A whole line of the text, whatever of it is selected: where its letters begin, and how far the rows at its top and the last one
/// go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Edges {
    pub left: f32,
    top: f32,
    foot: f32,
}

impl Edges {
    /// None for a line without letters.
    pub fn of(rows: &[Rect]) -> Option<Self> {
        let end = |row: &Rect| row.x + row.w;
        let (last, others) = rows.split_last()?;
        if others.is_empty() && last.w <= TAIL {
            return None;
        }
        let left = rows.iter().map(|row| row.x).fold(f32::MAX, f32::min);
        let foot = end(last);
        let top = others.iter().map(end).reduce(f32::max).unwrap_or(foot);
        let (top, foot) = if (top - foot).abs() < NEAR { (top.max(foot), top.max(foot)) } else { (top, foot) };
        Some(Self { left, top, foot })
    }

    /// The same between the lines with letters above it and below it.
    fn between(self, above: Option<Self>, below: Option<Self>) -> Self {
        let like = |own: f32, other: Option<f32>| other.filter(|v| *v > own && *v - own < NEAR).unwrap_or(own);
        let (top, foot) = (like(self.top, above.map(|e| e.foot)), like(self.foot, below.map(|e| e.top)));
        if self.top == self.foot {
            Self { top: top.max(foot), foot: top.max(foot), ..self }
        } else {
            Self { top, foot, ..self }
        }
    }
}

/// A row that is selected, all of it or a part.
pub(super) struct Part {
    pub rect: Rect,
    /// The row with everything that is in it.
    pub whole: Rect,
    /// It is the last row of its line.
    pub is_foot: bool,
    pub line: Option<Edges>,
    /// The nearest lines with letters.
    pub above: Option<Edges>,
    pub below: Option<Edges>,
}

/// One selection: its rows from the top to the bottom.
#[derive(Default)]
pub(super) struct Figure {
    rows: Vec<Rect>,
    /// Where its first letter begins and its last one ends.
    pub letters: [f32; 2],
    round: f32,
    /// A handle stands at its beginning and at its end: there it has a corner.
    pub held: bool,
}

impl Figure {
    /// `left`: where the text begins in the lines the selection begins and ends in. `ends`: its last row is among the `parts`.
    pub fn over(parts: &[Part], left: f32, ends: bool) -> Self {
        let mut rows = Vec::with_capacity(parts.len());
        for (at, part) in parts.iter().enumerate() {
            let (rect, whole) = (part.rect, part.whole);
            let end = rect.x + rect.w;
            let from_the_start = rect.x - whole.x <= 1.0;
            let to_the_end = whole.x + whole.w - end <= 1.0;
            // A word in the middle of its line has as much air on both sides.
            let from = if from_the_start && (parts.len() > 1 || to_the_end) {
                part.line.map_or(rect.x, |line| line.left).min(rect.x).min(left) - AIR
            } else {
                rect.x - CLOSE
            };
            let to = match part.line {
                _ if !to_the_end || ends && at + 1 == parts.len() => end,
                Some(line) => {
                    let line = line.between(part.above, part.below);
                    if part.is_foot { line.foot } else { line.top }
                }
                // An empty line is as wide as the narrower one of its neighbours.
                None => match (part.above.map(|e| e.foot), part.below.map(|e| e.top)) {
                    (Some(a), Some(b)) => {
                        if (a - b).abs() < NEAR {
                            a.max(b)
                        } else {
                            a.min(b)
                        }
                    }
                    (a, b) => a.or(b).unwrap_or(end),
                },
            };
            rows.push(Rect { x: from, w: to.max(end) + CLOSE - from, ..rect });
        }
        let mut figure = Self::new(rows);
        if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
            figure.letters = [first.rect.x, last.rect.x + last.rect.w];
        }
        figure
    }

    /// `rows` as they are laid out: with room between a heading and its text, and sometimes a little over each other.
    fn new(mut rows: Vec<Rect>) -> Self {
        rows.retain(|row| row.w > 0.0 && row.h > 0.0);
        for at in 1..rows.len() {
            let (above, below) = (rows[at - 1], rows[at]);
            let end = below.y + below.h;
            let edge = ((above.y + above.h + below.y) / 2.0).clamp(above.y.min(end), end);
            rows[at - 1].h = edge - above.y;
            (rows[at].y, rows[at].h) = (edge, end - edge);
        }
        let round = if rows.len() > 1 { ROUND } else { ROUND_WORD };
        Self { rows, round, ..Self::default() }
    }

    /// It goes on above what is on the screen.
    pub fn comes_from_above(&mut self) {
        if let Some(first) = self.rows.first_mut() {
            (first.y, first.h) = (first.y - ROUND * 2.0, first.h + ROUND * 2.0);
        }
    }

    /// It goes on below.
    pub fn goes_on(&mut self) {
        if let Some(last) = self.rows.last_mut() {
            last.h += ROUND * 2.0;
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.rows.iter().any(|row| row.contains(x, y))
    }

    pub fn rows(&self) -> &[Rect] {
        &self.rows
    }

    /// The paths to fill. `origin`: where the column of text begins in the window; `scale`: dots of the screen in a point.
    pub fn paths(&self, origin: Point<Pixels>, scale: f32) -> Vec<Path> {
        let rows = self.on_dots(origin, scale);
        let count = parts(&rows).count();
        let parts = parts(&rows).enumerate();
        parts
            .filter_map(|(at, part)| outline(part, self.round, self.held && at == 0, self.held && at + 1 == count))
            .collect()
    }

    /// The rows in the window, with all edges on whole dots of the screen: between two of them they would be blurred.
    fn on_dots(&self, origin: Point<Pixels>, scale: f32) -> Vec<Row> {
        let dot = |v: f32| (v * scale).round() / scale;
        let (left, top) = (f32::from(origin.x), f32::from(origin.y));
        self.rows
            .iter()
            .map(|r| Row {
                left: dot(left + r.x),
                right: dot(left + r.x + r.w),
                top: dot(top + r.y),
                bottom: dot(top + r.y + r.h),
            })
            .filter(|r| r.right > r.left && r.bottom > r.top)
            .collect()
    }
}

/// The rows that hang together.
fn parts(rows: &[Row]) -> impl Iterator<Item = &[Row]> {
    rows.chunk_by(|a, b| a.right.min(b.right) - a.left.max(b.left) >= SHARED)
}

#[derive(Clone, Copy)]
struct Row {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Row {
    fn high(&self) -> f32 {
        self.bottom - self.top
    }

    fn round(&self, round: f32) -> f32 {
        round.min((self.right - self.left) / 2.0).min(self.high() / 2.0)
    }
}

/// Around all rows, with the clock. `begins`, `ends`: there stands a handle, and the corner is one.
fn outline(rows: &[Row], round: f32, begins: bool, ends: bool) -> Option<Path> {
    let (first, last) = (rows.first()?, rows.last()?);
    let one = rows.len() == 1;
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut path = PathBuilder::fill();
    let mut corner = |path: &mut PathBuilder, from: (f32, f32), tip: (f32, f32), to: (f32, f32)| {
        path.line_to(at(from.0, from.1));
        path.curve_to(at(to.0, to.1), at(tip.0, tip.1));
    };
    let corner_of = |row: &Row, sharp: bool| if sharp { 0.0 } else { row.round(round) };

    path.move_to(at((first.left + first.right) / 2.0, first.top));
    let r = corner_of(first, ends && one);
    corner(&mut path, (first.right - r, first.top), (first.right, first.top), (first.right, first.top + r));
    for pair in rows.windows(2) {
        step(
            &mut path,
            &mut corner,
            round,
            (pair[0].right, pair[1].right),
            pair[0].bottom,
            [pair[0].high(), pair[1].high()],
        );
    }
    let r = corner_of(last, ends);
    corner(&mut path, (last.right, last.bottom - r), (last.right, last.bottom), (last.right - r, last.bottom));
    let r = corner_of(last, begins && one);
    corner(&mut path, (last.left + r, last.bottom), (last.left, last.bottom), (last.left, last.bottom - r));
    for pair in rows.windows(2).rev() {
        step(
            &mut path,
            &mut corner,
            round,
            (pair[1].left, pair[0].left),
            pair[0].bottom,
            [-pair[1].high(), -pair[0].high()],
        );
    }
    let r = corner_of(first, begins);
    corner(&mut path, (first.left, first.top + r), (first.left, first.top), (first.left + r, first.top));
    path.close();
    path.build().ok()
}

/// From one row to the next along a side, at the height `edge`. The heights of the two are negative on the way up.
fn step(
    path: &mut PathBuilder,
    corner: &mut impl FnMut(&mut PathBuilder, (f32, f32), (f32, f32), (f32, f32)),
    round: f32,
    (from, to): (f32, f32),
    edge: f32,
    high: [f32; 2],
) {
    let far = to - from;
    if far == 0.0 {
        return;
    }
    let r = round.min(far.abs() / 2.0).min(high[0].abs() / 2.0).min(high[1].abs() / 2.0);
    let (across, down) = (r * far.signum(), r * high[0].signum());
    corner(path, (from, edge - down), (from, edge), (from + across, edge));
    corner(path, (to - across, edge), (to, edge), (to, edge + down));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn rows_have_no_gap_between_them_and_do_not_lie_over_each_other() {
        // A heading, an empty line that is lower than the caret in it, a text, nothing, and an entry of a list further down.
        let laid = vec![
            row(0.0, 0.0, 90.0, 46.0),
            row(0.0, 50.0, 7.0, 30.0),
            row(0.0, 75.0, 200.0, 30.0),
            row(0.0, 90.0, 0.0, 30.0),
            row(28.0, 110.0, 80.0, 30.0),
        ];
        let figure = Figure::new(laid);
        let rows = figure.rows();
        assert_eq!(rows.len(), 4);
        for pair in rows.windows(2) {
            assert_eq!(pair[0].y + pair[0].h, pair[1].y, "{pair:?}");
            assert!(pair[0].h > 0.0 && pair[1].h > 0.0);
        }
        assert_eq!((rows[0].y, rows[3].y + rows[3].h), (0.0, 140.0), "at the ends nothing is added");
        assert!(figure.contains(3.0, 48.0) && !figure.contains(30.0, 60.0));
    }

    fn line(rows: &[Rect]) -> Vec<Part> {
        let part = |at: usize| Part {
            rect: rows[at],
            whole: rows[at],
            is_foot: at + 1 == rows.len(),
            line: Edges::of(rows),
            above: None,
            below: None,
        };
        (0..rows.len()).map(part).collect()
    }

    /// Where the rows begin and end.
    fn sides(parts: &[Part], ends: bool) -> Vec<(f32, f32)> {
        Figure::over(parts, 0.0, ends).rows().iter().map(|r| (r.x, r.x + r.w)).collect()
    }

    #[test]
    fn a_word_has_air_and_whole_rows_have_a_straight_side() {
        let whole = row(0.0, 0.0, 300.0, 25.0);
        let word = |x: f32, w: f32| vec![Part { rect: row(x, 0.0, w, 25.0), ..line(&[whole]).remove(0) }];
        assert_eq!(sides(&word(40.0, 50.0), true), [(38.0, 92.0)]);
        assert_eq!(sides(&word(0.0, 50.0), true), [(-2.0, 52.0)], "the first word of its line");
        assert_eq!(sides(&word(0.0, 300.0), true), [(-8.0, 302.0)], "all of it");
        // From the middle of a paragraph to the middle of its last row.
        let rows = [row(0.0, 0.0, 480.0, 25.0), row(0.0, 25.0, 500.0, 25.0), row(0.0, 50.0, 200.0, 25.0)];
        let mut parts = line(&rows);
        parts[0].rect = row(120.0, 0.0, 360.0, 25.0);
        parts[2].rect = row(0.0, 50.0, 90.0, 25.0);
        assert_eq!(sides(&parts, true), [(118.0, 502.0), (-8.0, 502.0), (-8.0, 92.0)]);
        assert_eq!(
            Figure::over(&parts, 0.0, true).letters,
            [120.0, 90.0],
            "the hand holds the letters and not the air"
        );
    }

    #[test]
    fn a_row_is_as_long_as_its_neighbours_say() {
        let of = |y: f32, w: f32| line(&[row(0.0, y, w, 25.0)]).remove(0);
        let edges = |w: f32| Edges::of(&[row(0.0, 0.0, w, 25.0)]);
        assert_eq!(edges(TAIL), None, "an empty line has no letters");
        let parts = [
            Part { below: edges(430.0), ..of(0.0, 400.0) },
            Part { above: edges(400.0), below: edges(430.0), ..of(25.0, TAIL) },
            Part { above: edges(400.0), below: edges(200.0), ..of(50.0, 430.0) },
            Part { above: edges(430.0), below: edges(200.0), ..of(75.0, TAIL) },
            Part { above: edges(430.0), ..of(100.0, 200.0) },
        ];
        let rights: Vec<f32> = sides(&parts, true).iter().map(|side| side.1).collect();
        assert_eq!(rights, [432.0, 432.0, 432.0, 202.0, 202.0]);
    }

    #[test]
    fn rows_that_share_nothing_are_two_figures() {
        let origin = point(px(10.3), px(20.7));
        let paths = |rows: Vec<Rect>| Figure::new(rows).paths(origin, 1.25).len();
        let (text, end) = (row(0.0, 0.0, 80.0, 30.0), row(23.0, 30.0, 7.0, 30.0));
        assert_eq!(paths(vec![text, end]), 1);
        assert_eq!(paths(vec![row(0.0, 0.0, 7.0, 30.0), end]), 2);
        assert_eq!(paths(Vec::new()), 0);
        for row in Figure::new(vec![text, end]).on_dots(origin, 1.25) {
            for dots in [row.left, row.right, row.top, row.bottom].map(|v| v * 1.25) {
                assert!((dots - dots.round()).abs() < 0.01, "{dots}");
            }
        }
    }
}

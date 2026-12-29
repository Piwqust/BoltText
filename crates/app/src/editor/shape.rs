//! What is selected, as one figure over all its rows. Its colour lets through what lies under it, so nothing may be painted
//! twice, and rows that belong together have no gap between them.

use gpui_kit::{Path, PathBuilder, Pixels, Point, point, px};

use super::layout::Rect;

/// How round the corners are.
const ROUND: f32 = 4.0;
/// Two rows share at least so much of their width, or they are two figures.
const SHARED: f32 = 1.0;

/// One selection: its rows from the top to the bottom.
#[derive(Default)]
pub(super) struct Figure {
    rows: Vec<Rect>,
    /// A handle stands at its beginning and at its end: there it has a corner.
    pub held: bool,
}

impl Figure {
    /// `rows` as they are laid out: with room between a heading and its text, and sometimes a little over each other.
    pub fn new(mut rows: Vec<Rect>) -> Self {
        rows.retain(|row| row.w > 0.0 && row.h > 0.0);
        for at in 1..rows.len() {
            let (above, below) = (rows[at - 1], rows[at]);
            let end = below.y + below.h;
            let edge = ((above.y + above.h + below.y) / 2.0).clamp(above.y.min(end), end);
            rows[at - 1].h = edge - above.y;
            (rows[at].y, rows[at].h) = (edge, end - edge);
        }
        Self { rows, held: false }
    }

    /// It goes on above what is on the screen.
    pub fn comes_from_above(&mut self) {
        if let Some(first) = self.rows.first_mut() {
            (first.y, first.h) = (first.y - ROUND * 2.0, first.h + ROUND * 2.0);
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
        parts.filter_map(|(at, part)| outline(part, self.held && at == 0, self.held && at + 1 == count)).collect()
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

    fn round(&self) -> f32 {
        ROUND.min((self.right - self.left) / 2.0).min(self.high() / 2.0)
    }
}

/// Around all rows, with the clock. `begins`, `ends`: there stands a handle, and the corner is one.
fn outline(rows: &[Row], begins: bool, ends: bool) -> Option<Path> {
    let (first, last) = (rows.first()?, rows.last()?);
    let one = rows.len() == 1;
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut path = PathBuilder::fill();
    let mut corner = |path: &mut PathBuilder, from: (f32, f32), tip: (f32, f32), to: (f32, f32)| {
        path.line_to(at(from.0, from.1));
        path.curve_to(at(to.0, to.1), at(tip.0, tip.1));
    };
    let round = |row: &Row, sharp: bool| if sharp { 0.0 } else { row.round() };

    path.move_to(at((first.left + first.right) / 2.0, first.top));
    let r = round(first, ends && one);
    corner(&mut path, (first.right - r, first.top), (first.right, first.top), (first.right, first.top + r));
    for pair in rows.windows(2) {
        step(&mut path, &mut corner, (pair[0].right, pair[1].right), pair[0].bottom, [pair[0].high(), pair[1].high()]);
    }
    let r = round(last, ends);
    corner(&mut path, (last.right, last.bottom - r), (last.right, last.bottom), (last.right - r, last.bottom));
    let r = round(last, begins && one);
    corner(&mut path, (last.left + r, last.bottom), (last.left, last.bottom), (last.left, last.bottom - r));
    for pair in rows.windows(2).rev() {
        step(&mut path, &mut corner, (pair[1].left, pair[0].left), pair[0].bottom, [-pair[1].high(), -pair[0].high()]);
    }
    let r = round(first, begins);
    corner(&mut path, (first.left, first.top + r), (first.left, first.top), (first.left + r, first.top));
    path.close();
    path.build().ok()
}

/// From one row to the next along a side, at the height `edge`. The heights of the two are negative on the way up.
fn step(
    path: &mut PathBuilder,
    corner: &mut impl FnMut(&mut PathBuilder, (f32, f32), (f32, f32), (f32, f32)),
    (from, to): (f32, f32),
    edge: f32,
    high: [f32; 2],
) {
    let far = to - from;
    if far == 0.0 {
        return;
    }
    let r = ROUND.min(far.abs() / 2.0).min(high[0].abs() / 2.0).min(high[1].abs() / 2.0);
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

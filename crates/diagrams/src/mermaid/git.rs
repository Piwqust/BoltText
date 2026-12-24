//! Git graphs: a line for every branch, as far from the next one as their names, tags and texts need. The crate keeps all
//! of them 50 apart, cuts long names of branches at the edge and lays them over each other.

use std::collections::HashMap;

use mermaid_svg::ast::{CommitKind, GitDirection, GitEvent, GitGraphDiagram};

use super::board;
use crate::{
    Drawing, Mistake,
    paint::{Rgb, on},
    svg::{Canvas, Shape, Tools, Type, num},
    text::lines,
};

const PAD: f32 = 16.0;
const DOT: f32 = 7.0;
const LINE: f32 = 15.0;
const NAME: f32 = 12.0;
const TEXT: f32 = 11.0;

struct Commit {
    /// Nobody gave it a name if there is none; the crate's made-up ones say nothing.
    text: Vec<String>,
    tags: Vec<Vec<String>>,
    kind: CommitKind,
    /// Its place in time.
    at: usize,
    lane: usize,
    parents: Vec<usize>,
}

#[derive(Default)]
struct Reader {
    names: Vec<String>,
    orders: Vec<Option<usize>>,
    lanes: HashMap<String, usize>,
    /// The last commit of each branch.
    heads: Vec<Option<usize>>,
    ids: HashMap<String, usize>,
    commits: Vec<Commit>,
    now: usize,
}

impl Reader {
    fn lane(&mut self, name: &str) -> usize {
        if let Some(&lane) = self.lanes.get(name) {
            return lane;
        }
        let lane = self.names.len();
        self.lanes.insert(name.to_string(), lane);
        self.names.push(name.to_string());
        self.orders.push(None);
        self.heads.push(None);
        lane
    }

    fn commit(&mut self, id: Option<&str>, tags: &[String], kind: CommitKind, from: Option<usize>, tools: &Tools) {
        let wrap = |text: &str, most| tools.face.wrap(&lines(text).join(" "), TEXT, false, most);
        let parents = self.heads[self.now].into_iter().chain(from).collect();
        let tags = tags.iter().filter(|tag| !tag.trim().is_empty()).map(|tag| wrap(tag, 200.0)).collect();
        let text = id.filter(|id| !id.trim().is_empty()).map(|id| wrap(id, 130.0)).unwrap_or_default();
        let at = self.commits.len();
        self.commits.push(Commit { text, tags, kind, at, lane: self.now, parents });
        self.heads[self.now] = Some(at);
        if let Some(id) = id {
            self.ids.insert(id.to_string(), at);
        }
    }
}

fn read(chart: &GitGraphDiagram, tools: &Tools) -> Reader {
    let mut reader = Reader::default();
    reader.lane(&chart.config.main_branch_name);
    reader.orders[0] = chart.config.main_branch_order;
    for event in &chart.events {
        match event {
            GitEvent::Commit { id, tags, kind } => reader.commit(id.as_deref(), tags, *kind, None, tools),
            GitEvent::Branch { name, order } => {
                let head = reader.heads[reader.now];
                reader.now = reader.lane(name);
                reader.heads[reader.now] = head.or(reader.heads[reader.now]);
                reader.orders[reader.now] = order.or(reader.orders[reader.now]);
            }
            GitEvent::Checkout { name } => reader.now = reader.lane(name),
            GitEvent::Merge { from, id, tags, kind } => {
                let from = reader.lanes.get(from).and_then(|&lane| reader.heads[lane]);
                reader.commit(id.as_deref(), tags, *kind, from, tools);
            }
            GitEvent::CherryPick { commit_id, tag, .. } => {
                let from = reader.ids.get(commit_id).copied();
                let tag = tag.clone().unwrap_or_else(|| format!("cherry-pick: {commit_id}"));
                reader.commit(None, &[tag], CommitKind::CherryPick, from, tools);
            }
            _ => {}
        }
    }
    if chart.config.parallel_commits {
        // Right after the last of its parents.
        for at in 0..reader.commits.len() {
            let after = reader.commits[at].parents.iter().map(|&parent| reader.commits[parent].at + 1).max();
            reader.commits[at].at = after.unwrap_or(0);
        }
    }
    let mut order: Vec<usize> = (0..reader.names.len()).collect();
    order.sort_by_key(|&lane| (reader.orders[lane].unwrap_or(lane), lane));
    let mut places = vec![0; order.len()];
    for (place, &lane) in order.iter().enumerate() {
        places[lane] = place;
    }
    for commit in &mut reader.commits {
        commit.lane = places[commit.lane];
    }
    reader.names = order.into_iter().map(|lane| std::mem::take(&mut reader.names[lane])).collect();
    reader
}

/// How far the things at one place reach to both sides of it.
#[derive(Clone, Copy)]
struct Reach(f32, f32);

impl Reach {
    fn take(&mut self, before: f32, after: f32) {
        *self = Self(self.0.max(before), self.1.max(after));
    }
}

/// Places so far apart that nothing touches, the first one at the end of its own reach.
fn places(all: &[Reach], start: f32, least: f32) -> Vec<f32> {
    let mut at = start + all.first().map_or(0.0, |reach| reach.0);
    let next = all.iter().skip(1).map(|reach| reach.0).chain([0.0]);
    let step = all.iter().zip(next).map(|(reach, next)| (reach.1 + next + 10.0).max(least));
    step.map(|step| {
        at += step;
        at - step
    })
    .collect()
}

pub fn draw(chart: &GitGraphDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    let (paint, face) = (&tools.paint, &tools.face);
    let reader = read(chart, tools);
    let flat = !matches!(chart.direction, GitDirection::TopDown | GitDirection::BottomTop);
    let up = matches!(chart.direction, GitDirection::BottomTop);
    let named = chart.config.show_branches;
    let last = reader.commits.iter().map(|commit| commit.at).max().ok_or_else(Mistake::empty)?;

    let names: Vec<(Vec<String>, f32, f32)> = reader
        .names
        .iter()
        .map(|name| {
            let lines = face.wrap(&lines(name).join(" "), NAME, true, 240.0);
            let (wide, high) = (face.widest(&lines, NAME, true) + 20.0, lines.len() as f32 * LINE + 7.0);
            (lines, wide, high)
        })
        .collect();

    // Across the page and down it: time and branches, or the other way round.
    let time = |commit: &Commit| if up { last - commit.at } else { commit.at };
    let cell = |commit: &Commit| if flat { (time(commit), commit.lane) } else { (commit.lane, time(commit)) };
    let (columns, rows) = if flat { (last + 1, names.len()) } else { (names.len(), last + 1) };
    let mut across = vec![Reach(DOT + 2.0, DOT + 2.0); columns];
    let mut down = across.first().map(|reach| vec![*reach; rows]).unwrap_or_default();
    for commit in &reader.commits {
        let (column, row) = cell(commit);
        let tags = commit.tags.iter().map(|tag| face.widest(tag, TEXT, false) + 14.0 - DOT).fold(0.0, f32::max);
        let text = if chart.config.show_commit_label { &commit.text[..] } else { &[] };
        let wide = if text.is_empty() { 0.0 } else { face.widest(text, TEXT, false) + 9.0 };
        across[column].take(0.0, wide.max(tags));
        let above: f32 = commit.tags.iter().map(|tag| tag.len() as f32 * LINE + 7.0).sum();
        down[row].take(above + DOT + 4.0, if text.is_empty() { 0.0 } else { text.len() as f32 * LINE + 11.0 });
    }
    if named {
        for (at, (_, wide, high)) in names.iter().enumerate() {
            if flat { down[at].take(high / 2.0, high / 2.0) } else { across[at].take(wide / 2.0, wide / 2.0) }
        }
    }
    let widest = names.iter().map(|name| name.1).fold(0.0, f32::max);
    let highest = names.iter().map(|name| name.2).fold(0.0, f32::max);

    let left = if flat && named { PAD + widest + 14.0 } else { PAD };
    let xs = places(&across, left, 40.0);
    let right = xs.iter().zip(&across).map(|(x, reach)| x + reach.1).fold(0.0, f32::max);
    let right = if flat && named { right.max(xs[last] + 34.0) } else { right };
    let mut width = right + PAD;
    let mut canvas = Canvas::default();
    let top = board::title(&mut canvas, chart.title.as_deref(), &mut width, tools);
    let shift = (width - right - PAD) / 2.0;
    let xs: Vec<f32> = xs.into_iter().map(|x| x + shift).collect();
    let ys = places(&down, top + if flat || !named || up { 0.0 } else { highest + 10.0 }, 40.0);
    let mut bottom = ys.iter().zip(&down).map(|(y, reach)| y + reach.1).fold(0.0, f32::max);
    let place = |commit: &Commit| {
        let (column, row) = cell(commit);
        (xs[column], ys[row])
    };

    if named {
        let foot = bottom + 10.0;
        for (at, (lines, wide, high)) in names.iter().enumerate() {
            let thin = Shape::line(paint.edge).dash(true);
            let (x, y) = if flat {
                canvas.line(shift + left - 14.0, ys[at], shift + right, ys[at], thin);
                (shift + left - 14.0 - wide / 2.0, ys[at])
            } else {
                let y = if up { foot + highest / 2.0 } else { top + highest / 2.0 };
                canvas.line(xs[at], y, xs[at], if up { ys[0] - DOT } else { bottom }, thin);
                (xs[at], y)
            };
            let ground = paint.hue(at);
            canvas.rect(x - wide / 2.0, y - high / 2.0, *wide, *high, 11.0, Shape::fill(ground));
            canvas.block(x, y, lines, Type::new(NAME, on(ground)).middle().bold());
        }
        if up {
            bottom = foot + highest;
        }
    }
    for commit in &reader.commits {
        let to = place(commit);
        for (n, parent) in commit.parents.iter().map(|&parent| &reader.commits[parent]).enumerate() {
            let from = place(parent);
            // A new branch leaves its parent at once, a merged one stays on its own line to the end.
            let merged = n > 0;
            let colour = paint.hue(if merged { parent.lane } else { commit.lane });
            if merged && commit.kind == CommitKind::CherryPick {
                let line = Shape::line(paint.wire).width(1.2).dash(true);
                canvas.path(&bend(from, to, flat), line);
            } else {
                canvas.path(&bend(from, to, flat != merged), Shape::line(colour).width(2.5));
            }
        }
    }
    for commit in &reader.commits {
        let (x, y) = place(commit);
        dot(&mut canvas, (x, y), commit.kind, paint.hue(commit.lane), paint.paper);
        if chart.config.show_commit_label {
            for (at, line) in commit.text.iter().enumerate() {
                canvas.text(x + 9.0, y + 20.0 + at as f32 * LINE, line, Type::new(TEXT, paint.soft));
            }
        }
        let mut low = y - DOT - 4.0;
        for tag in &commit.tags {
            let (wide, high) = (face.widest(tag, TEXT, false) + 14.0, tag.len() as f32 * LINE + 3.0);
            canvas.rect(x - DOT, low - high, wide, high, 3.0, Shape::fill(paint.note).stroke(paint.note_edge));
            canvas.block(x - DOT + 7.0, low - high / 2.0, tag, Type::new(TEXT, paint.ink));
            low -= high + 4.0;
        }
    }
    Ok(canvas.finish(width, bottom + PAD, &tools.style))
}

/// A line with one round corner, or a straight one. With `down` it goes up or down first.
fn bend((x1, y1): (f32, f32), (x2, y2): (f32, f32), down: bool) -> String {
    let (x, y) = if down { (x1, y2) } else { (x2, y1) };
    let round = 9f32.min((x2 - x1).abs()).min((y2 - y1).abs());
    if round < 0.5 {
        return format!("M{} {}L{} {}", num(x1), num(y1), num(x2), num(y2));
    }
    let to = |x2: f32, y2: f32| (x + (x2 - x).clamp(-round, round), y + (y2 - y).clamp(-round, round));
    let (a, b) = (to(x1, y1), to(x2, y2));
    let points = [x1, y1, a.0, a.1, x, y, b.0, b.1, x2, y2].map(num);
    let [x1, y1, ax, ay, x, y, bx, by, x2, y2] = points;
    format!("M{x1} {y1}L{ax} {ay}Q{x} {y} {bx} {by}L{x2} {y2}")
}

fn dot(canvas: &mut Canvas, (x, y): (f32, f32), kind: CommitKind, colour: Rgb, paper: Rgb) {
    let full = Shape::fill(colour).stroke(paper).width(1.5);
    match kind {
        CommitKind::Highlight => {
            canvas.rect(x - DOT, y - DOT, 2.0 * DOT, 2.0 * DOT, 2.0, full);
            canvas.rect(x - 3.0, y - 3.0, 6.0, 6.0, 1.0, Shape::fill(paper));
        }
        CommitKind::Merge | CommitKind::CherryPick => {
            canvas.circle(x, y, DOT - 1.0, Shape::fill(paper).stroke(colour).width(2.5));
        }
        _ => canvas.circle(x, y, DOT, full),
    }
    if kind == CommitKind::Reverse {
        let cross = format!(
            "M{l} {t}L{r} {b}M{r} {t}L{l} {b}",
            l = num(x - 3.0),
            r = num(x + 3.0),
            t = num(y - 3.0),
            b = num(y + 3.0)
        );
        canvas.path(&cross, Shape::line(paper).width(1.8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, tests::light};

    #[test]
    fn nothing_touches() {
        let all = places(&[Reach(9.0, 60.0), Reach(9.0, 9.0), Reach(9.0, 9.0)], 5.0, 40.0);
        assert_eq!(all, [14.0, 93.0, 133.0]);
    }

    #[test]
    fn long_names_stay_inside() {
        for way in ["LR", "TB", "BT"] {
            let source = format!(
                "gitGraph {way}:\n commit tag: \"v1.0\" tag: \"v1.0-rc\"\n branch feature/user-authentication\n commit id: \"x\"\n \
                 branch bugfix/очень-длинное-имя-ветки-которое-не-влезает-в-одну-строку\n commit\n checkout main\n \
                 merge feature/user-authentication\n cherry-pick id: \"x\""
            );
            let svg = crate::draw(Kind::Mermaid, &source, &light()).unwrap().svg;
            for text in [">feature/user-authentication<", ">main<", ">v1.0-rc<", ">x<", ">cherry-pick: x<"] {
                assert!(svg.contains(text), "{way}: {text} in {svg}");
            }
        }
    }
}

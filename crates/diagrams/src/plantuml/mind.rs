//! Mind maps: `* root`, `** branch`, or with `+` and `-`, or with spaces before one star.

use mermaid_svg::ast::{Diagram, MindmapDiagram, MindmapNode, MindmapShape};

use super::{Page, plain, trim_marks};
use crate::{Drawing, Mistake, Style, mermaid};

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let mut nodes: Vec<(usize, String)> = Vec::new();
    let mut lines = page.lines.iter();
    while let Some(line) = lines.next() {
        let text = line.text.as_str();
        let mark = text.chars().next().filter(|letter| matches!(letter, '*' | '+' | '-' | '#'));
        let Some(mark) = mark else {
            if matches!(text, "left side" | "right side") {
                continue;
            }
            return Err(Mistake::at(line.at, "expected a line that begins with *", "строка должна начинаться со *"));
        };
        let deep = text.chars().take_while(|letter| *letter == mark).count();
        let rest = text[deep..].trim_start();
        // `_` takes the box away, `[#Orange]` colours it.
        let rest = rest.strip_prefix("[#").and_then(|rest| rest.split_once(']')).map_or(rest, |part| part.1);
        let rest = rest.trim_start_matches('_').trim_start();
        let text = if let Some(first) = rest.strip_prefix(':') {
            // More lines, up to a semicolon.
            let mut all = vec![first.to_string()];
            while !all.last().is_some_and(|line| line.ends_with(';')) {
                let Some(line) = lines.next() else { break };
                all.push(line.text.clone());
            }
            all.join("\n").trim_end_matches(';').to_string()
        } else {
            trim_marks(rest).0
        };
        nodes.push((deep.min(60), plain(&text)));
    }
    let Some(least) = nodes.iter().map(|node| node.0).min() else { return Err(Mistake::empty()) };
    // The way down to the node that was added last.
    let mut open: Vec<MindmapNode> = Vec::new();
    let node = |text: String, shape| MindmapNode { text, shape, icon: None, classes: Vec::new(), children: Vec::new() };
    let close = |open: &mut Vec<MindmapNode>, to: usize| {
        while open.len() > to.max(1) {
            if let (Some(child), Some(parent)) = (open.pop(), open.last_mut()) {
                parent.children.push(child);
            }
        }
    };
    for (deep, text) in nodes {
        let level = deep - least;
        if open.is_empty() {
            open.push(node(text, MindmapShape::Rounded));
            continue;
        }
        close(&mut open, level.max(1));
        open.push(node(text, MindmapShape::Default));
    }
    close(&mut open, 1);
    let chart = MindmapDiagram { root: open.pop(), ..MindmapDiagram::default() };
    mermaid::graph(Diagram::Mindmap(chart), Some(&page.title), style)
}

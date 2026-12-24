//! The crate takes every letter for equally wide, and that is too little for Russian. Here long labels are broken, and
//! those that are wider than it would think get letters nobody sees at their ends, until the box is as wide as it must
//! be. The invisible ones are taken out of the finished drawing.

use std::collections::HashMap;

use mermaid_svg::ast::{
    BlockItem, ClickAction, Diagram, GanttDiagram, GitEvent, MindmapNode, Style, TaskEnd, TaskStart,
};

use super::{recolour::sure, uml};
use crate::{
    paint::{on, read},
    svg::Tools,
    text::{Face, lines},
};

/// A letter without width.
pub const ROOM: char = '\u{200B}';

/// What the crate takes a letter for, at the base size: in boxes and on lines.
const BOX: f32 = 7.5;
const LINE: f32 = 7.0;

const ROOT: &str = "folio-root";

struct Fit<'a> {
    face: &'a Face,
}

impl Fit<'_> {
    /// Breaks a label into lines not wider than `most` and makes room for them.
    fn label(&self, label: &mut String, letter: f32, most: f32) {
        if label.starts_with(uml::is_plate) {
            return;
        }
        // Markdown between backticks and tags that set the text bold are drawn by the crate.
        let marked = label.contains('`') || ["<b>", "<i>", "<strong>", "<em>"].iter().any(|tag| label.contains(tag));
        if marked {
            let room = self.room(&lines(label).join(" "), letter, true);
            let room: String = std::iter::repeat_n(ROOM, room.min(40)).collect();
            // Markdown ends with its backtick.
            let end = label.trim_end();
            let end = if end.ends_with('`') { end.len() - 1 } else { end.len() };
            label.insert_str(end, &room);
            return;
        }
        let broken = self.face.wrap(label, 14.0, false, most);
        let padded: Vec<String> = broken.iter().map(|line| self.padded(line, letter, false)).collect();
        *label = padded.join("<br/>");
    }

    /// The box of a state is one line high, with room for two, and as wide as all its letters together.
    fn state(&self, label: &mut String) {
        let mut all = lines(label).into_iter();
        let first = all.next().unwrap_or_default();
        let rest = all.collect::<Vec<_>>().join(" ");
        *label = if rest.trim().is_empty() {
            self.padded(&first, BOX, false)
        } else {
            format!("{}\n{}", self.padded(&first, BOX, false), self.padded(&rest, BOX, false))
        };
    }

    /// One line that has to stay one.
    fn line(&self, text: &mut String, letter: f32, bold: bool) {
        *text = self.padded(text, letter, bold);
    }

    fn padded(&self, text: &str, letter: f32, bold: bool) -> String {
        let room = self.room(text, letter, bold);
        let side = |count: usize| std::iter::repeat_n(ROOM, count).collect::<String>();
        format!("{}{text}{}", side(room / 2), side(room - room / 2))
    }

    fn room(&self, text: &str, letter: f32, bold: bool) -> usize {
        let wide = self.face.width(text, 14.0, bold);
        let taken = text.chars().count() as f32 * letter;
        ((wide - taken) / letter).ceil().max(0.0) as usize
    }
}

pub fn fit(diagram: &mut Diagram, tools: &Tools) {
    let fit = Fit { face: &tools.face };
    match diagram {
        Diagram::Flowchart(chart) => {
            for node in &mut chart.nodes {
                fit.label(&mut node.text, BOX, 230.0);
                style(&mut node.style);
                forget(&mut node.click);
            }
            for edge in &mut chart.edges {
                if let Some(label) = &mut edge.label {
                    fit.label(label, LINE, 200.0);
                }
                edge.animate = false;
            }
            for group in &mut chart.subgraphs {
                fit.line(&mut group.label, BOX, false);
                style(&mut group.style);
            }
            styles(&mut chart.class_defs);
            chart.edge_styles.values_mut().for_each(style);
            style(&mut chart.link_style_default);
        }
        Diagram::State(chart) => {
            for state in &mut chart.states {
                fit.state(&mut state.label);
                style(&mut state.style);
                forget(&mut state.click);
            }
            for step in &mut chart.transitions {
                if let Some(label) = &mut step.label {
                    fit.label(label, LINE, 200.0);
                }
            }
            for note in &mut chart.notes {
                fit.line(&mut note.text, LINE, false);
            }
            styles(&mut chart.class_defs);
        }
        Diagram::Er(chart) => {
            for entity in &mut chart.entities {
                fit.line(&mut entity.label, BOX, true);
                for row in &mut entity.attributes {
                    fit.line(&mut row.type_, BOX, false);
                    fit.line(&mut row.name, BOX, false);
                    row.comment.iter_mut().for_each(|comment| fit.line(comment, BOX, false));
                }
                style(&mut entity.style);
            }
            for link in &mut chart.relations {
                fit.line(&mut link.label, LINE, false);
            }
            styles(&mut chart.class_defs);
        }
        Diagram::Mindmap(chart) => {
            if let Some(root) = &mut chart.root {
                branch(root, &fit);
                // The root stands on a full colour, which the crate cannot tell.
                root.classes.push(ROOT.into());
                let ground = tools.paint.hue(0);
                let style = vec![("fill".into(), sure(ground)), ("color".into(), sure(on(ground)))];
                chart.class_defs.insert(ROOT.into(), style);
            }
            styles(&mut chart.class_defs);
        }
        Diagram::Gantt(chart) => {
            calm(chart);
            for section in &mut chart.sections {
                fit.line(&mut section.name, BOX, false);
                for task in &mut section.tasks {
                    fit.line(&mut task.name, BOX, false);
                    forget(&mut task.click);
                }
            }
        }
        Diagram::GitGraph(chart) => {
            // A branch is known by its name, so all its names have to change in the same way.
            let name = |name: &mut String| fit.line(name, LINE, true);
            name(&mut chart.config.main_branch_name);
            for event in &mut chart.events {
                match event {
                    GitEvent::Branch { name: branch, .. } => name(branch),
                    GitEvent::Checkout { name: branch } => name(branch),
                    GitEvent::Merge { from, .. } => name(from),
                    _ => {}
                }
            }
        }
        Diagram::Block(chart) => {
            blocks(&mut chart.items, &fit);
            styles(&mut chart.class_defs);
        }
        Diagram::Architecture(chart) => {
            for edge in &mut chart.edges {
                if let Some(label) = &mut edge.label {
                    fit.line(label, LINE, false);
                }
            }
        }
        Diagram::Radar(chart) => {
            if let Some(title) = &mut chart.title {
                *title = title.trim_matches('"').to_string();
            }
            let wide = chart.axes.iter().map(|axis| tools.face.width(&axis.label, 14.0, false)).fold(40.0, f32::max);
            for margin in [&mut chart.margin_left, &mut chart.margin_right] {
                margin.get_or_insert(wide as f64 + 12.0);
            }
        }
        Diagram::Treemap(chart) => styles(&mut chart.class_defs),
        _ => {}
    }
}

/// The crate goes through a plan day by day, and a year half typed makes that thousands of years; a week without a working
/// day never ends.
fn calm(chart: &mut GanttDiagram) {
    let full = chart.date_format.as_deref().is_none_or(|format| format.contains("YYYY"));
    let far = |date: &str| {
        let numbers = date.split(|letter: char| !letter.is_ascii_digit()).filter(|part| !part.is_empty());
        let most = numbers.map(|part| part.parse().unwrap_or(u64::MAX)).max().unwrap_or(0);
        most > 2500 || full && most < 1500
    };
    for task in chart.sections.iter_mut().flat_map(|section| &mut section.tasks) {
        if matches!(&task.start, TaskStart::Date(date) if far(date)) {
            task.start = TaskStart::AfterPrevious;
        }
        match &mut task.end {
            TaskEnd::Date(date) if far(date) => task.end = TaskEnd::Duration(1.0),
            TaskEnd::Duration(days) => *days = if days.is_finite() { days.clamp(0.0, 3660.0) } else { 1.0 },
            _ => {}
        }
    }
    // The labels under the axis are wider than it thinks.
    if chart.axis_format.is_some() || full {
        let format = chart.axis_format.get_or_insert("%Y-%m-%d".into());
        let room = format.matches('%').count();
        format.extend(std::iter::repeat_n(ROOM, room));
    }
    // More marks than anybody could read.
    if chart.tick_interval.as_ref().is_some_and(|text| text.trim().starts_with('0')) {
        chart.tick_interval = None;
    }
    let days = [("mon", 1), ("tue", 2), ("wed", 4), ("thu", 8), ("fri", 16), ("sat", 32), ("sun", 64)];
    let mut off = 0;
    for word in chart.excludes.iter().flat_map(|line| line.split([',', ' '])).map(str::to_lowercase) {
        off |= days.iter().find(|(day, _)| word.starts_with(day)).map_or(0, |day| day.1);
        off |= if !word.starts_with("weekend") {
            0
        } else if chart.weekend.as_deref() == Some("friday") {
            48
        } else {
            96
        };
    }
    if off == 127 {
        chart.excludes.clear();
    }
}

fn branch(node: &mut MindmapNode, fit: &Fit) {
    fit.label(&mut node.text, LINE, 200.0);
    // Icons come from a font that is not here.
    node.icon = None;
    node.children.iter_mut().for_each(|child| branch(child, fit));
}

fn blocks(items: &mut [BlockItem], fit: &Fit) {
    for item in items {
        match item {
            BlockItem::Block(block) => {
                fit.label(&mut block.label, BOX, 230.0);
                style(&mut block.style);
            }
            BlockItem::Group(group) => blocks(&mut group.items, fit),
            _ => {}
        }
    }
}

/// Nothing in a drawing can be clicked.
fn forget(click: &mut Option<ClickAction>) {
    *click = None;
}

fn styles(all: &mut HashMap<String, Style>) {
    all.values_mut().for_each(style);
}

/// Lets through only what a drawing needs, and gives the text on a coloured ground a colour that can be read.
fn style(style: &mut Style) {
    style.retain_mut(|(key, value)| match key.trim() {
        "fill" | "stroke" | "color" if value.trim() == "none" || value.trim() == "transparent" => key != "color",
        "fill" | "stroke" | "color" => match read(value) {
            Some(colour) => {
                *value = sure(colour);
                true
            }
            None => false,
        },
        "stroke-width" | "stroke-dasharray" | "font-weight" | "font-style" | "opacity" => {
            value.chars().all(|letter| letter.is_ascii_alphanumeric() || " .,%-".contains(letter))
        }
        _ => false,
    });
    let of = |key: &str| style.iter().rev().find(|(name, _)| name == key).and_then(|(_, value)| read(value));
    if let (Some(ground), None) = (of("fill"), of("color")) {
        style.push(("color".into(), sure(on(ground))));
    }
}

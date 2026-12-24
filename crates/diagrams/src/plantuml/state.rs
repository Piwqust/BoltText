//! State diagrams. Mermaid took them over from PlantUML nearly as they were, so they are written down as Mermaid and
//! read as that.

use std::collections::HashMap;
use std::fmt::Write as _;

use mermaid_svg::{
    ParseError,
    ast::{Diagram, FlowDirection},
    parse,
};

use super::{Page, find, flow::link, named, plain, trim_marks};
use crate::{Drawing, Mistake, Style, mermaid};

#[derive(Default)]
struct Reader {
    /// Names as they are written, and the ones that stand for them.
    names: HashMap<String, String>,
    shown: Vec<(String, String)>,
    said: HashMap<String, Vec<String>>,
    out: String,
    /// Which line of the source each written line comes from.
    from: Vec<usize>,
}

impl Reader {
    fn name(&mut self, name: &str) -> String {
        let name = name.trim().trim_matches('"').trim();
        if matches!(name, "[*]" | "[H]" | "[H*]") {
            return name.to_string();
        }
        // `State[H]` is the history inside of a state.
        if name.ends_with("[H]") || name.ends_with("[H*]") {
            return "[H]".into();
        }
        if let Some(known) = self.names.get(name) {
            return known.clone();
        }
        let short = format!("s{}", self.names.len());
        self.names.insert(name.to_string(), short.clone());
        self.shown.push((short.clone(), plain(name)));
        short
    }

    fn write(&mut self, at: usize, line: &str) {
        self.out.push_str(line);
        self.out.push('\n');
        self.from.push(at);
    }
}

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let mut reader = Reader::default();
    let mut lines = page.lines.iter();
    let mut deep = 0usize;
    while let Some(line) = lines.next() {
        let (text, at) = (line.text.as_str(), line.at);
        let small = text.to_lowercase();
        if text == "}" {
            if deep > 0 {
                deep -= 1;
                reader.write(at, "}");
            }
        } else if matches!(text, "--" | "||") {
            reader.write(at, "--");
        } else if small.starts_with("note ") {
            let head = &text[5..];
            let (head, said) = match head.split_once(':') {
                Some((head, said)) => (head, plain(said.trim())),
                None if head.contains('"') => continue,
                None => {
                    let mut all = Vec::new();
                    for line in lines.by_ref() {
                        if line.text.to_lowercase().replace(' ', "") == "endnote" {
                            break;
                        }
                        all.push(plain(&line.text));
                    }
                    (head, all.join(" "))
                }
            };
            let (head, ..) = trim_marks(head);
            let small = head.to_lowercase();
            let side = if small.starts_with("left") { "left" } else { "right" };
            if let Some(who) = find(&head, " of ").map(|at| head[at + 4..].to_string()) {
                let who = reader.name(&who);
                reader.write(at, &format!("note {side} of {who} : {}", said.replace(['\n', ':'], " ")));
            }
        } else if small.starts_with("state ") {
            let open = text.ends_with('{');
            let (rest, stereotype, _) = trim_marks(text[6..].trim_end_matches('{').trim());
            let (rest, said) = match rest.split_once(" : ") {
                Some((rest, said)) => (rest.to_string(), Some(plain(said))),
                None => (rest, None),
            };
            let (id, shown) = named(&rest);
            let name = reader.name(&id);
            if shown != id {
                reader.shown.retain(|(known, _)| *known != name);
                reader.shown.push((name.clone(), plain(&shown)));
            }
            reader.said.entry(name.clone()).or_default().extend(said);
            let kind = stereotype.unwrap_or_default().to_lowercase();
            let kind = match kind.as_str() {
                "choice" | "fork" | "join" => kind,
                "end" => "join".into(),
                _ => String::new(),
            };
            if !kind.is_empty() {
                reader.shown.retain(|(known, _)| *known != name);
                reader.write(at, &format!("state {name} <<{kind}>>"));
            } else if open {
                deep += 1;
                reader.write(at, &format!("state {name} {{"));
            } else {
                reader.write(at, &name);
            }
        } else if let Some(link) = link(text) {
            let (from, to) = if link.head.contains('>') || !link.tail.contains('<') {
                (link.from, link.to)
            } else {
                (link.to, link.from)
            };
            let (from, ..) = trim_marks(from);
            let (to, ..) = trim_marks(to);
            if from.is_empty() || to.is_empty() {
                return Err(Mistake::at(
                    at,
                    "an arrow needs a state at both ends",
                    "на обоих концах стрелки нужно состояние",
                ));
            }
            let (from, to) = (reader.name(&from), reader.name(&to));
            let mut arrow = format!("{from} --> {to}");
            let label = plain(link.label).replace(['\n', ':', ';'], " ");
            if !label.trim().is_empty() {
                _ = write!(arrow, " : {}", label.trim());
            }
            reader.write(at, &arrow);
        } else if let Some((name, said)) = text.split_once(':') {
            let name = reader.name(name);
            reader.said.entry(name.clone()).or_default().push(plain(said.trim()));
        } else {
            return Err(Mistake::at(
                at,
                "expected a state or an arrow between two states",
                "здесь должно быть состояние или стрелка между двумя состояниями",
            ));
        }
    }
    for _ in 0..deep {
        reader.write(0, "}");
    }
    let mut head = String::from("stateDiagram-v2\n");
    if page.direction == FlowDirection::LeftRight {
        head.push_str("direction LR\n");
    }
    let before = head.lines().count();
    let source = head + &reader.out;
    let mut chart = parse(&source).map_err(|error| match error {
        ParseError::Syntax { kind, message, line } => {
            let line = reader.from.get(line.saturating_sub(before + 1)).copied();
            Mistake { line, ..mermaid::syntax(kind, &message, 0) }
        }
        _ => Mistake::failed(),
    })?;
    if let Diagram::State(chart) = &mut chart {
        for state in &mut chart.states {
            let Some((_, shown)) = reader.shown.iter().find(|(short, _)| *short == state.id) else { continue };
            let said = reader.said.get(&state.id).map(|said| said.join(" ")).filter(|said| !said.is_empty());
            state.label = said.map_or(shown.clone(), |said| format!("{shown}\n{said}"));
        }
    }
    mermaid::graph(chart, Some(&page.title), style)
}

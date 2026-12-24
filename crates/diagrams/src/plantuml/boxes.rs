//! Use case, component and deployment diagrams: things of many shapes, groups around them and lines between them.

use std::collections::HashMap;

use mermaid_svg::ast::{Diagram, EdgeHead, EdgeLine, FlowchartDiagram, NodeShape};

use super::{Page, find, flow::link, named, plain, trim_marks};
use crate::{
    Drawing, Mistake, Style,
    graph::{edge, group, node},
    mermaid::{self, figure},
    paint::{Paint, hex},
    sequence::Look,
};

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let chart = read(page, style)?;
    if chart.nodes.is_empty() {
        return Err(Mistake::empty());
    }
    mermaid::graph(Diagram::Flowchart(chart), None, style)
}

/// What a thing looks like: a shape around its name, or a figure above it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    Shape(NodeShape),
    Figure(Look),
    /// A small circle.
    Interface,
}

fn form(word: &str) -> Option<Form> {
    Some(match word {
        "actor" | "person" => Form::Figure(Look::Actor),
        "boundary" => Form::Figure(Look::Boundary),
        "control" => Form::Figure(Look::Control),
        "entity" => Form::Figure(Look::Entity),
        "usecase" | "storage" => Form::Shape(NodeShape::Stadium),
        "interface" | "circle" | "port" | "portin" | "portout" => Form::Interface,
        "component" => Form::Shape(NodeShape::Subroutine),
        "database" => Form::Shape(NodeShape::Cylinder),
        "queue" => Form::Shape(NodeShape::DirectAccessStorage),
        "collections" | "stack" => Form::Shape(NodeShape::MultiDocument),
        "file" | "artifact" => Form::Shape(NodeShape::Document),
        "cloud" | "card" => Form::Shape(NodeShape::Round),
        "hexagon" => Form::Shape(NodeShape::Hexagon),
        "node" | "folder" | "frame" | "rectangle" | "agent" | "package" | "label" | "process" | "action"
        | "container" => Form::Shape(NodeShape::Rect),
        _ => return None,
    })
}

#[derive(Default)]
struct Reader {
    chart: FlowchartDiagram,
    /// Names as they are written, and the things or groups they stand for.
    names: HashMap<String, String>,
    open: Vec<usize>,
    /// Whether somebody unknown is a person.
    people: bool,
    last: Option<String>,
}

fn read(page: &Page, style: &Style) -> Result<FlowchartDiagram, Mistake> {
    let paint = Paint::new(style);
    let mut reader = Reader::default();
    reader.chart.direction = page.direction;
    if !page.title.is_empty() {
        reader.chart.title = Some(page.title.clone());
    }
    reader.people = page.lines.iter().any(|line| line.text.starts_with("usecase") || line.text.contains('('));
    let mut lines = page.lines.iter();
    while let Some(line) = lines.next() {
        let text = line.text.as_str();
        let (word, rest) = text.split_once([' ', '\t']).unwrap_or((text, ""));
        let small = word.trim_end_matches('/').to_lowercase();
        if text == "}" {
            reader.open.pop();
        } else if small == "together" {
            // Only keeps things near each other.
            reader.open.extend(reader.open.last().copied());
        } else if small == "note" {
            let head = rest.trim();
            let (head, said) = match head.split_once(':') {
                Some((head, said)) if !head.starts_with('"') => (head.to_string(), plain(said.trim())),
                _ if head.starts_with('"') => {
                    let (name, shown) = named(head);
                    (format!("as {name}"), plain(&shown))
                }
                _ => {
                    let mut all = Vec::new();
                    for line in lines.by_ref() {
                        if line.text.to_lowercase().replace(' ', "") == "endnote" {
                            break;
                        }
                        all.push(plain(&line.text));
                    }
                    (head.to_string(), all.join("\n"))
                }
            };
            let id = format!("n{}", reader.chart.nodes.len());
            let mut new = node(&id, &said, NodeShape::Rect);
            new.style = vec![("fill".into(), hex(paint.note)), ("stroke".into(), hex(paint.note_edge))];
            new.style.push(("color".into(), hex(paint.ink)));
            reader.place(&id);
            reader.chart.nodes.push(new);
            let (head, ..) = trim_marks(&head);
            if let Some(name) = head.strip_prefix("as ") {
                reader.names.insert(name.trim().to_string(), id);
            } else {
                let target = match find(&head, " of ") {
                    Some(at) => Some(reader.thing(&head[at + 4..])),
                    None => reader.last.clone(),
                };
                if let Some(target) = target {
                    reader.chart.edges.push(edge(&target, &id, "", EdgeLine::Dotted, EdgeHead::None));
                }
            }
        } else if let Some(form) = form(&small).filter(|_| !rest.is_empty() && !is_link(rest)) {
            let opens = rest.ends_with('{');
            let mut rest = rest.trim_end_matches('{').trim().to_string();
            if rest.ends_with('[') {
                // The text stands in brackets over several lines.
                let mut all = Vec::new();
                for line in lines.by_ref() {
                    if line.text.ends_with(']') {
                        all.push(line.text.trim_end_matches(']').to_string());
                        break;
                    }
                    all.push(line.text.clone());
                }
                let name = rest.trim_end_matches('[').trim().to_string();
                rest = format!("\"{}\" as {}", all.join("\\n").trim_end_matches("\\n"), name.trim_matches('"'));
            }
            if opens {
                reader.group(&rest);
            } else {
                reader.declare(&rest, form);
            }
        } else if let Some(link) = link(text) {
            if link.from.is_empty() || link.to.is_empty() {
                return Err(Mistake::at(
                    line.at,
                    "a line needs something at both ends",
                    "у линии должно быть два конца",
                ));
            }
            let (mut from, mut to) = (reader.thing(link.from), reader.thing(link.to));
            let end = |signs: &str| match signs {
                "" => EdgeHead::None,
                signs if signs.contains(['>', '<', '|', '^']) => EdgeHead::Arrow,
                signs if signs.contains(['o', '0', '@', '(', ')']) => EdgeHead::Circle,
                signs if signs.contains(['x', '+']) => EdgeHead::Cross,
                _ => EdgeHead::None,
            };
            let (mut tail, mut head) = (end(link.tail), end(link.head));
            if link.up {
                (from, to, tail, head) = (to, from, head, tail);
            }
            let line = match (link.hidden, link.dashed) {
                (true, _) => EdgeLine::Invisible,
                (_, true) => EdgeLine::Dotted,
                _ => EdgeLine::Solid,
            };
            let label = plain(link.label).replace("<<", "«").replace(">>", "»");
            let mut new = edge(&from, &to, &label, line, head);
            new.tail = tail;
            let note = |note: &str| if note.is_empty() { String::new() } else { format!("[{note}]") };
            let notes = [note(link.from_note), note(link.to_note)].join(" ");
            if !notes.trim().is_empty() {
                new.label = Some(format!("{} {}", new.label.unwrap_or_default(), notes.trim()).trim().to_string());
            }
            reader.chart.edges.push(new);
        } else if text.starts_with(['(', '[', ':']) {
            reader.declare(text, Form::Shape(NodeShape::Rect));
        } else {
            return Err(Mistake::at(
                line.at,
                "expected a thing or a line between two things",
                "здесь должен быть предмет или линия между двумя предметами",
            ));
        }
    }
    // A group with nothing in it is a thing like others.
    loop {
        let empty =
            reader.chart.subgraphs.iter().position(|one| one.node_ids.is_empty() && one.child_subgraph_ids.is_empty());
        let Some(at) = empty else { break };
        let one = reader.chart.subgraphs.remove(at);
        for parent in &mut reader.chart.subgraphs {
            if let Some(place) = parent.child_subgraph_ids.iter().position(|id| *id == one.id) {
                parent.child_subgraph_ids.remove(place);
                parent.node_ids.push(one.id.clone());
            }
        }
        reader.chart.nodes.push(node(&one.id, &one.label, NodeShape::Rect));
    }
    Ok(reader.chart)
}

fn is_link(text: &str) -> bool {
    link(text).is_some_and(|link| !link.from.is_empty() && !link.to.is_empty() || !link.head.is_empty())
}

impl Reader {
    fn place(&mut self, id: &str) {
        if let Some(&at) = self.open.last() {
            self.chart.subgraphs[at].node_ids.push(id.to_string());
        }
    }

    fn group(&mut self, text: &str) {
        let (text, stereotype, _) = trim_marks(text);
        let (name, shown) = named(&text);
        let id = format!("g{}", self.chart.subgraphs.len());
        let shown = plain(&shown);
        let label = stereotype.map_or(shown.clone(), |word| format!("«{word}» {shown}"));
        // Without a name the crate would show its own.
        let label = if label.is_empty() { figure::NOTHING.to_string() } else { label };
        if let Some(&at) = self.open.last() {
            self.chart.subgraphs[at].child_subgraph_ids.push(id.clone());
        }
        self.chart.subgraphs.push(group(&id, &label));
        self.open.push(self.chart.subgraphs.len() - 1);
        self.names.insert(name, id);
    }

    /// Reads `(Use) as U`, `[Part]`, `:Man: as M`, `"Long" as L` or `Name`, and draws it as `usual` if nothing in it says
    /// otherwise.
    fn declare(&mut self, text: &str, usual: Form) -> String {
        let (text, stereotype, colour) = trim_marks(text);
        let (name, shown) = named(&text);
        let mut form = usual;
        let mut strip = |text: &str| {
            let text = text.trim();
            for (open, close, own) in [
                ("(", ")", Form::Shape(NodeShape::Stadium)),
                ("[", "]", Form::Shape(NodeShape::Subroutine)),
                (":", ":", Form::Figure(Look::Actor)),
            ] {
                if let Some(inside) = text.strip_prefix(open).and_then(|text| text.strip_suffix(close))
                    && !inside.is_empty()
                {
                    form = own;
                    return inside.trim().to_string();
                }
            }
            if let Some(rest) = text.strip_prefix("()") {
                form = Form::Interface;
                return rest.trim().trim_matches('"').to_string();
            }
            text.to_string()
        };
        let (mut key, shown) = (strip(&name), strip(&shown));
        if name.starts_with("()") {
            key = key.trim_matches('"').to_string();
        }
        // A group may be called what a thing in it is called: `(pay)` is never the group `pay`.
        let own = name.trim();
        let known = self.names.get(own).or(self.names.get(&key).filter(|id| own == key || !id.starts_with('g')));
        if let Some(id) = known {
            return id.clone();
        }
        let own = own.to_string();
        let id = format!("n{}", self.chart.nodes.len());
        let mut label = plain(&shown);
        if let Some(word) = stereotype {
            label = format!("«{word}»\n{label}");
        }
        let mut new = match form {
            Form::Shape(shape) => node(&id, &label, shape),
            Form::Figure(look) => figure::node(&id, &label, Some(look)),
            Form::Interface => figure::node(&id, &label, None),
        };
        if let (Form::Shape(_), Some(colour)) = (form, colour) {
            new.style.push(("fill".into(), hex(colour)));
        }
        self.place(&id);
        self.chart.nodes.push(new);
        self.names.insert(own, id.clone());
        self.names.entry(key).or_insert(id.clone());
        self.last = Some(id.clone());
        id
    }

    /// The end of a line: something known, or something new.
    fn thing(&mut self, text: &str) -> String {
        let text = text.trim();
        if let Some(id) = self.names.get(text.trim_matches('"')) {
            return id.clone();
        }
        let usual = if self.people { Form::Figure(Look::Actor) } else { Form::Shape(NodeShape::Rect) };
        self.declare(text, usual)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::light;

    fn chart(source: &str) -> FlowchartDiagram {
        read(&Page::read(source).unwrap(), &light()).unwrap_or_else(|mistake| panic!("{mistake:?}"))
    }

    #[test]
    fn use_cases() {
        let chart = chart(
            "left to right direction\nactor Гость as g\npackage Ресторан {\nusecase \"Поесть\" as UC1\n(Заплатить) as UC2\n}\n\
             g --> UC1\ng --> UC2\nUC1 ..> UC2 : <<include>>\n:Chef: -- (Cook)\nnote right of g : text",
        );
        assert_eq!(chart.nodes.len(), 6);
        assert_eq!(chart.subgraphs[0].node_ids.len(), 2);
        assert_eq!(chart.edges.len(), 5);
        assert_eq!(chart.edges[2].label.as_deref(), Some("«include»"));
        assert_eq!(chart.edges[2].line, EdgeLine::Dotted);
        assert!(chart.nodes.iter().any(|node| node.text == "Cook" && node.shape == NodeShape::Stadium));
    }

    #[test]
    fn components() {
        let chart = chart(
            "package \"Some Group\" {\nHTTP - [First Component]\n[Another Component]\n}\nnode \"Other\" as O {\n}\n\
             database MySQL\ninterface \"Data Access\" as DA\nDA -- [First Component]\n[Another Component] --> O\n\
             component C [\nmany\nlines\n]\nC -up-> MySQL",
        );
        let texts: Vec<_> = chart.nodes.iter().map(|node| node.text.as_str()).collect();
        assert!(texts.contains(&"First Component") && texts.contains(&"many\\nlines"), "{texts:?}");
        assert_eq!(chart.subgraphs.len(), 1);
        let same = self::chart("rectangle pay {\nA -- (pay)\n(pay) --> B\n}");
        assert_eq!((same.nodes.len(), same.edges.len(), same.subgraphs[0].node_ids.len()), (3, 2, 3));
        assert_eq!(texts.iter().filter(|text| **text == "First Component").count(), 1);
        assert_eq!(chart.edges.len(), 4);
    }
}

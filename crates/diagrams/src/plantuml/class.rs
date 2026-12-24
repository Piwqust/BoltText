//! Class and object diagrams of PlantUML.

use std::collections::HashMap;

use mermaid_svg::ast::{
    ClassDiagram, ClassMember, ClassNote, ClassRelation, ClassRelationKind as Kind, Diagram, MemberKind, Namespace,
    UmlClass, Visibility,
};

use super::{Page, find, flow::link, named, plain, trim_marks};
use crate::{Drawing, Mistake, Style, mermaid, mermaid::turn::relation, paint::hex, sequence::js::after};

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let chart = read(page)?;
    if chart.classes.is_empty() {
        return Err(Mistake::empty());
    }
    mermaid::graph(Diagram::Class(chart), Some(&page.title), style)
}

#[derive(Default)]
struct Reader {
    chart: ClassDiagram,
    places: HashMap<String, usize>,
    /// The groups that are open, by their place in the chart; `together` has none.
    open: Vec<Option<usize>>,
    /// Notes that have a name of their own.
    notes: HashMap<String, usize>,
    last: Option<usize>,
}

fn read(page: &Page) -> Result<ClassDiagram, Mistake> {
    let mut reader = Reader::default();
    reader.chart.direction = page.direction;
    let mut lines = page.lines.iter();
    while let Some(line) = lines.next() {
        let text = line.text.as_str();
        let small = text.to_lowercase();
        let word = small.split([' ', '\t', '{']).next().unwrap_or_default();
        if text == "}" {
            reader.open.pop();
        } else if matches!(word, "package" | "namespace" | "together") && text.ends_with('{') {
            reader.group(text[word.len()..].trim_end_matches('{').trim(), word == "together");
        } else if matches!(word, "package" | "namespace") {
            // Without a body there is nothing to draw around.
        } else if word == "note" {
            let head = text[4..].trim();
            let mut block = || {
                let mut all = Vec::new();
                for line in lines.by_ref() {
                    if line.text.to_lowercase().replace(' ', "") == "endnote" {
                        break;
                    }
                    all.push(plain(&line.text));
                }
                all.join("\n")
            };
            reader.note(head, &mut block);
        } else if let Some((kind, rest)) = declaration(text) {
            let body = rest.contains('{');
            let (rest, inside) = rest.split_once('{').map_or((rest, ""), |(rest, inside)| (rest, inside));
            let at = reader.declare(kind, rest);
            if body && let Some((inside, _)) = inside.split_once('}') {
                for part in inside.split(';') {
                    reader.member(at, part);
                }
            } else if body {
                reader.member(at, inside);
                let mut deep = 1;
                for line in lines.by_ref() {
                    deep += line.text.ends_with('{') as i32 - (line.text == "}") as i32;
                    if deep <= 0 {
                        break;
                    }
                    reader.member(at, &line.text);
                }
            }
        } else if let Some(link) = link(text) {
            if link.hidden {
                continue;
            }
            let (mut from, mut to) = (link.from, link.to);
            if from.is_empty() || to.is_empty() {
                return Err(Mistake::at(
                    line.at,
                    "a line needs a class at both ends",
                    "на обоих концах линии нужен класс",
                ));
            }
            // `(A, B) .. C`: a class of the relation between two others is tied to both.
            let pair = |end: &str| end.strip_prefix('(').and_then(|end| end.strip_suffix(')')).map(str::to_string);
            if let Some((pair, other)) = pair(from).map(|pair| (pair, to)).or(pair(to).map(|pair| (pair, from))) {
                for one in pair.split(',').filter(|one| !one.trim().is_empty()) {
                    let (one, other) = (reader.who(one), reader.who(other));
                    let of = |at: usize| reader.chart.classes[at].name.clone();
                    let new = relation(&of(one), &of(other), Kind::LinkDashed, "");
                    reader.chart.relations.push(new);
                }
                continue;
            }
            for (note, other) in [(from, to), (to, from)] {
                if let Some(&at) = reader.notes.get(note) {
                    let who = reader.who(other);
                    reader.chart.notes[at].target = Some(reader.chart.classes[who].name.clone());
                }
            }
            if reader.notes.contains_key(from) || reader.notes.contains_key(to) {
                continue;
            }
            let (mut tail, mut head) = (link.tail, link.head);
            let (mut from_note, mut to_note) = (link.from_note, link.to_note);
            if link.up {
                (from, to, tail, head, from_note, to_note) = (to, from, head, tail, to_note, from_note);
            }
            let (from, to) = (reader.who(from), reader.who(to));
            let of = |at: usize| reader.chart.classes[at].name.clone();
            let label = plain(link.label);
            // `label >` says which way it is read.
            let label = label.trim_end_matches([' ', '<', '>']).trim_start_matches(['<', '>', ' ']);
            let mut new = relation(&of(from), &of(to), Kind::Link, label);
            ends(&mut new, tail, head, link.dashed);
            let note = |note: &str| (!note.trim().is_empty()).then(|| plain(note.trim()));
            (new.from_card, new.to_card) = (note(from_note), note(to_note));
            reader.chart.relations.push(new);
        } else if let Some((name, member)) = text.split_once(':') {
            let at = reader.who(name);
            reader.member(at, member);
        } else {
            return Err(Mistake::at(
                line.at,
                "expected a class or a line between two classes",
                "здесь должен быть класс или линия между двумя классами",
            ));
        }
    }
    Ok(reader.chart)
}

/// The word a declaration begins with, as the stereotype it gives, and the rest.
fn declaration(text: &str) -> Option<(&'static str, &str)> {
    const WORDS: [(&str, &str); 14] = [
        ("abstract class", "abstract"),
        ("abstract", "abstract"),
        ("static class", ""),
        ("class", ""),
        ("interface", "interface"),
        ("enum", "enumeration"),
        ("annotation", "annotation"),
        ("entity", "entity"),
        ("struct", "struct"),
        ("protocol", "protocol"),
        ("exception", "exception"),
        ("metaclass", "metaclass"),
        ("object", ""),
        ("map", "map"),
    ];
    WORDS.into_iter().find_map(|(word, kind)| {
        let rest = text.strip_prefix(word).filter(|rest| rest.starts_with([' ', '\t']))?.trim();
        (!rest.is_empty() && !rest.starts_with(['<', '-', '.', '*', ':'])).then_some((kind, rest))
    })
}

fn ends(link: &mut ClassRelation, tail: &str, head: &str, dashed: bool) {
    let kind = |signs: &str| {
        Some(if signs.contains('|') || signs.contains('^') {
            if dashed { Kind::Realization } else { Kind::Inheritance }
        } else if signs.contains('*') {
            Kind::Composition
        } else if signs.contains('o') {
            Kind::Aggregation
        } else if signs.contains(['<', '>']) {
            if dashed { Kind::Dependency } else { Kind::Association }
        } else {
            return None;
        })
    };
    link.lollipop_from = tail.contains(')');
    link.lollipop_to = head.contains('(');
    match (kind(tail), kind(head)) {
        (Some(one), two) => (link.kind, link.reversed, link.to_kind) = (one, true, two),
        (None, Some(two)) => link.kind = two,
        (None, None) => link.kind = if dashed { Kind::LinkDashed } else { Kind::Link },
    }
}

impl Reader {
    fn group(&mut self, text: &str, bare: bool) {
        if bare {
            self.open.push(None);
            return;
        }
        let (text, ..) = trim_marks(text);
        let (id, shown) = named(&text);
        let depth = self.open.iter().flatten().count();
        let label = Some(plain(&shown));
        // The same package may be opened twice.
        let known = self.chart.namespaces.iter().position(|group| group.name == id);
        let at = known.unwrap_or_else(|| {
            self.chart.namespaces.push(Namespace { name: id, label, depth, class_names: Vec::new() });
            self.chart.namespaces.len() - 1
        });
        self.open.push(Some(at));
    }

    fn who(&mut self, name: &str) -> usize {
        let name = name.trim().trim_matches('"').trim().to_string();
        if let Some(&at) = self.places.get(&name) {
            return at;
        }
        self.add(&name, &name, None)
    }

    fn add(&mut self, id: &str, shown: &str, stereotype: Option<String>) -> usize {
        let label = plain(shown);
        self.chart.classes.push(UmlClass {
            name: id.to_string(),
            label: (label != id).then_some(label),
            stereotype,
            members: Vec::new(),
            classes: Vec::new(),
            style: Vec::new(),
            click: None,
        });
        let at = self.chart.classes.len() - 1;
        self.places.insert(id.to_string(), at);
        for group in self.open.iter().flatten() {
            self.chart.namespaces[*group].class_names.push(id.to_string());
        }
        at
    }

    fn declare(&mut self, kind: &str, rest: &str) -> usize {
        let (rest, stereotype, colour) = trim_marks(rest);
        // `class A extends B implements C, D`
        let mut parents: Vec<(String, bool)> = Vec::new();
        let mut head = rest.as_str();
        for (word, dashed) in [(" implements ", true), (" extends ", false)] {
            if let Some(at) = head.find(word) {
                let list = head[at + word.len()..].split(" extends ").next().unwrap_or_default();
                parents.extend(list.split(',').map(|name| (name.trim().to_string(), dashed)));
                head = &head[..at];
            }
        }
        let (id, shown) = named(head);
        // The letters of a generic class belong to what is shown only.
        let id = match id.find('<') {
            Some(at) if at > 0 => id[..at].trim().to_string(),
            _ => id,
        };
        let word = match (kind, stereotype) {
            ("", stereotype) => stereotype,
            (kind, Some(stereotype)) => Some(format!("{kind}, {stereotype}")),
            (kind, None) => Some(kind.to_string()),
        };
        let at = match self.places.get(&id) {
            Some(&at) => {
                if shown != id {
                    self.chart.classes[at].label = Some(plain(&shown));
                }
                self.chart.classes[at].stereotype = word;
                at
            }
            None => self.add(&id, &shown, word),
        };
        if let Some(colour) = colour {
            self.chart.classes[at].style.push(("fill".into(), hex(colour)));
        }
        for (parent, dashed) in parents {
            if !parent.is_empty() {
                let parent = self.who(&parent);
                let mut link = relation(&self.chart.classes[parent].name, &id, Kind::Link, "");
                ends(&mut link, "<|", "", dashed);
                self.chart.relations.push(link);
            }
        }
        self.last = Some(at);
        at
    }

    fn member(&mut self, at: usize, text: &str) {
        let text = text.trim();
        // Lines that part one group of members from the next, with a title or without.
        let sign = ["--", "..", "==", "__"].iter().find(|sign| text.starts_with(**sign));
        if let Some(sign) = sign {
            let title = plain(text.trim_matches(|letter: char| sign.contains(letter)).trim());
            if !title.is_empty() {
                let member = ClassMember { visibility: Visibility::Default, text: title, kind: MemberKind::Attribute };
                self.chart.classes[at].members.push(member);
            }
            return;
        }
        let mut text = plain(text);
        let mut mark = "";
        let mut kind = if text.contains('(') { MemberKind::Method } else { MemberKind::Attribute };
        for (word, sign) in
            [("{static}", "$"), ("{classifier}", "$"), ("{abstract}", "*"), ("{field}", ""), ("{method}", "")]
        {
            if let Some(found) = find(&text, word) {
                text.replace_range(found..found + word.len(), "");
                match word {
                    "{field}" => kind = MemberKind::Attribute,
                    "{method}" => kind = MemberKind::Method,
                    _ => mark = sign,
                }
            }
        }
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let (visibility, rest) = match text.chars().next() {
            Some('+') => (Visibility::Public, &text[1..]),
            Some('-') => (Visibility::Private, &text[1..]),
            Some('#') => (Visibility::Protected, &text[1..]),
            Some('~') => (Visibility::Package, &text[1..]),
            _ => (Visibility::Default, text),
        };
        let text = format!("{}{mark}", rest.trim());
        self.chart.classes[at].members.push(ClassMember { visibility, text, kind });
    }

    fn note(&mut self, head: &str, block: &mut dyn FnMut() -> String) {
        // `note "text" as N`
        if head.starts_with('"') {
            let (name, text) = named(head);
            self.add_note(None, plain(&text));
            self.notes.insert(name, self.chart.notes.len() - 1);
            return;
        }
        if let Some(name) = after(head, "as") {
            let text = block();
            self.add_note(None, text);
            self.notes.insert(name.to_string(), self.chart.notes.len() - 1);
            return;
        }
        let (head, text) = match head.split_once(':') {
            Some((head, text)) if !text.starts_with(':') => (head, plain(text.trim())),
            _ => (head, block()),
        };
        let (head, ..) = trim_marks(head);
        if head.to_lowercase().contains("on link") {
            return;
        }
        let target = match find(&head, " of ") {
            // `A::member` is a note on a member.
            Some(at) => Some(self.who(head[at + 4..].split("::").next().unwrap_or_default())),
            None => self.last,
        };
        self.add_note(target, text);
    }

    fn add_note(&mut self, target: Option<usize>, text: String) {
        let target = target.map(|at| self.chart.classes[at].name.clone());
        self.chart.notes.push(ClassNote { target, text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_and_lines() {
        let chart = read(
            &Page::read(
                "package \"Мой пакет\" as P {\nabstract class Фигура<T> <<model>> #pink {\n+area(): f32\n{static} -count : int\n--\n\
                 .. note ..\n}\n}\nclass \"Long name\" as L extends Фигура implements I\ninterface I\nФигура <|-- Circle\n\
                 Circle \"1\" *-- \"many\" Point : has >\nPoint ..> I\nA -up-|> B\nCircle : radius\nnote left of L : hello\n\
                 note \"free\" as N\nN .. A\nenum Color { RED; GREEN }",
            )
            .unwrap(),
        )
        .unwrap();
        let of = |name: &str| chart.classes.iter().find(|class| class.name == name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(of("Фигура").label.as_deref(), Some("Фигура<T>"));
        assert_eq!(of("Фигура").stereotype.as_deref(), Some("abstract, model"));
        assert_eq!(of("Фигура").members.len(), 3);
        assert_eq!(of("Фигура").members[1].text, "count : int$");
        assert_eq!(of("L").label.as_deref(), Some("Long name"));
        assert_eq!(of("Color").members.len(), 2);
        assert_eq!(chart.namespaces[0].class_names, ["Фигура"]);
        assert_eq!(chart.relations.len(), 6);
        let many = chart.relations.iter().find(|link| link.kind == Kind::Composition).unwrap();
        assert_eq!((many.from_card.as_deref(), many.to_card.as_deref()), (Some("1"), Some("many")));
        assert!(many.reversed && many.label.as_deref() == Some("has"));
        let up = chart.relations.last().unwrap();
        assert_eq!((up.from.as_str(), up.to.as_str(), up.reversed), ("B", "A", true));
        assert_eq!(chart.notes[1].target.as_deref(), Some("A"));
    }
}

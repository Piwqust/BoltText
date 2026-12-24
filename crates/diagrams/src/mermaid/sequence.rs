//! From the tree of the crate to our own steps.

use std::collections::HashMap;

use mermaid_svg::ast::{
    AltBranch, ArrowKind, NotePosition, ParticipantKind, SequenceBlock, SequenceDiagram, SequenceItem,
};

use crate::{
    paint,
    sequence::{Chart, End, Group, Head, Look, Message, Person, Side, Step},
};

pub fn chart(from: &SequenceDiagram) -> Chart {
    let mut chart = Chart { title: from.title.clone(), ..Chart::default() };
    let mut who = HashMap::new();
    for person in &from.participants {
        who.insert(person.id.as_str(), chart.people.len());
        let look = match person.kind {
            ParticipantKind::Actor => Look::Actor,
            ParticipantKind::Boundary => Look::Boundary,
            ParticipantKind::Control => Look::Control,
            ParticipantKind::Entity => Look::Entity,
            ParticipantKind::Database => Look::Database,
            _ => Look::Box,
        };
        chart.people.push(Person { name: person.display.clone(), look });
    }
    items(&from.items, &who, &mut chart);
    chart
}

fn items(from: &[SequenceItem], who: &HashMap<&str, usize>, chart: &mut Chart) {
    let known = |name: &String| who.get(name.as_str()).copied();
    for item in from {
        match item {
            SequenceItem::Message(message) => {
                let (Some(from), Some(to)) = (known(&message.from), known(&message.to)) else { continue };
                let (dashed, tail, head) = ends(message.arrow);
                let (from, to, text) = (End::Of(from), End::Of(to), message.text.clone());
                chart.steps.push(Step::Message(Message { from, to, text, dashed, head, tail, colour: None }));
            }
            SequenceItem::Note(note) => {
                let mut over = note.participants.iter().filter_map(known);
                let Some(first) = over.next() else { continue };
                let last = over.next_back().unwrap_or(first);
                let side = match note.position {
                    NotePosition::LeftOf => Side::Left(first),
                    NotePosition::RightOf => Side::Right(first),
                    _ => Side::Over(first.min(last), first.max(last)),
                };
                chart.steps.push(Step::Note { side, text: note.text.clone() });
            }
            SequenceItem::Activate(name) => chart.steps.extend(known(name).map(Step::Start)),
            SequenceItem::Deactivate(name) => chart.steps.extend(known(name).map(Step::Stop)),
            SequenceItem::Create(name) => chart.steps.extend(known(name).map(Step::Create)),
            SequenceItem::Destroy(name) => chart.steps.extend(known(name).map(Step::Destroy)),
            SequenceItem::Alt(parts) => branches("alt", parts, who, chart),
            SequenceItem::Par(parts) => branches("par", parts, who, chart),
            SequenceItem::Critical(parts) => branches("critical", parts, who, chart),
            SequenceItem::Loop(inside) => block("loop", inside, who, chart),
            SequenceItem::Opt(inside) => block("opt", inside, who, chart),
            SequenceItem::Break(inside) => block("break", inside, who, chart),
            SequenceItem::Rect(band) => {
                chart.steps.push(Step::Band(band.color.as_deref().and_then(paint::read)));
                items(&band.items, who, chart);
                chart.steps.push(Step::BandEnd);
            }
            SequenceItem::Box(group) => {
                let inside: Vec<usize> = group.participant_ids.iter().filter_map(known).collect();
                if let (Some(&from), Some(&to)) = (inside.iter().min(), inside.iter().max()) {
                    let colour = group.color.as_deref().and_then(paint::read);
                    chart.groups.push(Group { text: group.label.clone(), colour, from, to });
                }
            }
            SequenceItem::AutoNumber(count) => {
                chart.steps.push(Step::Number(count.map(|count| (count.start, count.step))));
            }
            _ => {}
        }
    }
}

fn branches(word: &str, parts: &[AltBranch], who: &HashMap<&str, usize>, chart: &mut Chart) {
    for (at, part) in parts.iter().enumerate() {
        let text = part.label.clone();
        chart.steps.push(if at == 0 { Step::Open { word: word.into(), text } } else { Step::Else { text } });
        items(&part.items, who, chart);
    }
    if !parts.is_empty() {
        chart.steps.push(Step::Close);
    }
}

fn block(word: &str, block: &SequenceBlock, who: &HashMap<&str, usize>, chart: &mut Chart) {
    chart.steps.push(Step::Open { word: word.into(), text: block.label.clone() });
    items(&block.items, who, chart);
    chart.steps.push(Step::Close);
}

/// Whether the line is dashed, and what is at its beginning and at its end.
fn ends(arrow: ArrowKind) -> (bool, Head, Head) {
    use ArrowKind as A;
    match arrow {
        A::Solid => (false, Head::None, Head::None),
        A::Dashed => (true, Head::None, Head::None),
        A::DashedArrow => (true, Head::None, Head::Arrow),
        A::Cross => (false, Head::None, Head::Cross),
        A::DashedCross => (true, Head::None, Head::Cross),
        A::Open => (false, Head::None, Head::Open),
        A::DashedOpen => (true, Head::None, Head::Open),
        A::BiSolidArrow => (false, Head::Arrow, Head::Arrow),
        A::BiDashedArrow => (true, Head::Arrow, Head::Arrow),
        A::HalfArrowTop => (false, Head::None, Head::HalfTop),
        A::HalfArrowBottom => (false, Head::None, Head::HalfBottom),
        A::DashedHalfArrowTop => (true, Head::None, Head::HalfTop),
        A::DashedHalfArrowBottom => (true, Head::None, Head::HalfBottom),
        A::HalfArrowStartTop => (false, Head::HalfTop, Head::None),
        A::HalfArrowStartBottom => (false, Head::HalfBottom, Head::None),
        A::DashedHalfArrowStartTop => (true, Head::HalfTop, Head::None),
        A::DashedHalfArrowStartBottom => (true, Head::HalfBottom, Head::None),
        _ => (false, Head::None, Head::Arrow),
    }
}

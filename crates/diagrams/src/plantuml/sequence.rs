//! Sequence diagrams of PlantUML.

use std::collections::HashMap;

use super::{Page, named, plain, trim_marks};
use crate::{
    Drawing, Mistake, Style, paint,
    sequence::{
        self, Chart, End, Group, Head, Look, Message, Side, Step,
        js::{after, nowhere},
    },
};

pub fn draw(page: &Page, style: &Style) -> Result<Drawing, Mistake> {
    let chart = read(page)?;
    if chart.people.is_empty() {
        return Err(Mistake::empty());
    }
    Ok(sequence::draw(&chart, style))
}

#[derive(Default)]
struct Reader {
    chart: Chart,
    names: HashMap<String, usize>,
    /// Who works, and who made him.
    working: Vec<(usize, Option<usize>)>,
    /// Between whom the last message went.
    last: Option<(End, End)>,
    boxes: Vec<(String, Option<paint::Rgb>, usize)>,
}

fn look(word: &str) -> Option<Look> {
    Some(match word.to_ascii_lowercase().as_str() {
        "participant" => Look::Box,
        "actor" => Look::Actor,
        "boundary" => Look::Boundary,
        "control" => Look::Control,
        "entity" => Look::Entity,
        "database" => Look::Database,
        "queue" => Look::Queue,
        "collections" => Look::Collections,
        _ => return None,
    })
}

fn read(page: &Page) -> Result<Chart, Mistake> {
    let mut reader = Reader::default();
    if !page.title.is_empty() {
        reader.chart.title = Some(page.title.clone());
    }
    let mut lines = page.lines.iter();
    while let Some(line) = lines.next() {
        let text = line.text.trim_start_matches('&').trim();
        let small = text.to_lowercase();
        let (first, rest) = text.split_once([' ', '\t']).unwrap_or((text, ""));
        let word = first.to_lowercase();
        // The lines of a note or a reference go on until its end.
        let mut block = |ends: &[&str]| {
            let mut all = Vec::new();
            for line in lines.by_ref() {
                let small = line.text.to_lowercase();
                if ends.iter().any(|end| small == *end) {
                    break;
                }
                all.push(line.text.as_str());
            }
            all.join("\n")
        };
        if let Some(look) = look(&word).filter(|_| !rest.is_empty() && !is_message(text)) {
            reader.declare(rest, look);
        } else if let Some(who) = after(text, "create").filter(|_| !is_message(text)) {
            let (kind, name) = who.split_once(' ').map_or((None, who), |(kind, name)| (look(kind), name));
            let who = match kind {
                Some(look) => reader.declare(name, look),
                None => reader.declare(who, Look::Box),
            };
            reader.chart.steps.push(Step::Create(who));
        } else if small == "end box" || small == "endbox" {
            reader.end_box();
        } else if word == "box" {
            let (text, _, colour) = trim_marks(rest);
            let from = reader.chart.people.len();
            reader.boxes.push((plain(text.trim_matches('"')), colour, from));
        } else if matches!(word.as_str(), "note" | "hnote" | "rnote") {
            let (head, said) = rest.split_once(':').map_or((rest, None), |(head, said)| (head, Some(said.trim())));
            let said = match said {
                Some(said) => said.to_string(),
                None => block(&["end note", "endnote", "end hnote", "endhnote", "end rnote", "endrnote"]),
            };
            let (head, ..) = trim_marks(head);
            let Some(side) = reader.side(&head) else {
                return Err(nowhere(line.at));
            };
            reader.chart.steps.push(Step::Note { side, text: plain(&said) });
        } else if word == "ref" {
            let (head, said) = rest.split_once(':').map_or((rest, None), |(head, said)| (head, Some(said.trim())));
            let said = said.map_or_else(|| block(&["end ref", "endref"]), str::to_string);
            let who = after(head.trim(), "over").unwrap_or(head);
            let all: Vec<usize> =
                who.split(',').filter(|who| !who.trim().is_empty()).map(|who| reader.who(who)).collect();
            if let (Some(&from), Some(&to)) = (all.iter().min(), all.iter().max()) {
                reader.chart.steps.push(Step::Ref { from, to, text: plain(&said) });
            }
        } else if matches!(word.as_str(), "alt" | "opt" | "loop" | "par" | "break" | "critical" | "group") {
            let (rest, ..) = if rest.starts_with('#') { trim_marks(rest) } else { (rest.to_string(), None, None) };
            // The first text of a group stands in its corner.
            let (word, text) = match (word.as_str(), rest.split_once('[')) {
                ("group", Some((name, text))) => (name.trim().to_string(), text.trim_end_matches(']').to_string()),
                ("group", None) if !rest.is_empty() => (rest, String::new()),
                _ => (word, rest),
            };
            reader.chart.steps.push(Step::Open { word: plain(&word), text: plain(&text) });
        } else if word == "else" || word == "also" {
            reader.chart.steps.push(Step::Else { text: plain(rest) });
        } else if small == "end" || small.starts_with("end ") && !is_message(text) {
            reader.chart.steps.push(Step::Close);
        } else if word == "activate" {
            let (name, ..) = trim_marks(rest);
            let who = reader.who(&name);
            reader.start(who);
        } else if word == "deactivate" {
            let who = reader.who(rest);
            reader.stop(who);
        } else if word == "destroy" {
            let who = reader.who(rest);
            reader.stop(who);
            reader.chart.steps.push(Step::Destroy(who));
        } else if word == "return" {
            let (from, to) = match reader.working.last() {
                Some(&(who, Some(by))) => (who, by),
                _ => match reader.last {
                    Some((End::Of(from), End::Of(to))) => (to, from),
                    _ => {
                        return Err(Mistake::at(
                            line.at,
                            "return to whom? Nobody is active",
                            "кому вернуть? Никто не работает",
                        ));
                    }
                },
            };
            reader.message(End::Of(from), End::Of(to), plain(rest), true, (Head::None, Head::Arrow), None);
            reader.stop(from);
        } else if word == "autonumber" {
            let mut numbers = rest.split_whitespace().map_while(|part| part.parse::<f64>().ok());
            let count = match rest.split_whitespace().next() {
                Some("stop") => None,
                _ => Some((numbers.next().unwrap_or(1.0), numbers.next().unwrap_or(1.0))),
            };
            reader.chart.steps.push(Step::Number(count));
        } else if text.starts_with("==") {
            reader.chart.steps.push(Step::Divider(plain(text.trim_matches('=').trim())));
        } else if text.starts_with("...") {
            reader.chart.steps.push(Step::Pause(plain(text.trim_matches('.').trim())));
        } else if text.starts_with("||") {
            reader.chart.steps.push(Step::Pause(String::new()));
        } else if small == "autoactivate on" || small == "autoactivate off" {
        } else if let Some(arrow) = arrow(text) {
            reader.arrow(arrow);
        } else {
            return Err(Mistake::at(
                line.at,
                "expected something like A -> B: text",
                "здесь должно быть что-то вроде A -> B: текст",
            ));
        }
    }
    while !reader.boxes.is_empty() {
        reader.end_box();
    }
    Ok(reader.chart)
}

impl Reader {
    fn declare(&mut self, text: &str, look: Look) -> usize {
        // `order 10` and a note in brackets are not used.
        let (text, stereotype, _) = trim_marks(text);
        let text = text.split(" order ").next().unwrap_or_default();
        let (name, shown) = named(text);
        let shown = match stereotype {
            Some(word) => format!("«{word}»\n{}", plain(&shown)),
            None => plain(&shown),
        };
        if let Some(&at) = self.names.get(&name) {
            self.chart.people[at].look = look;
            return at;
        }
        self.names.insert(name, self.chart.people.len());
        self.chart.people.push(sequence::Person { name: shown, look });
        self.chart.people.len() - 1
    }

    fn who(&mut self, name: &str) -> usize {
        let (name, shown) = named(name);
        if let Some(&at) = self.names.get(&name) {
            return at;
        }
        self.names.insert(name, self.chart.people.len());
        self.chart.people.push(sequence::Person { name: plain(&shown), look: Look::Box });
        self.chart.people.len() - 1
    }

    fn side(&mut self, head: &str) -> Option<Side> {
        let head = head.trim();
        for (word, side) in [("left", Side::Left as fn(usize) -> Side), ("right", Side::Right)] {
            let Some(rest) = after(head, word) else { continue };
            if let Some(who) = after(rest, "of") {
                return (!who.is_empty()).then(|| side(self.who(who)));
            }
            // Beside the last message.
            let (from, to) = match self.last {
                Some((End::Of(from), End::Of(to))) => (from.min(to), from.max(to)),
                Some((End::Of(who), _) | (_, End::Of(who))) => (who, who),
                _ => (0, self.chart.people.len().checked_sub(1)?),
            };
            return Some(side(if word == "left" { from } else { to }));
        }
        if after(head, "across").is_some() {
            return Some(Side::Over(0, self.chart.people.len().checked_sub(1)?));
        }
        let who = after(head, "over")?;
        let all: Vec<usize> = who.split(',').filter(|who| !who.trim().is_empty()).map(|who| self.who(who)).collect();
        Some(Side::Over(*all.iter().min()?, *all.iter().max()?))
    }

    fn end_box(&mut self) {
        if let Some((text, colour, from)) = self.boxes.pop()
            && self.chart.people.len() > from
        {
            self.chart.groups.push(Group { text, colour, from, to: self.chart.people.len() - 1 });
        }
    }

    fn start(&mut self, who: usize) {
        let by = match self.last {
            Some((End::Of(from), End::Of(to))) if to == who => Some(from),
            _ => None,
        };
        self.working.push((who, by));
        self.chart.steps.push(Step::Start(who));
    }

    fn stop(&mut self, who: usize) {
        if let Some(at) = self.working.iter().rposition(|work| work.0 == who) {
            self.working.remove(at);
            self.chart.steps.push(Step::Stop(who));
        }
    }

    fn message(
        &mut self,
        from: End,
        to: End,
        text: String,
        dashed: bool,
        ends: (Head, Head),
        colour: Option<paint::Rgb>,
    ) {
        let (tail, head) = ends;
        self.chart.steps.push(Step::Message(Message { from, to, text, dashed, head, tail, colour }));
        self.last = Some((from, to));
    }

    fn arrow(&mut self, arrow: Arrow) {
        let mut end = |name: &str, first: bool| match name {
            "[" | "?" if first => End::Left,
            "]" | "?" => End::Right,
            name => End::Of(self.who(name)),
        };
        let (mut from, mut to) = (end(arrow.from, true), end(arrow.to, false));
        let (mut tail, mut head) = (arrow.tail, arrow.head);
        // `A <- B` goes from B to A.
        if head == Head::None && tail != Head::None {
            (from, to, tail, head) = (to, from, head, tail);
        }
        let of = |end: End| if let End::Of(who) = end { Some(who) } else { None };
        if let (true, Some(who)) = (arrow.marks.contains("**"), of(to)) {
            self.chart.steps.push(Step::Create(who));
        }
        self.message(from, to, plain(arrow.text), arrow.dashed, (tail, head), arrow.colour);
        if let (true, Some(who)) = (arrow.marks.contains("--"), of(from)) {
            self.stop(who);
        }
        if let (true, Some(who)) = (arrow.marks.contains("++"), of(to)) {
            self.start(who);
        }
        if let (true, Some(who)) = (arrow.marks.contains("!!"), of(to)) {
            self.stop(who);
            self.chart.steps.push(Step::Destroy(who));
        }
    }
}

struct Arrow<'a> {
    from: &'a str,
    to: &'a str,
    tail: Head,
    head: Head,
    dashed: bool,
    colour: Option<paint::Rgb>,
    /// `++`, `--`, `**` and `!!` after the second name.
    marks: &'a str,
    text: &'a str,
}

fn is_message(text: &str) -> bool {
    arrow(text).is_some()
}

/// A name at the beginning, and what follows it.
fn name(text: &str, first: bool) -> Option<(&str, &str)> {
    if let Some(rest) = text.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some((&text[..end + 2], &rest[end + 1..]));
    }
    if text.starts_with(if first { ['[', '?'] } else { [']', '?'] }) {
        return Some((&text[..1], &text[1..]));
    }
    let stop =
        |letter: char| letter.is_whitespace() || matches!(letter, '-' | '<' | '>' | ':' | '\\' | '/' | '"' | '[' | ']');
    let end = text.find(stop).unwrap_or(text.len());
    // `Bob++`
    let end = text[..end].find("++").or(text[..end].find("**")).or(text[..end].find("!!")).unwrap_or(end);
    (end > 0).then(|| (&text[..end], &text[end..]))
}

fn arrow(line: &str) -> Option<Arrow<'_>> {
    let (from, rest) = name(line, true)?;
    let rest = rest.trim_start();
    let bytes = rest.as_bytes();
    let mut at = 0;
    if matches!(bytes.first(), Some(b'o' | b'x')) && matches!(bytes.get(1), Some(b'<' | b'-' | b'\\' | b'/')) {
        at = 1;
    }
    let mut colour = None;
    let mut dashes = 0;
    let (mut shaft, mut after) = (None, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'-' => {
                shaft.get_or_insert(at);
                dashes += 1;
                at += 1;
                after = at;
            }
            b'[' if dashes > 0 => {
                let end = rest[at..].find(']')? + at;
                colour = rest[at + 1..end].split(',').find_map(paint::read);
                at = end + 1;
                after = at;
            }
            b'<' | b'>' | b'\\' | b'/' => at += 1,
            b'o' | b'x'
                if dashes > 0 && bytes.get(at + 1).is_none_or(|next| matches!(next, b' ' | b'\t' | b']' | b'"')) =>
            {
                at += 1;
                break;
            }
            _ => break,
        }
    }
    let shaft = shaft?;
    let head = |signs: &str| match signs {
        "" => Head::None,
        signs if signs.contains('x') => Head::Cross,
        signs if signs.contains('o') => Head::Circle,
        ">>" | "<<" => Head::Open,
        signs if signs.contains(['>', '<']) => Head::Arrow,
        signs if signs.contains('\\') => Head::HalfTop,
        _ => Head::HalfBottom,
    };
    let (tail, head) = (head(&rest[..shaft]), head(&rest[after..at]));
    let (to, rest) = name(rest[at..].trim_start(), false)?;
    // `"Bob" as B` names somebody on the way: the name is enough.
    let (marks, text) = rest.split_once(':').unwrap_or((rest, ""));
    let marks = marks.trim();
    let known = |part: &str| part.starts_with(['+', '-', '*', '!', '#']);
    if !marks.split_whitespace().all(known) {
        return None;
    }
    Some(Arrow { from, to, tail, head, dashed: dashes > 1, colour, marks, text: text.trim() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(source: &str) -> Chart {
        read(&Page::read(source).unwrap()).unwrap_or_else(|mistake| panic!("{mistake:?}"))
    }

    fn messages(chart: &Chart) -> Vec<&Message> {
        chart
            .steps
            .iter()
            .filter_map(|step| if let Step::Message(message) = step { Some(message) } else { None })
            .collect()
    }

    #[test]
    fn arrows() {
        let chart = chart(
            "Alice -> Bob: Привет\nBob --> Alice : ok\nAlice->>\"Long one\": x\nBob <- Alice\nBob ->x Alice\nAlice ->o Bob\n\
             Alice <-> Bob\nAlice -[#red]-> Bob: r\n[-> Alice : in\nAlice ->] : out\nAlice -\\ Bob",
        );
        let all = messages(&chart);
        assert_eq!(all.len(), 11);
        assert_eq!(chart.people.len(), 3);
        assert!(all[1].dashed && all[1].text == "ok");
        assert_eq!(all[2].head, Head::Open);
        assert_eq!((all[3].from, all[3].to), (End::Of(0), End::Of(1)));
        assert_eq!([all[4].head, all[5].head, all[6].tail], [Head::Cross, Head::Circle, Head::Arrow]);
        assert_eq!(all[7].colour, Some([255, 0, 0]));
        assert_eq!((all[8].from, all[9].to), (End::Left, End::Right));
        assert_eq!(all[10].head, Head::HalfTop);
    }

    #[test]
    fn everything_else() {
        let chart = chart(
            "actor \"Иван\" as I #red\nparticipant S <<server>>\nbox \"in\" #LightBlue\ndatabase D\nend box\nautonumber 5 10\n\
             I -> S ++ : a\nS -> D ** : new\nnote right: beside\nnote over I, D\ntwo\nlines\nend note\nalt yes\nS -> S : self\n\
             else no\nref over I, S : see\nend\ngroup Mine [text]\nend\n== part ==\n... later ...\nreturn done\ndestroy D",
        );
        assert_eq!(chart.people.len(), 3);
        assert_eq!(chart.people[0].name, "Иван");
        assert_eq!(chart.people[1].name, "«server»\nS");
        assert_eq!(chart.groups.len(), 1);
        let has = |test: fn(&Step) -> bool| assert!(chart.steps.iter().any(test));
        has(|step| matches!(step, Step::Create(2)));
        has(|step| matches!(step, Step::Note { side: Side::Right(2), .. }));
        has(|step| matches!(step, Step::Note { side: Side::Over(0, 2), text } if text == "two\nlines"));
        has(|step| matches!(step, Step::Open { word, text } if word == "Mine" && text == "text"));
        has(|step| matches!(step, Step::Number(Some((5.0, 10.0)))));
        has(|step| matches!(step, Step::Message(m) if m.text == "done" && m.dashed && m.to == End::Of(0)));
    }

    #[test]
    fn says_where_it_is_wrong() {
        let page = Page::read("A -> B\n\nwhat is this").unwrap();
        assert_eq!(read(&page).unwrap_err().line, Some(2));
    }
}

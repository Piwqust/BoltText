//! js-sequence-diagrams: `Title:`, `participant`, `A->B: text` with its four arrows, and notes.

use super::{Chart, End, Head, Message, Person, Side, Step};
use crate::{Drawing, Mistake, Style};

pub fn draw(source: &str, style: &Style) -> Result<Drawing, Mistake> {
    let chart = read(source)?;
    if chart.people.is_empty() {
        return Err(Mistake::empty());
    }
    Ok(super::draw(&chart, style))
}

/// Names people as they are written, and as they are shown when `participant` gave them another name.
#[derive(Default)]
struct Names(Vec<(String, usize)>);

impl Names {
    fn find(&mut self, chart: &mut Chart, name: &str) -> usize {
        let name = name.trim().trim_matches('"').trim();
        if let Some((_, at)) = self.0.iter().find(|(known, _)| known == name) {
            return *at;
        }
        self.add(chart, name, name)
    }

    fn add(&mut self, chart: &mut Chart, name: &str, shown: &str) -> usize {
        chart.people.push(Person { name: shown.to_string(), ..Person::default() });
        self.0.push((name.to_string(), chart.people.len() - 1));
        chart.people.len() - 1
    }
}

fn read(source: &str) -> Result<Chart, Mistake> {
    let mut chart = Chart::default();
    let mut names = Names::default();
    for (at, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (order, text) = match line.split_once(':') {
            Some((order, text)) => (order.trim(), text.trim()),
            None => (line, ""),
        };
        if order.eq_ignore_ascii_case("title") {
            chart.title = Some(text.to_string());
        } else if let Some(who) = after(line, "participant") {
            let who = who.trim_end_matches(':');
            // `participant Long name as L`: the short name comes last.
            match who.rsplit_once(" as ") {
                Some((shown, name)) if !name.trim().is_empty() => {
                    let shown = shown.trim().trim_matches('"');
                    if !names.0.iter().any(|(known, _)| known == name.trim()) {
                        names.add(&mut chart, name.trim(), shown);
                    }
                }
                _ if who.trim().is_empty() => return Err(Mistake::at(at, "participant who?", "participant — кто?")),
                _ => _ = names.find(&mut chart, who),
            }
        } else if let Some(place) = after(order, "note") {
            let side = if let Some(who) = after(place, "left of") {
                Side::Left(one(who, &mut names, &mut chart, at)?)
            } else if let Some(who) = after(place, "right of") {
                Side::Right(one(who, &mut names, &mut chart, at)?)
            } else if let Some(who) = after(place, "over") {
                let (first, last) = who.split_once(',').unwrap_or((who, who));
                let first = one(first, &mut names, &mut chart, at)?;
                let last = one(last, &mut names, &mut chart, at)?;
                Side::Over(first.min(last), first.max(last))
            } else {
                return Err(nowhere(at));
            };
            chart.steps.push(Step::Note { side, text: text.to_string() });
        } else if let Some((from, dashed, head, to)) = arrow(order) {
            let from = one(from, &mut names, &mut chart, at)?;
            let to = one(to, &mut names, &mut chart, at)?;
            let (from, to, text) = (End::Of(from), End::Of(to), text.to_string());
            chart.steps.push(Step::Message(Message { from, to, text, dashed, head, tail: Head::None, colour: None }));
        } else {
            return Err(Mistake::at(
                at,
                "expected something like A->B: text",
                "здесь должно быть что-то вроде A->B: текст",
            ));
        }
    }
    Ok(chart)
}

/// A note that does not say whose it is.
pub fn nowhere(line: usize) -> Mistake {
    Mistake::at(
        line,
        "a note is left of, right of or over somebody",
        "заметка стоит left of, right of или over: слева, справа или над кем-то",
    )
}

fn one(name: &str, names: &mut Names, chart: &mut Chart, line: usize) -> Result<usize, Mistake> {
    if name.trim().is_empty() {
        return Err(Mistake::at(line, "a name is missing", "не хватает имени"));
    }
    Ok(names.find(chart, name))
}

/// What follows `word` at the beginning of `text`, whichever case it has.
pub fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let head = text.get(..word.len())?;
    let rest = &text[word.len()..];
    let ends = rest.is_empty() || rest.starts_with([' ', '\t']);
    (head.eq_ignore_ascii_case(word) && ends).then(|| rest.trim())
}

/// `A->B` into its two sides and the line between them.
fn arrow(text: &str) -> Option<(&str, bool, Head, &str)> {
    let at = text.find('-')?;
    let rest = &text[at + 1..];
    let (dashed, rest) = rest.strip_prefix('-').map_or((false, rest), |rest| (true, rest));
    let (head, to) = if let Some(to) = rest.strip_prefix(">>") {
        (Head::Open, to)
    } else if let Some(to) = rest.strip_prefix('>') {
        (Head::Arrow, to)
    } else {
        (Head::None, rest)
    };
    Some((&text[..at], dashed, head, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_everything_the_language_has() {
        let chart = read(
            "Title: Привет\n# note to self\nparticipant Андрей Китаев as A\nA->B: раз\\nдва\nB-->A: b\nA->>C: c\n\
             C-->>C: d\nNote left of A: слева\nNote right of B: r\nnote over A,C: o",
        )
        .unwrap();
        assert_eq!(chart.title.as_deref(), Some("Привет"));
        let names: Vec<_> = chart.people.iter().map(|person| person.name.as_str()).collect();
        assert_eq!(names, ["Андрей Китаев", "B", "C"]);
        assert_eq!(chart.steps.len(), 7);
        assert!(matches!(&chart.steps[3], Step::Message(m) if m.dashed && m.head == Head::Open && m.from == m.to));
        assert!(matches!(chart.steps[6], Step::Note { side: Side::Over(0, 2), .. }));
    }

    #[test]
    fn says_where_it_is_wrong() {
        assert_eq!(read("A->B: x\nwhat").unwrap_err().line, Some(1));
        assert_eq!(read("Note under A: x").unwrap_err().line, Some(0));
        assert!(read("A->").is_err());
    }
}

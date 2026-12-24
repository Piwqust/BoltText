//! PlantUML without PlantUML: the common part of sequence, class, use case, component, deployment, state, activity and
//! mind map diagrams, read here and drawn like the others. Nothing is sent anywhere, and no Java is needed.

mod activity;
mod boxes;
mod class;
mod flow;
mod mind;
mod sequence;
mod state;

use mermaid_svg::ast::FlowDirection;

use crate::{Drawing, Mistake, Style};

/// Deeper than anybody nests what he wants to see.
const DEEP: usize = 60;

pub fn draw(source: &str, style: &Style) -> Result<Drawing, Mistake> {
    let page = Page::read(source)?;
    if page.lines.is_empty() {
        return Err(Mistake::empty());
    }
    let mut deep = 0usize;
    for line in &page.lines {
        if line.text.starts_with('}') {
            deep = deep.saturating_sub(1);
        }
        deep += line.text.ends_with('{') as usize;
        if deep > DEEP {
            return Err(Mistake::too_deep(line.at));
        }
    }
    match page.guess() {
        Guess::Mind => mind::draw(&page, style),
        Guess::Activity => activity::draw(&page, style),
        Guess::State => state::draw(&page, style),
        Guess::Class => class::draw(&page, style),
        Guess::Boxes => boxes::draw(&page, style),
        Guess::Sequence => sequence::draw(&page, style),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Guess {
    Sequence,
    Class,
    State,
    Activity,
    Boxes,
    Mind,
}

struct Line {
    /// In the source, from zero.
    at: usize,
    text: String,
}

/// The source without comments and without what only says how it should look.
struct Page {
    title: String,
    lines: Vec<Line>,
    direction: FlowDirection,
    mind: bool,
}

impl Page {
    fn read(source: &str) -> Result<Self, Mistake> {
        let mut page = Self { title: String::new(), lines: Vec::new(), direction: FlowDirection::TopDown, mind: false };
        let mut comment = false;
        // What ends the block that is being passed over, and whether it is the title.
        let mut until: Option<(&str, bool)> = None;
        for (at, line) in source.lines().enumerate() {
            let mut line = line.trim().to_string();
            loop {
                if comment {
                    let Some(end) = line.find("'/") else {
                        line.clear();
                        break;
                    };
                    line = line[end + 2..].trim().to_string();
                    comment = false;
                }
                let Some(start) = line.find("/'") else { break };
                let rest = line.split_off(start);
                match rest.find("'/") {
                    Some(end) => line.push_str(&rest[end + 2..]),
                    None => {
                        comment = true;
                        break;
                    }
                }
            }
            let line = line.trim();
            if line.is_empty() || line.starts_with('\'') {
                continue;
            }
            let small = line.to_lowercase();
            if let Some((end, title)) = until {
                if small.starts_with(end) || end == "end title" && small == "endtitle" {
                    until = None;
                } else if title {
                    page.title.push_str(line);
                    page.title.push('\n');
                }
                continue;
            }
            if let Some(kind) = small.strip_prefix("@start") {
                let kind = kind.split_whitespace().next().unwrap_or_default();
                match kind.split('(').next().unwrap_or_default() {
                    "uml" => {}
                    "mindmap" => page.mind = true,
                    kind => {
                        return Err(Mistake::at(
                            at,
                            &format!("PlantUML diagrams of the kind {kind} are not supported"),
                            &format!("схемы PlantUML вида {kind} не поддерживаются"),
                        ));
                    }
                }
                continue;
            }
            if small.starts_with("@end") {
                break;
            }
            let first = small.split([' ', '\t', '{']).next().unwrap_or_default();
            match first {
                "skinparam" | "skinparamlocked" if line.ends_with('{') => until = Some(("}", false)),
                "skinparam" | "hide" | "show" | "remove" | "restore" | "scale" | "skin" | "sprite" | "caption"
                | "newpage" | "allowmixing" | "allow_mixing" | "mainframe" | "footbox" | "page" | "set" => {}
                "<style>" => until = Some(("</style>", false)),
                "header" | "footer" | "legend" if small == first || first == "legend" => {
                    until = Some((if first == "legend" { "end" } else { "end " }, false));
                }
                "header" | "footer" => {}
                "center" | "left" | "right" if small.ends_with("header") || small.ends_with("footer") => {}
                "title" if small == "title" => until = Some(("end title", true)),
                "title" => page.title = line["title".len()..].trim().to_string(),
                _ if small == "left to right direction" => page.direction = FlowDirection::LeftRight,
                _ if small == "top to bottom direction" => page.direction = FlowDirection::TopDown,
                _ if line.starts_with('!') => {}
                _ => page.lines.push(Line { at, text: line.to_string() }),
            }
        }
        page.title = plain(page.title.trim());
        Ok(page)
    }

    /// PlantUML has no word for the kind of a diagram: what is in it tells.
    fn guess(&self) -> Guess {
        if self.mind {
            return Guess::Mind;
        }
        let texts = || self.lines.iter().map(|line| line.text.as_str());
        let first = |line: &str| line.split([' ', '\t', '{', '(']).next().unwrap_or_default().to_lowercase();
        let activity = |line: &str| {
            let small = line.to_lowercase();
            matches!(small.as_str(), "start" | "stop" | "repeat" | "fork" | "split")
                || line.starts_with(':') && line.ends_with(';')
                || small.starts_with("if (") && small.contains("then")
                || small.starts_with("while (")
        };
        if texts().any(activity) {
            return Guess::Activity;
        }
        if texts().any(|line| line.starts_with("(*)") || line.ends_with("(*)")) {
            return Guess::Activity;
        }
        if texts().any(|line| line.contains("[*]") || first(line) == "state") {
            return Guess::State;
        }
        const PEOPLE: [&str; 8] =
            ["participant", "actor", "boundary", "control", "entity", "database", "collections", "queue"];
        if texts().any(|line| matches!(first(line).as_str(), "participant" | "autonumber" | "activate" | "alt" | "box"))
        {
            return Guess::Sequence;
        }
        const CLASSES: [&str; 9] =
            ["class", "abstract", "enum", "annotation", "object", "struct", "exception", "protocol", "metaclass"];
        const THINGS: [&str; 20] = [
            "usecase",
            "component",
            "node",
            "cloud",
            "folder",
            "frame",
            "artifact",
            "rectangle",
            "storage",
            "agent",
            "card",
            "file",
            "stack",
            "person",
            "hexagon",
            "label",
            "process",
            "action",
            "port",
            "container",
        ];
        if texts().any(|line| CLASSES.contains(&first(line).as_str())) {
            return Guess::Class;
        }
        let thing = |line: &str| {
            let head = line.split(" : ").next().unwrap_or_default();
            let head = head.trim_start();
            THINGS.contains(&first(line).as_str())
                || head.starts_with("()")
                || head.starts_with('(') && head.contains(')')
                || head.starts_with(':') && head[1..].contains(':')
                || flow::link(head).is_some_and(|link| {
                    [link.from, link.to].iter().any(|end| {
                        let end = end.trim();
                        end.starts_with('(') && end.contains(')')
                            || end.starts_with('[') && end.contains(']') && !end.starts_with("[-")
                            || end.starts_with(':') && end.ends_with(':') && end.len() > 2
                    })
                })
                || head.starts_with('[') && head.contains(']') && !head.starts_with("[-") && !head.starts_with("[<")
        };
        if texts().any(thing) {
            return Guess::Boxes;
        }
        let relation = |line: &str| {
            flow::link(line).is_some_and(|link| {
                link.tail.contains(['|', '*', '#', '+', '^', 'o']) || link.head.contains(['|', '*', '#', '+', '^', 'o'])
            }) && !line.contains("->o")
                && !line.contains("o<-")
        };
        if texts().any(|line| first(line) == "interface" || relation(line)) {
            return Guess::Class;
        }
        // A group of things, and people only with lines to things.
        if texts().any(|line| first(line) == "package" || PEOPLE.contains(&first(line).as_str()) && line.ends_with('{'))
        {
            return Guess::Boxes;
        }
        Guess::Sequence
    }
}

/// Text without the marks for bold, italic and the like, and without icons.
fn plain(text: &str) -> String {
    let mut out = text.to_string();
    for mark in ["**", "\"\"", "//", "~~"] {
        while let Some(start) = out.find(mark) {
            let after = start + mark.len();
            // The slashes of an address stay.
            if mark == "//" && out[..start].ends_with(':') {
                break;
            }
            let Some(end) = out[after..].find(mark) else { break };
            out.replace_range(after + end..after + end + mark.len(), "");
            out.replace_range(start..after, "");
        }
    }
    for open in ["<&", "<$"] {
        while let Some(start) = out.find(open) {
            let Some(end) = out[start..].find('>') else { break };
            out.replace_range(start..start + end + 1, "");
        }
    }
    out
}

/// `"Long name" as L`, `L as "Long name"`, `"Long name"` or `Name`: the name things are called by and the one shown.
fn named(text: &str) -> (String, String) {
    let text = text.trim();
    let bare = |part: &str| part.trim().trim_matches('"').to_string();
    if let Some((one, two)) = split_as(text) {
        let (one, two) = (one.trim(), two.trim());
        return if two.starts_with('"') { (bare(one), bare(two)) } else { (bare(two), bare(one)) };
    }
    (bare(text), bare(text))
}

/// At the word `as` outside of quotes.
fn split_as(text: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (at, letter) in text.char_indices() {
        if letter == '"' {
            quoted = !quoted;
        } else if !quoted && letter == ' ' && text[at..].get(..4).is_some_and(|word| word.eq_ignore_ascii_case(" as "))
        {
            return Some((&text[..at], &text[at + 4..]));
        }
    }
    None
}

/// Where a word stands, whichever case it has. A lower-case copy of the text would not do: `İ` gets longer in it.
fn find(text: &str, word: &str) -> Option<usize> {
    let mut places = text.char_indices().map(|(at, _)| at);
    places.find(|at| text.get(*at..*at + word.len()).is_some_and(|part| part.eq_ignore_ascii_case(word)))
}

/// Takes `<<stereotype>>` and `#colour` out of the end of a declaration.
fn trim_marks(text: &str) -> (String, Option<String>, Option<crate::paint::Rgb>) {
    let mut text = text.to_string();
    let mut stereotype = None;
    while let (Some(start), Some(end)) = (text.find("<<"), text.rfind(">>")) {
        if end < start {
            break;
        }
        let inside = text[start + 2..end].trim();
        // `(S,#FF7700) Singleton`: the letter in the circle is not drawn.
        let inside = inside.split_once(')').filter(|_| inside.starts_with('(')).map_or(inside, |part| part.1);
        let inside = inside.replace(">><<", ", ").replace(">> <<", ", ");
        stereotype = Some(inside.trim().to_string()).filter(|word| !word.is_empty());
        text.replace_range(start..end + 2, " ");
    }
    let mut colour = None;
    let outside = text.rfind('"').map_or(0, |at| at + 1);
    if let Some(at) = text[outside..].find('#').map(|at| at + outside) {
        let word = text[at..].split([' ', '\t', '{', ';']).next().unwrap_or_default().to_string();
        // `#line:red` and `#white/yellow` have more than one colour.
        let first = word.trim_start_matches('#').split(['/', '|', '\\', '-', ':']).next().unwrap_or_default();
        colour = crate::paint::read(&format!("#{first}"));
        text.replace_range(at..at + word.len(), "");
    }
    (text.trim().to_string(), stereotype, colour)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(source: &str) -> Guess {
        Page::read(source).unwrap().guess()
    }

    #[test]
    fn kinds_are_guessed() {
        assert_eq!(guess("Alice -> Bob: hi"), Guess::Sequence);
        assert_eq!(guess("actor A\ndatabase B\nA -> B"), Guess::Sequence);
        assert_eq!(guess("A <|-- B"), Guess::Class);
        assert_eq!(guess("interface I\nI <|.. B"), Guess::Class);
        assert_eq!(guess("[*] --> A"), Guess::State);
        assert_eq!(guess(":User: --> (Use it)"), Guess::Boxes);
        assert_eq!(guess("actor U\nU --> (Use it)"), Guess::Boxes);
        assert_eq!(guess("[A] --> [B]"), Guess::Boxes);
        assert_eq!(guess("package \"x\" {\n[A]\n}"), Guess::Boxes);
        assert_eq!(guess("start\n:x;"), Guess::Activity);
        assert_eq!(guess("@startmindmap\n* a"), Guess::Mind);
        assert_eq!(guess("[-> A: x"), Guess::Sequence);
    }

    #[test]
    fn comments_and_looks_go() {
        let page = Page::read(
            "@startuml x\n' one\n/' two\nthree '/\nskinparam a b\nskinparam c {\n d e\n}\n!theme x\ntitle **T**\nA -> B /' in '/ : t\n@enduml\nafter",
        )
        .unwrap();
        assert_eq!(page.title, "T");
        assert_eq!(page.lines.len(), 1);
        assert_eq!((page.lines[0].at, page.lines[0].text.as_str()), (10, "A -> B  : t"));
        assert!(Page::read("@startsalt").is_err());
    }

    #[test]
    fn names_and_marks() {
        assert_eq!(named("\"Long as name\" as L"), ("L".into(), "Long as name".into()));
        assert_eq!(named("L as \"Long\""), ("L".into(), "Long".into()));
        assert_eq!(named("Имя"), ("Имя".into(), "Имя".into()));
        let (text, stereotype, colour) = trim_marks("Foo << (S,#FF7700) Single >> #pink");
        assert_eq!((text.as_str(), stereotype.as_deref()), ("Foo", Some("Single")));
        assert_eq!(colour, Some([255, 192, 203]));
        assert_eq!(plain("a **b** //c// http://d <&key> ~"), "a b c http://d  ~");
        assert_eq!(find("İİ left OF Б", " of "), Some(9));
        for source in ["class Б\nnote İ of Б : x", "[Б]\nnote İ of [Б] : x", "[*] --> Б\nnote İ of Б : x"] {
            assert!(crate::draw(crate::Kind::PlantUml, source, &crate::tests::light()).is_ok(), "{source}");
        }
    }
}

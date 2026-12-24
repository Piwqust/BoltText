//! From lines to steps inside of steps.

use super::super::{Line, Page, plain, trim_marks};
use crate::{Mistake, paint::Rgb, sequence::js::after};

#[derive(Debug, PartialEq)]
pub enum Item {
    Start,
    /// A circle around a dot, or around a cross.
    Stop,
    End,
    /// The way ends without a sign.
    Detach,
    Break,
    Action {
        text: String,
        colour: Option<Rgb>,
    },
    /// A small circle with a letter.
    Spot(String),
    /// What stands beside the next arrow.
    Arrow(String),
    Note {
        left: bool,
        text: String,
    },
    If {
        question: String,
        yes: (String, Vec<Item>),
        no: (String, Vec<Item>),
    },
    Switch {
        question: String,
        cases: Vec<(String, Vec<Item>)>,
    },
    While {
        question: String,
        yes: String,
        no: String,
        items: Vec<Item>,
        back: Option<String>,
    },
    Repeat {
        items: Vec<Item>,
        question: String,
        yes: String,
        no: String,
        back: Option<String>,
    },
    /// Side by side at the same time; a split has thin lines.
    Fork {
        thin: bool,
        ways: Vec<Vec<Item>>,
    },
    Frame {
        name: String,
        items: Vec<Item>,
    },
}

/// Deeper than anybody writes by hand.
const DEEP: usize = 40;

struct Reader<'a> {
    lines: &'a [Line],
    at: usize,
    deep: usize,
}

pub fn read(page: &Page) -> Result<Vec<Item>, Mistake> {
    let mut reader = Reader { lines: &page.lines, at: 0, deep: 0 };
    let items = reader.items()?;
    match reader.now() {
        Some(text) => Err(Mistake::at(
            reader.line(),
            &format!("{} has no beginning", short(text)),
            &format!("у {} нет начала", short(text)),
        )),
        None => Ok(items),
    }
}

fn old(line: usize) -> Mistake {
    Mistake::at(
        line,
        "the old activity syntax with (*) is not supported: use start and :step;",
        "старая запись с (*) не поддерживается: пишите start и :шаг;",
    )
}

fn short(text: &str) -> String {
    text.chars().take(30).collect()
}

fn word(text: &str) -> String {
    text.split([' ', '\t', '(', '{', ':', ';']).next().unwrap_or_default().to_lowercase()
}

/// `(no) elseif (b) then (yes)` into what stands before the word and the rest.
fn before(text: &str) -> (&str, &str) {
    let rest = text.strip_prefix('(').and_then(|text| text.split_once(')'));
    rest.map(|(said, rest)| (said, rest.trim())).filter(|(_, rest)| word(rest) == "elseif").unwrap_or(("", text))
}

/// Words that belong to something around them.
fn closes(text: &str) -> bool {
    let (_, text) = before(text);
    let small = text.to_lowercase();
    matches!(
        word(text).as_str(),
        "else" | "elseif" | "endif" | "endwhile" | "backward" | "case" | "endswitch" | "}" | "end" | "again"
    ) && small != "end"
        || small.starts_with("repeat while")
        || small.starts_with("repeatwhile")
        || matches!(
            small.as_str(),
            "fork again" | "split again" | "forkagain" | "splitagain" | "endfork" | "endsplit" | "endmerge"
        )
}

/// `if (a) then (b)` as `if`, `a`, `then`, `b`.
fn parts(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('(') {
        let mut deep = 0;
        let end = rest[start..].char_indices().find(|(_, letter)| {
            deep += match letter {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            deep == 0
        });
        let (inside, next) = match end {
            Some((end, _)) => (&rest[start + 1..start + end], &rest[start + end + 1..]),
            None => (&rest[start + 1..], ""),
        };
        out.push((rest[..start].trim().to_lowercase(), plain(inside.trim())));
        rest = next;
    }
    if !rest.trim().is_empty() {
        out.push((rest.trim().to_lowercase(), String::new()));
    }
    out
}

fn said(parts: &[(String, String)], words: &[&str]) -> String {
    parts.iter().find(|(word, _)| words.contains(&word.as_str())).map(|part| part.1.clone()).unwrap_or_default()
}

impl Reader<'_> {
    fn now(&self) -> Option<&str> {
        self.lines.get(self.at).map(|line| line.text.as_str())
    }

    fn line(&self) -> usize {
        self.lines.get(self.at).or(self.lines.last()).map_or(0, |line| line.at)
    }

    /// The next line if it begins with one of `words`, and goes on to the one after it.
    fn take(&mut self, words: &[&str]) -> Option<String> {
        let text = self.now()?;
        let small = text.to_lowercase();
        let found = words.iter().any(|word| {
            small.strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '(', ';', '{', '\t']))
        });
        let text = found.then(|| text.to_string())?;
        self.at += 1;
        Some(text)
    }

    /// All steps up to something that belongs to what is around them.
    fn items(&mut self) -> Result<Vec<Item>, Mistake> {
        self.deep += 1;
        if self.deep > DEEP {
            return Err(Mistake::too_deep(self.line()));
        }
        let mut items = Vec::new();
        // The steps of the lane that is open.
        let mut lane: Option<(String, Vec<Item>)> = None;
        while let Some(text) = self.now() {
            if closes(text) {
                break;
            }
            if text.starts_with('|') && text.len() > 1 && text.ends_with('|') {
                let name = text.trim_matches('|').rsplit('|').next().unwrap_or_default().trim().to_string();
                self.at += 1;
                if let Some((name, inside)) = lane.take() {
                    items.push(Item::Frame { name, items: inside });
                }
                lane = Some((plain(&name), Vec::new()));
                continue;
            }
            let item = self.item()?;
            lane.as_mut().map_or(&mut items, |lane| &mut lane.1).extend(item);
        }
        if let Some((name, inside)) = lane {
            items.push(Item::Frame { name, items: inside });
        }
        self.deep -= 1;
        Ok(items)
    }

    fn item(&mut self) -> Result<Option<Item>, Mistake> {
        let (at, text) = (self.line(), self.now().unwrap_or_default().to_string());
        let small = text.trim_end_matches(';').trim().to_lowercase();
        self.at += 1;
        Ok(Some(match small.as_str() {
            "start" => Item::Start,
            "stop" => Item::Stop,
            "end" => Item::End,
            "kill" | "detach" => Item::Detach,
            "break" => Item::Break,
            _ if text.starts_with(':') || text.starts_with('#') && text.contains(':') => {
                let (colour, text) = match text.strip_prefix(':') {
                    Some(text) => (None, text.to_string()),
                    None => {
                        let (colour, text) = text.split_once(':').unwrap_or(("", &text));
                        (trim_marks(colour).2, text.to_string())
                    }
                };
                Item::Action { text: self.action(text), colour }
            }
            _ if text.starts_with("->") || text.starts_with("-[") => {
                let text = text.split_once('>').map_or("", |part| part.1);
                Item::Arrow(plain(text.trim().trim_end_matches(';')))
            }
            _ if text.starts_with('(') && text.ends_with(')') && text.chars().count() <= 6 => {
                if text == "(*)" {
                    return Err(old(at));
                }
                Item::Spot(text[1..text.len() - 1].to_string())
            }
            _ if text.starts_with("(*)") || text.contains("-->") => {
                return Err(old(at));
            }
            _ => match word(&text).as_str() {
                "if" => self.choice(&text)?,
                "switch" => {
                    let question = parts(&text).into_iter().next().map(|part| part.1).unwrap_or_default();
                    let mut cases = Vec::new();
                    while let Some(case) = self.take(&["case"]) {
                        let label = parts(&case).into_iter().next().map(|part| part.1).unwrap_or_default();
                        cases.push((label, self.items()?));
                    }
                    self.take(&["endswitch"]);
                    if cases.is_empty() {
                        return Err(Mistake::at(at, "a switch needs a case", "для switch нужен хотя бы один case"));
                    }
                    Item::Switch { question, cases }
                }
                "while" => {
                    let all = parts(&text);
                    let items = self.items()?;
                    let back = self.backward();
                    let end = self.take(&["endwhile", "end while"]).unwrap_or_default();
                    Item::While {
                        question: said(&all, &["while"]),
                        yes: said(&all, &["is", "equals"]),
                        no: parts(&end).into_iter().next().map(|part| part.1).unwrap_or_default(),
                        items,
                        back,
                    }
                }
                "repeat" => {
                    let mut items = Vec::new();
                    // `repeat :first step;`
                    if let Some(first) = text.get(6..).map(str::trim).and_then(|rest| rest.strip_prefix(':')) {
                        items.push(Item::Action { text: self.action(first.to_string()), colour: None });
                    }
                    items.extend(self.items()?);
                    let back = self.backward();
                    let end = self.take(&["repeat while", "repeatwhile"]).unwrap_or_default();
                    let all = parts(&end);
                    Item::Repeat {
                        items,
                        question: said(&all, &["repeat while", "repeatwhile"]),
                        yes: said(&all, &["is", "equals"]),
                        no: said(&all, &["not"]),
                        back,
                    }
                }
                kind @ ("fork" | "split") => {
                    let (again, end) = match kind {
                        "fork" => (["fork again", "forkagain"], ["end fork", "endfork", "end merge", "endmerge"]),
                        _ => (["split again", "splitagain"], ["end split", "endsplit", "end split", "endsplit"]),
                    };
                    let mut ways = vec![self.items()?];
                    while self.take(&again).is_some() {
                        ways.push(self.items()?);
                    }
                    self.take(&end);
                    Item::Fork { thin: kind == "split", ways }
                }
                kind @ ("partition" | "group" | "package" | "rectangle" | "card")
                    if text.ends_with('{') || kind == "group" =>
                {
                    let (name, ..) = trim_marks(text[kind.len()..].trim().trim_end_matches('{'));
                    let items = self.items()?;
                    self.take(&["}", "end group", "endgroup"]);
                    Item::Frame { name: plain(name.trim_matches('"')), items }
                }
                "note" | "floating" => {
                    let rest = after(&text, "floating").unwrap_or(&text);
                    let rest = after(rest, "note").unwrap_or_default();
                    let left = rest.to_lowercase().starts_with("left");
                    let said = match rest.split_once(':') {
                        Some((_, said)) => plain(said.trim()),
                        None => {
                            let mut all = Vec::new();
                            while let Some(line) = self.now() {
                                let end = line.to_lowercase().replace(' ', "") == "endnote";
                                if !end {
                                    all.push(plain(line));
                                }
                                self.at += 1;
                                if end {
                                    break;
                                }
                            }
                            all.join("\n")
                        }
                    };
                    Item::Note { left, text: said }
                }
                _ => {
                    return Err(Mistake::at(
                        at,
                        "expected a step like :text; or a word like if, while, fork",
                        "здесь должен быть шаг вида :текст; или слово вроде if, while, fork",
                    ));
                }
            },
        }))
    }

    /// The text of a step, over as many lines as it takes to its end.
    fn action(&mut self, first: String) -> String {
        const ENDS: [char; 8] = [';', '|', '<', '>', '/', '\\', ']', '}'];
        let mut all = first;
        while !all.ends_with(ENDS) {
            let Some(line) = self.now() else { break };
            all.push('\n');
            all.push_str(line);
            self.at += 1;
        }
        let text = all.strip_suffix(ENDS).unwrap_or(&all);
        plain(text.trim())
    }

    fn backward(&mut self) -> Option<String> {
        let text = self.take(&["backward"]).or_else(|| {
            // The colon comes right after the word.
            let text = self.now().filter(|text| text.to_lowercase().starts_with("backward"))?.to_string();
            self.at += 1;
            Some(text)
        })?;
        let text = text.split_once(':').map_or("", |part| part.1).to_string();
        Some(self.action(text))
    }

    /// After `if` or `elseif`.
    fn choice(&mut self, text: &str) -> Result<Item, Mistake> {
        let all = parts(text);
        let question = said(&all, &["if", "elseif", "else if"]);
        let label = all.iter().skip(1).map(|part| part.1.as_str()).find(|text| !text.is_empty()).unwrap_or_default();
        let yes = (label.to_string(), self.items()?);
        let (label, other) = self.now().map_or(("", ""), before);
        let (label, other) = (plain(label), other.to_string());
        let no = if matches!(word(&other).as_str(), "elseif") || other.to_lowercase().starts_with("else if") {
            self.at += 1;
            // One question inside the no of the other.
            self.deep += 1;
            if self.deep > DEEP {
                return Err(Mistake::too_deep(self.line()));
            }
            let inside = self.choice(&other)?;
            self.deep -= 1;
            (label, vec![inside])
        } else if let Some(other) = self.take(&["else"]) {
            let label = parts(&other).into_iter().next().map(|part| part.1).unwrap_or_default();
            let items = self.items()?;
            self.take(&["endif", "end if"]);
            (label, items)
        } else {
            self.take(&["endif", "end if"]);
            (String::new(), Vec::new())
        };
        Ok(Item::If { question, yes, no })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(source: &str) -> Vec<Item> {
        read(&Page::read(source).unwrap()).unwrap_or_else(|mistake| panic!("{mistake:?}"))
    }

    fn action(text: &str) -> Item {
        Item::Action { text: text.into(), colour: None }
    }

    #[test]
    fn steps_nest() {
        let all = items(
            "start\n:one\ntwo;\nif (Ready (now)?) then (yes)\n:a;\nelseif (maybe) then (well)\n:b;\nelse (no)\nstop\nendif\n\
             while (more?) is (ja)\n:c;\nbackward:d;\nendwhile (nein)\nrepeat\n:e;\nrepeat while (again?) is (y) not (n)\n\
             fork\n:f;\nfork again\n:g;\nend fork\n-> label;\n#pink:h;\nnote right: beside\nend",
        );
        assert_eq!(all[0], Item::Start);
        assert_eq!(all[1], action("one\ntwo"));
        let Item::If { question, yes, no } = &all[2] else { panic!() };
        assert_eq!((question.as_str(), yes.0.as_str(), &yes.1[0]), ("Ready (now)?", "yes", &action("a")));
        assert!(matches!(&no.1[0], Item::If { question, no, .. } if question == "maybe" && no.1 == [Item::Stop]));
        assert!(
            matches!(&all[3], Item::While { yes, no, back: Some(back), .. } if yes == "ja" && no == "nein" && back == "d")
        );
        assert!(matches!(&all[4], Item::Repeat { yes, no, items, .. } if yes == "y" && no == "n" && items.len() == 1));
        assert!(matches!(&all[5], Item::Fork { ways, thin: false } if ways.len() == 2));
        assert_eq!(all[6], Item::Arrow("label".into()));
        assert!(matches!(&all[7], Item::Action { colour: Some(_), .. }));
        assert_eq!(all[9], Item::End);
    }

    #[test]
    fn lanes_and_frames() {
        let all = items("|Клиент|\nstart\n:a;\n|#pink|Bank|\n:b;\npartition Core {\n:c;\n}\nstop");
        assert!(matches!(&all[0], Item::Frame { name, items } if name == "Клиент" && items.len() == 2));
        assert!(matches!(&all[1], Item::Frame { name, items } if name == "Bank" && items.len() == 3));
    }

    #[test]
    fn says_where_it_is_wrong() {
        let wrong = |source: &str| read(&Page::read(source).unwrap()).unwrap_err().line;
        assert_eq!(wrong("start\nendif"), Some(1));
        assert_eq!(wrong("(*) --> \"a\""), Some(0));
        assert_eq!(wrong("start\nhello"), Some(1));
    }
}

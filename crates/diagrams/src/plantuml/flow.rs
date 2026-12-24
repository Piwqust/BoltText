//! The arrows of PlantUML between two things: `A "1" *-left-> "many" B : label`.

/// An arrow taken apart. The ends are as they are written, quotes and brackets included.
#[derive(Debug, PartialEq)]
pub struct Link<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// What is at its beginning and at its end: `<|`, `*`, `>`, ...
    pub tail: &'a str,
    pub head: &'a str,
    pub dashed: bool,
    /// Written with the second thing above the first.
    pub up: bool,
    pub hidden: bool,
    pub label: &'a str,
    /// The numbers in quotes beside the ends.
    pub from_note: &'a str,
    pub to_note: &'a str,
}

const ENDS: &[u8] = b"<>|*o#x+^{}@0()\\/";

/// None when there is no arrow in the line.
pub fn link(line: &str) -> Option<Link<'_>> {
    let bytes = line.as_bytes();
    let (mut quoted, mut round, mut square) = (false, 0i32, 0i32);
    let mut start = None;
    for at in 0..bytes.len() {
        match bytes[at] {
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'(' => round += 1,
            b')' => round -= 1,
            b'[' => square += 1,
            b']' => square -= 1,
            b':' if at > 0
                && round <= 0
                && square <= 0
                && bytes[at - 1] == b' '
                && bytes.get(at + 1) == Some(&b' ') =>
            {
                return None;
            }
            b'-' | b'.' | b'=' | b'~' if round <= 0 && square <= 0 && is_arrow(bytes, at) => {
                start = Some(at);
                break;
            }
            _ => {}
        }
    }
    let first = start?;
    let mut left = first;
    while left > 0 && ENDS.contains(&bytes[left - 1]) && !closes(bytes, left - 1) {
        left -= 1;
    }
    // A letter only belongs to the arrow when it does not belong to a name.
    let letter = |at: usize| matches!(bytes[at], b'o' | b'x' | b'0');
    let apart = |byte: u8| byte.is_ascii_whitespace() || matches!(byte, b'"' | b')' | b']');
    while left < first && letter(left) && (left == 0 || !apart(bytes[left - 1])) {
        left += 1;
    }
    let mut at = first;
    let (mut up, mut hidden) = (false, false);
    while at < bytes.len() {
        match bytes[at] {
            b'-' | b'.' | b'=' | b'~' => at += 1,
            b'[' => {
                let end = line[at..].find(']')? + at;
                hidden |= line[at..end].contains("hidden");
                at = end + 1;
            }
            letter if letter.is_ascii_lowercase() => {
                let long = bytes[at..].iter().take_while(|letter| letter.is_ascii_lowercase()).count();
                let word = &line[at..at + long];
                let turn =
                    matches!(word, "u" | "up" | "d" | "do" | "down" | "l" | "le" | "left" | "r" | "ri" | "right");
                if !turn || !matches!(bytes.get(at + long), Some(b'-' | b'.' | b'=' | b'[')) {
                    break;
                }
                up |= word.starts_with('u');
                at += long;
            }
            _ => break,
        }
    }
    let shaft = at;
    while at < bytes.len() && ENDS.contains(&bytes[at]) && !opens(bytes, at) {
        at += 1;
    }
    let alone = line[at..].trim().is_empty();
    while at > shaft && letter(at - 1) && (alone || !apart(bytes[at]) && !matches!(bytes[at], b'(' | b'[' | b':')) {
        at -= 1;
    }
    let (from, from_note) = beside(line[..left].trim(), false);
    let rest = line[at..].trim();
    let (to, label) = cut_label(rest);
    let (to, to_note) = beside(to.trim(), true);
    let body = &line[first..shaft];
    let dashed = body.trim_matches(|letter: char| letter.is_ascii_lowercase()).contains(['.', '~'])
        || line[left..first].contains('.');
    Some(Link {
        from,
        to,
        tail: &line[left..first],
        head: &line[shaft..at],
        dashed,
        up,
        hidden,
        label: label.trim(),
        from_note,
        to_note,
    })
}

/// A dash inside a name is none: it is an arrow with a second sign, an end, a direction or a space beside it.
fn is_arrow(bytes: &[u8], at: usize) -> bool {
    let before = at.checked_sub(1).map(|at| bytes[at]);
    let after = bytes.get(at + 1).copied();
    let sign = |byte: Option<u8>| {
        byte.is_some_and(|byte| matches!(byte, b'-' | b'.' | b'=' | b'~' | b'>' | b'[' | b'\\' | b'/'))
    };
    let space = |byte: Option<u8>| byte.is_none_or(|byte| byte.is_ascii_whitespace());
    let end = before.is_some_and(|byte| ENDS.contains(&byte) && !byte.is_ascii_alphanumeric());
    if matches!(bytes[at], b'=' | b'~') && !sign(after) {
        return false;
    }
    sign(after)
        || end && !matches!(before, Some(b')'))
        || space(before) && (space(after) || turns(&bytes[at + 1..]) || after == Some(b'(') && !opens(bytes, at + 1))
}

/// `left-` and the like after the first dash.
fn turns(rest: &[u8]) -> bool {
    [&b"up-"[..], b"down-", b"left-", b"right-", b"u-", b"d-", b"l-", b"r-", b"up.", b"down.", b"left.", b"right."]
        .iter()
        .any(|word| rest.starts_with(word))
}

/// The bracket of `(Use case)-->`.
fn closes(bytes: &[u8], at: usize) -> bool {
    bytes[at] == b')' && at > 0 && bytes[at - 1] != b'(' || bytes[at] == b'}' && at > 1 && bytes[at - 1] != b' '
}

/// The bracket of `-->(Use case)`; a bare `(` before a space or a zero is the end of an arrow.
fn opens(bytes: &[u8], at: usize) -> bool {
    bytes[at] == b'(' && !matches!(bytes.get(at + 1), None | Some(b' ' | b'0' | b')'))
}

/// The number in quotes at the side of the arrow.
fn beside(text: &str, first: bool) -> (&str, &str) {
    if first
        && let Some(rest) = text.strip_prefix('"')
        && let Some((note, name)) = rest.split_once('"')
        && !name.trim().is_empty()
    {
        return (name.trim(), note);
    }
    if !first
        && let Some(rest) = text.strip_suffix('"')
        && let Some((name, note)) = rest.rsplit_once('"')
        && !name.trim().is_empty()
    {
        return (name.trim(), note);
    }
    (text, "")
}

/// At the first colon outside of quotes, brackets and `:Actor:`.
fn cut_label(text: &str) -> (&str, &str) {
    let skip = text.strip_prefix(':').and_then(|rest| rest.find(':')).map_or(0, |at| at + 2);
    let (mut quoted, mut deep) = (false, 0i32);
    for (at, letter) in text.char_indices().skip_while(|(at, _)| *at < skip) {
        match letter {
            '"' => quoted = !quoted,
            '(' | '[' if !quoted => deep += 1,
            ')' | ']' if !quoted => deep -= 1,
            ':' if !quoted && deep <= 0 => {
                // `ns::Name`
                if text[at + 1..].starts_with(':') || text[..at].ends_with(':') {
                    continue;
                }
                return (&text[..at], &text[at + 1..]);
            }
            _ => {}
        }
    }
    (text, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_come_apart() {
        let of = |line| {
            let link = link(line).unwrap_or_else(|| panic!("{line}"));
            (link.from, link.tail, link.head, link.to, link.label)
        };
        assert_eq!(of("A --> B : text"), ("A", "", ">", "B", "text"));
        assert_eq!(of("A<|--B"), ("A", "<|", "", "B", ""));
        assert_eq!(of("Animal <|-down- Duck"), ("Animal", "<|", "", "Duck", ""));
        assert_eq!(of("Zoo o-- Dog"), ("Zoo", "o", "", "Dog", ""));
        assert_eq!(of("Zoo --o Dog"), ("Zoo", "", "o", "Dog", ""));
        assert_eq!(of("Foo--Bar"), ("Foo", "", "", "Bar", ""));
        assert_eq!(
            of("(Use the app) ..> (Log in) : <<include>>"),
            ("(Use the app)", "", ">", "(Log in)", "<<include>>")
        );
        assert_eq!(of(":Main user: -> (Start)"), (":Main user:", "", ">", "(Start)", ""));
        assert_eq!(of("A -[#red,dashed]-> B"), ("A", "", ">", "B", ""));
        assert_eq!(of("[one-two] --> [Б]: x"), ("[one-two]", "", ">", "[Б]", "x"));
        assert_eq!(of("A - B"), ("A", "", "", "B", ""));
        assert_eq!(of("A -left-> :Actor: : hi"), ("A", "", ">", ":Actor:", "hi"));
        assert_eq!(of("A ()-- B"), ("A", "()", "", "B", ""));
        assert_eq!(of("[A] -( I"), ("[A]", "", "(", "I", ""));
        assert_eq!(of("a.b.C --> d.E"), ("a.b.C", "", ">", "d.E", ""));
    }

    #[test]
    fn numbers_and_dashes() {
        let one = link("Class01 \"1\" *-- \"many\" Class02 : contains").unwrap();
        assert_eq!((one.from_note, one.to_note, one.tail), ("1", "many", "*"));
        assert!(link("A ..> B").unwrap().dashed);
        assert!(!link("A --> B").unwrap().dashed);
        assert!(link("A -up-> B").unwrap().up);
        assert!(link("A -[hidden]-> B").unwrap().hidden);
        for line in ["class foo-bar", "note left : a -- b", "x", "", "-", "\"a -> b", "+method() : a"] {
            let _ = link(line);
        }
        assert_eq!(link("class foo-bar"), None);
        assert_eq!(link("Foo : name - x"), None);
    }
}

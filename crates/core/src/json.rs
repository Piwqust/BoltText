//! JSON laid out for reading, and put into one line again. Only the blanks between its parts change: every number, every
//! name and every text stays letter for letter what it is, in its order, twice if it is there twice. Whoever reads a file
//! into values and writes them anew changes 1.0 to 1 and loses the end of a long number.

/// Where the text stops being JSON, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wrong(pub usize);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// `{` or `[`
    Open(u8),
    Close(u8),
    Comma,
    Colon,
    /// A text, a number or a word, with all its letters.
    Value,
    /// To the end of its line, or between its signs. Files of settings have them, though JSON knows none.
    Comment,
}

struct Parts<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parts<'a> {
    fn next(&mut self) -> Result<Option<(Part, &'a str, usize)>, Wrong> {
        let bytes = self.text.as_bytes();
        while bytes.get(self.at).is_some_and(|b| b.is_ascii_whitespace())
            || self.text[self.at..].starts_with('\u{FEFF}')
        {
            self.at += if bytes[self.at].is_ascii_whitespace() { 1 } else { 3 };
        }
        let start = self.at;
        let Some(first) = bytes.get(start) else { return Ok(None) };
        let rest = &self.text[start..];
        let (part, length) = match first {
            b'{' | b'[' => (Part::Open(*first), 1),
            b'}' | b']' => (Part::Close(*first), 1),
            b',' => (Part::Comma, 1),
            b':' => (Part::Colon, 1),
            b'"' => (Part::Value, string(rest).ok_or(Wrong(start))?),
            b'/' if rest.starts_with("//") => (Part::Comment, rest.find('\n').unwrap_or(rest.len())),
            b'/' if rest.starts_with("/*") => (Part::Comment, rest.find("*/").ok_or(Wrong(start))? + 2),
            b if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.') => {
                let inside = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.');
                (Part::Value, rest.bytes().take_while(|b| inside(b)).count())
            }
            _ => return Err(Wrong(start)),
        };
        self.at = start + length;
        Ok(Some((part, rest[..length].trim_end(), start)))
    }
}

/// How long the text in quotes is that begins here. Nothing: it does not end in its line.
fn string(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (at, byte) in text.bytes().enumerate().skip(1) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => return Some(at + 1),
            b'\n' => return None,
            _ => {}
        }
    }
    None
}

/// One value after another, as `.jsonl` has them, each laid out; `indent`: what a level is moved in by.
pub fn lay_out(text: &str, indent: &str) -> Result<String, Wrong> {
    write(text, Some(indent))
}

/// Every value in one line of its own.
pub fn in_one_line(text: &str) -> Result<String, Wrong> {
    write(text, None)
}

fn write(text: &str, indent: Option<&str>) -> Result<String, Wrong> {
    let mut parts = Parts { text, at: 0 };
    let mut out = String::with_capacity(text.len() + text.len() / 2);
    let mut open: Vec<u8> = Vec::new();
    let mut before: Option<Part> = None;
    let line = |out: &mut String, depth: usize| {
        if let Some(indent) = indent {
            out.push('\n');
            (0..depth).for_each(|_| out.push_str(indent));
        }
    };
    while let Some((part, letters, at)) = parts.next()? {
        // A value may stand at the beginning, after a comma and after a colon. Two side by side are a mistake inside of
        // something, and outside of everything a new line of a file with many.
        let ends = matches!(before, Some(Part::Value | Part::Close(_)));
        let starts = matches!(part, Part::Value | Part::Open(_));
        if starts && ends {
            if !open.is_empty() {
                return Err(Wrong(at));
            }
            out.push('\n');
        }
        match part {
            Part::Comment => {
                let Some(indent) = indent else {
                    // Everything after it would become a part of it.
                    return Err(Wrong(at));
                };
                // One at the end of a line stays there.
                let same_line = before.is_some() && !text[..at].trim_end_matches([' ', '\t']).ends_with('\n');
                if same_line && !out.is_empty() {
                    out.push(' ');
                } else if !out.is_empty() {
                    out.push('\n');
                    open.iter().for_each(|_| out.push_str(indent));
                }
                out.push_str(letters);
                if before.is_none() {
                    out.push('\n');
                    continue;
                }
                before = Some(part);
                continue;
            }
            Part::Close(sign) => {
                let opened = if sign == b'}' { b'{' } else { b'[' };
                if open.pop() != Some(opened) || before == Some(Part::Colon) {
                    return Err(Wrong(at));
                }
                // Nothing inside: `{}` stays together.
                if !matches!(before, Some(Part::Open(_))) {
                    line(&mut out, open.len());
                }
            }
            Part::Comma | Part::Colon => {
                let fits = ends && !open.is_empty() && (part == Part::Comma || open.last() == Some(&b'{'));
                if !fits && before != Some(Part::Comment) {
                    return Err(Wrong(at));
                }
            }
            Part::Value | Part::Open(_) => {
                if matches!(before, Some(Part::Open(_) | Part::Comma | Part::Comment)) && !open.is_empty() {
                    line(&mut out, open.len());
                }
            }
        }
        out.push_str(letters);
        if part == Part::Colon || part == Part::Comma && indent.is_none() {
            out.push(' ');
        }
        if let Part::Open(sign) = part {
            open.push(sign);
        }
        before = Some(part);
    }
    if !open.is_empty() || before == Some(Part::Colon) {
        return Err(Wrong(text.len()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_laid_out_and_nothing_in_it_changes() {
        let text = r#"{"id":1.0,"big":12345678901234567890,"a":[1,2,{"b":null}],"none":{},"empty":[ ],"т":"с \"кавычками\", и: {}"}"#;
        let laid = lay_out(text, "  ").unwrap();
        let wanted = "{\n  \"id\": 1.0,\n  \"big\": 12345678901234567890,\n  \"a\": [\n    1,\n    2,\n    {\n      \"b\": null\n    }\n  ],\n  \"none\": {},\n  \"empty\": [],\n  \"т\": \"с \\\"кавычками\\\", и: {}\"\n}";
        assert_eq!(laid, wanted);
        assert_eq!(lay_out(&laid, "  ").unwrap(), laid, "a second time changes nothing");
        // The same parts in the same order.
        let bare = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(bare(&in_one_line(&laid).unwrap()), bare(text));
        assert!(!in_one_line(&laid).unwrap().contains('\n'));
    }

    #[test]
    fn many_values_stay_many() {
        let text = "{\"a\":1}\n{\"a\":[2]}\n\n3\n";
        assert_eq!(lay_out(text, "\t").unwrap(), "{\n\t\"a\": 1\n}\n{\n\t\"a\": [\n\t\t2\n\t]\n}\n3");
        assert_eq!(in_one_line(&lay_out(text, "\t").unwrap()).unwrap(), "{\"a\": 1}\n{\"a\": [2]}\n3");
    }

    #[test]
    fn remarks_stay_where_they_are() {
        let text = "// settings\n{\n  \"a\": 1, // one\n  /* two */\n  \"b\": 2\n}";
        assert_eq!(lay_out(text, "  ").unwrap(), text);
        assert!(in_one_line(text).is_err(), "in one line the rest would be a remark");
    }

    #[test]
    fn what_is_no_json_is_left_alone() {
        for (text, at) in [
            ("{\"a\":1", 6),
            ("{\"a\" 1}", 5),
            ("[1 2]", 3),
            ("[1,2}", 4),
            ("{\"a\":}", 5),
            ("\"open", 0),
            ("[1,,2]", 3),
            ("1,2", 1),
            ("<html>", 0),
        ] {
            assert_eq!(lay_out(text, " "), Err(Wrong(at)), "{text}");
        }
        assert_eq!(lay_out("", " ").unwrap(), "");
    }

    /// Whatever is typed: an answer or a place, and never the end of the program.
    #[test]
    fn random_signs_break_nothing() {
        let mut dice = crate::chance::chance(7);
        let signs =
            ["{", "}", "[", "]", ",", ":", "\"", "\\", "1", "ж", " ", "\n", "//", "/*", "*/", "null", "\u{FEFF}"];
        for _ in 0..3000 {
            let text: String = (0..dice(14)).map(|_| signs[dice(signs.len())]).collect();
            if let Ok(laid) = lay_out(&text, "  ") {
                assert_eq!(lay_out(&laid, "  ").as_deref(), Ok(&*laid), "{text:?}");
            }
        }
    }
}

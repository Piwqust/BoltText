//! Blocks the parser does not know, or knows too little of: the properties at the very beginning, and
//! formulas between two `$$`, in which an empty line or a line with a minus must not begin something else.
//!
//! They are found first and their letters are covered up, so that the parser sees plain text of the same
//! length there.

use std::{borrow::Cow, ops::Range};

use super::{Meta, MetaForm, Part, Syntax};

pub(super) struct Own<'a> {
    pub meta: Option<Meta>,
    pub maths: Vec<Range<usize>>,
    /// The text without them.
    pub covered: Cow<'a, str>,
}

/// Which part of a block of several lines a line is.
pub(super) fn part_of(line: usize, lines: &Range<usize>) -> Part {
    if lines.len() == 1 {
        Part::Body
    } else if line == lines.start {
        Part::Open
    } else if line + 1 == lines.end {
        Part::Close
    } else {
        Part::Body
    }
}

/// The first bytes of all lines.
pub(super) fn starts_of(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(memchr::memchr_iter(b'\n', text.as_bytes()).map(|at| at + 1)).collect()
}

fn line_at<'a>(text: &'a str, starts: &[usize], n: usize) -> &'a str {
    let end = starts.get(n + 1).map_or(text.len(), |next| next - 1);
    &text[starts[n]..end]
}

/// The properties at the very beginning: what they are written in, they themselves, and the text after their last line.
pub(crate) fn front(text: &str) -> Option<(MetaForm, &str, &str)> {
    if !text.starts_with(['-', '+', ';', '{']) {
        return None;
    }
    let starts = starts_of(text);
    let line = |n: usize| line_at(text, &starts, n);
    let found = meta(starts.len(), line)?;
    let last = found.lines.end - 1;
    let end = starts[last] + line(last).len();
    // The brackets belong to an object, the other lines only stand around it.
    let inside = if text.starts_with('{') { &text[..end] } else { &text[starts[1]..starts[last]] };
    Some((found.form, inside, &text[end..]))
}

/// `starts` are the first bytes of all lines.
pub(super) fn find<'a>(text: &'a str, starts: &[usize], syntax: Syntax) -> Own<'a> {
    let line = |n: usize| line_at(text, starts, n);
    let meta = meta(starts.len(), line);
    let first = meta.as_ref().map_or(0, |m| m.lines.end);
    let maths = if syntax.math && memchr::memmem::find(text.as_bytes(), b"$$").is_some() {
        maths(first..starts.len(), line)
    } else {
        Vec::new()
    };
    if meta.is_none() && maths.is_empty() {
        return Own { meta, maths, covered: Cow::Borrowed(text) };
    }
    let mut covered = text.as_bytes().to_vec();
    let mut cover = |n: usize, from: usize, sign: u8| {
        let start = starts[n] + from;
        covered[start..starts[n] + line(n).len()].fill(sign);
    };
    if let Some(meta) = &meta {
        for n in meta.lines.clone() {
            // The last line looks like a rule: what comes right after it is a paragraph of its own.
            let last = n + 1 == meta.lines.end && line(n).trim_end().len() == 3;
            if !line(n).trim().is_empty() {
                cover(n, 0, if last { b'*' } else { b'x' });
            }
        }
    }
    for lines in &maths {
        let marks = begin(line(lines.start));
        for n in lines.clone().filter(|n| !line(*n).trim().is_empty()) {
            cover(n, inside_of(line(n), n == lines.start, marks), b'x');
        }
    }
    // Whole lines from some letter on were filled with signs of one byte.
    let covered = String::from_utf8(covered).unwrap_or_else(|_| text.to_string());
    Own { meta, maths, covered: Cow::Owned(covered) }
}

/// Where a formula begins in one of its lines: behind the signs of the quote and the indent that its first line has.
fn inside_of(text: &str, is_first: bool, (quotes, most): (usize, usize)) -> usize {
    if is_first {
        return most;
    }
    let from = quoted(text, quotes).unwrap_or(0);
    let spaces = text[from..].bytes().take_while(|b| *b == b' ').count();
    from + spaces.min(most.saturating_sub(from))
}

/// The formulas that take whole lines, for a text without properties: where each stands and what is written between its
/// `$$`, without the signs of quotes and lists. And the text with all of them covered up.
pub(crate) fn formulas(text: &str) -> (Vec<(Range<usize>, String)>, Cow<'_, str>) {
    let starts = starts_of(text);
    let line = |n: usize| line_at(text, &starts, n);
    let own = find(text, &starts, Syntax::default());
    let formula = |lines: &Range<usize>| {
        let (last, marks) = (lines.end - 1, begin(line(lines.start)));
        let of = |n: usize| &line(n)[inside_of(line(n), n == lines.start, marks)..];
        let whole = lines.clone().map(of).collect::<Vec<_>>().join("\n");
        let bare = whole.trim();
        let bare = bare.strip_prefix("$$").unwrap_or(bare);
        let bare = bare.strip_suffix("$$").unwrap_or(bare).trim();
        (starts[lines.start] + marks.1..starts[last] + line(last).trim_end().len(), bare.to_string())
    };
    (own.maths.iter().map(formula).collect(), own.covered)
}

/// They stand for the inner brackets of `[[1]](address)`. Nobody types them.
const COVERS: [char; 2] = ['\u{1}', '\u{2}'];

/// `[[1]](address)` is a link whose words have brackets of their own: many programs write their sources so. The parser takes
/// it for the name of a note, unless the inner brackets are covered up.
pub(crate) fn doubled(text: &str) -> Cow<'_, str> {
    let mut covered: Option<Vec<u8>> = None;
    for close in memchr::memmem::find_iter(text.as_bytes(), b"]](") {
        let Some(open) = text[..close].rfind(['[', ']', '\n']).filter(|at| text[..=*at].ends_with("[[")) else {
            continue;
        };
        if open + 1 < close && begins_with_address(&text[close + 3..]) {
            let covered = covered.get_or_insert_with(|| text.as_bytes().to_vec());
            (covered[open], covered[close]) = (COVERS[0] as u8, COVERS[1] as u8);
        }
    }
    // One sign of one byte took the place of another.
    covered.and_then(|covered| String::from_utf8(covered).ok()).map_or(Cow::Borrowed(text), Cow::Owned)
}

/// Whether an address stands here and then a `)`, and not a remark in brackets.
fn begins_with_address(text: &str) -> bool {
    const LONGEST: usize = 2048;
    let text = &text[..text.floor_char_boundary(LONGEST.min(text.len()))];
    let end = text.find(|c: char| c == ')' || c.is_whitespace()).unwrap_or(0);
    text[..end].contains(['/', '.', '#', ':'])
        && (text[end..].starts_with(')') || text[end..].trim_start().starts_with('"'))
}

/// The brackets again where they were covered.
pub(crate) fn undoubled(text: &str) -> Cow<'_, str> {
    if text.contains(COVERS) { text.replace(COVERS[0], "[").replace(COVERS[1], "]").into() } else { text.into() }
}

fn meta<'a>(count: usize, line: impl Fn(usize) -> &'a str) -> Option<Meta> {
    let (form, close): (_, &[&str]) = match line(0).trim_end() {
        "---" => (MetaForm::Yaml, &["---", "..."]),
        "+++" => (MetaForm::Toml, &["+++"]),
        ";;;" => (MetaForm::Json, &[";;;"]),
        "{" => (MetaForm::Json, &["}"]),
        _ => return None,
    };
    let end = (1..count).find(|n| close.contains(&line(*n).trim_end()))?;
    let begins = (1..end).find(|n| !line(*n).trim().is_empty());
    let fits = match begins {
        // `---` with an empty line after it is a rule, unless nothing at all is written yet.
        Some(n) if close != ["}"] => n == 1,
        Some(n) => line(n).trim_start().starts_with('"'),
        None => end > 1 && close != ["}"],
    };
    fits.then_some(Meta { lines: 0..end + 1, form })
}

fn maths<'a>(lines: Range<usize>, line: impl Fn(usize) -> &'a str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // The sign and the length of the fence of a code block we are in.
    let mut fence: Option<(u8, usize)> = None;
    let mut n = lines.start;
    while n < lines.end {
        let text = line(n);
        let body = text.trim_start_matches([' ', '\t', '>']);
        let sign = body.as_bytes().first().copied().unwrap_or(b' ');
        let length = body.bytes().take_while(|b| *b == sign).count();
        if let Some((open, least)) = fence {
            if sign == open && length >= least && body.trim_end().len() == length {
                fence = None;
            }
        } else if matches!(sign, b'`' | b'~') && length >= 3 {
            if sign == b'~' || !body[length..].contains('`') {
                fence = Some((sign, length));
            }
        } else if let Some(end) = math_at(n, lines.end, &line) {
            out.push(n..end);
            n = end;
            continue;
        }
        n += 1;
    }
    out
}

/// The end of the formula that begins in this line.
fn math_at<'a>(first: usize, end: usize, line: impl Fn(usize) -> &'a str) -> Option<usize> {
    let text = line(first);
    let (quotes, from) = begin(text);
    let after = text[from..].strip_prefix("$$")?;
    let after = after.trim_end();
    if let Some(inside) = after.strip_suffix("$$").filter(|t| !t.trim().is_empty()) {
        return (!inside.contains("$$")).then_some(first + 1);
    }
    if after.contains("$$") {
        return None;
    }
    let alone = after.trim().is_empty();
    for n in first + 1..end {
        let text = line(n);
        let body = text[quoted(text, quotes)?..].trim();
        if let Some(before) = body.strip_suffix("$$") {
            return (!before.contains("$$")).then_some(n + 1);
        }
        // `$$ and more` somewhere in a text is no formula unless it ends in the same paragraph.
        if !alone && body.is_empty() || body.contains("$$") {
            return None;
        }
    }
    None
}

/// How many signs of a quote a line begins with, and where the text after them and after the marker of a
/// list begins.
fn begin(text: &str) -> (usize, usize) {
    let quotes = text.bytes().take_while(|b| matches!(b, b' ' | b'\t' | b'>')).filter(|b| *b == b'>').count();
    let mut at = text.len() - text.trim_start_matches([' ', '\t', '>']).len();
    let rest = &text[at..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let marker = match rest.as_bytes().get(digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => 1,
        Some(b'.' | b')') if (1..10).contains(&digits) => digits + 1,
        _ => 0,
    };
    let spaces = rest[marker..].len() - rest[marker..].trim_start_matches(' ').len();
    if marker > 0 && spaces > 0 {
        at += marker + spaces;
    }
    (quotes, at)
}

/// Where the text after so many signs of a quote begins. None: there are fewer.
fn quoted(text: &str, count: usize) -> Option<usize> {
    let mut end = 0;
    for _ in 0..count {
        let spaces = text[end..].bytes().take_while(|b| *b == b' ').count();
        if text.as_bytes().get(end + spaces) != Some(&b'>') {
            return None;
        }
        end += spaces + 1;
    }
    Some(end)
}

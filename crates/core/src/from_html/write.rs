//! From blocks and runs of text to Markdown.

use super::read::{Block, Kind, Run, Style};

/// Runs of spaces as one. A hard space between two letters stays: somebody has put it there.
pub fn squeeze(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let space = |c: char| c == '\u{A0}' || (c.is_whitespace() && c != '\u{202F}');
        if !space(letter) {
            // Nobody sees them, and they are in the way of everybody.
            if !matches!(letter, '\u{200B}' | '\u{FEFF}' | '\u{AD}') {
                out.push(letter);
            }
            continue;
        }
        let mut alone = true;
        while letters.next_if(|c| space(*c)).is_some() {
            alone = false;
        }
        let edge = out.is_empty() || letters.peek().is_none();
        out.push(if letter == '\u{A0}' && alone && !edge { '\u{A0}' } else { ' ' });
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Text,
    Heading,
    Cell,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Strong,
    Emphasis,
    Strike,
    Underline,
    Marker,
    Sub,
    Sup,
}

impl Mark {
    fn signs(self) -> (&'static str, &'static str) {
        match self {
            Self::Strong => ("**", "**"),
            Self::Emphasis => ("*", "*"),
            Self::Strike => ("~~", "~~"),
            Self::Marker => ("==", "=="),
            Self::Underline => ("<u>", "</u>"),
            Self::Sub => ("<sub>", "</sub>"),
            Self::Sup => ("<sup>", "</sup>"),
        }
    }

    fn all(style: &Style) -> Vec<Self> {
        let pairs = [
            (style.strong, Self::Strong),
            (style.emphasis, Self::Emphasis),
            (style.strike, Self::Strike),
            (style.underline, Self::Underline),
            (style.marker, Self::Marker),
            (style.sub, Self::Sub),
            (style.sup, Self::Sup),
        ];
        pairs.into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect()
    }
}

/// Runs of text with their marks. Spaces at the edge of a bold word go out of the marks, or they would not count.
fn write_runs(runs: &[Run], place: Place) -> String {
    let whole: String = runs.iter().filter(|r| r.kind == Kind::Text).map(|r| r.text.as_str()).collect();
    let mut out = String::new();
    let mut at = 0;
    while at < runs.len() {
        // Everything with the same address is one link.
        let link = runs[at].style.link.clone();
        let count = runs[at..].iter().take_while(|r| r.style.link == link).count();
        let part = &runs[at..at + count];
        at += count;
        let Some(address) = link else {
            write_part(part, place, &whole, &mut out);
            continue;
        };
        let words: String = part.iter().map(|r| if r.kind == Kind::Break { " " } else { r.text.as_str() }).collect();
        let trimmed = words.trim();
        if trimmed.is_empty() {
            out.push_str(&words);
            continue;
        }
        if words.starts_with(char::is_whitespace) && !out.ends_with([' ', '\n']) {
            out.push(' ');
        }
        let bare = |text: &str| {
            text.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string()
        };
        let plain = part.iter().all(|r| r.kind == Kind::Text && !r.style.code);
        if plain && bare(trimmed) == bare(&address) && address.starts_with("http") {
            out.push_str(&address);
        } else if plain && address.strip_prefix("mailto:") == Some(trimmed) {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("<{trimmed}>"));
        } else {
            let mut inside = String::new();
            // Marks around a whole link stand outside of it.
            let common: Vec<Mark> = Mark::all(&part[0].style)
                .into_iter()
                .filter(|m| part.iter().all(|r| Mark::all(&r.style).contains(m) || r.text.trim().is_empty()))
                .collect();
            let bared: Vec<Run> = part.iter().map(|r| Run { style: without(&r.style, &common), ..r.clone() }).collect();
            write_part(&bared, if place == Place::Text { Place::Heading } else { place }, &whole, &mut inside);
            common.iter().for_each(|m| out.push_str(m.signs().0));
            let _ =
                std::fmt::Write::write_fmt(&mut out, format_args!("[{}]({})", inside.trim(), destination(&address)));
            common.iter().rev().for_each(|m| out.push_str(m.signs().1));
        }
        if words.ends_with(char::is_whitespace) {
            out.push(' ');
        }
    }
    let out = out.trim().to_string();
    if place == Place::Text { guard_lines(&out) } else { out }
}

fn without(style: &Style, marks: &[Mark]) -> Style {
    let mut style = style.clone();
    for mark in marks {
        match mark {
            Mark::Strong => style.strong = false,
            Mark::Emphasis => style.emphasis = false,
            Mark::Strike => style.strike = false,
            Mark::Underline => style.underline = false,
            Mark::Marker => style.marker = false,
            Mark::Sub => style.sub = false,
            Mark::Sup => style.sup = false,
        }
    }
    style
}

fn write_part(runs: &[Run], place: Place, whole: &str, out: &mut String) {
    let mut open: Vec<Mark> = Vec::new();
    let mut space: Option<char> = None;
    let close_to = |open: &mut Vec<Mark>, count: usize, out: &mut String| {
        while open.len() > count {
            if let Some(mark) = open.pop() {
                out.push_str(mark.signs().1);
            }
        }
    };
    for run in runs {
        if run.kind == Kind::Break {
            close_to(&mut open, 0, out);
            space = None;
            match place {
                Place::Text => out.push_str("  \n"),
                Place::Heading => space = Some(' '),
                Place::Cell => out.push_str("<br>"),
            }
            continue;
        }
        let text = run.text.trim();
        let first = run.text.chars().next().filter(|c| c.is_whitespace());
        if let Some(first) = first {
            space = space.or(Some(first));
        }
        if text.is_empty() {
            continue;
        }
        let mut wanted = Mark::all(&run.style);
        // A heading and the head of a table are bold already.
        if place == Place::Heading && run.style.link.is_none() {
            wanted.retain(|m| *m != Mark::Strong);
        }
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        // What goes on may stand in another order: only what ends is closed.
        let kept = if open.iter().all(|m| wanted.contains(m)) { open.len().max(kept) } else { kept };
        close_to(&mut open, kept, out);
        if let Some(space) = space.take()
            && !out.is_empty()
            && !out.ends_with([' ', '\n'])
        {
            out.push(space);
        }
        for mark in wanted {
            if !open.contains(&mark) {
                out.push_str(mark.signs().0);
                open.push(mark);
            }
        }
        match run.kind {
            Kind::Ready => out.push_str(text),
            _ if run.style.code => out.push_str(&code(text, place)),
            _ => escape(text, whole, place, out),
        }
        space = run.text.chars().next_back().filter(|c| c.is_whitespace());
    }
    close_to(&mut open, 0, out);
    if let Some(space) = space {
        out.push(space);
    }
}

/// `a` or `` a`b ``.
fn code(text: &str, place: Place) -> String {
    let longest = longest_run(text, '`');
    let fence = "`".repeat(longest + 1);
    let room = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    let text = if place == Place::Cell { text.replace('|', "\\|") } else { text.to_string() };
    format!("{fence}{room}{text}{room}{fence}")
}

fn longest_run(text: &str, sign: char) -> usize {
    text.split(|c| c != sign).map(str::len).max().unwrap_or(0)
}

/// Signs that would turn into marks get a `\` before them, and no others: the text should stay readable. `whole` is
/// the text of the paragraph: a single star in it is no mark.
fn escape(text: &str, whole: &str, place: Place, out: &mut String) {
    let many = |sign: char| whole.matches(sign).nth(1).is_some();
    let (stars, lines, ticks, tildes, dollars) =
        (many('*'), many('_'), many('`'), whole.matches("~~").nth(1).is_some(), many('$'));
    let marker = whole.matches("==").nth(1).is_some();
    let mut before = ' ';
    for (at, letter) in text.char_indices() {
        let rest = &text[at + letter.len_utf8()..];
        let next = rest.chars().next().unwrap_or(' ');
        let loose = before.is_whitespace() && next.is_whitespace();
        let inside_word = before.is_alphanumeric() && next.is_alphanumeric();
        let guard = match letter {
            '*' => stars && !loose,
            '_' => lines && !loose && !inside_word,
            '`' => ticks,
            '~' => tildes && (next == '~' || before == '~'),
            '=' => marker && (next == '=' || before == '='),
            '$' => {
                dollars && !next.is_whitespace() && rest.contains('$')
                    || dollars && !before.is_whitespace() && !next.is_ascii_digit()
            }
            '\\' => next.is_ascii_punctuation(),
            '<' => next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'),
            '&' => rest.split(';').next().is_some_and(|w| {
                w.len() < rest.len()
                    && (2..12).contains(&w.len())
                    && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
            }),
            '[' => {
                next == '^'
                    || rest.find(']').is_some_and(|end| rest[end + 1..].starts_with(['(', '[', ':']))
                    || (at == 0 && matches!(rest.get(..2), Some(" ]" | "x]" | "X]")))
            }
            '|' => place == Place::Cell,
            _ => false,
        };
        if guard {
            out.push('\\');
        }
        out.push(letter);
        before = letter;
    }
}

/// The beginning of a line may look like a list, a heading or a quote.
fn guard_lines(text: &str) -> String {
    let guard = |line: &str| -> String {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        let after = &line[digits..];
        let spaced = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
        if (1..10).contains(&digits) && after.starts_with(['.', ')']) && spaced(&after[1..]) {
            return format!("{}\\{after}", &line[..digits]);
        }
        let marks = line.bytes().take_while(|b| *b == b'#').count();
        let bare = line.trim_end();
        let rule = bare.len() > 2 && ['-', '=', '*', '_'].iter().any(|s| bare.chars().all(|c| c == *s || c == ' '));
        let item = line.starts_with(['-', '+', '*']) && spaced(&line[1..]);
        if (1..7).contains(&marks) && spaced(&line[marks..])
            || item
            || line.starts_with('>')
            || rule
            || line.starts_with("```")
        {
            return format!("\\{line}");
        }
        line.to_string()
    };
    text.split('\n').map(guard).collect::<Vec<_>>().join("\n")
}

/// An address that has spaces or brackets in it stands in `<>`.
pub fn destination(address: &str) -> String {
    let address = address.trim().replace('\n', "");
    let open = address.matches('(').count();
    if address.is_empty() || address.contains([' ', '<', '>']) || open != address.matches(')').count() {
        format!("<{}>", address.replace('<', "%3C").replace('>', "%3E"))
    } else {
        address
    }
}

pub fn cell_text(blocks: &[Block], head: bool) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        match block {
            Block::Text(runs) | Block::Heading(_, runs) | Block::WordItem { runs, .. } => {
                let bared: Vec<Run>;
                let runs = if head {
                    bared =
                        runs.iter().map(|r| Run { style: without(&r.style, &[Mark::Strong]), ..r.clone() }).collect();
                    &bared
                } else {
                    runs
                };
                parts.push(write_runs(runs, Place::Cell));
            }
            Block::Code(_, text) => {
                parts.extend(text.lines().filter(|l| !l.trim().is_empty()).map(|l| code(l.trim_end(), Place::Cell)));
            }
            Block::Quote(inside) => parts.push(cell_text(inside, head)),
            Block::List { start, items } => {
                for (n, item) in items.iter().enumerate() {
                    let mark = start.map_or_else(|| "•".to_string(), |s| format!("{}.", s + n as u64));
                    parts.push(format!("{mark} {}", cell_text(&item.blocks, head)));
                }
            }
            Block::Table { rows, .. } => parts.extend(rows.iter().map(|row| row.join(" "))),
            Block::Ready(text) => parts.push(text.replace('|', "\\|")),
            Block::Rule => {}
        }
    }
    parts.retain(|p| !p.trim().is_empty());
    parts.join("<br>")
}

pub fn write_blocks(blocks: &[Block]) -> String {
    let mut out = String::new();
    for (n, block) in blocks.iter().enumerate() {
        if n > 0 {
            // Two lists one after another would grow together.
            let two = matches!((&blocks[n - 1], block), (Block::List { start: a, .. }, Block::List { start: b, .. }) if a.is_some() == b.is_some());
            out.push_str(if two { "\n\n<!-- -->\n\n" } else { "\n\n" });
        }
        out.push_str(&write_block(block));
    }
    out
}

fn write_block(block: &Block) -> String {
    match block {
        Block::Text(runs) | Block::WordItem { runs, .. } => write_runs(runs, Place::Text),
        Block::Heading(level, runs) => format!("{} {}", "#".repeat(*level), write_runs(runs, Place::Heading)),
        Block::Code(language, text) => {
            let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
            format!("{fence}{language}\n{text}\n{fence}")
        }
        Block::Quote(inside) => {
            let quoted = write_blocks(inside);
            let lines = quoted.split('\n').map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") });
            lines.collect::<Vec<_>>().join("\n")
        }
        Block::List { start, items } => {
            // Air between the items only where one of them has several paragraphs.
            let airy = items.iter().any(|item| {
                item.blocks.iter().skip(1).any(|b| !matches!(b, Block::List { .. }))
                    || !matches!(
                        item.blocks.first(),
                        None | Some(Block::Text(_) | Block::Heading(..) | Block::List { .. })
                    )
            });
            let mut parts = Vec::new();
            for (n, item) in items.iter().enumerate() {
                let mark = start.map_or_else(|| "- ".to_string(), |s| format!("{}. ", s + n as u64));
                let task = item.task.map_or("", |done| if done { "[x] " } else { "[ ] " });
                let mut inside = String::new();
                for (n, block) in item.blocks.iter().enumerate() {
                    if n > 0 {
                        inside.push_str(if airy { "\n\n" } else { "\n" });
                    }
                    inside.push_str(&write_block(block));
                }
                let room = " ".repeat(mark.len());
                let inside: Vec<String> = inside
                    .split('\n')
                    .enumerate()
                    .map(|(n, line)| if n == 0 || line.is_empty() { line.to_string() } else { format!("{room}{line}") })
                    .collect();
                parts.push(format!("{mark}{task}{}", inside.join("\n")).trim_end().to_string());
            }
            parts.join(if airy { "\n\n" } else { "\n" })
        }
        Block::Table { rows, aligns } => {
            let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
            let mut lines: Vec<String> = Vec::with_capacity(rows.len() + 1);
            for (n, row) in rows.iter().enumerate() {
                lines.push(line(row));
                if n == 0 {
                    lines.push(format!("| {} |", aligns.join(" | ")));
                }
            }
            lines.join("\n")
        }
        Block::Rule => "---".into(),
        Block::Ready(text) => text.clone(),
    }
}

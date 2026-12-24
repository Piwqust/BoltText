//! Coloured code.

use std::fmt::Write as _;

use super::{Purpose, escape};
use crate::syntax::{Language, Token, colour};

/// The class of a word, its colour on light and on dark.
const COLOURS: [(&str, &str, &str); 9] = [
    ("c", "#6b737c", "#8b949e"),
    ("k", "#a6266e", "#f08fb4"),
    ("p", "#5c6570", "#9aa3ad"),
    ("s", "#2f6f2f", "#a3cf8a"),
    ("e", "#0f6f7c", "#7fcbd4"),
    ("n", "#8f4e00", "#e8b571"),
    ("f", "#1f5fae", "#8dbbf5"),
    ("t", "#6f42a8", "#c8a6ee"),
    ("d", "#b3282d", "#f08a80"),
];

fn class(token: Token) -> &'static str {
    match token {
        Token::Comment => "c",
        Token::Keyword | Token::Tag | Token::Special => "k",
        Token::Operator | Token::Punctuation => "p",
        Token::String | Token::Added => "s",
        Token::Escape | Token::Meta | Token::Link => "e",
        Token::Number | Token::Constant => "n",
        Token::Function | Token::Attribute => "f",
        Token::Type | Token::Heading => "t",
        Token::Property | Token::Parameter => "v",
        Token::Strong => "b",
        Token::Emphasis => "i",
        Token::Removed => "d",
    }
}

/// The colours as a style sheet.
pub fn style(dark_too: bool) -> String {
    let mut out = String::new();
    let mut put = |dark: bool| {
        for (class, light, other) in COLOURS {
            let _ = write!(out, "pre .{class} {{ color: {}; }} ", if dark { other } else { light });
        }
        out.push('\n');
    };
    put(false);
    if dark_too {
        put(true);
        let at = out.find('\n').map_or(0, |at| at + 1);
        out.insert_str(at, "@media screen and (prefers-color-scheme: dark) { ");
        out.push_str("}\n");
    }
    out.push_str("pre .b { font-weight: 700; } pre .i, pre .c { font-style: italic; }\n");
    out
}

/// `<pre>` with a colour for every kind of word. `word` is the name of the language as the text gives it.
pub fn block(language: Language, word: &str, text: &str, purpose: Purpose) -> String {
    let mut out = String::with_capacity(text.len() * 2 + 64);
    match purpose {
        Purpose::Page => out.push_str("<pre><code>"),
        Purpose::Paste => out
            .push_str("<pre style=\"font-family: Consolas, monospace; background: #f5f7f9; padding: 8px 12px\"><code>"),
        Purpose::Source => {
            out.push_str("<pre><code");
            if !word.is_empty() {
                out.push_str(" class=\"language-");
                escape(word, &mut out);
                out.push('"');
            }
            out.push('>');
            escape(text, &mut out);
            out.push_str("\n</code></pre>\n");
            return out;
        }
    }
    for (n, (line, spans)) in text.split('\n').zip(colour(language, text)).enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut from = 0;
        for span in spans {
            let (start, end) = (span.start as usize, span.end as usize);
            escape(&line[from..start], &mut out);
            let class = class(span.token);
            if purpose == Purpose::Page {
                let _ = write!(out, "<span class=\"{class}\">");
            } else {
                let colour = COLOURS.iter().find(|c| c.0 == class).map_or("inherit", |c| c.1);
                let _ = write!(out, "<span style=\"color: {colour}\">");
            }
            escape(&line[start..end], &mut out);
            out.push_str("</span>");
            from = end;
        }
        escape(&line[from..], &mut out);
    }
    out.push_str("</code></pre>\n");
    out
}

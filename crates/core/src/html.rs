//! A document as a page for the browser: one file with its style inside.

use pulldown_cmark::{CodeBlockKind, CowStr, Event, Parser, Tag, TagEnd, html};

use crate::{
    markdown::parse_options,
    syntax::{Language, Token, colour},
};

const STYLE: &str = include_str!("html.css");

/// The page of a Markdown text.
pub fn page(title: &str, text: &str) -> String {
    let mut body = String::with_capacity(text.len() * 2);
    let mut code: Option<(Language, String)> = None;
    let events = Parser::new_ext(text, parse_options()).filter_map(|event| match (&event, &mut code) {
        (Event::Start(Tag::CodeBlock(kind)), _) => {
            let word = match kind {
                CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next().unwrap_or_default().to_string(),
                CodeBlockKind::Indented => String::new(),
            };
            code = Some((Language::by_word(&word), String::new()));
            None
        }
        (Event::Text(text), Some((_, all))) => {
            all.push_str(text);
            None
        }
        (Event::End(TagEnd::CodeBlock), Some(_)) => {
            let (language, all) = code.take()?;
            Some(Event::Html(CowStr::from(code_block(language, all.trim_end_matches('\n')))))
        }
        (Event::Start(Tag::MetadataBlock(_)), _) => {
            code = Some((Language::plain(), String::new()));
            None
        }
        (Event::End(TagEnd::MetadataBlock(_)), _) => {
            code = None;
            None
        }
        _ => Some(event),
    });
    html::push_html(&mut body, events);
    wrap(title, &body)
}

/// The page of a code file.
pub fn code_page(title: &str, language: Language, text: &str) -> String {
    wrap(title, &code_block(language, text))
}

fn wrap(title: &str, body: &str) -> String {
    let mut name = String::new();
    escape(title, &mut name);
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n<article>\n{body}</article>\n</body>\n</html>\n"
    )
}

fn code_block(language: Language, text: &str) -> String {
    let mut out = String::from("<pre><code>");
    for (n, (line, spans)) in text.split('\n').zip(colour(language, text)).enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut from = 0;
        for span in spans {
            let (start, end) = (span.start as usize, span.end as usize);
            escape(&line[from..start], &mut out);
            out.push_str("<span class=\"");
            out.push_str(class(span.token));
            out.push_str("\">");
            escape(&line[start..end], &mut out);
            out.push_str("</span>");
            from = end;
        }
        escape(&line[from..], &mut out);
    }
    out.push_str("</code></pre>\n");
    out
}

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

fn escape(text: &str, out: &mut String) {
    for letter in text.chars() {
        match letter {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_the_text_and_coloured_code() {
        let page =
            page("a < b", "---\nsecret: 1\n---\n# Привет\n\n```rust\nlet a = \"<\";\n```\n\n| a |\n|---|\n| 1 |\n");
        assert!(
            page.contains("<title>a &lt; b</title>") && page.contains("<h1>Привет</h1>") && page.contains("<table>")
        );
        assert!(page.contains("<span class=\"k\">let</span>") && page.contains("&lt;"));
        assert!(!page.contains("secret"));
    }
}

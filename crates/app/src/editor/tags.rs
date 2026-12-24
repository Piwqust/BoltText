//! Tab after `div#menu.wide` in HTML writes the whole element.

use gpui_kit::Context;
use letterpin_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{LineKind, Part},
    syntax::Language,
};

use super::Editor;

/// Elements without anything inside.
const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "wbr"];
const KNOWN: &str = "a abbr address article aside audio b base blockquote body br button canvas caption cite code col \
                     colgroup dd del details dialog div dl dt em embed fieldset figcaption figure footer form h1 h2 h3 \
                     h4 h5 h6 head header hr html i iframe img input ins kbd label legend li link main map mark menu \
                     meta nav object ol optgroup option output p picture pre progress q s samp script section select \
                     small source span strong style sub summary sup svg table tbody td template textarea tfoot th \
                     thead time title tr u ul var video wbr";

/// The element a word like `tag#id.class` stands for, and where the caret goes in it.
fn element(word: &str) -> Option<(String, usize)> {
    let end = word.find(['#', '.']).unwrap_or(word.len());
    let (tag, mut rest) = word.split_at(end);
    let tag = if tag.is_empty() && !rest.is_empty() { "div" } else { tag };
    if !KNOWN.split_whitespace().any(|t| t == tag) {
        return None;
    }
    let (mut id, mut classes) = ("", Vec::new());
    while let Some(sign) = rest.chars().next() {
        let next = rest[1..].find(['#', '.']).map_or(rest.len(), |at| at + 1);
        let name = &rest[1..next];
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return None;
        }
        if sign == '#' {
            id = name
        } else {
            classes.push(name)
        }
        rest = &rest[next..];
    }
    let mut open = format!("<{tag}");
    if !id.is_empty() {
        open.push_str(&format!(" id=\"{id}\""));
    }
    if !classes.is_empty() {
        open.push_str(&format!(" class=\"{}\"", classes.join(" ")));
    }
    open.push_str(match tag {
        "img" => " src=\"\" alt=\"\"",
        "input" => " type=\"text\"",
        "a" => " href=\"\"",
        "link" => " rel=\"stylesheet\" href=\"\"",
        _ => "",
    });
    let first = open.find("=\"\"").map(|at| at + 2);
    open.push('>');
    let inside = open.len();
    if !VOID.contains(&tag) {
        open.push_str(&format!("</{tag}>"));
    }
    Some((open, first.unwrap_or(inside)))
}

impl Editor {
    /// Writes the element a word before the caret stands for. False: this is no HTML, or no such word.
    pub(super) fn expand_tag(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.selection.is_empty() {
            return false;
        }
        let line = self.caret_line();
        let language = match &self.doc {
            Some(doc) => match doc.line(line).kind {
                LineKind::Code { code, part: Part::Body } => Language::by_word(&doc.codes[code as usize].language),
                LineKind::Html => Language::by_word("html"),
                _ => return false,
            },
            None => self.language,
        };
        if !matches!(language.name(), "HTML" | "XML" | "Vue Component" | "Svelte" | "PHP") {
            return false;
        }
        let at = self.selection.head;
        let before = self.rope().text(self.start_of(line)..at).into_owned();
        let word = before.rsplit(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '/')).next();
        let word = word.unwrap_or_default();
        if word.is_empty() || before[..before.len() - word.len()].ends_with(['<', '/', '"']) {
            return false;
        }
        let Some((text, caret)) = element(word) else { return false };
        let start = at - word.len();
        self.replace(start..at, &text, Selection::caret(start + caret), Doing::Other, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::element;

    #[test]
    fn words_become_elements() {
        let of = |word: &str| {
            element(word).map(|(mut text, caret)| {
                text.insert(caret, '|');
                text
            })
        };
        assert_eq!(of("div#a.b.c").unwrap(), "<div id=\"a\" class=\"b c\">|</div>");
        assert_eq!(of(".wide").unwrap(), "<div class=\"wide\">|</div>");
        assert_eq!(of("img").unwrap(), "<img src=\"|\" alt=\"\">");
        assert_eq!(of("a").unwrap(), "<a href=\"|\"></a>");
        assert_eq!(of("br").unwrap(), "<br>|");
        assert_eq!(of("text"), None);
        assert_eq!(of("p."), None);
    }
}

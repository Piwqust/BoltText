//! Copying as HTML, and pasting what other programs put on the clipboard as HTML.

use bolttext_core::{
    buffer::Lines as _,
    encoding::is_no_letter,
    from_html,
    html::{self, Body, Purpose},
    markdown::LineKind,
};
use gpui_kit::{App, ClipboardItem, Context};

use super::Editor;
use crate::{i18n::t, settings::Settings};

/// Says that the HTML is our own: its Markdown lies beside it, and nothing need be guessed.
const OURS: &str = "<!--bolttext-->";
/// More than this and the plain text will do.
const LONGEST: usize = 8 << 20;

/// Signs that stand for bytes of this file mean something only in it: other programs get the sign for what is no letter.
pub(super) fn for_others(text: String) -> String {
    if text.contains(is_no_letter) { text.replace(is_no_letter, "\u{FFFD}") } else { text }
}

/// Which marks the person has switched on.
pub fn marks(settings: &Settings) -> html::Marks {
    html::Marks {
        sub_sup: settings.sub_sup,
        highlight: settings.highlight_marks,
        footnotes: settings.footnotes,
        math: settings.math,
        alerts: settings.alerts,
        html: settings.html,
        wiki: settings.wiki_links,
        diagrams: settings.diagrams,
    }
}

pub fn alert_names() -> [String; 5] {
    [
        t("Note", "Заметка"),
        t("Tip", "Совет"),
        t("Important", "Важно"),
        t("Warning", "Внимание"),
        t("Caution", "Осторожно"),
    ]
    .map(String::from)
}

impl Editor {
    /// What is selected, or the block the caret is in.
    fn chosen_text(&self) -> String {
        for_others(if self.has_selection() { self.selected_text() } else { self.block_text() })
    }

    fn as_html(&self, purpose: Purpose, cx: &App) -> String {
        let folder = self.file.path.as_ref().and_then(|p| p.parent()).map(Into::into);
        let paste = purpose == Purpose::Paste;
        let body = Body {
            marks: marks(cx.global::<Settings>()),
            breaks: paste,
            // Another program finds a picture by its whole address only.
            folder: folder.filter(|_| paste),
            alerts: alert_names(),
            purpose,
            ..Body::default()
        };
        html::piece(&self.chosen_text(), &body)
    }

    /// For a letter or a document: with its looks, and as Markdown for whoever takes text only.
    pub(super) fn copy_rich(&mut self, cx: &mut Context<Self>) {
        let (text, html) = (self.chosen_text(), self.as_html(Purpose::Paste, cx));
        if !text.trim().is_empty() {
            put(&text, &format!("{OURS}{html}"), cx);
        }
    }

    pub(super) fn copy_html(&mut self, cx: &mut Context<Self>) {
        let html = self.as_html(Purpose::Source, cx);
        if !html.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(html));
        }
    }

    pub(super) fn copy_markdown(&mut self, cx: &mut Context<Self>) {
        let text = self.chosen_text();
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Whether what lies on the clipboard comes from a table of another program.
    pub(super) fn is_from_table() -> bool {
        taken().is_some_and(|html| !html.contains(OURS) && html.contains("<table"))
    }

    /// The HTML of the clipboard as Markdown, if this is a place for it and it says more than the text beside it.
    pub(super) fn dressed_clipboard(&self) -> Option<String> {
        if !self.is_markdown() {
            return None;
        }
        let at = self.selection.range().start;
        let line = self.rope().line_of(at);
        // Code is code, and a cell of a table has no room for paragraphs.
        let literal = self.doc().is_some_and(|doc| {
            !matches!(doc.line(line).kind, LineKind::Text | LineKind::Blank | LineKind::Heading(_) | LineKind::Define)
        });
        if literal {
            return None;
        }
        let html = taken()?;
        if html.len() > LONGEST || html.contains(OURS) {
            return None;
        }
        let text = from_html::richer(&html)?;
        let range = self.rope().line_range(line);
        let (before, after) =
            (self.rope().text(range.start..at), self.rope().text(self.selection.range().end.min(range.end)..range.end));
        Some(fitted(text, &before, &after))
    }
}

/// A block that is pasted into the middle of a line begins on a line of its own; words join the line.
fn fitted(text: String, before: &str, after: &str) -> String {
    let is_block = |line: &str| {
        let line = line.trim_start();
        let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
        ["# ", "## ", "### ", "#### ", "##### ", "###### ", "- ", "> ", "| ", "```", "---", "$$"]
            .iter()
            .any(|m| line.starts_with(m))
            || (digits.len() < line.len() && digits.starts_with(". "))
    };
    let (first, last) = (text.lines().next().unwrap_or_default(), text.lines().next_back().unwrap_or_default());
    let mut out = String::new();
    // A mark that waits for its words, as after `- `, takes them.
    if is_block(first) && !before.trim().is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&text);
    if !after.trim().is_empty() && (is_block(last) || text.contains("\n\n")) {
        out.push_str("\n\n");
    }
    out
}

#[cfg(not(test))]
fn put(text: &str, html: &str, cx: &mut App) {
    if !crate::win::clipboard::put(text, html) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    }
}

#[cfg(not(test))]
fn taken() -> Option<String> {
    crate::win::clipboard::html()
}

#[cfg(test)]
use fake::{put, taken};

/// Tests have a clipboard of their own, and this is where its HTML lies.
#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        pub static HTML: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    pub fn put(text: &str, html: &str, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        HTML.set(Some(html.to_string()));
    }

    pub fn taken() -> Option<String> {
        HTML.with_borrow(Clone::clone)
    }
}

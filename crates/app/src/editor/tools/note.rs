//! A bubble at a footnote that was clicked: the beginning of the note, and the way to it.

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Doc, InlineKind, LineKind},
};

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::{editor::Bring, i18n::t, settings::Settings};

/// So many letters of a note are shown.
const MOST: usize = 100;

#[derive(Clone)]
pub struct Note {
    /// Where the footnote is mentioned.
    at: Range<usize>,
    /// `[^1]`
    name: String,
    /// Where its text begins, and the beginning of that.
    found: Option<(usize, String)>,
}

impl Editor {
    /// Opens the bubble if this is a place in `[^1]`.
    pub(in crate::editor) fn note_at(&mut self, at: usize, cx: &mut Context<Self>) -> bool {
        if !self.has_tools() {
            return false;
        }
        let Some(doc) = self.doc.clone() else { return false };
        let line = self.rope().line_of(at);
        let mentions = doc.inlines(line).iter().filter(|i| i.full.end <= self.rope().len());
        let mention = mentions
            .filter_map(
                |i| if let InlineKind::Footnote(number) = i.kind { Some((i.full.clone(), number)) } else { None },
            )
            .find(|(range, _)| range.start <= at && at <= range.end);
        let (mention, number) = match mention {
            Some((range, number)) => (range, Some(number)),
            // Without a note it is plain text for the parser.
            None => match self.lone_mention(&doc, line, at) {
                Some(range) if cx.global::<Settings>().footnotes => (range, None),
                _ => return false,
            },
        };
        let name = self.rope().text(mention.clone()).into_owned();
        // The note itself, if there is one.
        let line = number.and_then(|n| doc.notes.get(n as usize)).and_then(|note| note.line);
        let place = line.and_then(|line| doc.inlines(line).iter().find(|i| matches!(i.kind, InlineKind::Note(_))));
        let found = place.filter(|i| i.full.end <= self.rope().len()).map(|i| {
            let line = self.rope().line_range(self.rope().line_of(i.full.start));
            let text = self.rope().text(i.full.end..line.end.max(i.full.end)).into_owned();
            let start = i.full.end + text.len() - text.trim_start().len();
            let mut short: String = text.trim().chars().take(MOST).collect();
            if text.trim().chars().count() > MOST {
                short.push('…');
            }
            (start, short)
        });
        self.open_tool(Open::Note(Note { at: mention, name, found }), cx);
        true
    }

    /// `[^name]` around a place in plain text.
    fn lone_mention(&self, doc: &Doc, line: usize, at: usize) -> Option<Range<usize>> {
        if !matches!(doc.line(line).kind, LineKind::Text | LineKind::Heading(_)) {
            return None;
        }
        let (text, start) = (self.text_at(line), self.start_of(line));
        let from =
            text[..at - start].rfind("[^").or_else(|| text[at - start..].starts_with("[^").then_some(at - start))?;
        let name = &text[from + 2..];
        let to = from + 2 + name.find(']')?;
        let good = !name.starts_with(']') && !text[from + 2..to].contains(['[', ' ', '^']) && to + 1 >= at - start;
        let range = start + from..start + to + 1;
        let taken = doc.inlines(line).iter().any(|i| i.full.start < range.end && range.start < i.full.end);
        (good && !taken && !text[to + 1..].starts_with([':', '('])).then_some(range)
    }

    fn go_to_note(&mut self, cx: &mut Context<Self>) {
        let Some(Open::Note(note)) = self.tools.open.take() else { return };
        if let Some((start, _)) = note.found {
            return self.select(Selection::caret(start), Bring::Middle, cx);
        }
        // A new one stands at the end of the text.
        let end = self.rope().len();
        let count = self.rope().line_count();
        let lead = match (0..count).rfind(|n| !self.is_empty_line(*n)) {
            Some(last) if last + 1 == count => "\n\n",
            Some(last) if last + 2 == count => "\n",
            _ => "",
        };
        let text = format!("{lead}{}: ", note.name);
        self.replace(end..end, &text, Selection::caret(end + text.len()), Doing::Other, cx);
    }

    pub(super) fn draw_note(&mut self, look: &Look, all: &mut Vec<AnyElement>, cx: &mut Context<Self>) {
        let Some(Open::Note(note)) = &self.tools.open else { return };
        let missing = t("This footnote doesn’t exist yet", "Такой сноски пока нет");
        let empty = t("The footnote is empty", "Сноска пуста");
        let text = match &note.found {
            Some((_, text)) if text.is_empty() => empty.to_string(),
            Some((_, text)) => text.clone(),
            None => missing.to_string(),
        };
        let written = note.found.as_ref().is_some_and(|f| !f.1.is_empty());
        let (at, accent) = (note.at.clone(), look.accent);
        let way = if note.found.is_some() { t("Go to", "Перейти") } else { t("Create", "Создать") };
        let card = card(look)
            .p(u(5.0))
            .pl(u(12.0))
            .flex()
            .items_center()
            .gap(u(8.0))
            .child(
                div()
                    .max_w(u(270.0))
                    .py(u(3.0))
                    .line_height(u(19.0))
                    .text_color(if written { look.ink } else { look.soft })
                    .child(text),
            )
            .child(
                div()
                    .id("go")
                    .flex_none()
                    .h(u(26.0))
                    .px(u(9.0))
                    .flex()
                    .items_center()
                    .rounded(u(6.0))
                    .text_color(accent)
                    .child(Touch::new([accent.opacity(0.1), accent.opacity(0.18)], 6.0))
                    .child(way)
                    .on_click(cx.listener(|this, _, _, cx| this.go_to_note(cx))),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.tools.open = None;
                cx.notify();
            }));
        all.push(
            Float::new(&cx.entity(), self.fade(self.tools.number, Side::Below, card), move |e, own, window, cx| {
                let target = e.window_spot(at.start, window, cx)?;
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 5.0)))
            })
            .into_any_element(),
        );
    }
}

//! A bubble at a footnote that was clicked: the beginning of the note, and the way to it.

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::InlineKind,
};

use super::{
    float::{Along, Float, Side, beside},
    *,
};
use crate::{editor::Bring, i18n::t};

/// So many letters of a note are shown.
const MOST: usize = 100;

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
        let inlines = doc.inlines(line).iter();
        let Some(mention) = inlines
            .filter(|i| i.kind == InlineKind::Footnote)
            .find(|i| i.full.start <= at && at <= i.full.end && i.full.end <= self.rope().len())
        else {
            return false;
        };
        let name = self.rope().text(mention.full.clone()).into_owned();
        if name.ends_with(':') || !name.starts_with("[^") {
            return false;
        }
        let head = format!("{name}:");
        let place = doc.inlines.iter().find(|i| {
            let fits = i.kind == InlineKind::Footnote && i.full.len() == head.len() && i.full.end <= self.rope().len();
            fits && self.rope().text(i.full.clone()) == head
        });
        let found = place.map(|i| {
            let line = self.rope().line_range(self.rope().line_of(i.full.start));
            let text = self.rope().text(i.full.end..line.end.max(i.full.end)).into_owned();
            let start = i.full.end + text.len() - text.trim_start().len();
            let mut short: String = text.trim().chars().take(MOST).collect();
            if text.trim().chars().count() > MOST {
                short.push('…');
            }
            (start, short)
        });
        self.open_tool(Open::Note(Note { at: mention.full.clone(), name, found }), cx);
        true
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
        let missing = t("There is no such note yet", "Такой сноски пока нет");
        let empty = t("The note is empty", "Сноска пуста");
        let text = match &note.found {
            Some((_, text)) if text.is_empty() => empty.to_string(),
            Some((_, text)) => text.clone(),
            None => missing.to_string(),
        };
        let written = note.found.as_ref().is_some_and(|f| !f.1.is_empty());
        let (at, accent) = (note.at.clone(), look.accent);
        let way = if note.found.is_some() { t("Go to", "Перейти") } else { t("Create", "Создать") };
        let card = card(look)
            .max_w(u(340.0))
            .p(u(5.0))
            .pl(u(12.0))
            .flex()
            .items_center()
            .gap(u(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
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
                    .hover(move |b| b.bg(accent.opacity(0.1)))
                    .child(way)
                    .on_click(cx.listener(|this, _, _, cx| this.go_to_note(cx))),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.tools.open = None;
                cx.notify();
            }));
        all.push(
            Float::new(&cx.entity(), fade(self.tools.number, card), move |e, own, window, cx| {
                let target = e.window_spot(at.start, window, cx)?;
                Some(beside(e.frame.bounds, target, own, (Side::Below, Along::Start, 5.0)))
            })
            .into_any_element(),
        );
    }
}

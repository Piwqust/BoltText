//! Tasks of a text: how many are done, and getting the finished ones out of the way.

use std::{cell::RefCell, ops::Range, rc::Rc};

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{Doc, LineKind, List, Tasks},
};
use gpui_kit::Context;

use super::{Editor, EditorEvent, fold::section};
use crate::i18n::t;

/// The tasks of the text, and the state of it they were counted in.
#[derive(Default)]
pub(super) struct Counted(RefCell<Option<(u64, Rc<Tasks>)>>);

fn is_done(doc: &Doc, item: &Range<usize>) -> bool {
    doc.line(item.start).item.and_then(|i| i.task).is_some_and(|(_, done)| done)
}

impl Editor {
    /// Counted once for every change of the text, when somebody asks for the first time.
    fn all_tasks(&self) -> Option<Rc<Tasks>> {
        // Of a file that is still being read nobody knows how many there will be.
        let doc = self.doc.as_ref().filter(|_| !self.filling)?;
        let mut counted = self.tasks.0.borrow_mut();
        if let Some((_, tasks)) = counted.as_ref().filter(|(epoch, _)| *epoch == self.epoch) {
            return Some(tasks.clone());
        }
        let tasks = Rc::new(doc.tasks());
        *counted = Some((self.epoch, tasks.clone()));
        Some(tasks)
    }

    /// How many tasks are done and how many there are, in the whole text or in the lines that are selected.
    pub fn tasks(&self) -> Option<(usize, usize)> {
        let selected = self.selection.range();
        let whole = selected.is_empty() || selected == (0..self.rope().len());
        self.all_tasks()?.within(if whole { 0..usize::MAX } else { self.lines() })
    }

    /// The same for what stands under the heading in this line. Nothing if all of it stands under one of the headings below,
    /// which says so already.
    pub(super) fn tasks_under(&self, line: usize) -> Option<(usize, usize)> {
        let doc = self.doc.as_ref().filter(|doc| matches!(doc.line(line).kind, LineKind::Heading(_)))?;
        let (tasks, count) = (self.all_tasks()?, self.rope().line_count());
        let whole = section(doc, line, count)?;
        let all = tasks.within(whole.clone())?;
        let inner = doc.headings.iter().map(|h| h.line).skip_while(|n| *n <= line).take_while(|n| *n < whole.end);
        let mut inner = inner.filter_map(|n| tasks.within(section(doc, n, count)?));
        (self.is_folded(line) || !inner.any(|part| part.1 == all.1)).then_some(all)
    }

    /// The innermost list around a line that has tasks.
    fn task_list(&self, doc: &Doc, line: usize) -> Option<List> {
        let mut list = doc.list_at(line)?;
        while !list.items.iter().any(|item| doc.line(item.start).item.is_some_and(|i| i.task.is_some())) {
            list = doc.list_around(&list)?;
        }
        Some(list)
    }

    /// Puts the finished tasks of the list around a line below the open ones. Each goes with all that stands in it, and among
    /// themselves they keep their order.
    pub(super) fn sink_finished(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.clone() else { return };
        let Some(list) = self.task_list(&doc, line) else {
            let said = t("Put the cursor into a list of tasks first.", "Сначала поставьте курсор в список задач.");
            return cx.emit(EditorEvent::Say(said.into()));
        };
        let first = list.items.iter().position(|item| is_done(&doc, item));
        let last = list.items.iter().rposition(|item| !is_done(&doc, item));
        // What is above the first finished one and below the last open one stays as it is.
        let (Some(first), Some(last)) = (first, last) else { return };
        if first > last {
            return;
        }
        let items = &list.items[first..=last];
        let place = |item: &Range<usize>| self.start_of(item.start)..self.end_of(item.end - 1);
        let whole = place(&items[0]).start..place(&items[items.len() - 1]).end;
        // The first item may stand behind the marker of another one, `1. - [x] a`. That one stays in its line.
        let marker = |item: &Range<usize>| doc.line(item.start).item.map_or(0, |i| i.marker.0 as usize);
        let lead = |item: &Range<usize>| {
            let text = self.text_at(item.start);
            (text[..marker(item)].to_string(), doc.lead(item.start, &text)[..marker(item)].to_string())
        };
        let (kept, clean) = lead(&items[0]);
        let (open, done): (Vec<_>, Vec<_>) = items.iter().partition(|item| !is_done(&doc, item));
        let head = self.selection.head;
        let mut caret = None;
        let mut new = String::with_capacity(whole.len());
        for (at, item) in open.into_iter().chain(done).enumerate() {
            let own = place(item);
            let body = own.start + marker(item);
            new.push_str(&match at {
                0 => kept.clone(),
                _ if *item == items[0] => clean.clone(),
                _ => lead(item).0,
            });
            if (own.start..=own.end).contains(&head) {
                caret = Some(whole.start + new.len() + head.saturating_sub(body));
            }
            new.push_str(&self.text_of(body..own.end));
            // Between the items it stays as it was, with empty lines or without.
            if let Some(next) = items.get(at + 1) {
                new.push_str(&self.text_of(place(&items[at]).end..place(next).start));
            }
        }
        // The caret stays with its letters.
        let beside = if head > whole.end { head - whole.len() + new.len() } else { head.min(whole.start) };
        let after = Selection::caret(caret.unwrap_or(beside));
        let number = |item: &Range<usize>| doc.line(item.start).item.and_then(|i| i.number);
        let start = number(&list.items[0]);
        let counts = start.is_some() && list.items.iter().any(|item| number(item) != start);
        self.as_one(cx, |this, cx| {
            this.replace(whole, &new, after, Doing::Other, cx);
            if counts {
                this.renumber(items[0].start, start, cx);
            }
        });
        self.bring = None;
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use crate::{
        editor::{PARSED_AT_ONCE, layout::Mark},
        tests::open,
    };

    #[gpui_kit::test]
    async fn a_heading_knows_the_tasks_under_it(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = open(dir.path(), &[], cx).await;
        let text = "# a\n\n## b\n- [x] one\n- [ ] two\n\n## c\ntext\n\n## d\n- [ ] three\n";
        desk.new_page(text);
        let under =
            |desk: &mut crate::tests::Desk<'_>| desk.edit(|e, _| [0, 2, 3, 6, 9].map(|line| e.tasks_under(line)));
        assert_eq!(under(&mut desk), [Some((1, 3)), Some((1, 2)), None, None, Some((0, 1))]);
        desk.edit(|e, cx| e.toggle_task(4, cx));
        assert_eq!(under(&mut desk), [Some((2, 3)), Some((2, 2)), None, None, Some((0, 1))]);
        desk.press("ctrl-z");
        assert_eq!(under(&mut desk)[0], Some((1, 3)));
        // One of its parts has all of them: it is said there, until that part is out of sight.
        desk.new_page("# a\n\n## b\n- [x] one\n\n## c\ntext\n");
        assert_eq!(desk.edit(|e, _| [0, 2, 5].map(|line| e.tasks_under(line))), [None, Some((1, 1)), None]);
        desk.edit(|e, cx| e.toggle_fold(0, cx));
        assert_eq!(desk.edit(|e, _| e.tasks_under(0)), Some((1, 1)));
        desk.new_page(text);
        // Nobody knows them while only the beginning of the file is there.
        desk.edit(|e, _| e.filling = true);
        assert_eq!((under(&mut desk)[0], desk.edit(|e, _| e.tasks())), (None, None));
        desk.edit(|e, _| e.filling = false);
        // In a large text the numbers come with what is parsed behind the keys.
        PARSED_AT_ONCE.set(0);
        desk.write("- [x] four");
        desk.settle();
        assert_eq!(under(&mut desk)[0], Some((2, 4)));
        PARSED_AT_ONCE.set(300 * 1024);
    }

    #[gpui_kit::test]
    async fn they_stand_beside_it_until_the_caret_comes(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = open(dir.path(), &[], cx).await;
        desk.new_page("## Дела\n\n- [x] раз\n- [ ] два");
        let labels = |desk: &mut crate::tests::Desk<'_>| {
            let editor = desk.editor();
            desk.with(|_, window, cx| {
                editor.update(cx, |e, cx| {
                    let layout = e.layout(0, window, cx);
                    let labels = layout.marks.iter().filter(|m| matches!(m, Mark::Label { .. })).count();
                    (labels, layout.height)
                })
            })
        };
        let (beside, height) = labels(&mut desk);
        assert_eq!(beside, 1);
        desk.press("ctrl-home");
        assert_eq!(labels(&mut desk), (0, height), "nothing jumps");
        desk.edit(|e, cx| e.set_reading(true, cx));
        assert_eq!(labels(&mut desk), (1, height));
    }
}

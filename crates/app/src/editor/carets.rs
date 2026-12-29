//! Several carets at once. One of them is `Editor::selection`, as it is when there are no others; the rest stand beside it.
//!
//! What a key does is written for one caret, and stays so: with several it is done at one after another, and the text is
//! looked through only when all are done. For whoever takes it back it was one step.

use std::time::{Duration, Instant};

use bolttext_core::{
    Change, Selection,
    buffer::{Carets, Lines as _},
    search::Query,
};
use gpui_kit::{ClipboardItem, Context, Pixels, Point, Window};

use super::{Bring, Editor, EditorEvent, clipboard::for_others, layout::Rect, shape::Figure};

/// More carets than this nobody has put there on purpose.
const MOST: usize = 2000;
/// Letters written faster than this are taken back together, as with one caret.
const PAUSE: Duration = Duration::from_millis(900);

/// A caret with what moving up and down has to remember about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Caret {
    selection: Selection,
    goal: Option<f32>,
    behind: Option<usize>,
}

impl Caret {
    fn new(selection: Selection) -> Self {
        Self { selection, goal: None, behind: None }
    }
}

#[derive(Default)]
pub(super) struct Others {
    /// All carets but the one in `Editor::selection`.
    list: Vec<Caret>,
    /// All of them, while something is done at one after another.
    going: Option<Going>,
    /// The last letters written at several places: how many steps there were after it, and when that was.
    typed: Option<(usize, Instant)>,
    /// Where a rectangle of text was begun with the mouse: the line and how far to the right.
    pub corner: Option<(usize, f32)>,
}

struct Going {
    all: Vec<Caret>,
    now: usize,
    changed: bool,
}

impl Others {
    /// Whether the text and the window are told only when all carets have had their turn.
    pub fn is_going(&self) -> bool {
        self.going.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

impl Editor {
    /// How many carets there are.
    pub fn caret_count(&self) -> usize {
        self.others.list.len() + 1
    }

    pub(super) fn other_selections(&self) -> impl Iterator<Item = Selection> + '_ {
        self.others.list.iter().map(|caret| caret.selection)
    }

    pub(super) fn is_anything_selected(&self) -> bool {
        !self.selection.is_empty() || self.other_selections().any(|s| !s.is_empty())
    }

    /// Only the one caret stays. False: there were no others.
    pub(super) fn one_caret(&mut self, cx: &mut Context<Self>) -> bool {
        let had = !self.others.list.is_empty() && !self.others.is_going();
        if had {
            self.others.list.clear();
            cx.emit(EditorEvent::Moved);
            cx.notify();
        }
        had
    }

    fn own(&self) -> Caret {
        Caret { selection: self.selection, goal: self.goal, behind: self.behind }
    }

    fn become_caret(&mut self, caret: Caret) {
        (self.selection, self.goal, self.behind) = (caret.selection, caret.goal, caret.behind);
    }

    /// Does something at every caret.
    pub(super) fn at_each(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        mut act: impl FnMut(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        self.go_through(false, cx, |this, cx| act(this, window, cx));
    }

    /// The same for what writes. Where nothing may be written that is said once, and not by every caret.
    pub(super) fn write_at_each(&mut self, cx: &mut Context<Self>, act: impl FnMut(&mut Self, &mut Context<Self>)) {
        if self.others.is_empty() || self.may_write(cx) {
            self.go_through(false, cx, act);
        }
    }

    /// The same for what is done to whole lines: to each of them once, however many carets are in it.
    pub(super) fn at_each_line(&mut self, cx: &mut Context<Self>, act: impl FnMut(&mut Self, &mut Context<Self>)) {
        if self.others.is_empty() || self.may_write(cx) {
            self.go_through(true, cx, act);
        }
    }

    fn go_through(
        &mut self,
        by_lines: bool,
        cx: &mut Context<Self>,
        mut act: impl FnMut(&mut Self, &mut Context<Self>),
    ) {
        if self.others.is_empty() || self.others.is_going() {
            return act(self, cx);
        }
        let (own, steps) = (self.own(), self.buffer.steps());
        let mut all = std::mem::take(&mut self.others.list);
        all.push(own);
        all.sort_by_key(|caret| (caret.selection.range().start, caret.selection.range().end));
        let main = all.iter().position(|caret| *caret == own).unwrap_or(0);
        let before = carets_of(&all, main);
        let count = all.len();
        let mut last = None;
        let mut again = Vec::with_capacity(count);
        for caret in &all {
            self.selection = caret.selection;
            let lines = self.lines();
            again.push(by_lines && last.is_some_and(|last| lines.start <= last));
            last = last.max(Some(lines.end - 1));
        }
        self.buffer.seal();
        self.others.going = Some(Going { all, now: 0, changed: false });
        for now in 0..count {
            let Some(going) = &mut self.others.going else { return };
            going.now = now;
            let caret = going.all[now];
            self.become_caret(caret);
            if !again[now] {
                act(self, cx);
            }
            let caret = self.own();
            if let Some(going) = &mut self.others.going {
                going.all[now] = caret;
            }
        }
        let Some(Going { all, changed, .. }) = self.others.going.take() else { return };
        if self.buffer.steps() > steps {
            self.buffer.join_from(steps, before, carets_of(&all, main));
        }
        let own = all[main];
        self.others.list = all;
        self.others.list.remove(main);
        self.become_caret(own);
        self.merge_carets();
        let own = self.own();
        if changed {
            self.looked_through_again(cx);
        }
        self.moved(Bring::Near, cx);
        // Moving forgets both, but it was moving up or down that has set them.
        (self.goal, self.behind) = (own.goal, own.behind);
        if changed {
            cx.emit(EditorEvent::Edited);
        }
    }

    /// Something was written at one caret: the others stand where they stood in the text. True: more is to come, and nobody
    /// has to look through the text yet.
    pub(super) fn carets_follow(&mut self, changes: &[Change]) -> bool {
        let follow = |caret: &mut Caret| {
            for change in changes {
                caret.selection.anchor = change.follow(caret.selection.anchor);
                caret.selection.head = change.follow(caret.selection.head);
            }
        };
        self.others.list.iter_mut().for_each(follow);
        let Some(going) = &mut self.others.going else { return false };
        let now = going.now;
        going.all.iter_mut().enumerate().filter(|(at, _)| *at != now).for_each(|(_, caret)| follow(caret));
        going.changed = true;
        true
    }

    /// Letters from the keyboard, at every caret. A word is taken back as a whole.
    pub(super) fn typed_at_each(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.others.is_empty() {
            return self.typed(text, cx);
        }
        let steps = self.buffer.steps();
        self.write_at_each(cx, |this, cx| this.typed(text, cx));
        let goes_on = self.others.typed.take().is_some_and(|(at, when)| at == steps && when.elapsed() < PAUSE);
        if self.buffer.steps() == steps + 1 {
            if goes_on && !text.chars().all(char::is_whitespace) {
                self.buffer.join();
            }
            self.others.typed = Some((self.buffer.steps(), Instant::now()));
        }
    }

    /// The mouse has let go.
    pub(super) fn carets_settle(&mut self) {
        self.others.corner = None;
        if !self.others.is_empty() {
            self.merge_carets();
        }
    }

    /// Two that have come to one place are one from now on, and so are two selections that lie over each other.
    fn merge_carets(&mut self) {
        let own = self.own();
        let mut all = std::mem::take(&mut self.others.list);
        all.push(own);
        all.sort_by_key(|caret| (caret.selection.range().start, caret.selection.range().end));
        let mut main = own;
        let mut merged: Vec<Caret> = Vec::with_capacity(all.len());
        for caret in all {
            let is_main = caret == main;
            let Some(last) = merged.last_mut() else {
                merged.push(caret);
                continue;
            };
            let (a, b) = (last.selection.range(), caret.selection.range());
            let touch = b.start < a.end || b.start == a.start || b.start == a.end && (a.is_empty() || b.is_empty());
            if !touch {
                merged.push(caret);
                continue;
            }
            let was_main = *last == main;
            if b.end > a.end || a.is_empty() {
                let forward = if a.is_empty() { &caret } else { &*last }.selection;
                let whole = a.start..b.end.max(a.end);
                last.selection = if forward.head < forward.anchor {
                    Selection { anchor: whole.end, head: whole.start }
                } else {
                    Selection { anchor: whole.start, head: whole.end }
                };
                (last.goal, last.behind) = (caret.goal, caret.behind);
            }
            if was_main || is_main {
                main = *last;
            }
        }
        let at = merged.iter().position(|caret| *caret == main).unwrap_or(0);
        merged.remove(at);
        self.others.list = merged;
        self.become_caret(main);
    }

    /// Puts these in place of all carets there are; the last one is the one that is followed.
    fn set_carets(&mut self, mut all: Vec<Selection>, bring: Bring, cx: &mut Context<Self>) {
        // Those nearest to the last one are the ones that are seen.
        all.drain(..all.len().saturating_sub(MOST));
        let Some(main) = all.pop() else { return };
        self.others.list = all.into_iter().map(|s| Caret::new(self.off_line_ends(s))).collect();
        self.become_caret(Caret::new(self.off_line_ends(main)));
        self.buffer.seal();
        self.merge_carets();
        self.moved(bring, cx);
    }

    /// The carets that come back with a step that was taken back or done again.
    pub(super) fn carets_again(&mut self, others: Vec<Selection>) {
        self.others.list = others.into_iter().map(Caret::new).collect();
    }

    // ---- where they come from ------------------------------------------------------------------

    /// One more caret here, or one less if there is one already.
    pub(super) fn caret_here(&mut self, at: usize) {
        let holds = |s: Selection| s.range().start <= at && at <= s.range().end;
        if let Some(there) = self.others.list.iter().position(|caret| holds(caret.selection)) {
            self.others.list.remove(there);
        } else if holds(self.selection) {
            if let Some(other) = self.others.list.pop() {
                self.become_caret(other);
            }
        } else if self.caret_count() < MOST {
            let own = self.own();
            self.others.list.push(own);
            self.become_caret(Caret::new(Selection::caret(at)));
        }
        self.buffer.seal();
    }

    /// One more caret in the row above the first one or below the last one.
    pub(super) fn caret_beside(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let edge = |caret: &Caret| caret.selection.head;
        let own = self.own();
        let all = self.others.list.iter().copied().chain([own]);
        let last = if down { all.max_by_key(edge) } else { all.min_by_key(edge) };
        let Some(last) = last.filter(|_| self.caret_count() < MOST) else { return };
        // It is moved like any caret; those that are there stay where they are.
        let mut rest = std::mem::take(&mut self.others.list);
        rest.push(own);
        self.others.going = Some(Going { all: Vec::new(), now: 0, changed: false });
        self.become_caret(last);
        self.selection = Selection::caret(last.selection.head);
        self.vertical(down, 1, false, window, cx);
        self.others.going = None;
        let new = self.own();
        if new.selection.head == last.selection.head {
            self.become_caret(own);
            rest.pop();
        }
        self.others.list = rest;
        self.merge_carets();
        self.moved(Bring::Near, cx);
        (self.goal, self.behind) = (new.goal, new.behind);
    }

    /// The word at the caret; once more, the next place with the same letters is selected too.
    pub(super) fn select_same(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            let word = self.rope().word_at(self.selection.head);
            let word = Selection { anchor: word.start, head: word.end };
            return self.select(word, Bring::Near, cx);
        }
        let range = self.selection.range();
        let Some(query) = self.same_as_selected() else { return };
        let taken = |place: &std::ops::Range<usize>| self.other_selections().any(|s| s.range() == *place);
        // From here to the end, and from the beginning on.
        let Some(next) = query.next(self.rope(), range.end, &taken).filter(|place| *place != range) else { return };
        let own = self.own();
        self.others.list.push(own);
        self.become_caret(Caret::new(Selection { anchor: next.start, head: next.end }));
        self.merge_carets();
        self.buffer.seal();
        self.moved(Bring::Near, cx);
    }

    /// Every place with the letters that are selected, or with the word at the caret.
    pub(super) fn select_every_same(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            self.select_same(cx);
        }
        let Some(query) = self.same_as_selected() else { return };
        let own = self.selection.range();
        let going = std::sync::atomic::AtomicBool::new(false);
        let found = query.find(self.rope(), MOST, &going).unwrap_or_default();
        let mut all: Vec<Selection> = found
            .into_iter()
            .filter(|place| *place != own)
            .map(|place| Selection { anchor: place.start, head: place.end })
            .collect();
        all.push(Selection { anchor: own.start, head: own.end });
        self.set_carets(all, Bring::Near, cx);
        self.bring = None;
    }

    fn same_as_selected(&self) -> Option<Query> {
        const LONGEST: usize = 10_000;
        let range = self.selection.range();
        (!range.is_empty() && range.len() < LONGEST).then(|| Query {
            text: self.selected_text(),
            case: true,
            ..Query::default()
        })
    }

    /// A caret at the end of every selected line.
    pub(super) fn caret_in_every_line(&mut self, cx: &mut Context<Self>) {
        let lines = self.lines();
        let all = lines.map(|line| Selection::caret(self.end_of(line)));
        let shown = all.filter(|s| !self.is_out_of_sight(self.rope().line_of(s.head)));
        let all: Vec<Selection> = shown.take(MOST).collect();
        self.set_carets(all, Bring::Near, cx);
    }

    /// Selects the rectangle between where the button went down and this point: a part of every line.
    pub(super) fn select_block(&mut self, point: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.at_point(point, window, cx);
        let here = (self.rope().line_of(at), self.along(point));
        let from = *self.others.corner.get_or_insert(here);
        let lines = from.0.min(here.0)..=from.0.max(here.0);
        let (left, right) = (from.1.min(here.1), from.1.max(here.1));
        let mut all = Vec::new();
        for line in lines.take(MOST).filter(|line| !self.is_out_of_sight(*line)).collect::<Vec<_>>() {
            let (start, end) = (self.locate(line, from.1, 0.0, window, cx), self.locate(line, here.1, 0.0, window, cx));
            // A line that ends before the rectangle has no part in it.
            let reaches = self.spot(line, start.max(end) - self.start_of(line), window, cx).x + 1.0 >= left;
            if reaches || right - left < 1.0 {
                all.push(Selection { anchor: start, head: end });
            }
        }
        if from.0 > here.0 {
            all.reverse();
        }
        if !all.is_empty() {
            self.set_carets(all, Bring::Near, cx);
            self.bring = None;
        }
    }

    /// How far a point is to the right of where the lines begin.
    fn along(&self, point: Point<Pixels>) -> f32 {
        f32::from(point.x - self.frame.bounds.origin.x) - self.frame.left + self.scroll.x
    }

    // ---- the clipboard -------------------------------------------------------------------------

    /// Copies what is selected at every caret, each in a line of its own. False: there is one caret, or nothing is selected.
    pub(super) fn copy_each(&mut self, cx: &mut Context<Self>) -> bool {
        if self.others.is_empty() {
            return false;
        }
        let mut all: Vec<_> = self.other_selections().chain([self.selection]).map(|s| s.range()).collect();
        all.retain(|range| !range.is_empty());
        all.sort_by_key(|range| range.start);
        let texts: Vec<String> = all.into_iter().map(|range| self.text_of(range)).collect();
        if !texts.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(for_others(texts.join("\n"))));
        }
        true
    }

    /// Pastes at every caret: as many lines as there are carets are dealt out among them.
    pub(super) fn paste_each(&mut self, plain: bool, cx: &mut Context<Self>) -> bool {
        if self.others.is_empty() {
            return false;
        }
        let Some(item) = cx.read_from_clipboard() else { return true };
        let text = item.text().unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = text.strip_suffix('\n').unwrap_or(&text).split('\n').collect();
        if lines.len() != self.caret_count() {
            self.write_at_each(cx, |this, cx| this.paste_item(item.clone(), plain, cx));
            return true;
        }
        let mut lines = lines.into_iter();
        self.write_at_each(cx, |this, cx| {
            let line = lines.next().unwrap_or_default();
            this.paste_item(ClipboardItem::new_string(line.to_string()), true, cx);
        });
        true
    }

    // ---- on the screen -------------------------------------------------------------------------

    /// The other carets and what is selected at them, as far as they are on the screen.
    pub(super) fn place_others(
        &mut self,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Vec<Rect>, Vec<Figure>) {
        let (mut carets, mut selected) = (Vec::new(), Vec::new());
        if self.others.is_empty() {
            return (carets, selected);
        }
        let (Some(first), Some(last)) = (self.frame.lines.first(), self.frame.lines.last()) else {
            return (carets, selected);
        };
        let shown = self.rope().line_range(first.number).start..self.rope().line_range(last.number).end;
        let seen: Vec<Selection> =
            self.other_selections().filter(|s| s.range().start <= shown.end && s.range().end >= shown.start).collect();
        for selection in seen {
            if !selection.is_empty() {
                selected.push(self.figure(&selection.range(), height, window, cx));
            }
            let line = self.rope().line_of(selection.head);
            let Some(y) = self.frame.lines.iter().find(|p| p.number == line).map(|p| p.y as f32) else { continue };
            let spot = self.spot(line, selection.head - self.rope().line_range(line).start, window, cx);
            let tall = (spot.height * 0.82).round().min(spot.height);
            carets.push(Rect {
                x: spot.x - 1.0,
                y: y + spot.y + ((spot.height - tall) / 2.0).round(),
                w: 2.0,
                h: tall,
            });
        }
        (carets, selected)
    }
}

fn carets_of(all: &[Caret], main: usize) -> Carets {
    let others = all.iter().enumerate().filter(|(at, _)| *at != main).map(|(_, caret)| caret.selection);
    Carets { main: all[main].selection, others: others.collect() }
}

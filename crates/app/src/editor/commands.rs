//! What the keys do: moving, selecting, writing.

use std::cell::RefCell;

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    encoding::is_no_letter,
    markdown::{Alert, LineKind, ListKind, Part, Row},
};
use gpui_kit::{ClipboardEntry, ClipboardItem, Context, Div, InteractiveElement as _, Window};

use super::{
    Bring, Editor, EditorEvent,
    clipboard::for_others,
    formats::Format,
    keys::*,
    pictures::{Source, bracketed, is_picture, parenthesed},
    tables::for_cell,
};
use crate::{i18n::t, settings::Settings};

thread_local! {
    /// The line that was copied without a selection. Pasted, it comes above the current line as a whole.
    static WHOLE_LINE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// What was copied last if it holds bytes that are no letters: as other programs get it, as it stands here, and
    /// how the file is written.
    static WITH_BYTES: RefCell<Option<(String, String, &'static str)>> = const { RefCell::new(None) };
}

/// Listens to actions. The word before them says how each is done where there are several carets: `each` moves every one,
/// `write` writes at every one, `lines` changes every line once, `one` is for a single caret, which stays alone, and `own`
/// sees to it itself.
macro_rules! on {
    ($root:expr, $cx:expr, $how:ident; $($action:ident => |$editor:ident, $window:ident, $context:ident| $body:expr),* $(,)?) => {
        $root$(.on_action($cx.listener(
            |$editor: &mut Editor, _: &$action, $window: &mut Window, $context: &mut Context<Editor>| {
                let _ = (&$editor, &$window, &$context);
                // An open list or menu may want the key.
                if !$editor.tool_key(stringify!($action), $window, $context) {
                    on!(@$how $editor, $window, $context, $body)
                }
            },
        )))*
    };
    (@each $editor:ident, $window:ident, $context:ident, $body:expr) => {
        $editor.at_each($window, $context, |$editor, $window, $context| {
            let _ = (&$window, &$context);
            $body
        })
    };
    (@write $editor:ident, $window:ident, $context:ident, $body:expr) => {
        $editor.write_at_each($context, |$editor, $context| $body)
    };
    (@lines $editor:ident, $window:ident, $context:ident, $body:expr) => {
        $editor.at_each_line($context, |$editor, $context| $body)
    };
    (@one $editor:ident, $window:ident, $context:ident, $body:expr) => {{
        $editor.one_caret($context);
        $body
    }};
    (@own $editor:ident, $window:ident, $context:ident, $body:expr) => {
        $body
    };
}

pub(super) fn listen(root: Div, cx: &mut Context<Editor>) -> Div {
    let root = on!(root, cx, each;
        Left => |e, w, cx| e.sideways(false, false, cx),
        Right => |e, w, cx| e.sideways(true, false, cx),
        SelectLeft => |e, w, cx| e.sideways(false, true, cx),
        SelectRight => |e, w, cx| e.sideways(true, true, cx),
        WordLeft => |e, w, cx| e.go(e.rope().word_before(e.selection.head), false, false, cx),
        WordRight => |e, w, cx| e.go(e.rope().word_after(e.selection.head), true, false, cx),
        SelectWordLeft => |e, w, cx| e.go(e.rope().word_before(e.selection.head), false, true, cx),
        SelectWordRight => |e, w, cx| e.go(e.rope().word_after(e.selection.head), true, true, cx),
        Up => |e, w, cx| e.up_or_down(false, w, cx),
        Down => |e, w, cx| e.up_or_down(true, w, cx),
        SelectUp => |e, w, cx| e.vertical(false, 1, true, w, cx),
        SelectDown => |e, w, cx| e.vertical(true, 1, true, w, cx),
        RowStart => |e, w, cx| e.row_edge(false, false, w, cx),
        RowEnd => |e, w, cx| e.row_edge(true, false, w, cx),
        SelectRowStart => |e, w, cx| e.row_edge(false, true, w, cx),
        SelectRowEnd => |e, w, cx| e.row_edge(true, true, w, cx),
    );
    let root = on!(root, cx, one;
        PageUp => |e, w, cx| e.turn_page(false, false, w, cx),
        PageDown => |e, w, cx| e.turn_page(true, false, w, cx),
        SelectPageUp => |e, w, cx| e.turn_page(false, true, w, cx),
        SelectPageDown => |e, w, cx| e.turn_page(true, true, w, cx),
        TextStart => |e, w, cx| e.go(0, false, false, cx),
        TextEnd => |e, w, cx| e.go(e.rope().len(), true, false, cx),
        SelectTextStart => |e, w, cx| e.go(0, false, true, cx),
        SelectTextEnd => |e, w, cx| e.go(e.rope().len(), true, true, cx),
        SelectAll => |e, w, cx| {
            // The window stays where it is.
            let range = e.wider();
            e.selection = Selection { anchor: range.start, head: range.end };
            e.moved(Bring::Near, cx);
            e.bring = None;
        },
        SelectLine => |e, w, cx| e.select_lines(cx),
    );
    let root = on!(root, cx, own;
        Indent => |e, w, cx| if e.is_anything_selected() {
            e.at_each_line(cx, |e, cx| e.indent_or_tab(cx))
        } else {
            e.write_at_each(cx, |e, cx| e.indent_or_tab(cx))
        },
        SelectWord => |e, w, cx| e.select_same(cx),
        SelectSame => |e, w, cx| e.select_same(cx),
        SelectEverySame => |e, w, cx| e.select_every_same(cx),
        CaretAbove => |e, w, cx| e.caret_beside(false, w, cx),
        CaretBelow => |e, w, cx| e.caret_beside(true, w, cx),
        CaretInEveryLine => |e, w, cx| e.caret_in_every_line(cx),
        ScrollUp => |e, w, cx| { e.scroll_by(-60.0, w, cx); cx.notify() },
        ScrollDown => |e, w, cx| { e.scroll_by(60.0, w, cx); cx.notify() },
        Undo => |e, w, cx| e.step_back(true, cx),
        Redo => |e, w, cx| e.step_back(false, cx),
        Copy => |e, w, cx| if !e.copy_each(cx) { e.copy(false, cx) },
        Cut => |e, w, cx| if e.copy_each(cx) {
            e.write_at_each(cx, |e, cx| if !e.selection.is_empty() { e.delete_to(0, cx) })
        } else {
            e.copy(true, cx)
        },
        Paste => |e, w, cx| if !e.paste_each(false, cx) { e.paste_from_clipboard(false, cx) },
        PastePlain => |e, w, cx| if !e.paste_each(true, cx) { e.paste_from_clipboard(true, cx) },
        Cancel => |e, w, cx| if !e.close_tools(cx) && !e.one_caret(cx) { cx.propagate() },
    );
    let root = on!(root, cx, write;
        Backspace => |e, w, cx| e.backspace(cx),
        Delete => |e, w, cx| e.delete(cx),
        DeleteWordLeft => |e, w, cx| e.delete_word(false, cx),
        DeleteWordRight => |e, w, cx| e.delete_word(true, cx),
        DeleteRowStart => |e, w, cx| e.delete_to(e.rope().line_range(e.caret_line()).start, cx),
        NewLine => |e, w, cx| e.new_line(cx),
        PlainNewLine => |e, w, cx| e.soft_line(cx),
        LineBelow => |e, w, cx| if !e.is_live() || !e.new_row(false, cx) {
            let end = e.end_of(e.caret_line());
            e.selection = Selection::caret(end);
            e.new_line(cx);
        },
        LineAbove => |e, w, cx| if !e.is_live() || !e.new_row(true, cx) { e.line_above(cx) },
        Strong => |e, w, cx| e.toggle_format(Format::Strong, cx),
        Emphasis => |e, w, cx| e.toggle_format(Format::Emphasis, cx),
        Strike => |e, w, cx| e.toggle_format(Format::Strike, cx),
        InlineCode => |e, w, cx| e.toggle_format(Format::Code, cx),
        InlineMath => |e, w, cx| e.toggle_format(Format::Math, cx),
        Underline => |e, w, cx| e.toggle_format(Format::Underline, cx),
        Superscript => |e, w, cx| e.toggle_format(Format::Superscript, cx),
        Subscript => |e, w, cx| e.toggle_format(Format::Subscript, cx),
        Highlight => |e, w, cx| e.toggle_format(Format::Highlight, cx),
        ClearFormat => |e, w, cx| e.clear_format(cx),
    );
    let root = on!(root, cx, lines;
        DeleteLine => |e, w, cx| e.delete_line(cx),
        Outdent => |e, w, cx| if !e.next_cell(false, cx) { e.shift_lines(false, cx) },
        IndentLines => |e, w, cx| e.shift_lines(true, cx),
        OutdentLines => |e, w, cx| e.shift_lines(false, cx),
        CopyLineUp => |e, w, cx| e.copy_lines(false, cx),
        CopyLineDown => |e, w, cx| e.copy_lines(true, cx),
        ToggleComment => |e, w, cx| e.toggle_comment(cx),
        ToggleTask => |e, w, cx| e.toggle_task(e.caret_line(), cx),
        Heading1 => |e, w, cx| e.set_heading(1, cx),
        Heading2 => |e, w, cx| e.set_heading(2, cx),
        Heading3 => |e, w, cx| e.set_heading(3, cx),
        Heading4 => |e, w, cx| e.set_heading(4, cx),
        Heading5 => |e, w, cx| e.set_heading(5, cx),
        Heading6 => |e, w, cx| e.set_heading(6, cx),
        Promote => |e, w, cx| e.shift_heading(true, cx),
        Demote => |e, w, cx| e.shift_heading(false, cx),
    );
    on!(root, cx, one;
        MoveLineUp => |e, w, cx| e.move_lines(false, cx),
        MoveLineDown => |e, w, cx| e.move_lines(true, cx),
        SectionUp => |e, w, cx| e.move_section(false, cx),
        SectionDown => |e, w, cx| e.move_section(true, cx),
        InsertLink => |e, w, cx| e.insert_link(cx),
        InsertImage => |e, w, cx| e.ask_for_picture(None, w, cx),
        FoldSection => |e, w, cx| e.fold_here(cx),
        FoldAll => |e, w, cx| e.fold_all(true, cx),
        UnfoldAll => |e, w, cx| e.fold_all(false, cx),
        Paragraph => |e, w, cx| e.make_plain(cx),
        BulletList => |e, w, cx| e.toggle_list(ListKind::Bullet, cx),
        NumberList => |e, w, cx| e.toggle_list(ListKind::Number, cx),
        TaskList => |e, w, cx| e.toggle_list(ListKind::Task, cx),
        LooseList => |e, w, cx| e.toggle_loose(cx),
        Quote => |e, w, cx| e.toggle_quote(None, cx),
        AlertNote => |e, w, cx| e.toggle_quote(Some(Alert::Note), cx),
        AlertTip => |e, w, cx| e.toggle_quote(Some(Alert::Tip), cx),
        AlertImportant => |e, w, cx| e.toggle_quote(Some(Alert::Important), cx),
        AlertWarning => |e, w, cx| e.toggle_quote(Some(Alert::Warning), cx),
        AlertCaution => |e, w, cx| e.toggle_quote(Some(Alert::Caution), cx),
        CodeBlock => |e, w, cx| e.make_code_block(cx),
        MathBlock => |e, w, cx| e.toggle_math(cx),
        HtmlBlock => |e, w, cx| e.toggle_html(cx),
        FrontMatter => |e, w, cx| e.toggle_front_matter(cx),
        InsertTable => |e, w, cx| e.ask_for_table(cx),
        TableFromText => |e, w, cx| e.table_from_text(cx),
        CopyTable => |e, w, cx| e.copy_table(cx),
        FinishedDown => |e, w, cx| e.sink_finished(e.lines().start, cx),
        InsertRule => |e, w, cx| e.insert_rule(cx),
        DuplicateBlock => |e, w, cx| e.duplicate_block(cx),
        CreateParagraph => |e, w, cx| e.new_paragraph(cx),
        DeleteBlock => |e, w, cx| e.delete_block(cx),
        ParagraphBefore => |e, w, cx| e.paragraph_beside(true, cx),
        ParagraphAfter => |e, w, cx| e.paragraph_beside(false, cx),
        CopyMarkdown => |e, w, cx| {
            WHOLE_LINE.set(None);
            e.copy_markdown(cx);
        },
        CopyRich => |e, w, cx| e.copy_rich(cx),
        CopyHtml => |e, w, cx| e.copy_html(cx),
    )
}

/// What a comment begins and ends with.
fn comment_marks(language: &str) -> Option<(&'static str, &'static str)> {
    Some(match language {
        "Rust" | "C" | "C++" | "C#" | "Java" | "JavaScript" | "JavaScript (Babel)" | "TypeScript"
        | "TypescriptReact" | "Go" | "Swift" | "Kotlin" | "Scala" | "Dart" | "PHP" | "PHP Source" | "Zig" | "GLSL"
        | "SCSS" | "Sass" | "Less" | "Groovy" | "D" | "F#" | "Objective-C" | "Objective-C++" | "Protocol Buffer"
        | "Solidity" | "JSON" | "Verilog" | "SystemVerilog" | "Odin" | "V" => ("//", ""),
        "Python" | "Ruby" | "Shell" | "YAML" | "TOML" | "PowerShell" | "Perl" | "R" | "Makefile" | "CMake"
        | "Dockerfile" | "Nix" | "Elixir" | "Git Ignore" | "Git Attributes" | "DotENV" | "Terraform" | "Julia"
        | "Nim" | "Crystal" | "fish" | "nginx" | "GraphQL" | "Tcl" | "Gomod" | "CoffeeScript" | "Requirements.txt"
        | "Robot Framework" => ("#", ""),
        "SQL" | "Lua" | "Haskell" | "Ada" | "Elm" | "AppleScript" | "VHDL" => ("--", ""),
        "INI" | "Clojure" | "Lisp" | "Assembly (x86_64)" | "REG" | "Racket" | "Scheme" => (";", ""),
        "LaTeX" | "TeX" | "Erlang" | "MATLAB" | "BibTeX" => ("%", ""),
        "Batch" => ("REM", ""),
        "HTML" | "XML" | "Markdown" | "Vue Component" | "Svelte" => ("<!--", "-->"),
        "CSS" => ("/*", "*/"),
        "Vim script" => ("\"", ""),
        _ => return None,
    })
}

impl Editor {
    fn page(&self) -> usize {
        let line = self.setting.as_ref().map_or(22.0, |s| if s.live { s.ty.text_line() } else { s.ty.code_line() });
        ((f32::from(self.frame.bounds.size.height) / line) as usize).saturating_sub(3).max(1)
    }

    /// Puts the caret somewhere. Lines that are not shown at all are passed over, and so is what stands between the cells
    /// of a table.
    fn go(&mut self, to: usize, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let (mut to, mut forward) = (to, forward);
        loop {
            while let Some(line) = Some(self.rope().line_of(to)).filter(|line| self.is_hidden(*line)) {
                let range = self.rope().line_range(line);
                // Behind the last line there is nothing to go on to.
                forward &= range.end < self.rope().len();
                to = if forward { range.end + 1 } else { range.start.saturating_sub(1) };
            }
            // A word ends in the middle of `\r\n`: whoever stands before it already goes on to the next line.
            let before = self.off_line_end(to);
            if before != to {
                to = if forward && before <= self.selection.head { to + 1 } else { before };
                continue;
            }
            // A selection may well take the bars with it.
            let place = if extend { to } else { self.to_cell(to, forward) };
            if place == to {
                break;
            }
            to = place;
        }
        let anchor = if extend { self.selection.anchor } else { to };
        self.select(Selection { anchor, head: to }, Bring::Near, cx);
    }

    fn is_hidden(&self, line: usize) -> bool {
        self.is_live()
            && (self.is_out_of_sight(line)
                || self
                    .doc
                    .as_ref()
                    .is_some_and(|d| matches!(d.line(line).kind, LineKind::Table { row: Row::Rule, .. })))
    }

    fn sideways(&mut self, right: bool, extend: bool, cx: &mut Context<Self>) {
        let range = self.selection.range();
        let to = match (extend || range.is_empty(), right) {
            (false, true) => range.end,
            (false, false) => range.start,
            (true, true) => self.rope().after(self.selection.head),
            (true, false) => self.rope().before(self.selection.head),
        };
        self.go(to, right, extend, cx);
    }

    pub(super) fn vertical(
        &mut self,
        down: bool,
        count: usize,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut head = if extend || self.selection.is_empty() {
            self.selection.head
        } else if down {
            self.selection.range().end
        } else {
            self.selection.range().start
        };
        let lines = self.rope().line_count();
        let mut goal = self.goal;
        let mut behind = self.behind == Some(head);
        for _ in 0..count {
            let line = self.rope().line_of(head);
            let start = self.rope().line_range(line).start;
            let layout = self.layout(line, window, cx);
            let spot = match layout.spot_behind(head - start).filter(|_| behind) {
                Some(spot) => spot,
                None => self.spot(line, head - start, window, cx),
            };
            let x = *goal.get_or_insert(spot.x);
            if let Some(grid) = layout.grid {
                let y = spot.y as f64 + if down { 1.5 } else { -0.5 } * grid.row as f64;
                if y > 0.0 && y < grid.rows as f64 * grid.row as f64 {
                    (head, behind) = (self.locate(line, x, y, window, cx), false);
                    continue;
                }
            } else if let Some((src, at_end)) = layout.beside(head - start, x, down, behind) {
                (head, behind) = (start + src, at_end);
                continue;
            }
            behind = false;
            let mut next = line;
            let found = loop {
                next = match if down { next + 1 } else { next.wrapping_sub(1) } {
                    n if n < lines => n,
                    _ => break None,
                };
                let layout = self.layout(next, window, cx);
                if layout.height > 0.0 {
                    break Some(layout);
                }
            };
            head = match found {
                Some(layout) if layout.grid.is_some() => {
                    self.locate(next, x, if down { 0.0 } else { layout.height as f64 - 1.0 }, window, cx)
                }
                Some(layout) => {
                    let (src, at_end) = layout.edge(x, !down);
                    behind = at_end;
                    self.rope().line_range(next).start + src
                }
                None if down && self.is_out_of_sight(lines - 1) => head,
                None if down => self.rope().len(),
                None => 0,
            };
        }
        let anchor = if extend { self.selection.anchor } else { head };
        self.select(Selection { anchor, head }, Bring::Near, cx);
        self.goal = goal;
        self.behind = behind.then_some(head);
    }

    /// A page up or down. The caret stays at its height in the window and the text goes past it; who only reads has no
    /// caret, and there the text alone goes.
    fn turn_page(&mut self, down: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let height = f32::from(self.frame.bounds.size.height) as f64;
        if self.reading && !extend {
            let line = self.setting.as_ref().map_or(20.0, |s| s.ty.text_line()) as f64;
            return self.read_on((height - line * 2.0).max(line) * if down { 1.0 } else { -1.0 }, window, cx);
        }
        let line = self.caret_line();
        let top = self.frame.lines.iter().find(|p| p.number == line).map(|p| p.y);
        // Where it will be when the text has stopped moving.
        let place = top.map(|top| top + self.caret_spot(window, cx).y as f64 - self.glide);
        self.vertical(down, self.page(), extend, window, cx);
        if let Some(place) = place.filter(|y| (0.0..height).contains(y)) {
            self.bring = Some(Bring::At(place));
        }
    }

    /// Who reads turns the text with the keys as with the wheel.
    fn read_on(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        if self.smooth {
            self.glide += by;
        } else {
            self.scroll_by(by, window, cx);
        }
        cx.notify();
    }

    fn up_or_down(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading {
            return self.read_on(if down { 60.0 } else { -60.0 }, window, cx);
        }
        self.vertical(down, 1, false, window, cx);
    }

    fn row_edge(&mut self, end: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.selection.head;
        let line = self.rope().line_of(head);
        let range = self.rope().line_range(line);
        let layout = self.layout(line, window, cx);
        let (row, broken) = match layout.grid {
            Some(_) => (0..range.len(), false),
            None => layout.row_ends(head - range.start, self.behind == Some(head)),
        };
        let to = if end {
            self.off_line_end(range.start + row.end)
        } else if row.start > 0 && layout.grid.is_none() {
            range.start + row.start
        } else {
            // First to where the text begins, then to the beginning of the line.
            let text = self.rope().line_text(line);
            let body = match self.doc.as_ref().filter(|_| self.is_live()) {
                Some(doc) => doc.line(line).body as usize,
                None => text.len() - text.trim_start().len(),
            };
            if head == range.start + body { range.start } else { range.start + body }
        };
        self.go(to, end, extend, cx);
        self.behind = Some(to).filter(|to| end && broken && self.selection.head == *to);
    }

    fn select_lines(&mut self, cx: &mut Context<Self>) {
        let lines = self.lines();
        let start = self.rope().line_range(lines.start).start;
        let end = (self.rope().line_range(lines.end - 1).end + 1).min(self.rope().len());
        // Once more takes the next line too.
        let again = self.selection.range() == (start..end) && !self.selection.is_empty();
        let end =
            if again { (self.rope().line_range(self.rope().line_of(end)).end + 1).min(self.rope().len()) } else { end };
        self.select(Selection { anchor: start, head: end }, Bring::Near, cx);
    }

    /// The lines the selection touches. One that only its very beginning is selected of does not count.
    pub(super) fn lines(&self) -> std::ops::Range<usize> {
        let range = self.selection.range();
        let first = self.rope().line_of(range.start);
        let last = self.rope().line_of(range.end);
        let last = if last > first && self.rope().line_range(last).start == range.end { last - 1 } else { last };
        first..last + 1
    }

    // ---- writing -------------------------------------------------------------------------------

    /// Puts text in place of the selection and the caret after it.
    pub(super) fn write(&mut self, text: &str, doing: Doing, cx: &mut Context<Self>) {
        if self.write_over_cells(text, cx) {
            return;
        }
        self.enter_cell();
        let range = self.selection.range();
        let after = Selection::caret(range.start + text.len());
        self.replace(range, text, after, doing, cx);
    }

    fn delete_to(&mut self, to: usize, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            let range = self.selection.head.min(to)..self.selection.head.max(to);
            if !range.is_empty() {
                let after = Selection::caret(range.start);
                self.replace(range, "", after, Doing::Deleting, cx);
            }
            return;
        }
        if self.empty_cells(cx) {
            return;
        }
        let range = self.undressed(self.selection.range());
        self.replace_counting(range.clone(), "", Selection::caret(range.start), cx);
    }

    /// Up to the beginning of the word, or of the next one. Like Backspace and Delete it takes no marks of a line by halves,
    /// and it does not go out of a cell.
    fn delete_word(&mut self, right: bool, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            return self.delete_to(0, cx);
        }
        let done = if right { self.join_next(cx) } else { self.undress(cx) };
        if done {
            return;
        }
        let at = self.selection.head;
        let mut to = if right { self.rope().word_after(at) } else { self.rope().word_before(at) };
        if let Some(doc) = self.doc.clone().filter(|_| self.is_live()) {
            let line = self.caret_line();
            let body = self.start_of(line) + doc.line(line).body as usize;
            if let Some(cell) = self.cell_here(&doc) {
                to = to.clamp(self.cell_start(&cell).min(at), self.cell_end(&cell).max(at));
            } else if !right && body < at {
                to = to.max(body);
            }
        }
        if right && self.off_line_end(to) == at && to > at {
            // Of the end of a line nothing stays behind.
            to = self.rope().after(at);
        }
        // Around nothing the marks of a format would be letters like any other.
        let range = self.undressed(at.min(to)..at.max(to));
        if !range.is_empty() {
            let after = Selection::caret(range.start);
            self.replace(range, "", after, Doing::Deleting, cx);
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        if !self.cut_pair(cx) && !self.join_next(cx) {
            self.delete_to(self.rope().after(self.selection.head), cx);
        }
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            return self.delete_to(0, cx);
        }
        // An empty pair goes as it came.
        if self.cut_pair(cx) || self.undress(cx) {
            return;
        }
        let at = self.selection.head;
        let line = self.rope().line_range(self.rope().line_of(at));
        // An indent is short, and the line may be as long as a book.
        let before = if at - line.start < 1000 { self.text_of(line.start..at) } else { String::new() };
        if !before.is_empty() && before.bytes().all(|b| b == b' ') && self.indent != "\t" {
            // One step of indent at a time.
            let step = self.indent.len().max(1);
            let less = (before.len() - 1) / step * step;
            return self.delete_to(line.start + less, cx);
        }
        self.delete_to(self.rope().before(at), cx);
    }

    fn delete_line(&mut self, cx: &mut Context<Self>) {
        let lines = self.lines();
        let start = self.rope().line_range(lines.start).start;
        let end = self.rope().line_range(lines.end - 1).end;
        let length = self.rope().len();
        let range = if end < length { start..end + 1 } else { start.saturating_sub(1)..end };
        let caret = if end < length { start } else { self.rope().line_range(lines.start.saturating_sub(1)).start };
        self.replace_counting(range, "", Selection::caret(caret), cx);
    }

    /// An empty line before the one with the caret, in the same quote and as far to the right.
    fn line_above(&mut self, cx: &mut Context<Self>) {
        let line = self.caret_line();
        let (start, text) = (self.start_of(line), self.text_at(line));
        let lead = match &self.doc {
            Some(doc) => {
                let lead = doc.lead(line, &text);
                match doc.line(line).item {
                    // Before an item stands only what the whole list stands in.
                    Some(item) => lead[..item.marker.0 as usize].to_string(),
                    None => lead,
                }
            }
            None => text.chars().take_while(|c| matches!(c, ' ' | '\t')).collect(),
        };
        self.replace(start..start, &format!("{lead}\n"), Selection::caret(start + lead.len()), Doing::Other, cx);
    }

    /// Shift+Enter.
    fn soft_line(&mut self, cx: &mut Context<Self>) {
        if self.soft_enter(cx) {
            return;
        }
        if self.is_live() { self.new_line(cx) } else { self.write("\n", Doing::Other, cx) }
    }

    fn new_line(&mut self, cx: &mut Context<Self>) {
        if self.is_markdown() {
            if !self.selection.is_empty() {
                return self.as_one(cx, |this, cx| {
                    this.delete_to(0, cx);
                    this.selection = Selection::caret(this.selection.head);
                    this.new_line(cx);
                });
            }
            if self.enter(cx) {
                return;
            }
        }
        const FAR: usize = 4096;
        let range = self.selection.range();
        let line = self.rope().line_range(self.rope().line_of(range.start));
        // Its indent, and the last sign before the caret: the line may be as long as a book.
        let first = self.rope().floor_char_boundary(range.start.min(line.start + FAR));
        let last = self.rope().ceil_char_boundary(range.start.saturating_sub(FAR).max(line.start));
        let indent: String = self.text_of(line.start..first).chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
        let open = self.text_of(last..range.start).trim_end().chars().next_back();
        let next = (range.end < self.rope().len()).then(|| self.rope().char(range.end));
        let deeper = !self.is_markdown() && !self.language.is_plain() && matches!(open, Some('{' | '[' | '(' | ':'));
        if deeper {
            let inside = format!("\n{indent}{}", self.indent);
            let shut = matches!((open, next), (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')')));
            let text = if shut { format!("{inside}\n{indent}") } else { inside.clone() };
            let after = Selection::caret(range.start + inside.len());
            return self.replace(range, &text, after, Doing::Other, cx);
        }
        self.write(&format!("\n{indent}"), Doing::Other, cx);
    }

    fn indent_or_tab(&mut self, cx: &mut Context<Self>) {
        if self.next_cell(true, cx) || self.jump_out(cx) || self.expand_tag(cx) {
            return;
        }
        let in_list = self.doc.as_ref().is_some_and(|d| d.line(self.caret_line()).item.is_some());
        if !self.selection.is_empty() || in_list {
            return self.shift_lines(true, cx);
        }
        let step = self.step(cx);
        if step == "\t" {
            return self.write("\t", Doing::Typing, cx);
        }
        let (_, column) = self.position();
        self.write(&" ".repeat(step.len() - (column - 1) % step.len()), Doing::Typing, cx);
    }

    /// What one step to the right is made of.
    fn step(&self, cx: &Context<Self>) -> String {
        if cx.global::<Settings>().real_tabs || self.indent.is_empty() { "\t".into() } else { self.indent.clone() }
    }

    /// Moves the selected lines one step to the right or to the left; items of a list go with all that is in them.
    pub(super) fn shift_lines(&mut self, right: bool, cx: &mut Context<Self>) {
        let lines = self.lines();
        let doc = self.doc.clone();
        let listed = |n: usize| doc.as_ref().is_some_and(|d| d.list_at(n).is_some());
        let own_indent = |n: usize| {
            // Code in a list has an indent of its own.
            doc.as_ref().is_some_and(|d| match d.line(n).kind {
                LineKind::Code { code, part: Part::Body } => d.codes[code as usize].fenced,
                _ => false,
            })
        };
        if listed(lines.start) && !own_indent(lines.start) && self.move_items(right, cx) {
            return;
        }
        let step = self.step(cx);
        let mut edits = Vec::new();
        for line in lines {
            let text = self.text_at(line);
            // Behind the signs of a quote, and in code behind what the block stands in.
            let from = match &doc {
                Some(doc) if own_indent(line) => doc.line(line).prefix as usize,
                Some(doc) if doc.line(line).quote > 0 => {
                    let signs =
                        text.rfind('>').filter(|at| *at < doc.line(line).prefix as usize).map_or(0, |at| at + 1);
                    signs + text[signs..].starts_with(' ') as usize
                }
                _ => 0,
            };
            let start = self.start_of(line) + from.min(text.len());
            let rest = text.get(from..).unwrap_or_default();
            if right {
                if !rest.is_empty() {
                    edits.push((start..start, step.clone()));
                }
            } else {
                let most = if step == "\t" { cx.global::<Settings>().tab_size } else { step.len() };
                let spaces = rest.bytes().take(most.max(1)).take_while(|b| *b == b' ').count();
                let count = if rest.starts_with('\t') { 1 } else { spaces };
                if count > 0 {
                    edits.push((start..start + count, String::new()));
                }
            }
        }
        self.edit_lines(edits, cx);
    }

    /// Several small edits; the selection keeps to the letters it was on.
    pub(super) fn edit_lines(&mut self, edits: Vec<(std::ops::Range<usize>, String)>, cx: &mut Context<Self>) {
        let follow = |at: usize, stays: bool| {
            let mut moved = at;
            for (range, text) in edits.iter().rev() {
                if at > range.start || (at == range.start && !stays) {
                    moved = if at >= range.end { moved - range.len() + text.len() } else { moved - (at - range.start) };
                }
            }
            moved
        };
        let Selection { anchor, head } = self.selection;
        let after = Selection { anchor: follow(anchor, anchor < head), head: follow(head, head < anchor) };
        self.replace_many(&edits, after, cx);
    }

    fn move_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        self.counting(cx, |this, cx| this.swap_lines(down, cx));
    }

    fn swap_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let lines = self.lines();
        let other = if down { lines.end } else { lines.start.wrapping_sub(1) };
        if other >= self.rope().line_count() {
            return;
        }
        let ours = self.start_of(lines.start)..self.end_of(lines.end - 1);
        let their = self.start_of(other)..self.end_of(other);
        let (our_text, their_text) = (self.text_of(ours.clone()), self.text_of(their.clone()));
        // The end of the line between them stays between them.
        let end = self.text_of(ours.end.min(their.end)..ours.start.max(their.start));
        let by = their_text.len() + end.len();
        let Selection { anchor, head } = self.selection;
        if down {
            // A selection of whole lines ends on the next one, and there may be none any more.
            let most = self.rope().len();
            let after = Selection { anchor: (anchor + by).min(most), head: (head + by).min(most) };
            self.replace(ours.start..their.end, &format!("{their_text}{end}{our_text}"), after, Doing::Other, cx);
        } else {
            let after = Selection { anchor: anchor - by, head: head - by };
            self.replace(their.start..ours.end, &format!("{our_text}{end}{their_text}"), after, Doing::Other, cx);
        }
    }

    fn copy_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let lines = self.lines();
        let range = self.start_of(lines.start)..self.end_of(lines.end - 1);
        let text = self.text_of(range.clone());
        let by = if down { text.len() + 1 } else { 0 };
        let after = Selection { anchor: self.selection.anchor + by, head: self.selection.head + by };
        self.replace(range.end..range.end, &format!("\n{text}"), after, Doing::Other, cx);
    }

    fn toggle_comment(&mut self, cx: &mut Context<Self>) {
        let Some((open, close)) = comment_marks(self.language.name()) else { return };
        let lines: Vec<(usize, String)> = self
            .lines()
            .map(|n| (self.rope().line_range(n).start, self.rope().line_text(n).into_owned()))
            .filter(|(_, t)| !t.trim().is_empty())
            .collect();
        let all = lines.iter().all(|(_, text)| text.trim_start().starts_with(open));
        let least = lines.iter().map(|(_, text)| text.len() - text.trim_start().len()).min().unwrap_or(0);
        let mut edits = Vec::new();
        for (start, text) in &lines {
            let spaces = text.len() - text.trim_start().len();
            if all {
                let from = start + spaces;
                let space = text[spaces + open.len()..].starts_with(' ') as usize;
                edits.push((from..from + open.len() + space, String::new()));
                let body = spaces + open.len() + space;
                if !close.is_empty() && text.len() >= body && text[body..].trim_end().ends_with(close) {
                    let end = start + text.trim_end().len();
                    let from = end - close.len();
                    let space = text[body..from - start].ends_with(' ') as usize;
                    edits.push((from - space..end, String::new()));
                }
            } else {
                // Blanks are not all of one length: this may be the middle of one.
                let from = start + text.floor_char_boundary(least);
                edits.push((from..from, format!("{open} ")));
                if !close.is_empty() {
                    edits.push((start + text.len()..start + text.len(), format!(" {close}")));
                }
            }
        }
        self.edit_lines(edits, cx);
    }

    pub(super) fn step_back(&mut self, back: bool, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let step = if back { self.buffer.undo() } else { self.buffer.redo() };
        if let Some((selection, changes)) = step {
            self.one_caret(cx);
            self.selection = selection;
            if let Some((charset, ending)) = self.buffer.written(back) {
                (self.file.charset, self.file.ending) = (charset, ending);
            }
            self.follow_line_ends();
            self.changed(&changes, cx);
            let others = self.buffer.others(back);
            self.carets_again(others);
        }
    }

    // ---- the clipboard -------------------------------------------------------------------------

    fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            let line = self.caret_line();
            let text = self.copied(format!("{}\n", self.text_of(self.start_of(line)..self.end_of(line))));
            WHOLE_LINE.set(Some(text.clone()));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            if cut {
                self.delete_line(cx);
            }
            return;
        }
        if self.filling && self.selection.range().end == self.rope().len() {
            // The end of what is here is not the end of the file.
            let said = t("The file is still being read.", "Файл ещё читается с диска.");
            return cx.emit(EditorEvent::Say(said.into()));
        }
        WHOLE_LINE.set(None);
        cx.write_to_clipboard(ClipboardItem::new_string(self.copied(self.selected_text())));
        if cut {
            self.delete_to(0, cx);
        }
    }

    /// The text for the clipboard. Put back into a file of the same kind it is to be what it was, byte for byte.
    fn copied(&self, text: String) -> String {
        if !text.contains(is_no_letter) {
            WITH_BYTES.set(None);
            return text;
        }
        let theirs = for_others(text.clone());
        WITH_BYTES.set(Some((theirs.clone(), text, self.file.charset.name())));
        theirs
    }

    /// The same text with its bytes again, if it is what was copied here and this file can hold them.
    fn with_bytes(&self, text: String) -> String {
        let ours = WITH_BYTES.with_borrow(|copied| {
            let (theirs, ours, charset) = copied.as_ref()?;
            (self.file.charset.kept && *charset == self.file.charset.name() && *theirs == text).then(|| ours.clone())
        });
        ours.unwrap_or(text)
    }

    fn paste_from_clipboard(&mut self, plain: bool, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        if !plain && let Some(text) = self.dressed_clipboard() {
            if self.paste_table(&text, cx) {
                return;
            }
            // In a quote every line begins with its sign.
            let text = self.fitted(&text).unwrap_or(text);
            return self.write(&text, Doing::Other, cx);
        }
        self.paste_item(item, plain, cx);
    }

    pub(super) fn paste_item(&mut self, item: ClipboardItem, plain: bool, cx: &mut Context<Self>) {
        let pictures: Vec<Source> = item
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(paths) => Some(paths.paths()),
                _ => None,
            })
            .flatten()
            .filter(|path| is_picture(path))
            .map(|path| Source::File(path.clone()))
            .collect();
        if !pictures.is_empty() && self.is_markdown() && !plain {
            return self.paste_pictures(pictures, cx);
        }
        let Some(text) = item.text().filter(|t| !t.is_empty()) else {
            let image = item.entries().iter().find_map(|entry| match entry {
                ClipboardEntry::Image(image) => Some(Source::Data(image.format, image.bytes.clone())),
                _ => None,
            });
            if let Some(image) = image.filter(|_| self.is_markdown()) {
                self.paste_pictures(vec![image], cx);
            }
            return;
        };
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let whole = WHOLE_LINE.with_borrow(|line| line.as_ref() == Some(&text));
        let text = self.with_bytes(text);
        if whole && self.selection.is_empty() && !plain {
            let start = self.start_of(self.caret_line());
            let after = Selection::caret(self.selection.head + text.len());
            return self.replace_counting(start..start, &text, after, cx);
        }
        if !plain && self.paste_columns(&text, cx) {
            return;
        }
        let address =
            !text.contains(char::is_whitespace) && (text.starts_with("https://") || text.starts_with("http://"));
        if address && !plain && self.can_be_link() {
            let link = format!("[{}]({})", bracketed(&self.selected_text()), parenthesed(&text));
            return self.write(&link, Doing::Other, cx);
        }
        if let Some(inside) = self.fitted(&text) {
            return self.write(&inside, Doing::Other, cx);
        }
        self.write(&text, Doing::Other, cx);
    }

    /// Text for a place that is not free: a cell of a table has no lines and no bars, and the lines of a quote or an item
    /// begin with its marks.
    fn fitted(&self, text: &str) -> Option<String> {
        let doc = self.doc.as_ref().filter(|_| self.is_live())?;
        let line = self.lines().start;
        if self.cell_here(doc).is_some() {
            return Some(for_cell(text));
        }
        if !text.contains('\n') {
            return None;
        }
        let lead = doc.lead(line, &self.text_at(line));
        let code = matches!(doc.line(line).kind, LineKind::Code { .. } | LineKind::Math(_));
        let quoted = lead.contains('>') || code && !lead.is_empty();
        // Items that are pasted into a list bring their own marks.
        quoted.then(|| text.trim_end_matches('\n').replace('\n', &format!("\n{lead}")))
    }
}

//! What the keys do: moving, selecting, writing.

use std::cell::RefCell;

use folio_core::{
    Selection,
    buffer::{Doing, Lines as _},
    markdown::{LineKind, Row},
};
use gpui_kit::{ClipboardEntry, ClipboardItem, Context, Div, ImageFormat, InteractiveElement as _, Window};

use super::{Bring, Editor, EditorEvent, keys::*};
use crate::settings::Settings;

thread_local! {
    /// The line that was copied without a selection. Pasted, it comes above the current line as a whole.
    static WHOLE_LINE: RefCell<Option<String>> = const { RefCell::new(None) };
}

macro_rules! on {
    ($root:expr, $cx:expr; $($action:ident => |$editor:ident, $window:ident, $context:ident| $body:expr),* $(,)?) => {
        $root$(.on_action($cx.listener(
            |$editor: &mut Editor, _: &$action, $window: &mut Window, $context: &mut Context<Editor>| {
                let _ = (&$editor, &$window, &$context);
                $body
            },
        )))*
    };
}

pub(super) fn listen(root: Div, cx: &mut Context<Editor>) -> Div {
    let root = on!(root, cx;
        Left => |e, w, cx| e.sideways(false, false, cx),
        Right => |e, w, cx| e.sideways(true, false, cx),
        SelectLeft => |e, w, cx| e.sideways(false, true, cx),
        SelectRight => |e, w, cx| e.sideways(true, true, cx),
        WordLeft => |e, w, cx| e.go(e.rope().word_before(e.selection.head), false, false, cx),
        WordRight => |e, w, cx| e.go(e.rope().word_after(e.selection.head), true, false, cx),
        SelectWordLeft => |e, w, cx| e.go(e.rope().word_before(e.selection.head), false, true, cx),
        SelectWordRight => |e, w, cx| e.go(e.rope().word_after(e.selection.head), true, true, cx),
        Up => |e, w, cx| e.vertical(false, 1, false, w, cx),
        Down => |e, w, cx| e.vertical(true, 1, false, w, cx),
        SelectUp => |e, w, cx| e.vertical(false, 1, true, w, cx),
        SelectDown => |e, w, cx| e.vertical(true, 1, true, w, cx),
        PageUp => |e, w, cx| e.vertical(false, e.page(), false, w, cx),
        PageDown => |e, w, cx| e.vertical(true, e.page(), false, w, cx),
        SelectPageUp => |e, w, cx| e.vertical(false, e.page(), true, w, cx),
        SelectPageDown => |e, w, cx| e.vertical(true, e.page(), true, w, cx),
        RowStart => |e, w, cx| e.row_edge(false, false, w, cx),
        RowEnd => |e, w, cx| e.row_edge(true, false, w, cx),
        SelectRowStart => |e, w, cx| e.row_edge(false, true, w, cx),
        SelectRowEnd => |e, w, cx| e.row_edge(true, true, w, cx),
        TextStart => |e, w, cx| e.go(0, false, false, cx),
        TextEnd => |e, w, cx| e.go(e.rope().len(), true, false, cx),
        SelectTextStart => |e, w, cx| e.go(0, false, true, cx),
        SelectTextEnd => |e, w, cx| e.go(e.rope().len(), true, true, cx),
        SelectAll => |e, w, cx| {
            // The window stays where it is.
            e.selection = Selection { anchor: 0, head: e.rope().len() };
            e.moved(Bring::Near, cx);
            e.bring = None;
        },
        SelectLine => |e, w, cx| e.select_lines(cx),
        SelectWord => |e, w, cx| {
            let word = e.rope().word_at(e.selection.head);
            e.select(Selection { anchor: word.start, head: word.end }, Bring::Near, cx);
        },
        ScrollUp => |e, w, cx| { e.scroll_by(-60.0, w, cx); cx.notify() },
        ScrollDown => |e, w, cx| { e.scroll_by(60.0, w, cx); cx.notify() },
    );
    let root = on!(root, cx;
        Backspace => |e, w, cx| e.backspace(cx),
        Delete => |e, w, cx| e.delete_to(e.rope().after(e.selection.head), cx),
        DeleteWordLeft => |e, w, cx| e.delete_to(e.rope().word_before(e.selection.head), cx),
        DeleteWordRight => |e, w, cx| e.delete_to(e.rope().word_after(e.selection.head), cx),
        DeleteLine => |e, w, cx| e.delete_line(cx),
        NewLine => |e, w, cx| e.new_line(cx),
        PlainNewLine => |e, w, cx| e.write("\n", Doing::Other, cx),
        LineBelow => |e, w, cx| {
            let end = e.rope().line_range(e.caret_line()).end;
            e.selection = Selection::caret(end);
            e.new_line(cx);
        },
        LineAbove => |e, w, cx| {
            let start = e.rope().line_range(e.caret_line()).start;
            e.replace(start..start, "\n", Selection::caret(start), Doing::Other, cx);
        },
        Indent => |e, w, cx| e.indent_or_tab(cx),
        Outdent => |e, w, cx| if !e.next_cell(false, cx) { e.shift_lines(false, cx) },
        MoveLineUp => |e, w, cx| e.move_lines(false, cx),
        MoveLineDown => |e, w, cx| e.move_lines(true, cx),
        CopyLineUp => |e, w, cx| e.copy_lines(false, cx),
        CopyLineDown => |e, w, cx| e.copy_lines(true, cx),
        ToggleComment => |e, w, cx| e.toggle_comment(cx),
        Undo => |e, w, cx| e.step_back(true, cx),
        Redo => |e, w, cx| e.step_back(false, cx),
        Copy => |e, w, cx| e.copy(false, cx),
        Cut => |e, w, cx| e.copy(true, cx),
        Paste => |e, w, cx| e.paste_from_clipboard(false, cx),
        PastePlain => |e, w, cx| e.paste_from_clipboard(true, cx),
    );
    on!(root, cx;
        Strong => |e, w, cx| e.toggle_mark("**", cx),
        Emphasis => |e, w, cx| e.toggle_mark("*", cx),
        Strike => |e, w, cx| e.toggle_mark("~~", cx),
        InlineCode => |e, w, cx| e.toggle_mark("`", cx),
        InsertLink => |e, w, cx| e.insert_link(cx),
        Heading1 => |e, w, cx| e.set_heading(1, cx),
        Heading2 => |e, w, cx| e.set_heading(2, cx),
        Heading3 => |e, w, cx| e.set_heading(3, cx),
        Heading4 => |e, w, cx| e.set_heading(4, cx),
        Heading5 => |e, w, cx| e.set_heading(5, cx),
        Heading6 => |e, w, cx| e.set_heading(6, cx),
        Paragraph => |e, w, cx| e.set_heading(0, cx),
        BulletList => |e, w, cx| e.toggle_list("- ", cx),
        NumberList => |e, w, cx| e.toggle_list("1. ", cx),
        TaskList => |e, w, cx| e.toggle_list("- [ ] ", cx),
        Quote => |e, w, cx| e.toggle_quote(cx),
        CodeBlock => |e, w, cx| e.make_code_block(cx),
        InsertTable => |e, w, cx| e.insert_table(cx),
        InsertRule => |e, w, cx| e.insert_block("---\n", 4, cx),
        ToggleTask => |e, w, cx| e.toggle_task(e.caret_line(), cx),
        Underline => |e, w, cx| e.not_yet(cx),
        Superscript => |e, w, cx| e.not_yet(cx),
        Subscript => |e, w, cx| e.not_yet(cx),
        Highlight => |e, w, cx| e.not_yet(cx),
        InlineMath => |e, w, cx| e.toggle_mark("$", cx),
        InsertImage => |e, w, cx| e.not_yet(cx),
        ClearFormat => |e, w, cx| e.not_yet(cx),
        Promote => |e, w, cx| e.not_yet(cx),
        Demote => |e, w, cx| e.not_yet(cx),
        MathBlock => |e, w, cx| e.not_yet(cx),
        HtmlBlock => |e, w, cx| e.not_yet(cx),
        FrontMatter => |e, w, cx| e.not_yet(cx),
        LooseList => |e, w, cx| e.not_yet(cx),
        AlertNote => |e, w, cx| e.not_yet(cx),
        AlertTip => |e, w, cx| e.not_yet(cx),
        AlertImportant => |e, w, cx| e.not_yet(cx),
        AlertWarning => |e, w, cx| e.not_yet(cx),
        AlertCaution => |e, w, cx| e.not_yet(cx),
        DuplicateBlock => |e, w, cx| e.not_yet(cx),
        CreateParagraph => |e, w, cx| e.not_yet(cx),
        DeleteBlock => |e, w, cx| e.not_yet(cx),
        CopyRich => |e, w, cx| e.copy_rich(cx),
        CopyHtml => |e, w, cx| e.copy_html(cx),
        CopyMarkdown => |e, w, cx| e.copy_markdown(cx),
        Cancel => |e, w, cx| cx.propagate(),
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
    fn not_yet(&mut self, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::Say(crate::i18n::t("Not there yet", "Этого пока нет").into()));
    }

    fn page(&self) -> usize {
        let line = self.setting.as_ref().map_or(22.0, |s| if s.live { s.ty.text_line() } else { s.ty.code_line() });
        ((f32::from(self.frame.bounds.size.height) / line) as usize).saturating_sub(3).max(1)
    }

    /// Puts the caret somewhere. Lines that are not shown at all are passed over.
    fn go(&mut self, to: usize, forward: bool, extend: bool, cx: &mut Context<Self>) {
        let mut to = to;
        while let Some(line) = Some(self.rope().line_of(to)).filter(|line| self.is_hidden(*line)) {
            let range = self.rope().line_range(line);
            to = if forward { (range.end + 1).min(self.rope().len()) } else { range.start.saturating_sub(1) };
        }
        let anchor = if extend { self.selection.anchor } else { to };
        self.select(Selection { anchor, head: to }, Bring::Near, cx);
    }

    fn is_hidden(&self, line: usize) -> bool {
        self.is_live()
            && self.doc.as_ref().is_some_and(|d| matches!(d.line(line).kind, LineKind::Table { row: Row::Rule, .. }))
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

    fn vertical(&mut self, down: bool, count: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut head = if extend || self.selection.is_empty() {
            self.selection.head
        } else if down {
            self.selection.range().end
        } else {
            self.selection.range().start
        };
        let lines = self.rope().line_count();
        let mut goal = self.goal;
        for _ in 0..count {
            let line = self.rope().line_of(head);
            let start = self.rope().line_range(line).start;
            let spot = self.spot(line, head - start, window, cx);
            let x = *goal.get_or_insert(spot.x);
            let layout = self.layout(line, window, cx);
            if let Some(grid) = layout.grid {
                let y = spot.y as f64 + if down { 1.5 } else { -0.5 } * grid.row as f64;
                if y > 0.0 && y < grid.rows as f64 * grid.row as f64 {
                    head = self.locate(line, x, y, window, cx);
                    continue;
                }
            } else if let Some(src) = layout.beside(head - start, x, down) {
                head = start + src;
                continue;
            }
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
                Some(layout) => self.rope().line_range(next).start + layout.edge(x, !down),
                None if down => self.rope().len(),
                None => 0,
            };
        }
        let anchor = if extend { self.selection.anchor } else { head };
        self.select(Selection { anchor, head }, Bring::Near, cx);
        self.goal = goal;
    }

    fn row_edge(&mut self, end: bool, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.selection.head;
        let line = self.rope().line_of(head);
        let range = self.rope().line_range(line);
        let layout = self.layout(line, window, cx);
        let row = if layout.grid.is_some() { 0..range.len() } else { layout.row_ends(head - range.start) };
        let to = if end {
            range.start + row.end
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
        let range = self.selection.range();
        let after = Selection::caret(range.start + text.len());
        self.replace(range, text, after, doing, cx);
    }

    /// A letter from the keyboard.
    pub(super) fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let mut letters = text.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else { return self.write(text, Doing::Typing, cx) };
        if !cx.global::<Settings>().pair_brackets {
            return self.write(text, Doing::Typing, cx);
        }
        let prose = self.is_markdown() || self.language.is_plain();
        let range = self.selection.range();
        let close = match letter {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' | '`' => Some(letter),
            '\'' if !prose => Some('\''),
            '*' | '_' | '~' if self.is_markdown() && !range.is_empty() => Some(letter),
            '«' => Some('»'),
            _ => None,
        };
        let next = (range.end < self.rope().len()).then(|| self.rope().char(range.end));
        let before = (range.start > 0).then(|| self.rope().char(self.rope().before(range.start)));
        if !range.is_empty() {
            let Some(close) = close else { return self.write(text, Doing::Typing, cx) };
            // What is selected goes between the two.
            let inside = self.selected_text();
            let start = range.start + letter.len_utf8();
            let after = Selection { anchor: start, head: start + inside.len() };
            return self.replace(range, &format!("{letter}{inside}{close}"), after, Doing::Other, cx);
        }
        if next == Some(letter) && matches!(letter, ')' | ']' | '}' | '"' | '\'' | '`' | '»') {
            // It is there already.
            return self.select(Selection::caret(range.end + letter.len_utf8()), Bring::Near, cx);
        }
        let roomy =
            next.is_none_or(|c| c.is_whitespace() || matches!(c, ')' | ']' | '}' | ',' | ';' | '.' | ':' | '>'));
        let quote = close == Some(letter);
        let after_word = before.is_some_and(|c| c.is_alphanumeric() || c == letter || c == '\\');
        match close {
            Some(close) if roomy && !(quote && after_word) => {
                let after = Selection::caret(range.start + letter.len_utf8());
                self.replace(range, &format!("{letter}{close}"), after, Doing::Other, cx);
            }
            _ => self.write(text, Doing::Typing, cx),
        }
    }

    fn delete_to(&mut self, to: usize, cx: &mut Context<Self>) {
        let range = if self.selection.is_empty() {
            self.selection.head.min(to)..self.selection.head.max(to)
        } else {
            self.selection.range()
        };
        if !range.is_empty() {
            let after = Selection::caret(range.start);
            self.replace(range, "", after, Doing::Deleting, cx);
        }
    }

    fn backspace(&mut self, cx: &mut Context<Self>) {
        if !self.selection.is_empty() {
            return self.delete_to(0, cx);
        }
        let at = self.selection.head;
        let line = self.rope().line_range(self.rope().line_of(at));
        let before = self.rope().text(line.start..at).into_owned();
        // An empty pair goes as it came.
        if let (Some(open), true) = (before.chars().next_back(), at < line.end) {
            let close = self.rope().char(at);
            if matches!((open, close), ('(', ')') | ('[', ']') | ('{', '}') | ('"', '"') | ('`', '`') | ('«', '»'))
                && cx.global::<Settings>().pair_brackets
            {
                let start = at - open.len_utf8();
                return self.replace(start..at + close.len_utf8(), "", Selection::caret(start), Doing::Other, cx);
            }
        }
        if self.unwrap_line(at, cx) {
            return;
        }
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
        self.replace(range, "", Selection::caret(caret), Doing::Other, cx);
    }

    fn new_line(&mut self, cx: &mut Context<Self>) {
        if self.selection.is_empty() && self.continue_block(cx) {
            return;
        }
        let range = self.selection.range();
        let line = self.rope().line_range(self.rope().line_of(range.start));
        let before = self.rope().text(line.start..range.start).into_owned();
        let indent: String = before.chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
        let open = before.trim_end().chars().next_back();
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
        if self.next_cell(true, cx) {
            return;
        }
        let in_list = self.is_markdown() && self.doc.as_ref().is_some_and(|d| d.line(self.caret_line()).item.is_some());
        if !self.selection.is_empty() || in_list {
            return self.shift_lines(true, cx);
        }
        if self.indent == "\t" {
            return self.write("\t", Doing::Typing, cx);
        }
        let (_, column) = self.position();
        let step = self.indent.len().max(1);
        self.write(&" ".repeat(step - (column - 1) % step), Doing::Typing, cx);
    }

    /// Moves the selected lines one step to the right or to the left.
    pub(super) fn shift_lines(&mut self, right: bool, cx: &mut Context<Self>) {
        let mut edits = Vec::new();
        for line in self.lines() {
            let start = self.rope().line_range(line).start;
            let text = self.rope().line_text(line);
            // An item of a list goes under the text of the one above.
            let item = self.doc.as_ref().and_then(|d| d.line(line).item);
            let step = item.map_or(self.indent.clone(), |i| " ".repeat((i.marker.1 - i.marker.0 + 1) as usize));
            if right {
                if !text.is_empty() {
                    edits.push((start..start, step));
                }
            } else {
                let spaces = text.bytes().take(step.len().max(1)).take_while(|b| *b == b' ').count();
                let count = if text.starts_with('\t') { 1 } else { spaces };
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
        let lines = self.lines();
        let other = if down { lines.end } else { lines.start.wrapping_sub(1) };
        if other >= self.rope().line_count() {
            return;
        }
        let ours = self.rope().line_range(lines.start).start..self.rope().line_range(lines.end - 1).end;
        let their = self.rope().line_range(other);
        let (our_text, their_text) =
            (self.rope().text(ours.clone()).into_owned(), self.rope().text(their.clone()).into_owned());
        let Selection { anchor, head } = self.selection;
        if down {
            let by = their_text.len() + 1;
            // A selection of whole lines ends on the next one, and there may be none any more.
            let most = self.rope().len();
            let after = Selection { anchor: (anchor + by).min(most), head: (head + by).min(most) };
            self.replace(ours.start..their.end, &format!("{their_text}\n{our_text}"), after, Doing::Other, cx);
        } else {
            let by = their_text.len() + 1;
            let after = Selection { anchor: anchor - by, head: head - by };
            self.replace(their.start..ours.end, &format!("{our_text}\n{their_text}"), after, Doing::Other, cx);
        }
    }

    fn copy_lines(&mut self, down: bool, cx: &mut Context<Self>) {
        let lines = self.lines();
        let range = self.rope().line_range(lines.start).start..self.rope().line_range(lines.end - 1).end;
        let text = self.rope().text(range.clone()).into_owned();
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
                let from = start + least;
                edits.push((from..from, format!("{open} ")));
                if !close.is_empty() {
                    edits.push((start + text.len()..start + text.len(), format!(" {close}")));
                }
            }
        }
        self.edit_lines(edits, cx);
    }

    fn step_back(&mut self, back: bool, cx: &mut Context<Self>) {
        let step = if back { self.buffer.undo() } else { self.buffer.redo() };
        if let Some((selection, changes)) = step {
            self.selection = selection;
            self.changed(&changes, cx);
        }
    }

    // ---- the clipboard -------------------------------------------------------------------------

    fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        if self.selection.is_empty() {
            let line = self.rope().line_range(self.caret_line());
            let text = format!("{}\n", self.rope().text(line));
            WHOLE_LINE.set(Some(text.clone()));
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            if cut {
                self.delete_line(cx);
            }
            return;
        }
        WHOLE_LINE.set(None);
        cx.write_to_clipboard(ClipboardItem::new_string(self.selected_text()));
        if cut {
            self.delete_to(0, cx);
        }
    }

    fn paste_from_clipboard(&mut self, plain: bool, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        if !plain && let Some(text) = self.dressed_clipboard() {
            return self.write(&text, Doing::Other, cx);
        }
        self.paste_item(item, plain, cx);
    }

    pub(super) fn paste_item(&mut self, item: ClipboardItem, plain: bool, cx: &mut Context<Self>) {
        let Some(text) = item.text().filter(|t| !t.is_empty()) else {
            let image = item.entries().iter().find_map(|entry| match entry {
                ClipboardEntry::Image(image) => Some(image),
                _ => None,
            });
            if let Some(image) = image.filter(|_| self.is_markdown()) {
                self.paste_image(image.format, image.bytes.clone(), cx);
            }
            return;
        };
        let text = text.replace("\r\n", "\n");
        let whole = WHOLE_LINE.with_borrow(|line| line.as_ref() == Some(&text));
        if whole && self.selection.is_empty() && !plain {
            let start = self.rope().line_range(self.caret_line()).start;
            let after = Selection::caret(self.selection.head + text.len());
            return self.replace(start..start, &text, after, Doing::Other, cx);
        }
        let address =
            !text.contains(char::is_whitespace) && (text.starts_with("https://") || text.starts_with("http://"));
        if address && !plain && self.is_markdown() && !self.selection.is_empty() && !self.selected_text().contains('\n')
        {
            let link = format!("[{}]({text})", self.selected_text());
            return self.write(&link, Doing::Other, cx);
        }
        self.write(&text, Doing::Other, cx);
    }

    /// Puts a picture from the clipboard into a file beside the text.
    fn paste_image(&mut self, format: ImageFormat, bytes: Vec<u8>, cx: &mut Context<Self>) {
        use crate::i18n::t;
        let Some(folder) = self.file.path.as_ref().and_then(|p| p.parent()) else {
            let said = t(
                "Save the document first: the picture goes into a folder beside it.",
                "Сначала сохраните документ: картинка ляжет в папку рядом с ним.",
            );
            cx.emit(EditorEvent::Say(said.into()));
            return;
        };
        let extension = match format {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Svg => "svg",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tiff => "tiff",
            _ => "png",
        };
        let assets = folder.join("assets");
        let written = std::fs::create_dir_all(&assets).and_then(|()| {
            let mut number = 1;
            let name = loop {
                let name = format!("image-{number}.{extension}");
                if !assets.join(&name).exists() {
                    break name;
                }
                number += 1;
            };
            std::fs::write(assets.join(&name), bytes).map(|()| name)
        });
        match written {
            Ok(name) => self.write(&format!("![](assets/{name})"), Doing::Other, cx),
            Err(error) => cx.emit(EditorEvent::Say(format!(
                "{}: {error}",
                t("Couldn’t save the picture", "Не удалось сохранить картинку")
            ))),
        }
    }
}

//! The editor: one text with its caret, its scrolling and everything that is typed into it.
//!
//! Only the lines on the screen are ever laid out. Where the text is scrolled to is kept as a line and a
//! distance inside it, so the length of the file does not matter for drawing.

pub mod clipboard;
mod commands;
mod element;
mod heights;
mod input;
pub mod keys;
mod layout;
mod live;
mod markup;
pub mod spelling;

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use folio_core::{
    Buffer, Change, Charset, LineEnding, Selection,
    buffer::{Doing, Lines as _},
    file::{OpenedText, Stamp},
    markdown::{self, Doc, InlineKind, LineKind, Part},
    search::{MOST_FOUND, Query},
    stats::Stats,
    syntax::{self, Highlighter, Language, LineSpans},
};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, EventEmitter, FocusHandle, Focusable, ImgResourceLoader,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, Resource, Styled as _, Task,
    Window, div, px,
};
use ropey::Rope;

use self::{
    element::EditorElement,
    heights::Heights,
    layout::{Block, Env, Grid, LineLayout, Spot, Type},
    live::Picture,
};
use crate::{
    settings::{LastLine, Settings},
    theme::{Look, look},
};

/// A longer line is laid out in rows of so many letters each, and only the rows on the screen.
const LONG_LINE: usize = 32 * 1024;
/// A Markdown text up to this size is parsed at every key press; a larger one on another thread.
pub static PARSED_AT_ONCE: AtomicUsize = AtomicUsize::new(300 * 1024);
/// A longer text is searched on another thread.
const FOUND_AT_ONCE: usize = 4 << 20;
/// More places than this are replaced by writing that part of the text anew.
const EDITED_ONE_BY_ONE: usize = 2000;
/// So many lines and no more get a height guessed from their length.
const GUESSED: usize = 300_000;
/// Time for colours in one frame.
const COLOUR_BUDGET: Duration = Duration::from_millis(4);

pub enum EditorEvent {
    /// The text is another one.
    Edited,
    /// The caret, the selection, the counters, the way it is shown.
    Moved,
    OpenLink(String),
    /// Something went wrong or needs to be said.
    Say(String),
}

impl EventEmitter<EditorEvent> for Editor {}

/// The file a text belongs to.
#[derive(Clone, Debug)]
pub struct FileInfo {
    pub path: Option<PathBuf>,
    pub charset: Charset,
    pub ending: LineEnding,
    pub stamp: Option<Stamp>,
    pub readonly: bool,
    pub damaged: bool,
}

/// Where the text is scrolled to.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Scroll {
    line: usize,
    /// How far the top of the window is below the top of `line`. Above the first line there is room.
    offset: f64,
    x: f32,
}

/// A line where it stands in the window.
struct Placed {
    number: usize,
    /// From the top of the editor.
    y: f64,
    layout: Rc<LineLayout>,
}

/// What was drawn last: the mouse is asked against it.
#[derive(Default)]
struct Frame {
    bounds: Bounds<Pixels>,
    /// Where the column of text begins, from the left of the editor.
    left: f32,
    lines: Vec<Placed>,
}

/// What the layouts depend on besides the text.
#[derive(Clone, PartialEq)]
struct Setting {
    ty: Type,
    room: f32,
    wrap: bool,
    live: bool,
    look: u64,
}

struct CaretMove {
    from: Point<f32>,
    to: Point<f32>,
    height: (f32, f32),
    since: Instant,
}

/// A search on another thread. It ends when nobody waits for it any more.
struct Finding {
    stop: Arc<AtomicBool>,
    _task: Task<()>,
}

impl Drop for Finding {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drag {
    Letters,
    Words,
    Lines,
    Scrollbar,
}

pub struct Editor {
    pub focus: FocusHandle,
    pub file: FileInfo,
    buffer: Buffer,
    selection: Selection,
    /// Letters an input method has not finished yet.
    marked: Option<Range<usize>>,
    /// The column that moving up and down keeps to.
    goal: Option<f32>,
    /// What is touched, for showing the marks around it.
    touch: Range<usize>,

    language: Language,
    highlighter: Highlighter,
    colouring: Option<Task<()>>,
    doc: Option<Arc<Doc>>,
    parsing: Option<Task<()>>,
    /// The colours of code blocks by their text.
    blocks: HashMap<u64, Rc<Vec<LineSpans>>>,
    columns: HashMap<u64, Rc<Vec<f32>>>,
    /// Shows Markdown as finished text rather than as it is written.
    live: bool,
    /// Nothing can be written, and a click opens links.
    pub reading: bool,

    setting: Option<Setting>,
    /// Layouts made before this number changed are of no use.
    epoch: u64,
    layouts: HashMap<usize, (u64, u64, Rc<LineLayout>)>,
    heights: Heights,
    scroll: Scroll,
    /// How far the wheel still has to turn the text.
    glide: f64,
    last_frame: Option<Instant>,
    /// Bring the caret into view when the size is known.
    bring: Option<Bring>,
    frame: Frame,
    /// Inside of a frame pictures may be asked for.
    drawing: bool,

    drag: Option<Drag>,
    drag_from: Range<usize>,
    /// The pointer is above or below the window while selecting.
    drag_past: f32,
    scrollbar_hold: f32,
    caret_on: bool,
    caret_since: Instant,
    caret_move: Option<CaretMove>,
    caret_seen: Option<(usize, Point<f32>, f32)>,
    blinking: Option<Task<()>>,

    pub query: Query,
    found: Rc<Vec<Range<usize>>>,
    found_now: Option<usize>,
    finding: Option<Finding>,
    pub find_error: Option<String>,

    stats: Stats,
    counting: Option<Task<()>>,
    spelling: Option<spelling::Spelling>,
    /// What one step of indent is in this file.
    indent: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bring {
    /// Only as far as needed.
    Near,
    Middle,
}

impl Editor {
    pub fn new(path: Option<PathBuf>, opened: OpenedText, cx: &mut Context<Self>) -> Self {
        let OpenedText { rope, charset, ending, stamp, readonly, damaged } = opened;
        let first_line = if rope.line_range(0).len() < 512 { rope.line_text(0).into_owned() } else { String::new() };
        let language = Language::of_file(path.as_deref(), &first_line);
        let settings = cx.global::<Settings>();
        let stamp = path.is_some().then_some(stamp);
        let indent = indent_of(&rope, settings.tab_size);
        let live = settings.live;
        let mut this = Self {
            focus: cx.focus_handle(),
            file: FileInfo { path, charset, ending, stamp, readonly, damaged },
            highlighter: Highlighter::new(language, rope.line_count()),
            heights: Heights::new(Vec::new()),
            buffer: Buffer::new(rope),
            selection: Selection::default(),
            marked: None,
            goal: None,
            touch: 0..0,
            language,
            colouring: None,
            doc: None,
            parsing: None,
            blocks: HashMap::new(),
            columns: HashMap::new(),
            live,
            reading: false,
            setting: None,
            epoch: 0,
            layouts: HashMap::new(),
            scroll: Scroll { line: 0, offset: f64::MIN, x: 0.0 },
            glide: 0.0,
            last_frame: None,
            bring: None,
            frame: Frame::default(),
            drawing: false,
            drag: None,
            drag_from: 0..0,
            drag_past: 0.0,
            scrollbar_hold: 0.0,
            caret_on: true,
            caret_since: Instant::now(),
            caret_move: None,
            caret_seen: None,
            blinking: None,
            query: Query::default(),
            found: Rc::default(),
            found_now: None,
            finding: None,
            find_error: None,
            stats: Stats::default(),
            counting: None,
            spelling: None,
            indent,
        };
        this.parse(cx);
        this.count(cx);
        this
    }

    /// A new page, written as the settings want it.
    pub fn empty(cx: &mut Context<Self>) -> Self {
        let settings = cx.global::<Settings>();
        let charset = Charset::offered().find(|c| c.name() == settings.new_charset);
        let ending = settings.new_ending.as_deref().and_then(LineEnding::by_name);
        let mut this = Self::with_text(OpenedText::of(""), cx);
        this.file.charset = charset.unwrap_or(Charset::UTF8);
        this.file.ending = ending.unwrap_or_else(LineEnding::native);
        this
    }

    /// Markdown that belongs to no file yet.
    pub fn with_text(text: OpenedText, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(None, text, cx);
        this.set_language(Language::by_word("markdown"), cx);
        this
    }

    /// A page for a file that is not there yet.
    pub fn empty_at(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self::empty(cx);
        this.set_language(Language::of_file(Some(&path), ""), cx);
        this.file.path = Some(path);
        this
    }

    // ---- what others ask -----------------------------------------------------------------------

    pub fn rope(&self) -> &Rope {
        self.buffer.rope()
    }

    pub fn is_changed(&self) -> bool {
        self.buffer.is_changed()
    }

    pub fn is_blank(&self) -> bool {
        self.file.path.is_none() && self.rope().len() == 0
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn is_markdown(&self) -> bool {
        self.language.is_markdown()
    }

    /// Whether the marks of Markdown are hidden.
    pub fn is_live(&self) -> bool {
        self.live && self.doc.is_some()
    }

    pub fn doc(&self) -> Option<&Arc<Doc>> {
        self.doc.as_ref()
    }

    pub fn stats(&self) -> Stats {
        if self.selection.is_empty() || self.selection.range().len() > 2_000_000 {
            self.stats
        } else {
            Stats::of(self.rope().slice(self.selection.range()))
        }
    }

    pub fn has_selection(&self) -> bool {
        !self.selection.is_empty()
    }

    pub fn caret(&self) -> usize {
        self.selection.head
    }

    /// The line and the column of the caret as people count them.
    pub fn position(&self) -> (usize, usize) {
        let line = self.rope().line_of(self.selection.head);
        let start = self.rope().line_range(line).start;
        let column = self.rope().byte_to_char_idx(self.selection.head) - self.rope().byte_to_char_idx(start);
        (line + 1, column + 1)
    }

    pub fn caret_line(&self) -> usize {
        self.rope().line_of(self.selection.head)
    }

    /// The first line in the window, for coming back to the same place.
    pub fn top_line(&self) -> usize {
        self.scroll.line
    }

    pub fn selected_text(&self) -> String {
        self.rope().slice(self.selection.range()).to_string()
    }

    pub fn found(&self) -> (Option<usize>, usize) {
        (self.found_now, self.found.len())
    }

    pub fn is_finding(&self) -> bool {
        self.finding.is_some()
    }

    // ---- the text ------------------------------------------------------------------------------

    /// Everything that is changed goes through here.
    fn replace(&mut self, range: Range<usize>, text: &str, after: Selection, doing: Doing, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let change = self.buffer.edit(range, text, self.selection, after, doing);
        self.selection = after;
        self.changed(&[change], cx);
    }

    fn may_write(&self, cx: &mut Context<Self>) -> bool {
        if self.reading {
            return false;
        }
        if self.file.readonly {
            let said = crate::i18n::t("This file may only be read.", "Этот файл открыт только для чтения.");
            cx.emit(EditorEvent::Say(said.into()));
        }
        !self.file.readonly
    }

    fn replace_many(&mut self, edits: &[(Range<usize>, String)], after: Selection, cx: &mut Context<Self>) {
        if edits.is_empty() || !self.may_write(cx) {
            return;
        }
        let changes = self.buffer.edit_many(edits, self.selection, after);
        self.selection = after;
        self.changed(&changes, cx);
    }

    fn changed(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        let guess = self.setting.as_ref().map_or(20.0, |s| if s.live { s.ty.text_line() } else { s.ty.code_line() });
        for change in changes {
            self.highlighter.edited(change);
            self.heights.edited(change, guess);
            if change.line < self.scroll.line {
                self.scroll.line =
                    (self.scroll.line + change.lines_inserted).saturating_sub(change.lines_removed).max(change.line);
            }
        }
        if let Some(doc) = &mut self.doc
            && self.buffer.rope().len() > PARSED_AT_ONCE.load(Ordering::Relaxed)
        {
            Arc::make_mut(doc).shift(changes, self.buffer.rope());
        }
        // A caret outside of the text would be the end of the program.
        let place = |at: usize| self.rope().floor_char_boundary(at.min(self.rope().len()));
        debug_assert_eq!(place(self.selection.head), self.selection.head);
        self.selection = Selection { anchor: place(self.selection.anchor), head: place(self.selection.head) };
        self.epoch += 1;
        self.marked = None;
        self.parse(cx);
        self.count(cx);
        self.find_again(false, cx);
        self.moved(Bring::Near, cx);
        cx.emit(EditorEvent::Edited);
    }

    fn parse(&mut self, cx: &mut Context<Self>) {
        if !self.is_markdown() {
            self.doc = None;
            self.parsing = None;
            return;
        }
        let rope = self.rope().clone();
        if rope.len() <= PARSED_AT_ONCE.load(Ordering::Relaxed) {
            self.doc = Some(Arc::new(markdown::parse(&rope.to_string())));
            self.parsing = None;
            return;
        }
        if self.parsing.is_some() {
            // It is at work; what it finds out will be old, and it begins anew then.
            return;
        }
        let version = self.buffer.version();
        let work = cx.background_spawn(async move { markdown::parse(&rope.to_string()) });
        self.parsing = Some(cx.spawn(async move |this, cx| {
            let doc = work.await;
            let _ = this.update(cx, |this, cx| {
                this.parsing = None;
                if this.buffer.version() == version {
                    this.doc = Some(Arc::new(doc));
                    this.guess_heights();
                    this.epoch += 1;
                    cx.emit(EditorEvent::Moved);
                    cx.notify();
                } else {
                    this.parse(cx);
                }
            });
        }));
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let rope = self.rope().clone();
        let small = rope.len() < 100_000;
        if small {
            self.stats = Stats::of(rope.slice(..));
            return;
        }
        self.counting = Some(cx.spawn(async move |this, cx| {
            // Counting hundreds of megabytes takes a second: not at every pause.
            cx.background_executor().timer(Duration::from_millis(250 + rope.len() as u64 / 500_000)).await;
            let stats = cx.background_spawn(async move { Stats::of(rope.slice(..)) }).await;
            let _ = this.update(cx, |this, cx| {
                this.stats = stats;
                cx.emit(EditorEvent::Moved);
            });
        }));
    }

    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        self.language = language;
        self.highlighter = Highlighter::new(language, self.rope().line_count());
        self.colouring = None;
        self.epoch += 1;
        self.parse(cx);
        self.setting = None;
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// Grows with every change of the text.
    pub fn version(&self) -> u64 {
        self.buffer.version()
    }

    /// The text of `version` was saved, maybe under another name.
    pub fn saved(&mut self, path: PathBuf, stamp: Stamp, version: u64, cx: &mut Context<Self>) {
        let renamed = self.file.path.as_ref() != Some(&path);
        self.file.path = Some(path);
        self.file.stamp = Some(stamp);
        self.file.damaged = false;
        if self.buffer.version() == version {
            self.buffer.mark_saved();
        }
        if renamed {
            let language = Language::of_file(self.file.path.as_deref(), &self.rope().line_text(0));
            if language != self.language {
                self.set_language(language, cx);
            }
        }
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// Its file is gone from the disk: what is here is all there is.
    pub fn lost_file(&mut self, cx: &mut Context<Self>) {
        self.file.stamp = None;
        self.buffer.mark_unsaved();
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    /// The file has another name or place now.
    pub fn set_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let language = Language::of_file(Some(&path), &self.rope().line_text(0));
        self.file.path = Some(path);
        if language != self.language {
            self.set_language(language, cx);
        }
        // Pictures beside the text are looked for in its folder.
        self.epoch += 1;
        cx.notify();
    }

    /// Before saving: the line breaks at the end of the text as the settings want them.
    pub fn end_with(&mut self, rule: LastLine, cx: &mut Context<Self>) {
        let rope = self.rope();
        let len = rope.len();
        let from = (0..len).rev().take_while(|at| rope.byte(*at) == b'\n').last().unwrap_or(len);
        let wanted = match rule {
            LastLine::Keep => return,
            LastLine::One if from > 0 => "\n",
            _ => "",
        };
        if len - from != wanted.len() {
            let clip = |at: usize| at.min(from + wanted.len());
            let after = Selection { anchor: clip(self.selection.anchor), head: clip(self.selection.head) };
            self.replace(from..len, wanted, after, Doing::Other, cx);
        }
    }

    /// The file was changed by somebody else: its text comes in as one step that can be taken back.
    pub fn reload(&mut self, opened: OpenedText, cx: &mut Context<Self>) {
        let new = opened.rope.to_string();
        let old = self.rope().to_string();
        let same_start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
        let same_start = old.floor_char_boundary(same_start).min(new.floor_char_boundary(same_start));
        let most = old.len().min(new.len()) - same_start;
        let mut same_end = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
        while !old.is_char_boundary(old.len() - same_end) || !new.is_char_boundary(new.len() - same_end) {
            same_end -= 1;
        }
        (self.file.charset, self.file.ending) = (opened.charset, opened.ending);
        (self.file.stamp, self.file.readonly, self.file.damaged) = (Some(opened.stamp), false, opened.damaged);
        if old != new {
            let range = same_start..old.len() - same_end;
            let text = &new[same_start..new.len() - same_end];
            let change = Change {
                start: range.start,
                removed: range.len(),
                inserted: text.len(),
                line: 0,
                lines_removed: 0,
                lines_inserted: 0,
            };
            let after =
                Selection { anchor: change.follow(self.selection.anchor), head: change.follow(self.selection.head) };
            self.replace(range, text, after, Doing::Other, cx);
            self.bring = None;
        }
        self.file.readonly = opened.readonly;
        self.buffer.mark_saved();
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// The file will be written another way: that is a change too, though the text is the same.
    pub fn set_written(&mut self, charset: Option<Charset>, ending: Option<LineEnding>, cx: &mut Context<Self>) {
        let old = (self.file.charset, self.file.ending);
        self.file.charset = charset.unwrap_or(old.0);
        self.file.ending = ending.unwrap_or(old.1);
        if old != (self.file.charset, self.file.ending) {
            self.buffer.mark_unsaved();
            cx.emit(EditorEvent::Moved);
            cx.notify();
        }
    }

    /// Puts back what was written but not saved when the program was closed.
    pub fn take_draft(&mut self, text: &str, cx: &mut Context<Self>) {
        let whole = 0..self.rope().len();
        // It was written when that was allowed, and is not to be lost if it no longer is.
        let readonly = std::mem::replace(&mut self.file.readonly, false);
        self.replace(whole, text, Selection::default(), Doing::Other, cx);
        self.file.readonly = readonly;
        self.buffer.mark_unsaved();
        self.bring = None;
    }

    // ---- the caret -----------------------------------------------------------------------------

    fn select(&mut self, selection: Selection, bring: Bring, cx: &mut Context<Self>) {
        self.selection = selection;
        self.buffer.seal();
        self.goal = None;
        self.moved(bring, cx);
    }

    fn moved(&mut self, bring: Bring, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            self.touch_here();
        }
        self.bring = Some(bring);
        self.wake_caret(cx);
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// The marks around the caret are shown. A long selection would show all of them at once and move the
    /// text about, so only its moving end counts.
    fn touch_here(&mut self) {
        let range = self.selection.range();
        let one_line = self.rope().line_of(range.start) == self.rope().line_of(range.end);
        self.touch = if one_line { range } else { self.selection.head..self.selection.head };
    }

    fn wake_caret(&mut self, cx: &mut Context<Self>) {
        self.caret_on = true;
        self.caret_since = Instant::now();
        if self.blinking.is_some() {
            return;
        }
        self.blinking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(130)).await;
                let going = this.update(cx, |this, cx| {
                    let quiet = this.caret_since.elapsed().as_millis();
                    // After a minute without a key it stands still, and nothing is drawn any more.
                    let on = !(600..=60_000).contains(&quiet) || (quiet / 560).is_multiple_of(2);
                    if on != this.caret_on {
                        this.caret_on = on;
                        cx.notify();
                    }
                    if quiet > 60_000 {
                        this.blinking = None;
                    }
                    quiet <= 60_000
                });
                if !matches!(going, Ok(true)) {
                    return;
                }
            }
        }));
    }

    /// Puts the caret at the beginning of a line and shows it.
    pub fn go_to(&mut self, line: usize, column: usize, cx: &mut Context<Self>) {
        let line = line.min(self.rope().line_count() - 1);
        let range = self.rope().line_range(line);
        let at = self.rope().floor_char_boundary((range.start + column).min(range.end));
        self.select(Selection::caret(at), Bring::Middle, cx);
    }

    /// Comes back to where the text was left.
    pub fn restore(&mut self, caret: usize, line: usize, cx: &mut Context<Self>) {
        let caret = self.rope().floor_char_boundary(caret.min(self.rope().len()));
        self.selection = Selection::caret(caret);
        self.touch_here();
        if line > 0 {
            self.scroll = Scroll { line: line.min(self.rope().line_count() - 1), offset: 0.0, x: 0.0 };
        }
        cx.notify();
    }

    // ---- layout --------------------------------------------------------------------------------

    fn settle(&mut self, setting: Setting) {
        if self.setting.as_ref() == Some(&setting) {
            return;
        }
        let guess = self.setting.as_ref().is_none_or(|old| {
            old.ty != setting.ty
                || (old.room - setting.room).abs() > 40.0
                || old.wrap != setting.wrap
                || old.live != setting.live
        });
        if self.setting.as_ref().is_some_and(|old| old.live != setting.live)
            && self.scroll.line == 0
            && self.scroll.offset <= 0.0
        {
            // At the very top, where each of the two views has its own margin.
            self.scroll.offset = f64::MIN;
        }
        self.setting = Some(setting);
        self.epoch += 1;
        self.columns.clear();
        if guess || self.heights.len() != self.rope().line_count() {
            self.guess_heights();
        }
    }

    /// Heights of lines nobody has seen yet: by how many letters they have.
    fn guess_heights(&mut self) {
        let Some(setting) = &self.setting else { return };
        let count = self.rope().line_count();
        let (line, size) = if setting.live {
            (setting.ty.text_line(), setting.ty.text_size * 0.5)
        } else {
            (setting.ty.code_line(), setting.ty.code_size * 0.6)
        };
        if count > GUESSED || !(setting.live || setting.wrap) {
            self.heights = Heights::new(vec![line; count]);
            return;
        }
        let row = (setting.room / size).max(8.0);
        let doc = self.doc.as_ref().filter(|_| setting.live);
        let mut heights = Vec::with_capacity(count);
        let mut bytes = 0;
        // Letters of other alphabets take two bytes and more; a third too many does no harm.
        let guess = |number: usize, bytes: usize| {
            let rows = (bytes as f32 * 0.75 / row).ceil().max(1.0);
            match doc.map(|d| d.line(number).kind) {
                Some(LineKind::Blank) => line * 0.62,
                Some(LineKind::Heading(level)) => line * (2.6 - level as f32 * 0.25) * rows.min(3.0),
                Some(LineKind::Table { row: markdown::Row::Rule, .. }) => 0.0,
                Some(LineKind::Table { .. }) => line * 1.5,
                Some(LineKind::Code { .. }) => line * 0.85 * rows,
                _ => line * rows,
            }
        };
        for chunk in self.buffer.rope().chunks() {
            let mut rest = chunk;
            while let Some(end) = rest.find('\n') {
                heights.push(guess(heights.len(), bytes + end));
                bytes = 0;
                rest = &rest[end + 1..];
            }
            bytes += rest.len();
        }
        heights.push(guess(heights.len(), bytes));
        self.heights = Heights::new(heights);
    }

    /// The same for all lines that are drawn the same way whether the caret is near or not.
    fn look_of(&self, line: usize, range: &Range<usize>) -> u64 {
        if !self.is_live() {
            return 0;
        }
        let mut hash = DefaultHasher::new();
        if self.touch.start <= range.end && range.start <= self.touch.end {
            self.touch.hash(&mut hash);
        }
        self.is_block_touched(line).hash(&mut hash);
        hash.finish()
    }

    fn is_block_touched(&self, line: usize) -> bool {
        let Some(doc) = &self.doc else { return false };
        let caret = self.rope().line_of(self.touch.start);
        match doc.line(line).kind {
            LineKind::Code { code, .. } => doc.codes[code as usize].lines.contains(&caret),
            LineKind::Meta(_) => matches!(doc.line(caret).kind, LineKind::Meta(_)),
            LineKind::Math(_) => {
                let (first, last) = (line.min(caret), line.max(caret));
                last - first < 200 && (first..=last).all(|n| matches!(doc.line(n).kind, LineKind::Math(_)))
            }
            _ => false,
        }
    }

    fn layout(&mut self, line: usize, window: &mut Window, cx: &mut App) -> Rc<LineLayout> {
        let range = self.rope().line_range(line);
        let look = self.look_of(line, &range);
        if let Some((epoch, seen, layout)) = self.layouts.get(&line)
            && *epoch == self.epoch
            && *seen == look
        {
            return layout.clone();
        }
        let (layout, keep) = self.lay_out(line, range, window, cx);
        let layout = Rc::new(layout);
        if keep {
            if self.layouts.len() > 2000 {
                self.layouts.clear();
            }
            self.layouts.insert(line, (self.epoch, look, layout.clone()));
        }
        self.heights.set(line, layout.height);
        layout
    }

    fn lay_out(&mut self, line: usize, range: Range<usize>, window: &mut Window, cx: &mut App) -> (LineLayout, bool) {
        let Some(setting) = self.setting.clone() else { return (LineLayout::default(), false) };
        let system = window.text_system().clone();
        let looks: Look = look(cx).clone();
        let env = Env { system: &system, look: &looks, ty: &setting.ty, width: setting.room };
        if range.len() > LONG_LINE {
            let style = layout::Style::new(layout::Face::Code, setting.ty.code_size, looks.ink);
            let columns = ((setting.room / env.letter_width(&style)) as usize).max(16);
            let first = self.rope().byte_to_char_idx(range.start);
            let letters = self.rope().byte_to_char_idx(range.end) - first;
            let grid = Grid { columns, rows: letters.div_ceil(columns).max(1), row: setting.ty.code_line(), first };
            return (LineLayout { height: grid.rows as f32 * grid.row, grid: Some(grid), ..Default::default() }, true);
        }
        let text = self.rope().line_text(line).into_owned();
        let Some(doc) = self.doc.clone().filter(|_| setting.live) else {
            let width = setting.wrap.then_some(setting.room);
            return (env.code(&text, self.highlighter.spans(line), width), true);
        };
        let info = doc.line(line);
        let picture = live::only_picture(&text, range.start, &info, &doc, line).and_then(|inline| match inline.kind {
            InlineKind::Image(url) => Some(self.picture(&doc.urls[url as usize], window, cx)),
            _ => None,
        });
        let keep = !matches!(picture, Some(Picture::Loading));
        let columns = match info.kind {
            LineKind::Table { table, .. } => self.table_columns(table as usize, &doc, &env),
            _ => Rc::default(),
        };
        let (block, inside) = self.block_colours(line, &doc);
        let source = live::Source {
            text: &text,
            start: range.start,
            number: line,
            line: info,
            doc: &doc,
            touch: self.touch.clone(),
            touched: self.touch.start <= range.end && range.start <= self.touch.end,
            block_touched: self.is_block_touched(line),
            spans: block.as_ref().and_then(|b| b.get(inside)).map_or(&[], |s| s),
            columns: &columns,
            picture,
        };
        (env.live(&source), keep)
    }

    fn picture(&mut self, address: &str, window: &mut Window, cx: &mut App) -> Picture {
        let Some(path) = self.local(address) else { return Picture::Missing };
        let resource = Resource::Path(path.into());
        let loaded = if self.drawing {
            window.use_asset::<ImgResourceLoader>(&resource, cx)
        } else {
            window.get_asset::<ImgResourceLoader>(&resource, cx)
        };
        match loaded {
            None => Picture::Loading,
            Some(Ok(image)) => {
                let size = image.size(0);
                Picture::Ready(image, (size.width.0.max(1) as f32, size.height.0.max(1) as f32))
            }
            Some(Err(_)) => Picture::Missing,
        }
    }

    /// The file an address in the text means. Pictures from the internet are not fetched.
    pub fn local(&self, address: &str) -> Option<PathBuf> {
        let address = address.strip_prefix("file:///").unwrap_or(address);
        if address.contains("://") || address.starts_with("data:") || address.is_empty() {
            return None;
        }
        let path = PathBuf::from(percent_decoded(address.split(['?', '#']).next().unwrap_or(address)));
        if path.is_absolute() {
            return Some(path);
        }
        Some(self.file.path.as_ref()?.parent()?.join(path))
    }

    fn table_columns(&mut self, table: usize, doc: &Doc, env: &Env<'_>) -> Rc<Vec<f32>> {
        const MOST: usize = 300;
        let info = &doc.tables[table];
        let lines = info.lines.start..info.lines.end.min(info.lines.start + MOST).min(self.rope().line_count());
        let texts: Vec<(usize, usize, String)> =
            lines.map(|n| (n, self.rope().line_range(n).start, self.rope().line_text(n).into_owned())).collect();
        let mut hash = DefaultHasher::new();
        texts.iter().for_each(|(_, _, text)| text.hash(&mut hash));
        let room = env.width
            - doc.line(info.lines.start).lists as f32 * env.ty.text_size * 1.6
            - doc.line(info.lines.start).quote as f32 * env.ty.text_size * 1.15;
        room.to_bits().hash(&mut hash);
        let key = hash.finish();
        if let Some(columns) = self.columns.get(&key) {
            return columns.clone();
        }
        let rows = texts
            .iter()
            .filter(|(n, ..)| !matches!(doc.line(*n).kind, LineKind::Table { row: markdown::Row::Rule, .. }))
            .map(|(number, start, text)| live::Source {
                text,
                start: *start,
                number: *number,
                line: doc.line(*number),
                doc,
                touch: 0..0,
                touched: false,
                block_touched: false,
                spans: &[],
                columns: &[],
                picture: None,
            });
        let columns = Rc::new(env.columns(info.aligns.len(), rows, room));
        if self.columns.len() > 200 {
            self.columns.clear();
        }
        self.columns.insert(key, columns.clone());
        columns
    }

    /// The colours of the code block a line is in, and which of its lines this is.
    fn block_colours(&mut self, line: usize, doc: &Doc) -> (Option<Rc<Vec<LineSpans>>>, usize) {
        const MOST: usize = 128 * 1024;
        let (lines, language) = match doc.line(line).kind {
            LineKind::Code { code, part: Part::Body } => {
                let code = &doc.codes[code as usize];
                (code.body(), Language::by_word(&code.language))
            }
            LineKind::Meta(Part::Body) => {
                let end =
                    (line..doc.lines.len()).find(|n| doc.line(*n).kind != LineKind::Meta(Part::Body)).unwrap_or(line);
                (1..end, Language::by_word("yaml"))
            }
            LineKind::Math(Part::Body) => return (None, 0),
            _ => return (None, 0),
        };
        if language.is_plain() || lines.end > self.rope().line_count() {
            return (None, 0);
        }
        let from = lines.start;
        if self.rope().line_range(lines.end - 1).end - self.rope().line_range(lines.start).start > MOST {
            return (None, 0);
        }
        let mut code = String::new();
        for number in lines {
            if number > from {
                code.push('\n');
            }
            let text = self.rope().line_text(number);
            code.push_str(text.get(doc.line(number).prefix as usize..).unwrap_or_default());
        }
        let mut hash = DefaultHasher::new();
        (language, &code).hash(&mut hash);
        let key = hash.finish();
        if self.blocks.len() > 400 {
            self.blocks.clear();
        }
        let colours = self.blocks.entry(key).or_insert_with(|| Rc::new(syntax::colour(language, &code)));
        (Some(colours.clone()), line - from)
    }

    /// Colours for the lines on the screen; the rest is worked out on another thread.
    fn colour(&mut self, lines: Range<usize>, cx: &mut Context<Self>) {
        if self.is_live() || self.language.is_plain() {
            return;
        }
        let rope = self.buffer.rope().clone();
        let lines = lines.start..lines.end.min(rope.line_count());
        let (parsed, job) = self.highlighter.settle(&rope, lines, COLOUR_BUDGET);
        if parsed {
            // The lines on the screen may have been laid out with the colours from before.
            self.epoch += 1;
        }
        let Some(job) = job.filter(|job| !job.is_empty() && self.colouring.is_none()) else { return };
        let work = cx.background_spawn(async move { job.run() });
        self.colouring = Some(cx.spawn(async move |this, cx| {
            let done = work.await;
            let _ = this.update(cx, |this, cx| {
                this.colouring = None;
                this.highlighter.take(done);
                this.epoch += 1;
                cx.notify();
            });
        }));
    }

    /// Some rows of a very long line.
    fn grid_row(&self, line: usize, grid: &Grid, row: usize, window: &mut Window, cx: &mut App) -> Block {
        let rope = self.rope();
        let range = rope.line_range(line);
        let letters = rope.byte_to_char_idx(range.end);
        let from = rope.char_to_byte_idx((grid.first + row * grid.columns).min(letters));
        let to = rope.char_to_byte_idx((grid.first + (row + 1) * grid.columns).min(letters));
        let text = rope.text(from..to).into_owned();
        let setting = self.setting.as_ref().expect("a line is laid out after the size is known");
        let system = window.text_system().clone();
        let env = Env { system: &system, look: look(cx), ty: &setting.ty, width: setting.room };
        env.grid_rows(&text, from - range.start, row as f32 * grid.row)
    }

    // ---- places --------------------------------------------------------------------------------

    /// Where a byte of a line is, from the top left corner of the line.
    fn spot(&mut self, line: usize, src: usize, window: &mut Window, cx: &mut App) -> Spot {
        let layout = self.layout(line, window, cx);
        let Some(grid) = layout.grid else { return layout.spot(src) };
        let start = self.rope().line_range(line).start;
        let letter = self.rope().byte_to_char_idx(start + src) - grid.first;
        let row = (letter / grid.columns).min(grid.rows - 1);
        self.grid_row(line, &grid, row, window, cx).spot(src)
    }

    fn locate(&mut self, line: usize, x: f32, y: f64, window: &mut Window, cx: &mut App) -> usize {
        let layout = self.layout(line, window, cx);
        let start = self.rope().line_range(line).start;
        let Some(grid) = layout.grid else { return start + layout.locate(x, y as f32) };
        let row = ((y / grid.row as f64).max(0.0) as usize).min(grid.rows - 1);
        start + self.grid_row(line, &grid, row, window, cx).locate(x, row as f32 * grid.row)
    }

    /// The byte nearest to a point of the window.
    fn at_point(&mut self, point: Point<Pixels>, window: &mut Window, cx: &mut App) -> usize {
        let x = f32::from(point.x - self.frame.bounds.origin.x) - self.frame.left + self.scroll.x;
        let y = f32::from(point.y - self.frame.bounds.origin.y) as f64;
        let Some(first) = self.frame.lines.first() else { return 0 };
        if y < first.y {
            let (number, above) = (first.number, first.y);
            return if number == 0 {
                self.locate(0, x, 0.0, window, cx)
            } else {
                self.locate(number, x, y - above, window, cx)
            };
        }
        let placed = self.frame.lines.iter().rev().find(|p| p.y <= y && p.layout.height > 0.0);
        let Some((number, top, height)) = placed.map(|p| (p.number, p.y, p.layout.height as f64)) else { return 0 };
        if y > top + height && number + 1 >= self.rope().line_count() {
            return self.rope().len();
        }
        self.locate(number, x, (y - top).min(height - 1.0), window, cx)
    }

    // ---- scrolling -----------------------------------------------------------------------------

    /// Room above the first line, and how much of the window may stay empty below the last.
    fn margins(&self) -> (f64, f64) {
        let height = f32::from(self.frame.bounds.size.height) as f64;
        let settings = self.setting.as_ref();
        let live = settings.is_some_and(|s| s.live);
        (if live { 56.0 } else { 14.0 }, height * if live { 0.5 } else { 0.35 })
    }

    fn scroll_by(&mut self, distance: f64, window: &mut Window, cx: &mut App) {
        let (above, below) = self.margins();
        let count = self.rope().line_count();
        let mut scroll = self.scroll;
        scroll.line = scroll.line.min(count - 1);
        scroll.offset = scroll.offset.max(if scroll.line == 0 { -above } else { 0.0 }) + distance;
        while scroll.offset < 0.0 && scroll.line > 0 {
            scroll.line -= 1;
            scroll.offset += self.layout(scroll.line, window, cx).height as f64;
        }
        loop {
            let height = self.layout(scroll.line, window, cx).height as f64;
            if scroll.offset < height || scroll.line + 1 >= count {
                break;
            }
            scroll.offset -= height;
            scroll.line += 1;
        }
        if scroll.line == 0 {
            scroll.offset = scroll.offset.max(-above);
        }
        // The end of the text goes up to the middle of the window and no further.
        let window_height = f32::from(self.frame.bounds.size.height) as f64;
        let mut bottom = -scroll.offset;
        let mut line = scroll.line;
        while line < count && bottom < window_height {
            bottom += self.layout(line, window, cx).height as f64;
            line += 1;
        }
        let over = (window_height - below) - bottom;
        if line >= count && over > 0.0 {
            scroll.offset -= over;
            while scroll.offset < 0.0 && scroll.line > 0 {
                scroll.line -= 1;
                scroll.offset += self.layout(scroll.line, window, cx).height as f64;
            }
            if scroll.line == 0 {
                scroll.offset = scroll.offset.max(-above);
            }
        }
        self.scroll = scroll;
    }

    /// Scrolls so far that a place is in the window.
    fn show(&mut self, at: usize, bring: Bring, window: &mut Window, cx: &mut App) {
        const FAR: usize = 200;
        let height = f32::from(self.frame.bounds.size.height) as f64;
        let line = self.rope().line_of(at);
        let src = at - self.rope().line_range(line).start;
        let spot = self.spot(line, src, window, cx);
        let typewriter = cx.global::<Settings>().typewriter;
        let settings_margin = (spot.height as f64 * 2.0).min(height * 0.2);
        let top = self.scroll.line;
        let mut y = None;
        if line >= top && line - top < FAR {
            let above: f64 = (top..line).map(|n| self.layout(n, window, cx).height as f64).sum();
            y = Some(above - self.scroll.offset + spot.y as f64);
        } else if line < top && top - line < FAR {
            let above: f64 = (line..top).map(|n| self.layout(n, window, cx).height as f64).sum();
            y = Some(-above - self.scroll.offset + spot.y as f64);
        }
        let middle = height * 0.42;
        let seen = y.is_some_and(|y| y >= settings_margin && y + spot.height as f64 <= height - settings_margin);
        match y {
            _ if seen && !typewriter => {}
            Some(y) if typewriter => self.glide = y - middle,
            Some(y) if bring == Bring::Near => {
                self.glide = 0.0;
                let bottom = y + spot.height as f64 + settings_margin - height;
                self.scroll_by(if y < settings_margin { y - settings_margin } else { bottom.max(0.0) }, window, cx);
            }
            Some(y) if y.abs() < height * 2.0 => self.glide = y - middle,
            _ => {
                self.glide = 0.0;
                self.scroll = Scroll { line, offset: spot.y as f64, x: self.scroll.x };
                self.scroll_by(-middle, window, cx);
            }
        }
        let room = self.setting.as_ref().map_or(0.0, |s| s.room);
        if self.setting.as_ref().is_some_and(|s| !s.wrap && !s.live) {
            let margin = 60.0_f32.min(room * 0.2);
            if spot.x < self.scroll.x + margin {
                self.scroll.x = (spot.x - margin).max(0.0);
            } else if spot.x > self.scroll.x + room - margin {
                self.scroll.x = spot.x - room + margin;
            }
        } else {
            self.scroll.x = 0.0;
        }
    }

    /// How tall the whole text is and how much of it is above the window.
    fn extent(&self) -> (f64, f64) {
        let (above, below) = self.margins();
        let total = self.heights.total() + above + below;
        let line = self.scroll.line.min(self.heights.len());
        (total, self.heights.above(line) + self.scroll.offset + above)
    }

    fn scroll_to_share(&mut self, share: f64, window: &mut Window, cx: &mut Context<Self>) {
        let height = f32::from(self.frame.bounds.size.height) as f64;
        let (total, _) = self.extent();
        let (above, _) = self.margins();
        let y = share.clamp(0.0, 1.0) * (total - height).max(0.0);
        let (line, offset) = if y < above { (0, (y - above) as f32) } else { self.heights.find(y - above) };
        self.scroll = Scroll { line, offset: offset as f64, x: self.scroll.x };
        self.glide = 0.0;
        self.scroll_by(0.0, window, cx);
        cx.notify();
    }

    // ---- finding -------------------------------------------------------------------------------

    pub fn find(&mut self, query: Query, cx: &mut Context<Self>) {
        self.query = query;
        self.found_now = None;
        self.find_again(true, cx);
    }

    /// Looks through the text anew. `go`: then shows the first place from the caret on.
    fn find_again(&mut self, go: bool, cx: &mut Context<Self>) {
        self.finding = None;
        if self.query.text.is_empty() {
            self.found_now = None;
            return self.take_found(Ok(Vec::new()), false, cx);
        }
        let stop = Arc::new(AtomicBool::new(false));
        if self.rope().len() <= FOUND_AT_ONCE {
            let found = self.query.find(self.rope(), MOST_FOUND, &stop);
            return self.take_found(found, go, cx);
        }
        self.found = Rc::default();
        let (rope, query, ours) = (self.rope().clone(), self.query.clone(), stop.clone());
        let task = cx.spawn(async move |this, cx| {
            // The next letter of the word may be on its way.
            cx.background_executor().timer(Duration::from_millis(60)).await;
            let found = cx.background_spawn(async move { query.find(&rope, MOST_FOUND, &ours) }).await;
            let _ = this.update(cx, |this, cx| {
                this.finding = None;
                this.take_found(found, go, cx);
            });
        });
        self.finding = Some(Finding { stop, _task: task });
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    fn take_found(&mut self, found: Result<Vec<Range<usize>>, String>, go: bool, cx: &mut Context<Self>) {
        match found {
            Ok(found) => {
                self.found = Rc::new(found);
                self.find_error = None;
            }
            Err(error) => {
                self.found = Rc::default();
                self.find_error = Some(error);
            }
        }
        self.found_now = self.found_now.filter(|n| *n < self.found.len());
        if go && !self.found.is_empty() {
            let from = self.selection.range().start;
            let next = self.found.partition_point(|r| r.start < from);
            self.go_to_found(if next < self.found.len() { next } else { 0 }, cx);
        }
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    fn go_to_found(&mut self, number: usize, cx: &mut Context<Self>) {
        let Some(range) = self.found.get(number).cloned() else { return };
        self.found_now = Some(number);
        self.select(Selection { anchor: range.start, head: range.end }, Bring::Middle, cx);
    }

    pub fn find_next(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.found.is_empty() {
            return;
        }
        let here = self.selection.range();
        let count = self.found.len();
        let next = if forward {
            self.found.partition_point(|r| r.start < here.end.max(here.start + 1)) % count
        } else {
            (self.found.partition_point(|r| r.start < here.start) + count - 1) % count
        };
        self.go_to_found(next, cx);
    }

    pub fn replace_found(&mut self, with: &str, all: bool, cx: &mut Context<Self>) {
        if self.is_finding() || !self.may_write(cx) {
            return;
        }
        if all {
            return self.replace_every(with, cx);
        }
        let Some(range) = self.found_now.and_then(|n| self.found.get(n)).cloned() else {
            return self.find_next(true, cx);
        };
        let text = self.query.replacements(self.rope(), std::slice::from_ref(&range), with).remove(0);
        let after = Selection::caret(range.start + text.len());
        self.replace(range, &text, after, Doing::Other, cx);
        self.find_next(true, cx);
    }

    fn replace_every(&mut self, with: &str, cx: &mut Context<Self>) {
        let mut places = self.found.clone();
        if places.len() == MOST_FOUND {
            // There are more than are shown.
            places = Rc::new(self.query.find(self.rope(), usize::MAX, &AtomicBool::new(false)).unwrap_or_default());
        }
        let (Some(first), Some(last)) = (places.first(), places.last()) else { return };
        let texts = self.query.replacements(self.rope(), &places, with);
        // The caret stays with the letters around it.
        let old = self.selection.range().start;
        let mut caret = old;
        for (place, text) in places.iter().zip(&texts).take_while(|(place, _)| place.start < old) {
            let passed = place.len().min(old - place.start);
            caret = caret - passed + text.len();
        }
        let after = Selection::caret(caret);
        if places.len() > EDITED_ONE_BY_ONE {
            let mut whole = String::with_capacity(last.end - first.start);
            let mut from = first.start;
            for (place, text) in places.iter().zip(&texts) {
                self.rope().slice(from..place.start).chunks().for_each(|chunk| whole.push_str(chunk));
                whole.push_str(text);
                from = place.end;
            }
            self.replace(first.start..last.end, &whole, after, Doing::Other, cx);
        } else {
            let edits: Vec<_> = places.iter().cloned().zip(texts).collect();
            self.replace_many(&edits, after, cx);
        }
        let said =
            crate::i18n::count(places.len(), ["place replaced", "places replaced"], ["замена", "замены", "замен"]);
        cx.emit(EditorEvent::Say(said));
    }

    pub fn stop_finding(&mut self, cx: &mut Context<Self>) {
        self.query.text.clear();
        self.find_again(false, cx);
    }

    pub fn set_reading(&mut self, reading: bool, cx: &mut Context<Self>) {
        self.reading = reading;
        self.epoch += 1;
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// Pictures are read from the disk again.
    pub fn reload_pictures(&mut self, cx: &mut Context<Self>) {
        let addresses = self.doc.iter().flat_map(|doc| doc.urls.iter());
        for path in addresses.filter_map(|address| self.local(address)) {
            cx.remove_asset::<ImgResourceLoader>(&Resource::Path(path.into()));
        }
        self.epoch += 1;
        cx.notify();
    }

    pub fn set_live(&mut self, live: bool, cx: &mut Context<Self>) {
        self.live = live;
        self.bring = Some(Bring::Middle);
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }
}

/// What one step of indent is in this text: a tab, or the number of spaces that is met most.
fn indent_of(rope: &Rope, tab: usize) -> String {
    let (mut tabs, mut spaces) = (0, [0usize; 9]);
    let mut before = 0;
    for line in rope.lines(ropey::LineType::LF).take(2000) {
        let mut width = 0;
        for letter in line.chars() {
            match letter {
                '\t' => {
                    tabs += 1;
                    break;
                }
                ' ' => width += 1,
                '\n' => break,
                _ => {
                    let step = width.max(before) - width.min(before);
                    if (2..=8).contains(&step) {
                        spaces[step] += 1;
                    }
                    before = width;
                    break;
                }
            }
        }
    }
    let most = (2..=8).max_by_key(|n| (spaces[*n], 8 - n)).unwrap_or(tab);
    if tabs > spaces[most] {
        "\t".into()
    } else if spaces[most] > 0 {
        " ".repeat(most)
    } else {
        " ".repeat(tab)
    }
}

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().track_focus(&self.focus).key_context(if self.is_markdown() {
            "Editor Markdown"
        } else {
            "Editor"
        });
        commands::listen(root, cx).child(EditorElement { editor: cx.entity() }).text_size(px(14.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indent_of_a_file_is_noticed() {
        let of = |text: &str| indent_of(&Rope::from_str(text), 4);
        assert_eq!(of("a\n  b\n    c\n  d\n"), "  ");
        assert_eq!(of("a\n\tb\n\t\tc\n"), "\t");
        assert_eq!(of("a\n    b\n        c\n"), "    ");
        assert_eq!(of("plain"), "    ");
    }

    #[test]
    fn addresses_are_decoded() {
        assert_eq!(percent_decoded("a%20b%2Fc"), "a b/c");
        assert_eq!(percent_decoded("%D1%8F"), "я");
        assert_eq!(percent_decoded("100%"), "100%");
    }
}

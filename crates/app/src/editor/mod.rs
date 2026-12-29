//! The editor: one text with its caret, its scrolling and everything that is typed into it.
//!
//! Only the lines on the screen are ever laid out. Where the text is scrolled to is kept as a line and a
//! distance inside it, so the length of the file does not matter for drawing.

mod arrivals;
mod blocks;
mod carets;
pub mod clipboard;
mod commands;
mod drawn;
mod element;
mod ends;
mod fold;
pub mod formats;
mod heights;
mod hover;
mod input;
pub mod keys;
mod layout;
mod links;
mod live;
#[cfg(test)]
mod look_tests;
mod markup;
mod math;
mod numbers;
mod pairs;
mod pictures;
pub mod place;
mod sections;
mod shape;
mod sheets;
mod sketch;
pub mod spelling;
mod tables;
mod tags;
mod tasks;
mod tools;
mod turn;
mod veil;

use std::{
    cell::Cell,
    collections::HashMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use bolttext_core::{
    Buffer, Change, Charset, LineEnding, Selection,
    buffer::{Doing, Lines as _},
    file::{OpenedText, Stamp, is_far},
    markdown::{self, Doc, InlineKind, LineKind, MetaForm, Part, Syntax},
    search::{MOST_FOUND, Query},
    stats::Stats,
    syntax::{self, Highlighter, Language, LineSpans, Span},
};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, DragMoveEvent, EventEmitter, ExternalPaths, FocusHandle, Focusable,
    ImgResourceLoader, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, Resource,
    StatefulInteractiveElement as _, Styled as _, Task, WeakEntity, Window, div, px,
};
use ropey::Rope;

#[allow(unused_imports)] // What picture_at and picture_of tell others.
pub use self::hover::PictureAt;
use self::{
    drawn::{Closed, Shown},
    element::EditorElement,
    fold::Folds,
    heights::Heights,
    hover::Hover,
    layout::{Block, Env, Grid, LineLayout, Spot, Type},
    live::{Picture, Ways},
    math::Maths,
    sketch::{Sketches, SvgFile, SvgFiles},
};
use crate::{
    motion::Glows,
    settings::{LastLine, Settings},
    theme::{Look, look},
};

/// A longer line is laid out in rows of so many letters each, and only the rows on the screen.
const LONG_LINE: usize = 32 * 1024;
thread_local! {
    /// A Markdown text up to this size is parsed at every key press; a larger one on another thread. Tests change it, each
    /// for itself.
    pub static PARSED_AT_ONCE: Cell<usize> = const { Cell::new(300 * 1024) };
}
/// A longer text is searched on another thread.
const FOUND_AT_ONCE: usize = 4 << 20;
/// More places than this are replaced by writing that part of the text anew.
const EDITED_ONE_BY_ONE: usize = 2000;
/// So many lines and no more get a height guessed from their length.
const GUESSED: usize = 300_000;
/// Time for colours in one frame.
const COLOUR_BUDGET: Duration = Duration::from_millis(4);
/// A text that takes longer than this to be parsed is not parsed for every letter.
const NOTICED: Duration = Duration::from_millis(30);

pub enum EditorEvent {
    /// The text is another one.
    Edited,
    /// The caret, the selection, the counters, the way it is shown.
    Moved,
    OpenLink(String),
    /// A picture or a diagram is to be looked at alone.
    Look(crate::picture::Source),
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
#[derive(Clone)]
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
    /// How much there is before the column of text.
    margin: f32,
    wrap: bool,
    live: bool,
    look: u64,
    ways: Ways,
}

/// The colours of code blocks by their first line, and the columns of tables by their number, in one epoch.
#[derive(Default)]
struct Asked {
    epoch: u64,
    colours: HashMap<usize, Arc<Vec<LineSpans>>>,
    columns: HashMap<usize, Rc<Vec<f32>>>,
}

impl Asked {
    fn now(&mut self, epoch: u64) -> &mut Self {
        if self.epoch != epoch {
            *self = Self { epoch, ..Self::default() };
        }
        self
    }
}

/// Lines of code that were laid out, by their letters. With every letter that is typed all lines are looked at anew, for one
/// of them may have changed the colours of all that follow. Nearly always it has not, and wherever the line stands now it
/// looks as it did.
#[derive(Default)]
struct Laid {
    now: LaidLines,
    /// Those that go next, unless somebody asks for them.
    before: LaidLines,
}

/// Each with the colours it was laid out in.
type LaidLines = HashMap<Box<str>, (Box<[Span]>, Rc<LineLayout>)>;

impl Laid {
    /// More than a window shows.
    const MOST: usize = 400;

    fn find(&mut self, text: &str, spans: &[Span]) -> Option<Rc<LineLayout>> {
        if let Some((colours, layout)) = self.now.get(text) {
            return (**colours == *spans).then(|| layout.clone());
        }
        let (text, line) = self.before.remove_entry(text).filter(|(_, line)| *line.0 == *spans)?;
        let layout = line.1.clone();
        self.now.insert(text, line);
        Some(layout)
    }

    fn keep(&mut self, text: &str, spans: &[Span], layout: &Rc<LineLayout>) {
        if self.now.len() >= Self::MOST {
            self.before = std::mem::take(&mut self.now);
        }
        self.now.insert(text.into(), (spans.into(), layout.clone()));
    }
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
    /// A rectangle: a part of every line.
    Block,
    Scrollbar,
    /// Something of the tools, or selected text, see `tools::carry`.
    Carry,
}

pub struct Editor {
    me: WeakEntity<Self>,
    pub focus: FocusHandle,
    pub file: FileInfo,
    buffer: Buffer,
    selection: Selection,
    /// The carets besides that one.
    others: carets::Others,
    /// The handles of what is selected.
    ends: ends::Ends,
    /// Letters an input method has not finished yet.
    marked: Option<Range<usize>>,
    /// How many steps could be taken back before the input method began.
    composed: usize,
    /// What all line ends have become in a file that had several kinds of them.
    alike: Option<LineEnding>,
    /// The column that moving up and down keeps to.
    goal: Option<f32>,
    /// The caret stands at the end of a row that is broken at this place, not at the beginning of the next row: in the text
    /// both are one place.
    behind: Option<usize>,
    /// What is touched, for showing the marks around it.
    touch: Range<usize>,

    language: Language,
    highlighter: Highlighter,
    colouring: Option<Task<()>>,
    doc: Option<Arc<Doc>>,
    parsing: Option<Task<()>>,
    /// How long that took the last time.
    parse_took: Duration,
    /// Code blocks with their colours, the one asked for last at the end.
    blocks: Vec<syntax::Piece>,
    /// What every line of a block and every row of a table asks for. It is found out once as long as nothing changes.
    asked: Asked,
    /// How wide the cells of a row are by themselves, and their longest words.
    cells: HashMap<Box<str>, Rc<[(f32, f32)]>>,
    columns: HashMap<u64, Rc<Vec<f32>>>,
    /// Shows Markdown as finished text rather than as it is written.
    live: bool,
    /// Nothing can be written, and a click opens links.
    pub reading: bool,
    /// The file is still being read, and this is only its beginning. Saved like that it would be the end of the rest.
    filling: bool,
    /// What else than plain Markdown the text was read with.
    syntax: Syntax,
    sketches: Sketches,
    folds: Folds,
    /// A section on its way.
    turn: Option<turn::Turn>,
    arrivals: arrivals::Arrivals,
    /// How far the lines of code that are not broken are moved to the left, by the first line of the block.
    pushed: HashMap<usize, f32>,
    /// How large the SVG pictures of the text were asked for.
    svg_scale: f32,

    setting: Option<Setting>,
    /// Layouts made before this number changed are of no use.
    epoch: u64,
    layouts: HashMap<usize, (u64, u64, Rc<LineLayout>)>,
    laid: Laid,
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
    /// Where the text was scrolled to in the last frame, and which text it was.
    drawn_at: Option<(Scroll, u64)>,
    /// The headings around what is shown, as it was drawn last.
    place: place::Place,
    section: place::Line,
    /// The paragraph that is not dim.
    light: Option<veil::Light>,
    /// Tasks that have just been ticked, or not any more, by their lines.
    ticked: Vec<(usize, Instant)>,
    /// How far to the side the text is drawn just now.
    slid: f32,
    /// How much of its top lies under the field for finding.
    bar: f32,
    hovered: Hover,
    /// How much of what the pointer calls is there: the arrow of a heading or the button of a block, and its ground.
    glows: (Glows<usize>, Glows<hover::Press>),
    /// The block of code that was just copied.
    copied: Option<(usize, Instant)>,
    /// The wheel moves the text little by little.
    smooth: bool,
    /// The caret slides.
    slides: bool,
    /// The line that is written stays in the middle.
    typewriter: bool,
    no_scrollbar: bool,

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
    /// The version of the text that came out of replacing all places at once, and how many there were.
    replaced: Option<(u64, usize)>,
    finding: Option<Finding>,
    pub find_error: Option<String>,

    stats: Stats,
    counting: Option<Task<()>>,
    /// The numbers of what is selected: of which part, in which version of the text.
    chosen: Option<(Range<usize>, u64, Stats)>,
    counting_chosen: Option<Task<()>>,
    tasks: tasks::Counted,
    spelling: Option<spelling::Spelling>,
    /// What one step of indent is in this file.
    indent: String,
    state: formats::StateCache,
    tools: tools::Tools,
    links: links::Links,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Bring {
    /// Only as far as needed.
    Near,
    Middle,
    /// So far that it is at this height in the window.
    At(f64),
}

impl Editor {
    pub fn new(path: Option<PathBuf>, opened: OpenedText, cx: &mut Context<Self>) -> Self {
        let OpenedText { rope, charset, ending, stamp, readonly, damaged, markdown } = opened;
        let first_line = if rope.line_range(0).len() < 512 { rope.line_text(0).into_owned() } else { String::new() };
        let language = Language::of_file(path.as_deref(), &first_line);
        let settings = cx.global::<Settings>();
        let stamp = path.is_some().then_some(stamp);
        let indent = indent_of(&rope, settings.tab_size);
        let live = settings.live;
        let mut this = Self {
            me: cx.weak_entity(),
            focus: cx.focus_handle(),
            file: FileInfo { path, charset, ending, stamp, readonly, damaged },
            highlighter: Highlighter::new(language, rope.line_count()),
            heights: Heights::new(Vec::new()),
            buffer: Buffer::new(rope),
            selection: Selection::default(),
            others: carets::Others::default(),
            ends: ends::Ends::default(),
            marked: None,
            composed: 0,
            alike: None,
            goal: None,
            behind: None,
            touch: 0..0,
            language,
            colouring: None,
            doc: None,
            parsing: None,
            parse_took: Duration::ZERO,
            blocks: Vec::new(),
            asked: Asked::default(),
            cells: HashMap::new(),
            columns: HashMap::new(),
            live,
            reading: false,
            filling: false,
            syntax: syntax_of(settings),
            sketches: Sketches::default(),
            folds: Folds::default(),
            turn: None,
            arrivals: Default::default(),
            pushed: HashMap::new(),
            svg_scale: 1.0,
            setting: None,
            epoch: 0,
            layouts: HashMap::new(),
            laid: Laid::default(),
            scroll: Scroll { line: 0, offset: f64::MIN, x: 0.0 },
            glide: 0.0,
            last_frame: None,
            bring: None,
            frame: Frame::default(),
            drawing: false,
            drawn_at: None,
            place: place::Place::default(),
            section: place::Line::default(),
            light: None,
            ticked: Vec::new(),
            slid: 0.0,
            bar: 0.0,
            hovered: Hover::default(),
            glows: Default::default(),
            copied: None,
            smooth: true,
            slides: true,
            typewriter: false,
            no_scrollbar: false,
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
            replaced: None,
            finding: None,
            find_error: None,
            stats: Stats::default(),
            counting: None,
            chosen: None,
            counting_chosen: None,
            tasks: tasks::Counted::default(),
            spelling: None,
            indent,
            state: formats::StateCache::default(),
            tools: tools::Tools::default(),
            links: links::Links::default(),
        };
        this.take_doc(markdown, cx);
        this.count(cx);
        this
    }

    /// The first pages of a large file. They can be read, and nothing can be done to them until `fill` brings the whole.
    pub fn beginning(path: PathBuf, opened: OpenedText, cx: &mut Context<Self>) -> Self {
        Self { filling: true, ..Self::new(Some(path), opened, cx) }
    }

    /// Only the beginning of the file is here so far.
    pub fn is_filling(&self) -> bool {
        self.filling
    }

    /// The whole text is there. Whoever was reading its beginning goes on where they were.
    pub fn fill(&mut self, opened: OpenedText, cx: &mut Context<Self>) {
        let OpenedText { rope, charset, ending, stamp, readonly, damaged, markdown } = opened;
        // The lines are the same ones, but in a file with line ends of several kinds they are longer than was thought.
        let place = |at: usize| {
            let line = self.rope().line_of(at);
            (line, at - self.rope().line_range(line).start)
        };
        let (anchor, head) = (place(self.selection.anchor), place(self.selection.head));
        self.filling = false;
        self.one_caret(cx);
        self.file = FileInfo { path: self.file.path.take(), charset, ending, stamp: Some(stamp), readonly, damaged };
        self.renew(rope, cx);
        let place = |(line, column): (usize, usize)| {
            let range = self.rope().line_range(line.min(self.rope().line_count() - 1));
            self.rope().floor_char_boundary((range.start + column).min(range.end))
        };
        self.selection = Selection { anchor: place(anchor), head: place(head) };
        self.look_anew(markdown, cx);
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// Another text in place of this one, with nothing to take back.
    fn renew(&mut self, rope: Rope, cx: &App) {
        self.highlighter = Highlighter::new(self.language, rope.line_count());
        self.colouring = None;
        self.indent = indent_of(&rope, cx.global::<Settings>().tab_size);
        self.buffer.fill(rope);
    }

    /// Finds out about it what is known about every text.
    fn look_anew(&mut self, markdown: Option<(Syntax, Arc<Doc>)>, cx: &mut Context<Self>) {
        self.touch_here();
        self.drag_from = self.selection.range();
        self.take_doc(markdown, cx);
        self.epoch += 1;
        self.guess_heights();
        self.count(cx);
        self.find_again(false, cx);
    }

    /// What the text consists of, if that was found out where it was read.
    fn take_doc(&mut self, markdown: Option<(Syntax, Arc<Doc>)>, cx: &mut Context<Self>) {
        match markdown.filter(|(syntax, _)| *syntax == self.syntax && self.is_markdown()) {
            Some((_, doc)) => {
                (self.doc, self.parsing) = (Some(doc), None);
                self.refold();
                self.check_links(links::PAUSE, cx);
            }
            None => self.parse(cx),
        }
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

    /// How many lines are not as they are in the file, if that is known.
    pub fn lines_changed(&self) -> Option<usize> {
        self.buffer.lines_changed()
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
        match &self.chosen {
            _ if self.selection.is_empty() || self.selection.range() == (0..self.rope().len()) => self.stats,
            Some((_, _, stats)) => *stats,
            None => Stats::default(),
        }
    }

    /// Whether the numbers of the selection are of another one.
    fn is_miscounted(&self) -> bool {
        let (range, version) = (self.selection.range(), self.version());
        let counts = !range.is_empty() && range != (0..self.rope().len());
        counts
            && self.counting_chosen.is_none()
            && self.chosen.as_ref().is_none_or(|(of, at, _)| *of != range || *at != version)
    }

    /// The window is being drawn: whoever shows the numbers can be told only after that.
    fn count_soon(&mut self, cx: &mut Context<Self>) {
        if self.is_miscounted() {
            let this = cx.weak_entity();
            cx.defer(move |cx| drop(this.update(cx, |this, cx| this.count_chosen(cx))));
        }
    }

    /// Counts what is selected, once for every change of it. While a large selection grows the last count stays.
    fn count_chosen(&mut self, cx: &mut Context<Self>) {
        if !self.is_miscounted() {
            return;
        }
        let (range, version) = (self.selection.range(), self.version());
        if range.len() < 60_000 {
            self.chosen = Some((range.clone(), version, Stats::of(self.rope().slice(range))));
            return cx.emit(EditorEvent::Moved);
        }
        let rope = self.rope().clone();
        self.counting_chosen = Some(cx.spawn(async move |this, cx| {
            let part = range.clone();
            let stats = cx.background_spawn(async move { Stats::of(rope.slice(part)) }).await;
            let _ = this.update(cx, |this, cx| {
                this.counting_chosen = None;
                this.chosen = Some((range, version, stats));
                cx.emit(EditorEvent::Moved);
                // The selection may be another one by now.
                cx.notify();
            });
        }));
    }

    #[cfg(test)]
    pub fn is_caret_moving(&self) -> bool {
        self.caret_move.is_some()
    }

    /// The mouse is held down in the text.
    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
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

    pub fn selected(&self) -> Range<usize> {
        self.selection.range()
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

    /// A file with line ends of several kinds keeps its `\r\n` in the text. That is one end of a line: a place in the middle
    /// of it is the one before it, or whatever is done there would leave half of it behind.
    pub(super) fn off_line_end(&self, at: usize) -> usize {
        let rope = self.rope();
        let inside = at > 0 && at < rope.len() && rope.byte(at) == b'\n' && rope.byte(at - 1) == b'\r';
        at - inside as usize
    }

    fn off_line_ends(&self, selection: Selection) -> Selection {
        Selection { anchor: self.off_line_end(selection.anchor), head: self.off_line_end(selection.head) }
    }

    /// Whether an edit would leave half of a line end behind.
    fn tears(&self, range: &Range<usize>) -> bool {
        self.off_line_end(range.start) != range.start || self.off_line_end(range.end) != range.end
    }

    /// The same edits without tearing a line end apart, and the selection that belongs to them. The edits stand in the
    /// order of the text.
    fn past_line_ends(
        &self,
        edits: &[(Range<usize>, String)],
        after: Selection,
    ) -> (Vec<(Range<usize>, String)>, Selection) {
        let less = |at: usize| (at - self.off_line_end(at)) as isize;
        let follow = |place: usize| {
            let place = place as isize;
            // How much the edits so far move what comes after them, and how much further that is now.
            let (mut by, mut more) = (0, 0);
            for (range, text) in edits {
                let start = range.start as isize + by;
                if place >= start {
                    more -= less(range.start);
                }
                if place > start + text.len() as isize {
                    more += less(range.end);
                }
                by += text.len() as isize - range.len() as isize;
            }
            (place + more) as usize
        };
        let after = Selection { anchor: follow(after.anchor), head: follow(after.head) };
        let whole = |range: &Range<usize>| self.off_line_end(range.start)..self.off_line_end(range.end);
        (edits.iter().map(|(range, text)| (whole(range), text.clone())).collect(), after)
    }

    /// Puts text in place of a part. No end of a line is ever torn apart by it.
    fn replace(&mut self, range: Range<usize>, text: &str, after: Selection, doing: Doing, cx: &mut Context<Self>) {
        if !self.tears(&range) {
            return self.put(range, text, after, doing, cx);
        }
        let (edits, after) = self.past_line_ends(&[(range, text.to_string())], after);
        for (range, text) in edits {
            self.put(range, &text, after, doing, cx);
        }
    }

    fn replace_many(&mut self, edits: &[(Range<usize>, String)], after: Selection, cx: &mut Context<Self>) {
        if !edits.iter().any(|(range, _)| self.tears(range)) {
            return self.put_many(edits, after, cx);
        }
        let (edits, after) = self.past_line_ends(edits, after);
        self.put_many(&edits, after, cx);
    }

    /// Everything that is changed goes through here and through `put_many`: exactly this part becomes that text.
    fn put(&mut self, range: Range<usize>, text: &str, after: Selection, doing: Doing, cx: &mut Context<Self>) {
        if !self.may_write(cx) {
            return;
        }
        let change = self.buffer.edit(range, text, self.selection, after, doing);
        self.selection = after;
        self.changed(&[change], cx);
    }

    /// Does something to the text that is no writing of the person's: it is done also while one only reads.
    fn unlocked(&mut self, act: impl FnOnce(&mut Self)) {
        let (readonly, reading) = (self.file.readonly, self.reading);
        (self.file.readonly, self.reading) = (false, false);
        act(self);
        (self.file.readonly, self.reading) = (readonly, reading);
    }

    fn may_write(&self, cx: &mut Context<Self>) -> bool {
        if self.reading {
            return false;
        }
        if self.filling {
            let said = crate::i18n::t("The file is still being read.", "Файл ещё читается с диска.");
            cx.emit(EditorEvent::Say(said.into()));
            return false;
        }
        if self.file.readonly {
            let said = crate::i18n::t("This file is read-only.", "Этот файл открыт только для чтения.");
            cx.emit(EditorEvent::Say(said.into()));
        }
        !self.file.readonly
    }

    fn put_many(&mut self, edits: &[(Range<usize>, String)], after: Selection, cx: &mut Context<Self>) {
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
            self.move_folds(change);
            self.move_sketches(change);
            // The text may change while the button is down: where the selection was begun moves along.
            self.drag_from = change.follow(self.drag_from.start)..change.follow(self.drag_from.end);
            if change.line < self.scroll.line {
                self.scroll.line =
                    (self.scroll.line + change.lines_inserted).saturating_sub(change.lines_removed).max(change.line);
            }
        }
        let more_to_come = self.carets_follow(changes);
        if let Some(doc) = &mut self.doc
            && (more_to_come || self.buffer.rope().len() > PARSED_AT_ONCE.get())
        {
            Arc::make_mut(doc).shift(changes, self.buffer.rope());
            self.refold();
        }
        // A caret outside of the text would be the end of the program.
        let place = |at: usize| self.rope().floor_char_boundary(at.min(self.rope().len()));
        debug_assert_eq!(place(self.selection.head), self.selection.head);
        (self.selection, self.drag_from) = (
            Selection { anchor: place(self.selection.anchor), head: place(self.selection.head) },
            place(self.drag_from.start)..place(self.drag_from.end),
        );
        self.epoch += 1;
        self.marked = None;
        if more_to_come {
            return;
        }
        self.looked_through_again(cx);
        self.moved(Bring::Near, cx);
        cx.emit(EditorEvent::Edited);
    }

    /// Finds out about a text that has changed whatever is known about it.
    fn looked_through_again(&mut self, cx: &mut Context<Self>) {
        self.parse(cx);
        self.count(cx);
        self.find_again(false, cx);
    }

    fn parse(&mut self, cx: &mut Context<Self>) {
        if !self.is_markdown() {
            self.doc = None;
            self.parsing = None;
            return;
        }
        let rope = self.rope().clone();
        if rope.len() <= PARSED_AT_ONCE.get() {
            self.doc = Some(Arc::new(markdown::parse_with(&rope.to_string(), self.syntax)));
            self.parsing = None;
            self.refold();
            self.check_links(links::PAUSE, cx);
            return;
        }
        if self.parsing.is_some() {
            // It is at work; what it finds out will be old, and it begins anew then.
            return;
        }
        // A book takes a while. It is read when the keys rest for a moment, and not once for every letter: what has moved is
        // known without that, and only new marks wait for their looks.
        let took = self.parse_took;
        let rest = if took < NOTICED { Duration::ZERO } else { (took * 2).min(Duration::from_secs(1)) };
        self.parsing = Some(cx.spawn(async move |this, cx| {
            let mut seen = None;
            let (rope, version, syntax) = loop {
                let Ok(now) = this.update(cx, |this, _| (this.rope().clone(), this.buffer.version(), this.syntax))
                else {
                    return;
                };
                if rest.is_zero() || seen == Some(now.1) {
                    break now;
                }
                seen = Some(now.1);
                cx.background_executor().timer(rest).await;
            };
            let work = async move {
                let start = Instant::now();
                (markdown::parse_with(&rope.to_string(), syntax), start.elapsed())
            };
            let (doc, took) = cx.background_spawn(work).await;
            let _ = this.update(cx, |this, cx| {
                (this.parsing, this.parse_took) = (None, took);
                if this.buffer.version() == version && this.syntax == syntax {
                    this.doc = Some(Arc::new(doc));
                    this.refold();
                    this.reveal_caret();
                    this.guess_heights();
                    this.check_links(links::PAUSE, cx);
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

    /// Whether Undo would do something. Where one only reads it does nothing.
    pub fn can_undo(&self) -> bool {
        !self.reading && !self.file.readonly && self.buffer.has_undo()
    }

    pub fn can_redo(&self) -> bool {
        !self.reading && !self.file.readonly && self.buffer.has_redo()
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
            self.links_moved(cx);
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
        self.links_moved(cx);
        cx.notify();
    }

    /// Before saving: the line breaks at the end of the text as the settings want them.
    pub fn end_with(&mut self, rule: LastLine, cx: &mut Context<Self>) {
        let rope = self.rope();
        let len = rope.len();
        let from = (0..len).rev().take_while(|at| matches!(rope.byte(*at), b'\n' | b'\r')).last().unwrap_or(len);
        // Where there are several kinds of line ends the first one that stands there stays, and a new one is like the one
        // above it.
        let first = if from < len { from } else { rope.line_range(rope.line_count() - 1).start.saturating_sub(1) };
        let first = self.off_line_end(first);
        let sign = |at: usize| (at < len).then(|| rope.byte(at));
        let end = match (sign(first), sign(first + 1)) {
            (Some(b'\r'), Some(b'\n')) => "\r\n",
            (Some(b'\r'), _) => "\r",
            _ => "\n",
        };
        let wanted = match rule {
            LastLine::Keep => return,
            LastLine::One if from > 0 => end,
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
        let written = (self.file.charset, self.file.ending);
        (self.file.charset, self.file.ending, self.alike) = (opened.charset, opened.ending, None);
        (self.file.stamp, self.file.damaged) = (Some(opened.stamp), opened.damaged);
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
            // The two texts may begin to differ in the middle of a line end.
            self.unlocked(|this| this.put(range, text, after, Doing::Other, cx));
            // Whoever takes that back wants the file as it was, and not the old text written the new way.
            self.buffer.write_with_step(written, (opened.charset, opened.ending));
            self.bring = None;
        }
        self.file.readonly = opened.readonly;
        self.buffer.mark_saved();
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    /// The file will be written another way: that is a change too, though the text is the same.
    pub fn set_written(&mut self, charset: Option<Charset>, ending: Option<LineEnding>, cx: &mut Context<Self>) {
        if self.filling {
            return;
        }
        if ending.is_some_and(|ending| ending != LineEnding::Mixed) && !self.make_line_ends_alike(cx) {
            return;
        }
        let old = (self.file.charset, self.file.ending);
        self.file.charset = charset.unwrap_or(old.0);
        self.file.ending = ending.unwrap_or(old.1);
        self.alike = self.alike.and(ending).or(self.alike);
        if old != (self.file.charset, self.file.ending) {
            self.buffer.mark_unsaved();
            cx.emit(EditorEvent::Moved);
            cx.notify();
        }
    }

    /// Line ends of several kinds stand in the text as they are in the file. When all of them are to be of one kind they
    /// become plain ones, in one step. False: that may not be done here.
    fn make_line_ends_alike(&mut self, cx: &mut Context<Self>) -> bool {
        let mut signs = self.rope().chunks().scan(0, |start, chunk| {
            let here = *start;
            *start += chunk.len();
            Some((here, chunk))
        });
        let Some(from) = signs.find_map(|(start, chunk)| chunk.find('\r').map(|at| start + at)) else { return true };
        if !self.may_write(cx) {
            return false;
        }
        let old = self.rope().text(from..self.rope().len()).into_owned();
        let new = old.replace("\r\n", "\n").replace('\r', "\n");
        // Everybody stays at the letter where he was.
        let follow = |at: usize| if at <= from { at } else { at - old[..at - from].matches("\r\n").count() };
        let after = Selection { anchor: follow(self.selection.anchor), head: follow(self.selection.head) };
        let whole = from..from + old.len();
        self.put(whole, &new, after, Doing::Other, cx);
        self.bring = None;
        self.alike = Some(LineEnding::Lf);
        true
    }

    /// When that step is taken back the text has several kinds again, and it is to be written and shown as such.
    pub(super) fn follow_line_ends(&mut self) {
        if let Some(ending) = self.alike {
            let several = self.rope().chunks().any(|chunk| chunk.contains('\r'));
            self.file.ending = if several { LineEnding::Mixed } else { ending };
        }
    }

    /// Puts back what was written but not saved when the program was closed.
    pub fn take_draft(&mut self, text: &str, cx: &mut Context<Self>) {
        // It is where this text begins, and no step that Undo could take back: that would throw away what was written
        // the last time. What stands on the disk can be loaded.
        self.one_caret(cx);
        self.selection = Selection::default();
        self.renew(Rope::from_str(text), cx);
        self.buffer.mark_unsaved();
        self.look_anew(None, cx);
        self.bring = None;
        cx.emit(EditorEvent::Edited);
        cx.notify();
    }

    // ---- the caret -----------------------------------------------------------------------------

    fn select(&mut self, selection: Selection, bring: Bring, cx: &mut Context<Self>) {
        self.one_caret(cx);
        self.selection = selection;
        self.buffer.seal();
        self.goal = None;
        self.moved(bring, cx);
    }

    fn moved(&mut self, bring: Bring, cx: &mut Context<Self>) {
        self.behind = None;
        self.selection = self.off_line_ends(self.selection);
        self.reveal_caret();
        if self.others.is_going() {
            return;
        }
        if self.drag.is_none() {
            self.touch_here();
        }
        self.bring = Some(bring);
        self.tools_follow(cx);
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

    /// The same with a place in bytes.
    pub fn go_to_place(&mut self, at: usize, cx: &mut Context<Self>) {
        let at = self.rope().floor_char_boundary(at.min(self.rope().len()));
        self.select(Selection::caret(at), Bring::Middle, cx);
    }

    /// Puts a text in the place of another one, in one step. `at`: where the caret stands in it then.
    pub fn put_instead(&mut self, range: Range<usize>, text: &str, at: usize, cx: &mut Context<Self>) {
        if self.rope().slice(range.clone()) != *text {
            self.replace(range.clone(), text, Selection::caret(range.start + at), Doing::Other, cx);
            self.bring = Some(Bring::Middle);
        }
    }

    /// Comes back to where the text was left.
    pub fn restore(&mut self, caret: usize, line: usize, cx: &mut Context<Self>) {
        let caret = self.rope().floor_char_boundary(caret.min(self.rope().len()));
        self.selection = Selection::caret(self.off_line_end(caret));
        self.touch_here();
        if line > 0 {
            self.scroll = Scroll { line: line.min(self.rope().line_count() - 1), offset: 0.0, x: 0.0 };
        }
        cx.notify();
    }

    // ---- layout --------------------------------------------------------------------------------

    fn settle(&mut self, setting: Setting, syntax: Syntax, cx: &mut Context<Self>) {
        if self.syntax != syntax {
            self.syntax = syntax;
            self.epoch += 1;
            self.parse(cx);
        }
        if self.setting.as_ref() == Some(&setting) {
            return;
        }
        if self
            .setting
            .as_ref()
            .is_none_or(|old| old.ty != setting.ty || old.room != setting.room || old.live != setting.live)
        {
            self.drawn_at = None;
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
        self.laid = Laid::default();
        self.columns.clear();
        self.cells.clear();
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
        self.flatten_hidden();
    }

    /// The same for all lines that are drawn the same way whether the caret is near or not.
    fn look_of(&self, line: usize, range: &Range<usize>) -> u64 {
        if !self.is_live() {
            return 0;
        }
        let mut hash = DefaultHasher::new();
        if self.is_touched(range) {
            self.touch.hash(&mut hash);
        }
        self.is_block_touched(line).hash(&mut hash);
        self.is_folded(line).hash(&mut hash);
        self.pushed_by(line).to_bits().hash(&mut hash);
        hash.finish()
    }

    /// How far the code in this line is moved to the left.
    fn pushed_by(&self, line: usize) -> f32 {
        if self.pushed.is_empty() {
            return 0.0;
        }
        let block = self.doc.as_ref().and_then(|d| d.block_of(line));
        block.and_then(|b| self.pushed.get(&b.start)).copied().unwrap_or(0.0)
    }

    /// The marks in this part of the text are shown. Who only reads never sees them.
    fn is_touched(&self, range: &Range<usize>) -> bool {
        !self.reading && self.touch.start <= range.end && range.start <= self.touch.end
    }

    fn is_block_touched(&self, line: usize) -> bool {
        if self.reading {
            return false;
        }
        let Some(doc) = &self.doc else { return false };
        let caret = self.rope().line_of(self.touch.start);
        !matches!(doc.line(line).kind, LineKind::Table { .. })
            && doc.block_of(line).is_some_and(|lines| lines.contains(&caret))
    }

    fn layout(&mut self, line: usize, window: &mut Window, cx: &mut App) -> Rc<LineLayout> {
        if self.is_out_of_sight(line) {
            return Rc::default();
        }
        let range = self.rope().line_range(line);
        let look = self.look_of(line, &range);
        if let Some((epoch, seen, layout)) = self.layouts.get(&line)
            && *epoch == self.epoch
            && *seen == look
        {
            return layout.clone();
        }
        let is_code = self.doc.is_none() || self.setting.as_ref().is_some_and(|setting| !setting.live);
        let text = (is_code && range.len() <= LONG_LINE).then(|| self.rope().line_text(line).into_owned());
        let known = text.as_ref().and_then(|text| self.laid.find(text, self.highlighter.spans(line)));
        let (layout, keep) = match known {
            Some(layout) => (layout, true),
            None => {
                let (layout, keep) = self.lay_out(line, range, window, cx);
                let layout = Rc::new(layout);
                if let Some(text) = text.filter(|_| keep) {
                    self.laid.keep(&text, self.highlighter.spans(line), &layout);
                }
                (layout, keep)
            }
        };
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
        let maths = cx.default_global::<Maths>().clone();
        let (width, margin) = (setting.room, setting.margin);
        let env = Env { system: &system, maths: &maths, look: &looks, ty: &setting.ty, width, margin };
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
        let touched = self.is_touched(&range);
        let part = self.block_part(line, &doc, &env, window, cx);
        let (mut closed, mut under, mut note, mut whole) = (None, None, None, None);
        match part {
            BlockPart::Written => {}
            BlockPart::Behind => return (LineLayout::default(), true),
            BlockPart::Closed { shown, lines, start, enter } => {
                let last = self.rope().line_range(lines.end - 1).end;
                if matches!(shown, Shown::Page(_)) {
                    whole = Some(self.rope().text(range.start..last).into_owned());
                }
                closed = Some(Closed { shown, lines, len: last - range.start, start, enter });
            }
            BlockPart::Last { shown, wrong } => (under, note) = (shown, wrong),
        }
        let text = whole.unwrap_or(text);
        let lines = closed.as_ref().map_or(line..line + 1, |c| c.lines.clone());
        let pictures = self.pictures(doc.inlines_of(lines), &doc, window, cx);
        let keep = !pictures.iter().any(|p| matches!(p, Picture::Loading));
        let columns = match info.kind {
            LineKind::Table { table, .. } => self.table_columns(table as usize, &doc, &env, window, cx),
            _ => Rc::default(),
        };
        let (block, inside) = self.block_colours(line, &doc);
        let ways = Ways {
            cut_code: setting.ways.cut_code.map(|_| self.pushed_by(line)),
            hint: setting.ways.hint && touched && self.is_empty_paragraph(line, &doc),
            folded: self.is_folded(line),
            tasks: self.tasks_under(line).filter(|_| !touched),
            ..setting.ways
        };
        let source = live::Source {
            text: &text,
            start: range.start,
            number: line,
            line: info,
            doc: &doc,
            touch: self.touch.clone(),
            touched,
            block_touched: self.is_block_touched(line),
            spans: block.as_ref().and_then(|b| b.get(inside)).map_or(&[], |s| s),
            columns: &columns,
            pictures: &pictures,
            ways,
            lost: &self.links.lost.clone(),
            closed,
            under,
            note,
        };
        (env.live(&source), keep)
    }

    /// The caret is in an empty line that parts nothing: something is going to be written there.
    fn is_empty_paragraph(&self, line: usize, doc: &Doc) -> bool {
        let blank = |line: usize| doc.line(line).kind == LineKind::Blank;
        self.selection.is_empty()
            && !self.is_blank()
            && blank(line)
            && (line == 0 || blank(line - 1))
            && (line + 1 >= self.rope().line_count() || blank(line + 1))
    }

    /// What of a block of several lines this line shows.
    fn block_part(&mut self, line: usize, doc: &Doc, env: &Env<'_>, window: &mut Window, cx: &mut App) -> BlockPart {
        let kind = doc.line(line).kind;
        let Some(lines) = doc.block_of(line).filter(|l| l.end <= self.rope().line_count()) else {
            return BlockPart::Written;
        };
        let touched = self.is_block_touched(line);
        let room = env.room(&doc.line(lines.start));
        // The lines with the text itself, and what is wrong in it or how it looks.
        let (body, shown, note) = match kind {
            LineKind::Html => match doc.page_of(line).filter(|p| doc.pages[*p].known && !touched) {
                Some(page) => (lines.clone(), Some(Shown::Page(page)), None),
                None => return BlockPart::Written,
            },
            LineKind::Math(_) => {
                let source = self.formula_source(&lines, doc);
                if source.is_empty() {
                    return BlockPart::Written;
                }
                let inner = lines.start + 1..(lines.end - 1).max(lines.start + 1);
                let body = if inner.is_empty() { lines.clone() } else { inner };
                match env.formula_alone(&source, room) {
                    Ok(formula) => (body, Some(Shown::Formula(formula)), None),
                    Err(words) => (body, None, Some(wrong_formula(&words))),
                }
            }
            LineKind::Code { code, .. } => {
                const MOST: usize = 64 * 1024;
                let code = &doc.codes[code as usize];
                let body = code.body();
                let is_formula = code.language == "math" && self.syntax.math;
                let kind = bolttext_diagrams::Kind::of(&code.language).filter(|_| cx.global::<Settings>().diagrams);
                if body.is_empty() || !code.fenced || !code.closed || kind.is_none() && !is_formula {
                    return BlockPart::Written;
                }
                let length = self.rope().line_range(body.end - 1).end - self.rope().line_range(body.start).start;
                let source = self.code_of(lines.start).filter(|c| length < MOST && !c.trim().is_empty());
                let Some(source) = source else { return BlockPart::Written };
                match kind {
                    None => match env.formula_alone(&source, room) {
                        Ok(formula) => (body, Some(Shown::Formula(formula)), None),
                        Err(words) => (body, None, Some(wrong_formula(&words))),
                    },
                    Some(kind) => {
                        let scale = window.scale_factor();
                        let drawn = self.sketch(lines.start, kind, &source, (env.ty, env.look, room, scale), cx);
                        let note = drawn.note.map(|n| wrong(crate::i18n::t("The diagram", "Схема"), &n));
                        (body, drawn.sketch.map(Shown::Sketch), note)
                    }
                }
            }
            _ => return BlockPart::Written,
        };
        match shown {
            Some(shown) if !touched && note.is_none() => {
                if line != lines.start {
                    return BlockPart::Behind;
                }
                let start = self.rope().line_range(lines.start).start;
                let place = |line: usize, end: bool| {
                    let range = self.rope().line_range(line);
                    let at = if end { range.end } else { range.start + doc.line(line).prefix as usize };
                    at.min(range.end) - start
                };
                let single = body.start == lines.start && matches!(kind, LineKind::Math(_));
                let signs = if single { 2 } else { 0 };
                let enter = place(body.end - 1, true) - signs;
                BlockPart::Closed { shown, lines, start: place(body.start, false) + signs, enter }
            }
            shown if line + 1 == lines.end => BlockPart::Last { shown, wrong: note },
            _ => BlockPart::Written,
        }
    }

    /// What stands between the two `$$`.
    fn formula_source(&self, lines: &Range<usize>, doc: &Doc) -> String {
        let mut source = String::new();
        for number in lines.clone() {
            let text = self.rope().line_text(number);
            source.push_str(text.get(doc.line(number).prefix as usize..).unwrap_or_default());
            source.push('\n');
        }
        let inside = source.trim();
        let inside = inside.strip_prefix("$$").unwrap_or(inside);
        inside.strip_suffix("$$").unwrap_or(inside).trim().to_string()
    }

    /// The pictures among some marked pieces, in their order.
    fn pictures(&mut self, inlines: &[markdown::Inline], doc: &Doc, window: &mut Window, cx: &mut App) -> Vec<Picture> {
        let mut out = Vec::new();
        for inline in inlines {
            let url = match inline.kind {
                InlineKind::Image(url) => url,
                InlineKind::Picture(at) => doc.pictures[at as usize].url,
                _ => continue,
            };
            out.push(self.picture(&doc.urls[url as usize], window, cx));
        }
        out
    }

    fn picture(&mut self, address: &str, window: &mut Window, cx: &mut App) -> Picture {
        let Some(path) = self.picture_file(address) else {
            let far = address.contains("://") || address.starts_with("//") || self.local(address).is_some();
            return if far { Picture::Remote } else { Picture::Missing };
        };
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            let zoom = self.setting.as_ref().map_or(1.0, |s| s.ty.zoom);
            self.svg_scale = window.scale_factor() * zoom;
            let file = SvgFile::new(path, self.svg_scale);
            let opened = if self.drawing {
                window.use_asset::<SvgFiles>(&file, cx)
            } else {
                window.get_asset::<SvgFiles>(&file, cx)
            };
            return match opened {
                None => {
                    self.arrivals.wait_for(address);
                    Picture::Loading
                }
                Some(Some((image, size))) => {
                    self.arrivals.is_here(address, image.id);
                    Picture::Ready(image, size)
                }
                Some(None) => Picture::Missing,
            };
        }
        let resource = Resource::Path(path.into());
        let loaded = if self.drawing {
            window.use_asset::<ImgResourceLoader>(&resource, cx)
        } else {
            window.get_asset::<ImgResourceLoader>(&resource, cx)
        };
        match loaded {
            None => {
                self.arrivals.wait_for(address);
                Picture::Loading
            }
            Some(Ok(image)) => {
                self.arrivals.is_here(address, image.id);
                let size = image.size(0);
                Picture::Ready(image, (size.width.0.max(1) as f32, size.height.0.max(1) as f32))
            }
            Some(Err(_)) => Picture::Missing,
        }
    }

    /// The file of a picture. One on another computer is not asked for.
    fn picture_file(&self, address: &str) -> Option<PathBuf> {
        self.local(address).filter(|path| !is_far(path, self.file.path.as_deref()))
    }

    /// The file an address in the text means.
    pub fn local(&self, address: &str) -> Option<PathBuf> {
        bolttext_core::links::file_of(address, self.file.path.as_ref().and_then(|path| path.parent()))
    }

    fn table_columns(
        &mut self,
        table: usize,
        doc: &Doc,
        env: &Env<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Vec<f32>> {
        const MOST: usize = 300;
        if let Some(columns) = self.asked.now(self.epoch).columns.get(&table) {
            return columns.clone();
        }
        let info = &doc.tables[table];
        let lines = info.lines.start..info.lines.end.min(info.lines.start + MOST).min(self.rope().line_count());
        let texts: Vec<(usize, usize, String)> =
            lines.map(|n| (n, self.rope().line_range(n).start, self.rope().line_text(n).into_owned())).collect();
        let mut hash = DefaultHasher::new();
        texts.iter().for_each(|(_, _, text)| text.hash(&mut hash));
        let room = env.room(&doc.line(info.lines.start));
        room.to_bits().hash(&mut hash);
        let pictures: Vec<Vec<Picture>> =
            texts.iter().map(|(number, ..)| self.pictures(doc.inlines(*number), doc, window, cx)).collect();
        for picture in pictures.iter().flatten() {
            let size = if let Picture::Ready(_, size) = picture { *size } else { (0.0, 0.0) };
            (size.0.to_bits(), size.1.to_bits()).hash(&mut hash);
        }
        let key = hash.finish();
        // Pictures may still be on their way, and then the columns wait for them.
        let settled = pictures.iter().all(Vec::is_empty);
        if let Some(columns) = self.columns.get(&key).cloned() {
            if settled {
                self.asked.now(self.epoch).columns.insert(table, columns.clone());
            }
            return columns;
        }
        let lost = self.links.lost.clone();
        let count = info.aligns.len();
        let mut widths = vec![(0.0_f32, 0.0_f32); count];
        let rows = texts
            .iter()
            .zip(&pictures)
            .filter(|((n, ..), _)| !matches!(doc.line(*n).kind, LineKind::Table { row: markdown::Row::Rule, .. }))
            .map(|((number, start, text), pictures)| live::Source {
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
                pictures,
                ways: Ways::default(),
                lost: &lost,
                closed: None,
                under: None,
                note: None,
            });
        if self.cells.len() > MOST * 8 {
            self.cells.clear();
        }
        for row in rows {
            // A row that was not written in is as wide as it was.
            let plain =
                row.pictures.is_empty() && matches!(row.line.kind, LineKind::Table { row: markdown::Row::Body(_), .. });
            let cells = match self.cells.get(row.text).filter(|_| plain) {
                Some(cells) => cells.clone(),
                None => {
                    let cells: Rc<[(f32, f32)]> = env.cells(count, &row, room).into();
                    if plain {
                        self.cells.insert(row.text.into(), cells.clone());
                    }
                    cells
                }
            };
            for (width, cell) in widths.iter_mut().zip(cells.iter()) {
                *width = (width.0.max(cell.0), width.1.max(cell.1));
            }
        }
        let columns = Rc::new(env.columns(widths, room));
        if settled {
            self.asked.now(self.epoch).columns.insert(table, columns.clone());
        }
        if self.columns.len() > 200 {
            self.columns.clear();
        }
        self.columns.insert(key, columns.clone());
        columns
    }

    /// The colours of the code block a line is in, and which of its lines this is.
    fn block_colours(&mut self, line: usize, doc: &Doc) -> (Option<Arc<Vec<LineSpans>>>, usize) {
        const MOST: usize = 128 * 1024;
        let (lines, language) = match doc.line(line).kind {
            LineKind::Code { code, part: Part::Body } => {
                let code = &doc.codes[code as usize];
                (code.body(), Language::by_word(&code.language))
            }
            LineKind::Meta(part) => {
                let Some(meta) = &doc.meta else { return (None, 0) };
                // The brackets of an object belong to it.
                let first = self.rope().line_text(meta.lines.start);
                let whole = meta.form == MetaForm::Json && !first.starts_with(';');
                if !whole && part != Part::Body {
                    return (None, 0);
                }
                let language = match meta.form {
                    MetaForm::Yaml => "yaml",
                    MetaForm::Toml => "toml",
                    MetaForm::Json => "json",
                };
                let edge = !whole as usize;
                (meta.lines.start + edge..meta.lines.end - edge, Language::by_word(language))
            }
            LineKind::Math(part) => {
                let Some(math) = doc.math_of(line) else { return (None, 0) };
                let lines = doc.maths[math].clone();
                if part != Part::Body && self.rope().line_text(line).trim_end().ends_with("$$") && lines.len() > 1 {
                    return (None, 0);
                }
                (lines, Language::by_word("latex"))
            }
            LineKind::Html => match doc.page_of(line).map(|p| &doc.pages[p]).filter(|p| !p.comment) {
                Some(page) => (page.lines.clone(), Language::by_word("html")),
                None => return (None, 0),
            },
            _ => return (None, 0),
        };
        // An edit may have taken the block away from around the line, until the text has been read anew.
        if language.is_plain() || !lines.contains(&line) || lines.end > self.rope().line_count() {
            return (None, 0);
        }
        let from = lines.start;
        if let Some(colours) = self.asked.now(self.epoch).colours.get(&from) {
            return (Some(colours.clone()), line - from);
        }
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
        let known = self.blocks.iter().rposition(|piece| piece.is(language, &code));
        let piece = match known {
            Some(at) => self.blocks.remove(at),
            None => {
                // The block somebody writes in is nearly the one it was.
                let shares = |piece: &syntax::Piece| piece.shares(language, &code);
                let near = self.blocks.iter().enumerate().map(|(at, piece)| (shares(piece), at)).max();
                match near.filter(|(shared, _)| shared * 2 > code.len()) {
                    Some((_, at)) => {
                        let mut piece = self.blocks.remove(at);
                        piece.change(code);
                        piece
                    }
                    None => syntax::Piece::new(language, code),
                }
            }
        };
        let colours = piece.colours();
        if self.blocks.len() >= 100 {
            self.blocks.remove(0);
        }
        self.blocks.push(piece);
        self.asked.now(self.epoch).colours.insert(from, colours.clone());
        (Some(colours), line - from)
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
        let maths = cx.default_global::<Maths>().clone();
        let (width, margin) = (setting.room, setting.margin);
        let env = Env { system: &system, maths: &maths, look: look(cx), ty: &setting.ty, width, margin };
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

    /// Where the caret is, from the top left corner of its line.
    fn caret_spot(&mut self, window: &mut Window, cx: &mut App) -> Spot {
        let head = self.selection.head;
        let line = self.rope().line_of(head);
        let src = head - self.rope().line_range(line).start;
        if self.behind == Some(head)
            && let Some(spot) = self.layout(line, window, cx).spot_behind(src)
        {
            return spot;
        }
        self.spot(line, src, window, cx)
    }

    /// The end of the selection has come to a place with the mouse: whether the row that ends there was meant, or the one
    /// that begins there.
    fn meet_row(&mut self, point: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let head = self.selection.head;
        let line = self.rope().line_of(head);
        let src = head - self.rope().line_range(line).start;
        let top = self.frame.lines.iter().find(|p| p.number == line).map(|p| p.y as f32);
        let layout = self.layout(line, window, cx);
        let above = |top: f32| {
            let down = f32::from(point.y - self.frame.bounds.origin.y) - top;
            layout.spot_behind(src).is_some() && down < layout.spot(src).y
        };
        self.behind = top.is_some_and(above).then_some(head);
    }

    fn locate(&mut self, line: usize, x: f32, y: f64, window: &mut Window, cx: &mut App) -> usize {
        let layout = self.layout(line, window, cx);
        let start = self.rope().line_range(line).start;
        let src = match layout.grid {
            None => layout.locate(x, y as f32),
            Some(grid) => {
                let row = ((y / grid.row as f64).max(0.0) as usize).min(grid.rows - 1);
                self.grid_row(line, &grid, row, window, cx).locate(x, row as f32 * grid.row).0
            }
        };
        self.off_line_end(start + src)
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
        let above = if live { 42.0_f64.max(self.bar as f64 + 12.0) } else { 10.0 + self.bar as f64 };
        // A text that is seen as a whole needs no scrolling.
        let rest = height - above - self.heights.total();
        let whole = rest >= 0.0 && !self.typewriter;
        (above, if whole { rest } else { height * if live { 0.5 } else { 0.35 } })
    }

    fn scroll_by(&mut self, distance: f64, window: &mut Window, cx: &mut App) {
        let (above, below) = self.margins();
        let count = self.rope().line_count();
        let mut scroll = self.scroll;
        scroll.line = self.seen_up_to(scroll.line.min(count - 1));
        scroll.offset = scroll.offset.max(if scroll.line == 0 { -above } else { 0.0 }) + distance;
        while scroll.offset < 0.0 && scroll.line > 0 {
            scroll.line = self.seen_up_to(scroll.line - 1);
            scroll.offset += self.layout(scroll.line, window, cx).height as f64;
        }
        loop {
            let height = self.layout(scroll.line, window, cx).height as f64;
            let next = self.seen_from(scroll.line + 1);
            if scroll.offset < height || next >= count {
                break;
            }
            scroll.offset -= height;
            scroll.line = next;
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
            line = self.seen_from(line + 1);
        }
        let over = (window_height - below) - bottom;
        if line >= count && over > 0.0 {
            scroll.offset -= over;
            while scroll.offset < 0.0 && scroll.line > 0 {
                scroll.line = self.seen_up_to(scroll.line - 1);
                scroll.offset += self.layout(scroll.line, window, cx).height as f64;
            }
            if scroll.line == 0 {
                scroll.offset = scroll.offset.max(-above);
            }
        }
        self.scroll = scroll;
    }

    /// Pictures and drawings come when they are ready, blocks open and close. What is above the window may
    /// change its height by that, and what is in the window stays where it was.
    fn hold(&mut self, window: &mut Window, cx: &mut App) {
        if self.drawn_at != Some((self.scroll, self.buffer.version())) {
            return;
        }
        let Some(first) = self.frame.lines.first().filter(|p| p.y < 0.0) else { return };
        let (first, top) = (first.number, first.y);
        let block = self.doc.as_ref().filter(|_| self.is_live()).and_then(|d| d.block_of(first));
        let after = block.map_or(first + 1, |lines| lines.end);
        let still = self.frame.lines.iter().find(|p| p.number >= after && p.y >= 0.0).map(|p| (p.number, p.y));
        let Some((line, y)) = still.filter(|(line, _)| line - first < 400 && !self.is_out_of_sight(*line)) else {
            return;
        };
        let above: f64 = (first..line).map(|n| self.layout(n, window, cx).height as f64).sum();
        if (above - (y - top)).abs() > 0.5 {
            self.scroll = Scroll { line, offset: 0.0, x: self.scroll.x };
            self.scroll_by(-y, window, cx);
            self.drawn_at = Some((self.scroll, self.buffer.version()));
        }
    }

    /// Scrolls so far that a place is in the window.
    fn show(&mut self, at: usize, bring: Bring, window: &mut Window, cx: &mut App) {
        const FAR: usize = 200;
        let height = f32::from(self.frame.bounds.size.height) as f64;
        let line = self.rope().line_of(at);
        let src = at - self.rope().line_range(line).start;
        let spot =
            if at == self.selection.head { self.caret_spot(window, cx) } else { self.spot(line, src, window, cx) };
        let typewriter = cx.global::<Settings>().typewriter;
        let settings_margin = (spot.height as f64 * 2.0).min(height * 0.2);
        // What lies under the field for finding is not seen.
        let top_margin = settings_margin.max(self.bar as f64 + 6.0).min(height * 0.4);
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
        let seen = y.is_some_and(|y| y >= top_margin && y + spot.height as f64 <= height - settings_margin);
        match y {
            _ if seen && !typewriter && !matches!(bring, Bring::At(_)) => {}
            Some(y) if typewriter => self.glide_by(y - middle, window, cx),
            Some(y)
                if let Bring::At(place) = bring
                    && (y - place).abs() < height * 2.0 =>
            {
                self.glide_by(y - place, window, cx)
            }
            Some(y) if bring == Bring::Near => {
                self.glide = 0.0;
                let bottom = y + spot.height as f64 + settings_margin - height;
                self.scroll_by(if y < top_margin { y - top_margin } else { bottom.max(0.0) }, window, cx);
            }
            Some(y) if y.abs() < height * 2.0 => self.glide_by(y - middle, window, cx),
            _ => {
                let down = line > self.scroll.line;
                self.glide = 0.0;
                self.scroll = Scroll { line, offset: spot.y as f64, x: self.scroll.x };
                self.scroll_by(-if let Bring::At(place) = bring { place } else { middle }, window, cx);
                if let Bring::At(_) = bring
                    && self.smooth
                {
                    // Nobody wants to see a book rush by. The last piece of the way tells where one has come from.
                    let last = height * 0.7 * if down { 1.0 } else { -1.0 };
                    let there = self.scroll;
                    self.scroll_by(-last, window, cx);
                    self.glide = if self.scroll == there { 0.0 } else { last };
                }
            }
        }
        self.show_in_code(line, src, window, cx);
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

    /// Goes that far from where the text is now, as smoothly as the person likes it.
    fn glide_by(&mut self, distance: f64, window: &mut Window, cx: &mut App) {
        self.glide = if self.smooth { distance } else { 0.0 };
        if !self.smooth {
            self.scroll_by(distance, window, cx);
        }
    }

    /// Moves the lines of a block of code that are not broken to the left or to the right.
    fn push_code(&mut self, line: usize, by: f32) -> bool {
        let Some(block) = self.doc.as_ref().and_then(|d| d.block_of(line)) else { return false };
        let shown = self.frame.lines.iter().filter(|p| block.contains(&p.number));
        let (mut widest, mut room) = (0.0_f32, 0.0_f32);
        for layout in shown.map(|p| &p.layout) {
            let Some((left, right)) = layout.clip else { continue };
            widest = layout.blocks.iter().map(|b| b.width()).fold(widest, f32::max);
            room = right - left;
        }
        let before = self.pushed.get(&block.start).copied().unwrap_or(0.0);
        let now = (before + by).clamp(0.0, (widest - room + 30.0).max(0.0));
        self.pushed.insert(block.start, now);
        room > 0.0
    }

    /// Moves the code so far that a place in a long line can be seen.
    fn show_in_code(&mut self, line: usize, src: usize, window: &mut Window, cx: &mut App) {
        let layout = self.layout(line, window, cx);
        let Some((left, right)) = layout.clip else { return };
        let x = layout.spot(src).x;
        let by = if x < left + 24.0 { x - left - 24.0 } else { (x - right + 24.0).max(0.0) };
        if by == 0.0 {
            return;
        }
        if let Some(block) = self.doc.as_ref().and_then(|d| d.block_of(line)) {
            let pushed = self.pushed.entry(block.start).or_default();
            *pushed = (*pushed + by).max(0.0);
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
        (self.found_now, self.replaced) = (None, None);
        self.find_again(true, cx);
    }

    /// Looks for what was looked for before, from the caret on. The place it stands at already is not what is wanted.
    pub fn find_from_caret(&mut self, query: Query, forward: bool, cx: &mut Context<Self>) {
        self.query = query;
        (self.found_now, self.replaced) = (None, None);
        let at_once = self.rope().len() <= FOUND_AT_ONCE;
        self.find_again(!at_once, cx);
        if at_once {
            self.find_next(forward, cx);
        }
    }

    /// Whether what is selected is only the place that was found.
    pub fn is_at_found(&self) -> bool {
        self.found_now.and_then(|n| self.found.get(n)).is_some_and(|place| *place == self.selection.range())
    }

    /// How many places were replaced at once, as long as the text is what it was made by that.
    pub fn replaced(&self) -> Option<usize> {
        self.replaced.filter(|(version, _)| *version == self.version()).map(|(_, count)| count)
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
        // Whoever looks for `\r` means exactly that sign.
        self.put(range, &text, after, Doing::Other, cx);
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
            self.put(first.start..last.end, &whole, after, Doing::Other, cx);
        } else {
            let edits: Vec<_> = places.iter().cloned().zip(texts).collect();
            self.put_many(&edits, after, cx);
        }
        // The field says it, where one is looking.
        self.replaced = Some((self.version(), places.len()));
        cx.notify();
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
            cx.remove_asset::<SvgFiles>(&SvgFile::new(path.clone(), self.svg_scale));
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

/// What a line of a block shows.
enum BlockPart {
    /// Its source, like any other line.
    Written,
    /// Nothing: the first line shows the whole block.
    Behind,
    Closed {
        shown: Shown,
        lines: Range<usize>,
        start: usize,
        enter: usize,
    },
    /// Its source, and under it what the block looks like and what is wrong.
    Last {
        shown: Option<Shown>,
        wrong: Option<gpui_kit::SharedString>,
    },
}

fn wrong_formula(words: &str) -> gpui_kit::SharedString {
    wrong(crate::i18n::t("The formula", "Формула"), words)
}

fn wrong(what: &str, words: &str) -> gpui_kit::SharedString {
    if words.is_empty() { what.to_string().into() } else { format!("{what}: {words}").into() }
}

pub fn syntax_of(settings: &Settings) -> Syntax {
    Syntax {
        sub_sup: settings.sub_sup,
        highlight: settings.highlight_marks,
        footnotes: settings.footnotes,
        math: settings.math,
        alerts: settings.alerts,
        html: settings.html,
        wiki: settings.wiki_links,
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

/// For tests.
#[cfg(test)]
impl Editor {
    pub fn choose(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.select(Selection { anchor: from, head: to }, Bring::Near, cx);
    }

    pub fn chosen(&self) -> Range<usize> {
        self.selection.range()
    }

    pub fn steps(&self) -> usize {
        self.buffer.steps()
    }

    pub fn spot_of(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        self.window_spot(at, window, cx)
    }

    pub fn folded(&self) -> Vec<usize> {
        self.folded_lines().to_vec()
    }

    pub fn other_carets(&self) -> Vec<usize> {
        self.other_selections().map(|s| s.head).collect()
    }

    pub fn paint_text(&mut self, paint: formats::Paint, value: Option<&str>, cx: &mut Context<Self>) {
        self.set_colour(paint, value, cx);
    }
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().track_focus(&self.focus).key_context(if self.is_markdown() {
            "Editor Markdown"
        } else {
            "Editor"
        });
        let section = self.section_line(window, cx);
        let floating = self.tools(window, cx);
        commands::listen(root, cx)
            .id("editor")
            .on_mouse_move(cx.listener(|this, event, window, cx| this.tools_hover(event, window, cx)))
            .on_hover(cx.listener(|this, over, window, cx| this.tools_left(*over, window, cx)))
            .on_drag_move(cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| this.dragged(event, cx)))
            .child(EditorElement { editor: cx.entity() })
            .children(section)
            .children(floating)
            .text_size(px(14.0))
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
}

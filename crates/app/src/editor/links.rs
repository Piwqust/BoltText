//! Where links lead: what there is to link to while one is being written, and which of those in the text lead nowhere.
//!
//! The disk is asked on other threads only, and what it said is kept: a list is there with the next letter, and what is old
//! is found out again behind it.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttext_core::{
    Selection,
    buffer::{Doing, Lines as _},
    file::is_far,
    html,
    kinds::FileKind,
    links::{self, Asked, Shelf},
    markdown::{InlineKind, LineKind},
    search::{Where, fuzzy},
};
use gpui_kit::{App, AppContext as _, Context, Task};

use super::{
    Editor,
    pictures::{bracketed, written},
};
use crate::settings::Settings;

/// While a link is written a list older than this is found out again. The old one is shown meanwhile.
const FRESH: Duration = Duration::from_secs(8);
/// For links that are only looked at this is often enough. A large folder is looked through even less often.
const SEEN: Duration = Duration::from_secs(60);
/// After the last letter it takes so long until links are looked at.
pub(super) const PAUSE: Duration = Duration::from_millis(500);
/// Nobody searches with more letters than this.
const LONGEST: usize = 120;
/// More rows than this nobody looks through.
const MOST_ROWS: usize = 60;

/// What there is to link to, seen from the folder of the text.
pub struct Known {
    shelf: Shelf,
    /// What is nearest stands first.
    targets: Vec<Target>,
}

pub struct Target {
    pub path: PathBuf,
    pub kind: FileKind,
    /// A note without its ending, anything else with it.
    name: String,
    title: Option<String>,
    /// The way to its folder: "../people".
    pub folder: Arc<str>,
}

impl Target {
    /// What a link to it says: the title of a note, or its name.
    pub fn words(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}

impl Known {
    /// `file`: the text the links are to stand in. Nobody links to himself.
    fn new(shelf: Shelf, file: Option<&Path>) -> Self {
        let folder = file.and_then(Path::parent);
        // Many files lie in few folders.
        let mut ways: HashMap<&Path, (usize, Arc<str>)> = HashMap::new();
        let mut targets: Vec<(usize, Target)> = Vec::new();
        for found in shelf.files.iter().filter(|found| Some(found.path.as_path()) != file) {
            let parent = found.path.parent().unwrap_or(&found.path);
            let (far, way) = ways.entry(parent).or_insert_with(|| {
                let way = folder.map_or_else(|| parent.to_path_buf(), |folder| links::way(folder, parent));
                (way.components().count(), way.to_string_lossy().replace('\\', "/").into())
            });
            let target = Target {
                path: found.path.clone(),
                kind: found.kind,
                name: found.name().into_owned(),
                title: found.title.clone(),
                folder: way.clone(),
            };
            targets.push((*far, target));
        }
        targets.sort_by_cached_key(|(far, target)| (*far, target.folder.clone(), target.name.to_lowercase()));
        let targets = targets.into_iter().map(|(_, target)| target).collect();
        Self { shelf, targets }
    }
}

/// The titles of the headings of a text, and how deep each is.
type Headings = Arc<Vec<(u8, String)>>;

#[derive(Default)]
pub(super) struct Links {
    /// The folders the window shows.
    folders: Vec<PathBuf>,
    known: Option<Arc<Known>>,
    /// When the files were found, and whether they are being looked for now.
    found: Option<Instant>,
    finding: Option<Task<()>>,
    /// The headings of the text a link is being written to.
    headings: Option<(PathBuf, Headings, Instant)>,
    reading: Option<(PathBuf, Task<()>)>,
    /// A list was wanted in this version of the text, and there was nothing to show yet.
    wanted: Option<u64>,
    /// The addresses that lead nowhere, as they stand among those of the text.
    pub lost: Rc<HashSet<String>>,
    checking: Option<Task<()>>,
    /// When they were looked at, and how long that took.
    checked: Option<(Instant, Duration)>,
}

/// What of a link is being written.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Begun {
    /// `[words](no|`
    Address { picture: bool },
    /// `[words](note.md#he|`, and what stands before the `#`. `bare`: it is `[[#he|`, and there are no words yet.
    Heading { file: String, bare: bool },
    /// `[[no|`, or `![[no|` for a picture.
    Name { picture: bool },
}

/// The part of a link right before the caret that a choice takes the place of.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Part {
    pub begun: Begun,
    /// Where it begins in the text before the caret, and how much after the caret belongs to it.
    pub from: usize,
    after: usize,
    pub query: String,
    /// What is missing at the end of the link, and how much of its end the caret steps over when it is finished.
    close: &'static str,
    skip: usize,
    /// The words that stand in `[[note|words]]` already.
    words: Option<String>,
}

/// Where the bracket is that ends an address, if it is there before any space.
fn end_of_address(after: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, letter) in after.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            letter if letter.is_whitespace() => return None,
            _ => {}
        }
    }
    None
}

/// Whether the words of a link that end at this bracket begin somewhere, and whether they are those of a picture.
fn opening(before: &str) -> Option<bool> {
    let mut depth = 0;
    for (at, letter) in before.char_indices().rev() {
        let escaped = before[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1;
        match letter {
            _ if escaped => {}
            ']' => depth += 1,
            '[' if depth > 0 => depth -= 1,
            '[' => return Some(before[..at].ends_with('!')),
            _ => {}
        }
    }
    None
}

/// The link that is being written between these two halves of a line.
pub(super) fn part_of(before: &str, after: &str) -> Option<Part> {
    address_in(before, after).or_else(|| name_in(before, after)).filter(|part| part.query.len() <= LONGEST)
}

fn address_in(before: &str, after: &str) -> Option<Part> {
    let bracket = before.rfind("](")?;
    let picture = opening(&before[..bracket])?;
    let start = bracket + 2;
    let (pointed, address) = match before[start..].strip_prefix('<') {
        Some(rest) => (true, rest),
        None => (false, &before[start..]),
    };
    let unpaired = address.chars().try_fold(0, |depth, c| match c {
        ')' => (depth > 0).then(|| depth - 1),
        '(' => Some(depth + 1),
        _ => Some(depth),
    });
    let ended = if pointed { address.contains(['<', '>']) } else { unpaired.is_none() };
    let (after_it, close, skip) = match end_of_address(after) {
        _ if pointed => match after.find('>') {
            Some(at) if after[at + 1..].starts_with(')') => (at + 1, "", 1),
            _ => (0, ")", 1),
        },
        Some(at) => (at, "", 1),
        // A title stands behind it.
        None if after.trim_start().starts_with(['"', '\'']) => (0, "", 0),
        None => (0, ")", 1),
    };
    // An address on the internet, and the beginning of one.
    let whole = format!("{address}{}", &after[..after_it]);
    let small = address.to_ascii_lowercase();
    let begins = |sign: &str| small.len() > 1 && sign.starts_with(&small);
    let far = whole.contains("://") || small.starts_with("mailto:") || begins("https://") || begins("www.");
    if ended || far || address.contains(['"', '\n']) {
        return None;
    }
    let is_text = |file: &str| file.is_empty() || FileKind::of(Path::new(&html::plain(file))) == FileKind::Markdown;
    if let Some((file, heading)) = address.split_once('#').filter(|(file, _)| !picture && is_text(file)) {
        // The sign that ends `<…>` stays where it is.
        let (after, close, skip) = match (pointed, close) {
            (false, _) => (after_it, close, skip),
            (true, "") => (after_it - 1, "", 2),
            (true, _) => (0, ">)", 2),
        };
        let begun = Begun::Heading { file: file.to_string(), bare: false };
        let from = before.len() - heading.len();
        return Some(Part { begun, from, after, query: html::plain(heading), close, skip, words: None });
    }
    let query = html::plain(address);
    Some(Part { begun: Begun::Address { picture }, from: start, after: after_it, query, close, skip, words: None })
}

fn name_in(before: &str, after: &str) -> Option<Part> {
    let open = before.rfind("[[")?;
    let name = &before[open + 2..];
    let picture = before[..open].ends_with('!');
    let from = open - picture as usize;
    // `a[[1` is a place in a table of numbers, and `\[[` is no link.
    let stuck = before[..from].chars().next_back().is_some_and(|c| c.is_alphanumeric() || matches!(c, '\\' | '['));
    if stuck || name.contains(['[', ']', '|', '\n']) {
        return None;
    }
    let inside = after.find("]]").map(|end| &after[..end]).filter(|inside| !inside.contains(['[', ']']));
    let words = inside.and_then(|inside| Some(inside.split_once('|')?.1.to_string())).filter(|words| !words.is_empty());
    let part = Part {
        begun: Begun::Name { picture },
        from,
        after: inside.map_or(0, |inside| inside.len() + 2),
        query: name.to_string(),
        close: ")",
        skip: 1,
        words,
    };
    match name.split_once('#') {
        None => Some(part),
        Some(("", heading)) if !picture => {
            let begun = Begun::Heading { file: String::new(), bare: true };
            Some(Part { begun, query: heading.to_string(), ..part })
        }
        // The note has to be chosen first, see `Editor::take_for_heading`.
        Some(_) => None,
    }
}

/// How well something fits what was typed. The letters that fit are those of its first text.
fn fit(texts: [&str; 3], query: &str) -> Option<(i32, Vec<usize>)> {
    let [shown, name, path] = texts;
    let by_shown = fuzzy(shown, query);
    let by_name = fuzzy(name, query).map(|f| f.0 + if name.to_lowercase() == query.to_lowercase() { 200 } else { 0 });
    // By the names of its folders too, if there are some in what was typed.
    let by_path = if query.contains('/') { fuzzy(path, query).map(|f| f.0) } else { None };
    let score = by_shown.as_ref().map(|f| f.0 + 20).max(by_name).max(by_path)?;
    Some((score, by_shown.map(|f| f.1).unwrap_or_default()))
}

impl Editor {
    /// The link that is being written at the caret. Nothing in code and in formulas.
    pub(super) fn link_begun(&self) -> Option<Part> {
        let doc = self.doc.as_ref().filter(|_| self.selection.is_empty())?;
        let at = self.selection.head;
        let number = self.caret_line();
        if !matches!(doc.line(number).kind, LineKind::Text | LineKind::Heading(_) | LineKind::Table { .. }) {
            return None;
        }
        let line = self.rope().line_range(number);
        let (before, after) = (self.rope().text(line.start..at), self.rope().text(at..line.end));
        if !before.contains('[') {
            return None;
        }
        let literal = doc.inlines(number).iter().any(|i| {
            matches!(i.kind, InlineKind::Code | InlineKind::Math | InlineKind::Html)
                && i.full.start < at
                && at <= i.full.end
        });
        let part = part_of(&before, &after).filter(|_| !literal)?;
        Some(Part { from: line.start + part.from, ..part })
    }

    /// The folders this window shows: names of notes are looked for there.
    pub fn set_folders(&mut self, folders: &[PathBuf]) {
        if self.links.folders != folders {
            self.links.folders = folders.to_vec();
            self.links.found = None;
        }
    }

    /// Where the notes are looked for that a link of this text may mean.
    fn notes_place(&self, cx: &App) -> Option<Where> {
        let own = self.file.path.as_deref().and_then(Path::parent);
        let holds = |folder: &PathBuf| own.is_none_or(|own| own.starts_with(folder));
        // The window may not have said yet what it shows.
        let folders = match own {
            Some(own) if !self.links.folders.iter().any(holds) => vec![own.to_path_buf()],
            _ => self.links.folders.clone(),
        };
        let settings = cx.global::<Settings>();
        let (hidden, ignored) = (settings.search_hidden, settings.search_ignored);
        (!folders.is_empty()).then(|| Where { folders, hidden, ignored, excluded: settings.excluded.clone() })
    }

    /// Finds the files again if what is known of them is older than `age`. `titles`: those of the notes are wanted too.
    fn find_files(&mut self, age: Duration, titles: bool, cx: &mut Context<Self>) {
        if self.links.finding.is_some() {
            return;
        }
        let old = self.links.known.clone();
        let fresh = old.is_some() && self.links.found.is_some_and(|found| found.elapsed() < age);
        let lacks = move |known: &Arc<Known>| titles && known.shelf.lacks_titles();
        if fresh && !old.as_ref().is_some_and(lacks) {
            return;
        }
        let Some(place) = self.notes_place(cx) else { return };
        let file = self.file.path.clone();
        self.links.finding = Some(cx.spawn(async move |this, cx| {
            let mut known = old;
            if !fresh {
                let (before, file) = (known.take(), file.clone());
                let work = async move {
                    let near = file.as_deref().and_then(Path::parent);
                    let shelf = Shelf::gather(&place, near, before.as_ref().map(|known| &known.shelf));
                    Arc::new(Known::new(shelf, file.as_deref()))
                };
                let found = cx.background_spawn(work).await;
                let _ = this.update(cx, |this, cx| {
                    this.links.found = Some(Instant::now());
                    this.take_files(found.clone(), cx);
                });
                known = Some(found);
            }
            // The names are shown already while the titles are read.
            if let Some(known) = known.filter(lacks) {
                let work = async move { Arc::new(Known::new(known.shelf.with_titles(), file.as_deref())) };
                let found = cx.background_spawn(work).await;
                let _ = this.update(cx, |this, cx| this.take_files(found, cx));
            }
            let _ = this.update(cx, |this, _| this.links.finding = None);
        }));
    }

    fn take_files(&mut self, known: Arc<Known>, cx: &mut Context<Self>) {
        self.links.known = Some(known);
        self.renew_list(cx);
        self.check_links(Duration::ZERO, cx);
    }

    /// The text lies somewhere else now: everything is seen from there.
    pub(super) fn links_moved(&mut self, cx: &mut Context<Self>) {
        (self.links.known, self.links.found, self.links.headings) = (None, None, None);
        self.check_links(Duration::ZERO, cx);
    }

    /// There is something new to choose from: an open list shows it, and one that was waited for opens.
    fn renew_list(&mut self, cx: &mut Context<Self>) {
        let waits = self.links.wanted.take() == Some(self.version());
        self.renew_pick(waits, cx);
    }

    /// Sees to it that there is something to choose from for a link that is being written.
    pub(super) fn prepare_link(&mut self, part: &Part, cx: &mut Context<Self>) {
        self.links.wanted = Some(self.version());
        match &part.begun {
            Begun::Address { .. } | Begun::Name { .. } if self.file.path.is_some() => {
                self.find_files(FRESH, true, cx);
            }
            Begun::Heading { file, .. } if !file.is_empty() => self.read_headings(file.clone(), cx),
            _ => {}
        }
    }

    fn read_headings(&mut self, address: String, cx: &mut Context<Self>) {
        let Some(path) = self.local(&address).filter(|path| !is_far(path, self.file.path.as_deref())) else { return };
        let fresh = self.links.headings.as_ref().is_some_and(|(of, _, read)| *of == path && read.elapsed() < FRESH);
        if fresh || self.links.reading.as_ref().is_some_and(|(of, _)| *of == path) {
            return;
        }
        let (of, syntax) = (path.clone(), self.syntax);
        let task = cx.spawn(async move |this, cx| {
            let file = of.clone();
            let found = cx.background_spawn(async move { links::headings(&file, syntax) }).await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.links.reading = None;
                this.links.headings = Some((of, Arc::new(found), Instant::now()));
                this.renew_list(cx);
            });
        });
        self.links.reading = Some((path, task));
    }

    /// The headings an address may name after its `#`: their titles, how deep they are, and their names there.
    fn headings_of(&self, address: &str) -> Vec<(u8, String, String)> {
        let mut names = html::Anchors::default();
        let mut one = |level: u8, title: &str| (level, title.trim().to_string(), names.name(title));
        let own = self.file.path.as_deref();
        let path = self.local(address);
        if address.is_empty() || path.is_some() && path.as_deref().map(links::clean) == own.map(links::clean) {
            let headings = self.doc.iter().flat_map(|doc| &doc.headings);
            return headings.map(|h| one(h.level, &h.title)).collect();
        }
        match &self.links.headings {
            Some((of, headings, _)) if Some(of) == path.as_ref() => headings.iter().map(|(l, t)| one(*l, t)).collect(),
            _ => Vec::new(),
        }
    }

    /// The headings that fit what was typed, with the letters that do and their names in the address.
    pub(super) fn headings_to_choose(&self, file: &str, query: &str) -> Vec<(u8, String, Vec<usize>, String)> {
        // One may type the title or its name: "two-words".
        let query = query.replace('-', " ");
        let all = self.headings_of(file).into_iter().filter(|(_, title, name)| !title.is_empty() && !name.is_empty());
        if query.trim().is_empty() {
            return all.take(500).map(|(level, title, name)| (level, title, Vec::new(), name)).collect();
        }
        let fits = all.filter_map(|(level, title, name)| {
            let (score, places) = fuzzy(&title, &query)?;
            Some((score, (level, title, places, name)))
        });
        super::tools::best_first(fits.collect()).into_iter().take(MOST_ROWS).collect()
    }

    /// The files that fit what was typed, the best first, with the letters of what is shown that do: of the words for
    /// `[[`, of the name for an address.
    pub(super) fn files_to_choose(&self, begun: &Begun, query: &str) -> Vec<(usize, Vec<usize>)> {
        let Some(known) = self.links.known.as_ref().filter(|_| self.file.path.is_some()) else { return Vec::new() };
        let (picture, by_title) = match begun {
            Begun::Address { picture } => (*picture, false),
            Begun::Name { picture } => (*picture, true),
            Begun::Heading { .. } => return Vec::new(),
        };
        let query = query.trim().trim_start_matches("./").replace('\\', "/");
        let wanted = if picture { FileKind::Image } else { FileKind::Markdown };
        // Any file may be linked to, but notes are what is meant most.
        let fits = |kind: FileKind| kind == wanted || !picture && !by_title && !query.is_empty();
        let targets = known.targets.iter().enumerate().filter(|(_, target)| fits(target.kind));
        if query.is_empty() {
            return targets.take(MOST_ROWS).map(|(at, _)| (at, Vec::new())).collect();
        }
        let found = targets.filter_map(|(at, target)| {
            let shown = if by_title { target.words() } else { target.file_name() };
            let path = if query.contains('/') { format!("{}/{}", target.folder, target.name) } else { String::new() };
            let (score, places) = fit([shown, &target.name, &path], &query).or_else(|| {
                // Whoever writes an address may remember the title only.
                Some((fuzzy(target.title.as_deref()?, &query)?.0 / 2, Vec::new()))
            })?;
            Some((score + if target.kind == wanted { 60 } else { 0 }, (at, places)))
        });
        super::tools::best_first(found.collect()).into_iter().take(MOST_ROWS).collect()
    }

    /// Writes a chosen file into the link at the caret. `more`: the address goes on with a heading, and the caret waits there
    /// for it.
    pub(super) fn put_file(&mut self, target: &Target, more: bool, cx: &mut Context<Self>) {
        let Some(part) = self.link_begun() else { return };
        let folder = self.file.path.as_deref().and_then(Path::parent);
        let way = folder.map_or_else(|| target.path.clone(), |folder| links::way(folder, &target.path));
        let mut address = written(&way, None);
        if more {
            address.push('#');
        }
        match part.begun {
            Begun::Address { .. } => self.put_link(&part, &address, !more, cx),
            Begun::Name { picture } => {
                let words = part.words.clone().unwrap_or_else(|| target.words().to_string());
                let open = if picture { "![".to_string() } else { format!("[{}", self.fitting(&words)) };
                self.put_link(&part, &format!("{open}]({address}"), !more, cx);
            }
            Begun::Heading { .. } => {}
        }
    }

    /// Writes the name of a chosen heading.
    pub(super) fn put_heading(&mut self, title: &str, name: &str, cx: &mut Context<Self>) {
        let Some(part) = self.link_begun() else { return };
        match part.begun {
            Begun::Heading { bare: true, .. } => {
                let words = self.fitting(part.words.as_deref().unwrap_or(title));
                self.put_link(&part, &format!("[{words}](#{name}"), true, cx);
            }
            Begun::Heading { .. } => self.put_link(&part, name, true, cx),
            _ => {}
        }
    }

    /// Words as they can stand in a link here: a bar would end the cell of a table.
    fn fitting(&self, words: &str) -> String {
        let words = bracketed(words);
        let in_table =
            self.doc.as_ref().is_some_and(|doc| matches!(doc.line(self.caret_line()).kind, LineKind::Table { .. }));
        if in_table { words.replace("\\|", "|").replace('|', "\\|") } else { words }
    }

    fn range_of(&self, part: &Part) -> Range<usize> {
        let at = self.selection.head;
        part.from.min(at)..(at + part.after).min(self.rope().len())
    }

    /// Writes a link, or the part of one that is still missing, in one step.
    fn put_link(&mut self, part: &Part, link: &str, done: bool, cx: &mut Context<Self>) {
        let range = self.range_of(part);
        // A link that is finished lies behind the caret: one goes on writing after it.
        let after = range.start + link.len() + if done { part.skip } else { 0 };
        self.replace(range, &format!("{link}{}", part.close), Selection::caret(after), Doing::Other, cx);
    }

    // ---- links that lead nowhere -----------------------------------------------------------------

    /// Finds out behind the window which links lead nowhere, after `wait`.
    pub(super) fn check_links(&mut self, wait: Duration, cx: &mut Context<Self>) {
        // Of a file that is still being read nobody knows which headings are coming.
        if self.filling || self.doc.as_ref().is_none_or(|doc| doc.urls.is_empty()) {
            (self.links.checking, self.links.lost) = (None, Rc::default());
            return;
        }
        self.links.checking = Some(cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let now = this.update(cx, |this, _| {
                let doc = this.doc.clone();
                if doc.is_none() {
                    this.links.checking = None;
                }
                Some((doc?, this.rope().clone(), this.file.path.clone(), this.links.known.clone()))
            });
            let Ok(Some((doc, rope, path, known))) = now else { return };
            // While somebody else holds what a large text consists of, the next letter would have to copy all of it.
            let asked = cx.background_spawn(async move { Asked::of(&doc) }).await;
            let names = asked.calls_notes();
            let work = async move {
                let begun = Instant::now();
                let lost = asked.lost(&rope, path.as_deref(), known.as_ref().map(|known| &known.shelf));
                (lost, begun.elapsed())
            };
            let (lost, took) = cx.background_spawn(work).await;
            let _ = this.update(cx, |this, cx| {
                this.links.checking = None;
                this.links.checked = Some((Instant::now(), took));
                if *this.links.lost != lost {
                    this.links.lost = Rc::new(lost);
                    this.epoch += 1;
                    cx.notify();
                }
                if names {
                    // Where the notes lie whose names are called is known only from a list of all files.
                    let took = this.links.known.as_ref().map_or(Duration::ZERO, |known| known.shelf.took);
                    this.find_files(SEEN.max(took * 200), false, cx);
                }
            });
        }));
    }

    /// Every few seconds, while one looks at the text: others may have made or thrown away files.
    pub fn look_at_links(&mut self, cx: &mut Context<Self>) {
        // A text with very many links is looked at less often, and one nobody writes in hardly at all.
        let idle = self.caret_since.elapsed() > Duration::from_secs(60);
        let (share, least) = if idle { (1000, Duration::from_secs(30)) } else { (200, Duration::ZERO) };
        let early = self.links.checked.is_some_and(|(at, took)| {
            let long = took > Duration::from_millis(20);
            at.elapsed() < if long { (took * share).max(least) } else { least }
        });
        if !early {
            self.look_at_links_now(cx);
        }
    }

    fn look_at_links_now(&mut self, cx: &mut Context<Self>) {
        let busy = self.links.checking.is_some() || self.links.finding.is_some();
        if !busy && self.doc.as_ref().is_some_and(|doc| !doc.urls.is_empty()) {
            self.check_links(Duration::ZERO, cx);
        }
    }

    /// The window is used again. Notes may have been written elsewhere meanwhile, unless it takes long to look for them.
    pub fn come_back(&mut self, cx: &mut Context<Self>) {
        const SHORT: Duration = Duration::from_millis(500);
        if self.links.known.as_ref().is_some_and(|known| known.shelf.took < SHORT) {
            self.links.found = None;
        }
        self.look_at_links_now(cx);
    }

    /// The files have just changed: also the names of notes are looked for again.
    pub fn files_changed(&mut self, cx: &mut Context<Self>) {
        self.links.found = None;
        self.check_links(Duration::ZERO, cx);
    }

    /// Whether this address leads nowhere, as far as that is known.
    pub fn is_lost(&self, address: &str) -> bool {
        self.links.lost.contains(address)
    }

    /// The note a name in a text means, to be asked for on another thread: the place where notes are, and those that are
    /// known.
    pub fn notes(&self, cx: &App) -> (Option<Where>, Option<Arc<Known>>) {
        (self.notes_place(cx), self.links.known.clone())
    }

    pub(super) fn known(&self) -> Option<&Arc<Known>> {
        self.links.known.as_ref()
    }
}

impl Known {
    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn target(&self, at: usize) -> &Target {
        &self.targets[at]
    }
}

impl Target {
    pub fn file_name(&self) -> &str {
        self.path.file_name().and_then(|name| name.to_str()).unwrap_or(&self.name)
    }

    /// The name of a note, where its title is shown.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}

/// For tests.
#[cfg(test)]
impl Editor {
    pub fn lost_links(&self) -> Vec<String> {
        let mut lost: Vec<String> = self.links.lost.iter().cloned().collect();
        lost.sort();
        lost
    }

    pub fn is_looking_at_links(&self) -> bool {
        let links = &self.links;
        links.checking.is_some() || links.finding.is_some() || links.reading.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is being written where the bar stands, and what of the line it is.
    fn begun(line: &str) -> Option<(Begun, String, String)> {
        let (before, after) = line.split_once('¦').unwrap();
        let part = part_of(before, after)?;
        let piece = format!("{}{}", &before[part.from..], &after[..part.after]);
        Some((part.begun, part.query, piece))
    }

    #[test]
    fn a_link_that_is_being_written_is_known() {
        let address = |picture| Begun::Address { picture };
        let name = |picture| Begun::Name { picture };
        let heading = |file: &str, bare| Begun::Heading { file: file.into(), bare };
        for (line, what, query, piece) in [
            ("[a](¦)", address(false), "", ""),
            ("x [a [b] c](за¦)", address(false), "за", "за"),
            ("[a](no¦te.md)", address(false), "no", "note.md"),
            ("![a](p¦ и дальше", address(true), "p", "p"),
            ("[a](a%20b (1¦", address(false), "a b (1", "a%20b (1"),
            ("[a](<моя за¦>)", address(false), "моя за", "<моя за>"),
            ("[a](C# no¦)", address(false), "C# no", "C# no"),
            ("[a](#¦)", heading("", false), "", ""),
            ("[a](b.md#два-с¦лова) c", heading("b.md", false), "два-с", "два-слова"),
            ("[a](<b c.md#два¦>)", heading("b c.md", false), "два", "два"),
            ("[[¦]]", name(false), "", "[[]]"),
            ("a [[мой п¦ и дальше", name(false), "мой п", "[[мой п"),
            ("([[мой п¦лан|слова]])", name(false), "мой п", "[[мой план|слова]]"),
            ("![[p¦]]", name(true), "p", "![[p]]"),
            ("[[#два¦]]", heading("", true), "два", "[[#два]]"),
            ("[[a]] [[b¦", name(false), "b", "[[b"),
        ] {
            assert_eq!(begun(line), Some((what, query.into(), piece.into())), "{line}");
        }
        for line in [
            "a](b¦)",
            "\\[a](b¦)",
            "[a](b)¦",
            "[a](ht¦)",
            "[a](https://a.b¦)",
            "[a](a¦b://c)",
            "[a](mailto:a¦)",
            "[a](b.md \"c¦\")",
            "[a](<b> ¦)",
            "[[a]]¦",
            "[[a|b¦]]",
            "x[[1¦]]",
            "\\[[a¦]]",
            "[[a#b¦]]",
            "[a¦]",
            "¦[a](b)",
        ] {
            assert_eq!(begun(line), None, "{line}");
        }
    }

    #[test]
    fn what_was_typed_finds_the_better_fit() {
        let score = |texts, query| fit(texts, query).map(|f| f.0);
        assert!(score(["Plan", "Plan", ""], "plan") > score(["Planning", "Planning", ""], "plan"));
        assert!(score(["Bob Johnson", "bob", ""], "bob") > score(["Bobsleigh", "sleigh", ""], "bob"));
        assert_eq!(score(["Bob", "bob", "people/bob"], "xyz"), None);
        assert!(score(["Bob", "bob", "people/bob"], "peo/b").is_some());
    }
}

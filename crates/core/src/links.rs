//! Links between the files of a folder: which file an address speaks of, which notes there are to link to, which links lead
//! nowhere, and who links to a file.
//!
//! Everything here asks the disk and belongs on another thread, except where it says that it does not.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs::{self, File},
    path::{Component, Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use regex::Regex;
use ropey::Rope;

use crate::{
    file::{is_far, is_far_away},
    html::{Anchors, anchor, plain},
    kinds::FileKind,
    load::read_at,
    markdown::{Doc, InlineKind, Syntax, parse, parse_with},
    search::{FileHits, Where, decoded, hit},
};

/// More files of a folder than this are not known, and it is not looked through any longer than that.
const MOST_FILES: usize = 20_000;
const MOST_ENTRIES: usize = 200_000;
const LONGEST: Duration = Duration::from_secs(4);
/// The titles of so many notes are read, and no longer than that at a time. The others come the next time.
const MOST_TITLES: usize = 5000;
const LONGEST_READING: Duration = Duration::from_secs(6);
/// A title stands at the beginning of a note: no more of it is read.
const HEAD: usize = 8 * 1024;
/// Nobody writes more by hand.
const MOST_CHECKED: usize = 3000;
/// A longer text is not looked through for links.
const LARGEST: u64 = 16 << 20;

// ---- names of notes ------------------------------------------------------------------------------

/// Whether this can be the name of a note between two square brackets. `[[1, 2], [3, 4]]` is something else.
pub fn is_call(name: &str) -> bool {
    !name.trim().is_empty() && !name.contains(['[', ']', '\n'])
}

/// How a note that is called by its name, as Obsidian writes it, stands among the addresses of a text: with its brackets, so
/// that nobody takes it for a path.
pub fn called(name: &str) -> String {
    // In a table a backslash stands before the bar.
    format!("[[{}]]", name.strip_suffix('\\').unwrap_or(name).trim())
}

/// The name of the note and the heading in it, if an address is such a call. `[[#Heading]]` is one in the same text.
pub fn call(address: &str) -> Option<(&str, Option<&str>)> {
    let inside = address.strip_prefix("[[")?.strip_suffix("]]")?;
    let (name, heading) = match inside.split_once('#') {
        // Of several headings one under another the last is meant.
        Some((name, heading)) => (name, heading.rsplit('#').next()),
        None => (inside, None),
    };
    // `#^name` is a paragraph, and only Obsidian knows which.
    Some((name.trim(), heading.map(str::trim).filter(|h| !h.is_empty() && !h.starts_with('^'))))
}

/// The file such a name asks for: "Plan" is `Plan.md`, "plan.pdf" is itself.
pub fn file_name(name: &str) -> String {
    let kind = FileKind::of(Path::new(name));
    let ended = name.rsplit(['/', '\\']).next().is_some_and(|last| last.contains('.')) && kind != FileKind::Code;
    if ended { name.to_string() } else { format!("{name}.md") }
}

/// A call as an ordinary address for programs that know nothing of such names. A note is taken to lie beside the text.
pub fn address_of(called: &str) -> String {
    let Some((name, heading)) = call(called) else { return called.to_string() };
    let mut out = if name.is_empty() { String::new() } else { encoded(&file_name(name)) };
    if let Some(heading) = heading {
        out.push('#');
        out.push_str(&anchor(heading));
    }
    out
}

fn encoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for letter in path.replace('\\', "/").chars() {
        match letter {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            letter => out.push(letter),
        }
    }
    out
}

// ---- addresses -----------------------------------------------------------------------------------

/// The file of this computer an address means, whether it is there or not: the disk is not asked. `folder`: where the text
/// lies.
pub fn file_of(address: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let address = match address.strip_prefix("file://") {
        // `file:///C:/a.png` on Windows, `file:///home/a.png` elsewhere.
        Some(path) if path.starts_with('/') => &path[cfg!(windows) as usize..],
        _ => address,
    };
    if address.contains("://") || has_scheme(address) {
        return None;
    }
    let path = plain(address.split(['?', '#']).next().unwrap_or(address));
    if path.is_empty() {
        return None;
    }
    let path = PathBuf::from(path);
    if path.is_absolute() { Some(path) } else { Some(folder?.join(path)) }
}

/// `mailto:`, `tel:`, `data:`. One letter before the colon is a drive.
fn has_scheme(address: &str) -> bool {
    let is_part = |b: u8| b.is_ascii_alphanumeric() || b"+-.".contains(&b);
    address.split_once(':').is_some_and(|(scheme, _)| scheme.len() > 1 && scheme.bytes().all(is_part))
}

/// The path without `.` and `..`, as far as they can be told from the path alone.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The same for two paths that are one file: capital letters mean nothing to Windows, and hardly anything on a Mac.
fn key(path: &Path) -> String {
    let path = clean(path);
    let text = path.to_string_lossy();
    if cfg!(any(windows, target_os = "macos")) { text.to_lowercase() } else { text.into_owned() }
}

/// The way from a folder to a file, over the folders above if need be: `../people/bob.md`. The path itself if there is none.
pub fn way(from: &Path, to: &Path) -> PathBuf {
    let (from, to) = (clean(from), clean(to));
    let same = |a: &Component<'_>, b: &Component<'_>| key(Path::new(a.as_os_str())) == key(Path::new(b.as_os_str()));
    let shared = from.components().zip(to.components()).take_while(|(a, b)| same(a, b)).count();
    if shared == 0 {
        return to;
    }
    let up = from.components().skip(shared).map(|_| Component::ParentDir);
    up.chain(to.components().skip(shared)).collect()
}

/// The file that is there under this path. Many write the names of texts without their endings, as a wiki does.
pub fn there(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    let mut longer = path.as_os_str().to_owned();
    longer.push(".md");
    Some(PathBuf::from(longer)).filter(|path| path.is_file())
}

/// The name as the disk has it, where capital letters make no other file: a tab is not to be called `PLAN.MD` because a link
/// says so.
pub fn spelled(path: &Path) -> PathBuf {
    let Some(folder) = path.parent().filter(|_| cfg!(any(windows, target_os = "macos"))) else { return path.into() };
    let wanted = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let names = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name());
    let name = names.into_iter().find(|name| name.to_string_lossy().to_lowercase() == wanted);
    name.map_or_else(|| path.to_path_buf(), |name| folder.join(name))
}

/// The text of a file that lies here. Nobody wants a whole cloud downloaded for a look.
fn text_of(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > LARGEST || is_far_away(&meta) {
        return None;
    }
    decoded(fs::read(path).ok()?)
}

// ---- places in a text ----------------------------------------------------------------------------

/// The line of the heading a link names as GitHub does, and as an exported page does. The second of one name is `name-1`.
pub fn line_of<'a>(headings: impl IntoIterator<Item = (&'a str, usize)>, wanted: &str) -> Option<usize> {
    let wanted = wanted.to_lowercase();
    let mut names = Anchors::default();
    headings.into_iter().find_map(|(title, line)| (names.name(title) == wanted).then_some(line))
}

/// Names that tags give to places: `<a name="here">`, `<h2 id="there">`. With the byte each stands at.
fn marked(text: &str) -> impl Iterator<Item = (usize, String)> {
    static NAMED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)<[a-z][^<>]*?\s(?:id|name)\s*=\s*(?:"([^"]+)"|'([^']+)')"#).expect("a regular expression")
    });
    NAMED.captures_iter(text).filter_map(|found| {
        let name = found.get(1).or_else(|| found.get(2))?;
        Some((name.start(), name.as_str().to_lowercase()))
    })
}

/// The line an address names after its `#`: that of a heading, or of a tag with this name.
pub fn place(doc: &Doc, text: &Rope, wanted: &str) -> Option<usize> {
    line_of(doc.headings.iter().map(|h| (h.title.as_str(), h.line)), wanted).or_else(|| {
        let (wanted, text) = (wanted.to_lowercase(), text.to_string());
        let (at, _) = marked(&text).find(|(_, name)| *name == wanted)?;
        Some(text[..at].matches('\n').count())
    })
}

/// The same in a file.
pub fn place_in(path: &Path, wanted: &str, syntax: Syntax) -> Option<usize> {
    let text = text_of(path)?;
    place(&parse_with(&text, syntax), &Rope::from_str(&text), wanted)
}

/// The headings of a file: how deep each is, and its title.
pub fn headings(path: &Path, syntax: Syntax) -> Option<Vec<(u8, String)>> {
    let doc = parse_with(&text_of(path)?, syntax);
    Some(doc.headings.into_iter().map(|h| (h.level, h.title)).collect())
}

// ---- the files of a folder -----------------------------------------------------------------------

/// A file somebody may want to link to.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub kind: FileKind,
    /// The heading a note begins with.
    pub title: Option<String>,
    /// Its title has been looked for.
    read: bool,
    /// It lies in the cloud.
    far: bool,
    /// How it was then: one that has changed is read again.
    stamp: (Option<SystemTime>, u64),
}

impl Found {
    /// What people call it: a note without its ending, anything else with it.
    pub fn name(&self) -> Cow<'_, str> {
        let name = if self.kind == FileKind::Markdown { self.path.file_stem() } else { self.path.file_name() };
        name.unwrap_or_default().to_string_lossy()
    }
}

/// The files of a folder and of all below it, as they were found.
#[derive(Default, Debug)]
pub struct Shelf {
    pub files: Vec<Found>,
    /// Their numbers by their names in small letters.
    names: HashMap<String, Vec<u32>>,
    /// There were not too many of them.
    pub whole: bool,
    /// How long that took.
    pub took: Duration,
}

impl Shelf {
    /// Finds the files. No file is opened: titles are known only of those that `before` had already. `near`: the folder that
    /// counts most if there are too many.
    pub fn gather(place: &Where, near: Option<&Path>, before: Option<&Self>) -> Self {
        let begun = Instant::now();
        let mut this = Self { whole: true, ..Self::default() };
        let old: HashMap<&Path, &Found> =
            before.iter().flat_map(|b| &b.files).filter(|f| f.read).map(|f| (f.path.as_path(), f)).collect();
        let mut look = |walk: ignore::WalkBuilder, most: usize| {
            let mut entries = 0;
            for entry in walk.build() {
                entries += 1;
                if this.files.len() >= most || entries > MOST_ENTRIES || begun.elapsed() > LONGEST {
                    return false;
                }
                let Ok(entry) = entry else { continue };
                if !entry.file_type().is_some_and(|t| t.is_file()) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let stamp = (meta.modified().ok(), meta.len());
                let (path, far) = (entry.into_path(), is_far_away(&meta));
                let known = old.get(path.as_path()).filter(|known| known.stamp == stamp);
                let (title, read) = known.map_or((None, false), |known| (known.title.clone(), true));
                this.files.push(Found { kind: FileKind::of(&path), path, title, read, far, stamp });
            }
            true
        };
        let whole = place.walk().is_none_or(|walk| look(walk, MOST_FILES));
        if !whole && let Some(near) = near {
            // What was found lies wherever the disk has put it first. What is close at hand must not be missing.
            let place = Where { folders: vec![near.to_path_buf()], ..place.clone() };
            if let Some(mut walk) = place.walk() {
                walk.max_depth(Some(2));
                look(walk, MOST_FILES * 2);
            }
            let mut seen = HashSet::new();
            this.files.retain(|file| seen.insert(file.path.clone()));
        }
        for (number, file) in this.files.iter().enumerate() {
            this.names.entry(file.name().to_lowercase()).or_default().push(number as u32);
        }
        (this.whole, this.took) = (whole, begun.elapsed());
        this
    }

    /// Whether some notes have not been asked for their titles yet.
    pub fn lacks_titles(&self) -> bool {
        self.files.iter().any(Self::is_unread)
    }

    fn is_unread(file: &Found) -> bool {
        file.kind == FileKind::Markdown && !file.read && !file.far
    }

    /// The same files with the titles of the notes, or of as many as can be read in a short time.
    pub fn with_titles(&self) -> Self {
        let begun = Instant::now();
        let unread = self.files.iter().enumerate().filter(|(_, file)| Self::is_unread(file)).take(MOST_TITLES);
        let unread: Vec<(usize, &Path)> = unread.map(|(at, file)| (at, file.path.as_path())).collect();
        let titles = Mutex::new(Vec::with_capacity(unread.len()));
        shared(&unread, |(at, path)| {
            let title = title_of(path);
            titles.lock().unwrap_or_else(|e| e.into_inner()).push((*at, title));
            begun.elapsed() < LONGEST_READING
        });
        let mut files = self.files.clone();
        for (at, title) in titles.into_inner().unwrap_or_else(|e| e.into_inner()) {
            (files[at].title, files[at].read) = (title, true);
        }
        Self { files, names: self.names.clone(), whole: self.whole, took: self.took }
    }

    /// The file that is called so. Of several the one nearest to `beside`. The disk is not asked.
    pub fn find(&self, name: &str, beside: Option<&Path>) -> Option<&Path> {
        let name = name.replace('\\', "/").to_lowercase();
        let mut parts = name.split('/').filter(|part| !part.is_empty()).rev();
        let last = parts.next()?;
        let folders: Vec<&str> = parts.collect();
        let numbers = self.names.get(last).or_else(|| {
            let is_note = FileKind::of(Path::new(last)) == FileKind::Markdown;
            self.names.get(last.rsplit_once('.').filter(|_| is_note)?.0)
        });
        let fits = |path: &Path| {
            let above =
                path.ancestors().skip(1).filter_map(Path::file_name).map(|f| f.to_string_lossy().to_lowercase());
            let mut above = above.take(folders.len());
            folders.iter().all(|folder| above.next().as_deref() == Some(*folder))
        };
        let far = |path: &Path| beside.map_or(0, |folder| way(folder, path).components().count());
        let paths = numbers?.iter().map(|n| self.files[*n as usize].path.as_path()).filter(|path| fits(path));
        paths.min_by_key(|path| (far(path), path.components().count(), path.to_path_buf()))
    }
}

/// Gives a list to several threads. Each goes on as long as the work says so.
fn shared<T: Sync>(list: &[T], work: impl Fn(&T) -> bool + Sync) {
    // More of them only wait for the disk.
    const MOST: usize = 8;
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(MOST).min(list.len().div_ceil(16));
    let hand = || while list.get(next.fetch_add(1, Ordering::Relaxed)).is_some_and(&work) {};
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(hand);
        }
        hand();
    });
}

/// The title of a note: the heading it begins with, or one of the first level further down.
fn title_of(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut head = vec![0; HEAD];
    let read = read_at(&file, 0, &mut head).ok()?;
    head.truncate(read);
    if read == HEAD {
        // A letter may have been cut in two.
        let end = memchr::memrchr(b'\n', &head).unwrap_or(read);
        head.truncate(end);
    }
    let doc = parse(&decoded(head)?);
    let begins = doc.meta.as_ref().map_or(0, |meta| meta.lines.end);
    let first = (begins..doc.lines.len()).find(|n| doc.line(*n).kind != crate::markdown::LineKind::Blank);
    let title = doc.headings.iter().find(|h| h.level == 1 || Some(h.line) == first)?;
    Some(title.title.trim().to_string()).filter(|title| !title.is_empty())
}

/// The note a name means: beside the text first, then among the files that are known.
pub fn note(name: &str, folder: Option<&Path>, shelf: Option<&Shelf>) -> Option<PathBuf> {
    // The name of a drive or of another computer is no name of a note.
    let here = folder.filter(|_| !name.contains(':') && !name.starts_with(['/', '\\']));
    let beside = here.and_then(|folder| {
        let path = folder.join(name.replace('\\', "/"));
        let mut longer = path.as_os_str().to_owned();
        longer.push(".md");
        [PathBuf::from(longer), path].into_iter().find(|path| path.is_file()).map(|path| clean(&path))
    });
    beside.or_else(|| shelf?.find(name, folder).filter(|path| path.exists()).map(Path::to_path_buf))
}

// ---- links that lead nowhere ---------------------------------------------------------------------

/// The links of a text that lead to files or headings here, apart from the text itself: to ask the disk about them takes its
/// time, and the text goes on meanwhile.
pub struct Asked {
    /// Each once.
    addresses: Vec<String>,
    headings: HashSet<String>,
}

fn local_addresses(doc: &Doc) -> Vec<String> {
    let mut seen = HashSet::new();
    let links = doc.inlines.iter().filter_map(|inline| match inline.kind {
        InlineKind::Link(url) => doc.urls.get(url as usize).map(String::as_str),
        _ => None,
    });
    let ours = links.filter(|address| call(address).is_some() || !address.contains("://") && !has_scheme(address));
    ours.filter(|address| seen.insert(*address)).take(MOST_CHECKED).map(String::from).collect()
}

impl Asked {
    /// The disk is not asked.
    pub fn of(doc: &Doc) -> Self {
        let mut names = Anchors::default();
        let headings = doc.headings.iter().map(|h| names.name(&h.title)).collect();
        Self { addresses: local_addresses(doc), headings }
    }

    /// Whether notes are called by their names: those are known only from a list of all files.
    pub fn calls_notes(&self) -> bool {
        self.addresses.iter().any(|address| call(address).is_some_and(|(name, _)| !name.is_empty()))
    }

    /// The addresses that lead nowhere: to a file that is not there, or to a heading that is not in this text. What cannot be
    /// told is not among them, and nothing is asked of other computers. `path`: where the text lies.
    pub fn lost(self, text: &Rope, path: Option<&Path>, shelf: Option<&Shelf>) -> HashSet<String> {
        let folder = path.and_then(Path::parent);
        let headings = self.headings;
        // Few texts have any, and to look for them all of it has to be read.
        let mut marks: Option<HashSet<String>> = None;
        let mut is_here = |wanted: &str| {
            let wanted = wanted.to_lowercase();
            // A browser goes to the top.
            wanted.is_empty()
                || wanted == "top"
                || headings.contains(&wanted)
                || marks
                    .get_or_insert_with(|| marked(&text.to_string()).map(|(_, name)| name).collect())
                    .contains(wanted.strip_prefix("user-content-").unwrap_or(&wanted))
        };
        let mut is_lost = |address: &str| {
            if let Some((name, heading)) = call(address) {
                if name.is_empty() {
                    return heading.is_some_and(|heading| !is_here(&anchor(heading)));
                }
                // Without a list of all files nobody can say that there is no such note.
                return shelf.is_some_and(|shelf| shelf.whole && note(name, folder, Some(shelf)).is_none());
            }
            if let Some(heading) = address.strip_prefix('#') {
                return !is_here(&plain(heading));
            }
            // From the root of a site: where that is only its maker knows.
            if address.starts_with(['/', '\\', '?']) {
                return false;
            }
            file_of(address, folder).is_some_and(|file| !is_far(&file, path) && there(&file).is_none())
        };
        self.addresses.into_iter().filter(|address| is_lost(address)).collect()
    }
}

// ---- what links to a file ------------------------------------------------------------------------

/// Looks through the notes of a shelf for links to a file and tells of each note that has some, with one place for a line.
pub fn to(target: &Path, shelf: &Shelf, syntax: Syntax, stop: &AtomicBool, tell: impl Fn(FileHits) + Sync) {
    let target = clean(target);
    let wanted = key(&target);
    let stem = target.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let notes: Vec<&Path> =
        shelf.files.iter().filter(|f| f.kind == FileKind::Markdown && !f.far).map(|f| &*f.path).collect();
    let mut bare = PathBuf::from(&target);
    bare.set_extension("");
    // `[plan](plan)` leads to `plan.md` as long as nothing is called just that.
    let bare = (FileKind::of(&target) == FileKind::Markdown).then(|| key(&bare));
    let leads = |address: &str, folder: Option<&Path>| match call(address) {
        Some((name, _)) => {
            let last = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
            last.starts_with(&stem) && note(name, folder, Some(shelf)).is_some_and(|path| key(&path) == wanted)
        }
        None => file_of(address, folder).is_some_and(|file| {
            let file = key(&file);
            file == wanted || Some(&file) == bare.as_ref()
        }),
    };
    shared(&notes, |path| {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        if key(path) == wanted {
            return true;
        }
        let Some(text) = text_of(path) else { return true };
        // To read a text for its links takes longer than to see that its name is not in it. It may be written in signs.
        if !text.contains(['%', '\\', '&']) && !text.to_lowercase().contains(&stem) {
            return true;
        }
        let doc = parse_with(&text, syntax);
        let folder = path.parent();
        let mut hits = Vec::new();
        let mut start = 0;
        for (number, line) in text.split('\n').enumerate() {
            let link = doc.inlines(number).iter().find(|inline| {
                let url = match inline.kind {
                    InlineKind::Link(url) | InlineKind::Image(url) => Some(url),
                    InlineKind::Picture(at) => doc.pictures.get(at as usize).map(|picture| picture.url),
                    _ => None,
                };
                url.and_then(|url| doc.urls.get(url as usize)).is_some_and(|address| leads(address, folder))
            });
            if let Some(link) = link {
                let inside = link.inside();
                let shown = if inside.is_empty() { link.range.clone() } else { inside };
                hits.push(hit(number, line, shown.start - start..shown.end - start));
            }
            start += line.len() + 1;
        }
        if !hits.is_empty() {
            tell(FileHits { path: path.to_path_buf(), all: hits.len(), hits });
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with these files in it.
    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn shelf(dir: &tempfile::TempDir) -> Shelf {
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        Shelf::gather(&place, None, None).with_titles()
    }

    #[test]
    fn names_between_brackets() {
        assert_eq!(call("[[План]]"), Some(("План", None)));
        assert_eq!(call("[[a/b #Два слова#Ниже ]]"), Some(("a/b", Some("Ниже"))));
        assert_eq!((call("[[#A]]"), call("[[a#^x1]]"), call("a.md")), (Some(("", Some("A"))), Some(("a", None)), None));
        assert_eq!(called("a \\"), "[[a]]");
        for (name, address) in [
            ("[[План (1)]]", "План%20%281%29.md"),
            ("[[a#Два слова]]", "a.md#два-слова"),
            ("[[#Два слова]]", "#два-слова"),
            ("[[v1.2]]", "v1.2.md"),
            ("[[схема.pdf]]", "схема.pdf"),
            ("[[a.md]]", "a.md"),
        ] {
            assert_eq!(address_of(name), address, "{name}");
        }
        assert!(is_call("a") && !is_call(" ") && !is_call("1, 2], [3") && !is_call("a\nb"));
    }

    #[test]
    fn an_address_is_a_file_or_it_is_not() {
        let of = |address: &str| file_of(address, Some(Path::new("/notes")));
        assert_eq!(of("a%20b/c.md#d"), Some(Path::new("/notes").join("a b/c.md")));
        assert_eq!(of("a.md?raw=true"), Some(Path::new("/notes").join("a.md")));
        for no in ["https://a.b/c.md", "mailto:a@b.c", "tel:+100", "data:image/png,x", "#a", "", "file://nas/a.md"] {
            assert_eq!(of(no), None, "{no}");
        }
        assert_eq!(file_of("a.md", None), None, "a text without a file has no folder");
        #[cfg(windows)]
        assert_eq!(of("file:///C:/a%20b.md"), Some("C:/a b.md".into()));
    }

    #[test]
    fn the_way_from_a_folder_to_a_file() {
        let of = |from: &str, to: &str| way(Path::new(from), Path::new(to)).to_string_lossy().replace('\\', "/");
        assert_eq!(of("/a/b", "/a/b/c/d.md"), "c/d.md");
        assert_eq!(of("/a/b", "/a/c/d.md"), "../c/d.md");
        assert_eq!(of("/a/b/c", "/a/d.md"), "../../d.md");
        assert_eq!(of("/a/./b/../b", "/a/b/d.md"), "d.md");
        #[cfg(windows)]
        {
            assert_eq!(of(r"C:\Notes", r"c:\notes\a.md"), "a.md");
            assert_eq!(of(r"C:\Notes", r"D:\a.md"), "D:/a.md");
        }
    }

    #[test]
    fn notes_are_found_by_name_and_known_by_title() {
        let dir = folder(&[
            ("План.md", "---\na: 1\n---\n\n# Большой *план*\n"),
            ("люди/bob.md", "text\n\n## No title\n"),
            ("люди/alice.md", "text\n\n# Alice\n"),
            ("архив/План.md", "## Старый план"),
            ("архив/2024/заметка.md", ""),
            ("a.png", "x"),
            (".hidden/b.md", ""),
        ]);
        let shelf = shelf(&dir);
        let title = |name: &str| shelf.files.iter().find(|f| f.path == dir.path().join(name)).unwrap().title.clone();
        assert_eq!(title("План.md").as_deref(), Some("Большой план"));
        assert_eq!((title("люди/bob.md"), title("люди/alice.md").as_deref()), (None, Some("Alice")));
        assert_eq!(title("архив/План.md").as_deref(), Some("Старый план"), "it begins with this one");
        assert!(shelf.whole && !shelf.lacks_titles() && shelf.files.len() == 6);
        let find = |name: &str, beside: &str| {
            let found = shelf.find(name, Some(&dir.path().join(beside)))?;
            Some(found.strip_prefix(dir.path()).unwrap().to_string_lossy().replace('\\', "/"))
        };
        assert_eq!(find("план", "").as_deref(), Some("План.md"));
        assert_eq!(find("План", "архив").as_deref(), Some("архив/План.md"), "the nearest one");
        assert_eq!(find("Архив/план.md", "").as_deref(), Some("архив/План.md"));
        assert_eq!(find("bob", "архив/2024").as_deref(), Some("люди/bob.md"));
        assert_eq!(find("a.png", "люди").as_deref(), Some("a.png"));
        assert_eq!((find("план", "нет"), find("другие/bob", ""), find("..", "")), (Some("План.md".into()), None, None));
        // The disk itself is asked first: a note may have been written just now.
        fs::write(dir.path().join("люди/новая.md"), "").unwrap();
        let beside = Some(dir.path().join("люди"));
        assert_eq!(note("новая", beside.as_deref(), Some(&shelf)), Some(dir.path().join("люди/новая.md")));
        if cfg!(windows) {
            let found = note("BOB", beside.as_deref(), Some(&shelf)).unwrap();
            assert_eq!(spelled(&found).file_name(), Some("bob.md".as_ref()));
        }
        assert_eq!(note("//nas/a", beside.as_deref(), Some(&shelf)), None);
    }

    #[test]
    fn titles_are_read_once() {
        let dir = folder(&[("a.md", "# A"), ("b.md", "# B")]);
        let first = shelf(&dir);
        fs::write(dir.path().join("b.md"), "# Другое").unwrap();
        let place = Where { folders: vec![dir.path().to_path_buf()], ..Where::default() };
        let next = Shelf::gather(&place, None, Some(&first));
        let title = |shelf: &Shelf, name: &str| {
            shelf.files.iter().find(|f| f.path.ends_with(name)).and_then(|f| f.title.clone()).unwrap_or_default()
        };
        assert_eq!((title(&next, "a.md").as_str(), title(&next, "b.md").as_str()), ("A", ""));
        assert!(next.lacks_titles());
        assert_eq!(title(&next.with_titles(), "b.md"), "Другое");
    }

    #[test]
    fn links_that_lead_nowhere() {
        let dir = folder(&[("a.md", "x"), ("папка/б (1).md", "x"), ("папка/глубже/в.md", "x"), ("c.pdf", "x")]);
        let text = "# Два слова\n\n<a id=\"Метка\"></a>\n\n\
            [1](a.md) [2](нет.md) [3](папка/б%20%281%29.md#x) [4](папка) [5](a) [6](/docs/a) [7](https://no.no/a.md)\n\
            [8](#два-слова) [9](#нет) [10](#метка) [11](#) [12](mailto:a@b.c) [13](//no.invalid/a/b.md) ![x](нет.png)\n\
            [[a]] [[нет]] [[в]] [[#Два слова]] [[#Нет]] [[c.pdf]] [[a#Что угодно]] `[[код]]`\n\n[14][d]\n\n[d]: тоже%20нет.md\n";
        let doc = parse(text);
        let path = dir.path().join("текст.md");
        let shelf = shelf(&dir);
        let sorted = |shelf: Option<&Shelf>, path: Option<&Path>| {
            let lost = Asked::of(&doc).lost(&Rope::from_str(text), path, shelf);
            let mut lost: Vec<_> = lost.into_iter().collect();
            lost.sort();
            lost
        };
        assert_eq!(
            sorted(Some(&shelf), Some(&path)),
            ["#нет", "[[#Нет]]", "[[нет]]", "нет.md", "тоже%20нет.md"],
            "with a list of the files"
        );
        assert_eq!(sorted(None, Some(&path)), ["#нет", "[[#Нет]]", "нет.md", "тоже%20нет.md"], "without one");
        assert_eq!(sorted(None, None), ["#нет", "[[#Нет]]"], "a text that lies nowhere yet");
    }

    #[test]
    fn a_link_finds_the_heading_it_names() {
        let headings = [("A", 0), ("Два слова", 2), ("A", 4), ("A-1", 6), ("A", 8)];
        let line = |wanted: &str| line_of(headings, wanted);
        assert_eq!((line("a"), line("a-1"), line("a-1-1"), line("a-2")), (Some(0), Some(4), Some(6), Some(8)));
        assert_eq!((line("два-слова"), line("A"), line("a-3"), line("")), (Some(2), Some(0), None, None));
    }

    #[test]
    fn a_place_is_a_heading_or_a_tag() {
        let text = "# A\n\n<a\nname='B-c'></a>\n\n## A\n";
        let of = |wanted: &str| place(&parse(text), &Rope::from_str(text), wanted);
        assert_eq!((of("a"), of("a-1"), of("b-C"), of("d")), (Some(0), Some(5), Some(3), None));
    }

    #[test]
    fn what_links_to_a_file() {
        let dir = folder(&[
            ("План (1).md", "# План\n\n[сам](План%20%281%29.md)\n"),
            ("a.md", "первая\r\n\r\n- см. [план](План%20%281%29.md#x) и [ещё](<План (1).md>)\r\n"),
            ("внутри/b.md", "[x](../План%20(1).md)\n\n[[План (1)|слова]] и [[другое]]\n\n`[[План (1)]]`\n"),
            ("внутри/c.md", "[x](План%20(1).md)\n"),
            ("d.md", "План (1).md без ссылки\n"),
            ("e.txt", "[x](План%20(1).md)\n"),
            ("другой/План (1).md", ""),
            ("другой/f.md", "[[План (1)]]\n"),
        ]);
        let found = Mutex::new(Vec::new());
        let target = dir.path().join("План (1).md");
        to(&target, &shelf(&dir), Syntax::default(), &AtomicBool::new(false), |hits| found.lock().unwrap().push(hits));
        let mut found = found.into_inner().unwrap();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let lines: Vec<_> = found
            .iter()
            .flat_map(|f| f.hits.iter().map(|h| (f.path.file_name().unwrap(), h.line, &h.shown[h.marked.clone()])))
            .map(|(name, line, words)| format!("{}:{line} {words}", name.to_string_lossy()))
            .collect();
        assert_eq!(lines, ["a.md:2 план", "b.md:0 x", "b.md:2 слова"]);
        assert_eq!(found[0].hits[0].shown, "- см. [план](План%20%281%29.md#x) и [ещё](<План (1).md>)");
    }

    #[cfg(windows)]
    #[test]
    fn a_note_in_the_cloud_is_listed_and_not_read() {
        use std::os::windows::fs::OpenOptionsExt as _;
        const OFFLINE: u32 = 0x1000;
        let dir = folder(&[("a.md", "# A\n\n[x](far.md)")]);
        let far = dir.path().join("far.md");
        let mut file = File::options().write(true).create_new(true).attributes(OFFLINE).open(&far).unwrap();
        std::io::Write::write_all(&mut file, b"# Far\n\n[x](a.md)").unwrap();
        drop(file);
        let shelf = shelf(&dir);
        let entry = shelf.files.iter().find(|f| f.path == far).unwrap();
        assert!(entry.far && entry.title.is_none() && !shelf.lacks_titles());
        assert_eq!((headings(&far, Syntax::default()), shelf.find("far", None)), (None, Some(far.as_path())));
        let count = AtomicUsize::new(0);
        to(&dir.path().join("a.md"), &shelf, Syntax::default(), &AtomicBool::new(false), |_| {
            count.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(count.into_inner(), 0);
    }
}

//! What the person has chosen, and what was open last time. Two small JSON files.

use std::{
    collections::HashSet,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use bolttext_core::file::Stamp;
use gpui_kit::{App, Global, Task};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Name,
    Created,
    Modified,
}

/// What is open when the program starts without a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Startup {
    /// What was open last time.
    #[default]
    Last,
    Folder,
    Blank,
}

/// The icons for the files, the search, the contents, the themes and the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Rail {
    /// In the line under the text, whether the side panel is open or not.
    #[default]
    Bottom,
    /// A strip at the left that comes when the pointer goes to the edge.
    Edge,
    /// The same strip, always there.
    Always,
    /// Only beside the open panel.
    Hidden,
}

/// The heading of the section one is in, over the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SectionLine {
    /// While no contents stand beside the text: they say the same.
    #[default]
    Alone,
    Always,
    Never,
}

/// The line break at the very end of a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LastLine {
    /// As it is.
    #[default]
    Keep,
    One,
    None,
}

/// What becomes of a picture that is dropped into a text or pasted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PictureTo {
    /// It stays where it is, and one from the clipboard goes into the folder.
    #[default]
    Stay,
    Folder,
    /// A program of the person takes the file and prints the address it has now.
    Script,
}

macro_rules! settings {
    ($($(#[$about:meta])* $name:ident: $type:ty = $value:expr;)*) => {
        #[derive(Clone, Debug, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Settings {
            $($(#[$about])* pub $name: $type,)*
            /// How new the looks of the program are that these were chosen in, see `LOOKS`. A file that does not say it is older.
            #[serde(default)]
            looks: u32,
            #[serde(skip)]
            folder: PathBuf,
            /// The file as it was when it was read or written last.
            #[serde(skip)]
            stamp: Option<Stamp>,
            /// The file is there, but nobody could look into it yet. Until then nothing is written over it.
            #[serde(skip)]
            unread: bool,
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { $($name: $value,)* looks: LOOKS, folder: PathBuf::new(), stamp: None, unread: false }
            }
        }
    };
}

/// Goes up when the program looks different by itself. Whoever had what was usual before, and did not choose anything else, gets
/// the new once.
const LOOKS: u32 = 2;

settings! {
    // ---- the window
    /// "ru", "en" or nothing: as the system.
    language: Option<String> = None;
    /// The program stays awake when its window is closed, so that the next file opens at once.
    stay_ready: bool = true;
    /// Twice a day GitHub is asked for a newer version. For nothing else does the program go online.
    updates: bool = true;
    startup: Startup = Startup::Last;
    startup_folder: String = String::new();
    files_in_new_window: bool = false;
    folders_in_new_window: bool = false;
    /// Files are opened for reading only.
    open_for_reading: bool = false;
    rail: Rail = Rail::Bottom;
    sidebar: bool = false;
    sidebar_width: f32 = 248.0;
    tab_bar: bool = true;
    /// A file chosen in the side panel takes the place of the one before, until something is written in it.
    preview_tabs: bool = true;
    /// The panel lists the open files where there are no tabs for that.
    opened_files: bool = true;
    reveal_active: bool = true;
    toc: bool = true;
    toc_right: bool = true;
    toc_width: f32 = 220.0;
    toc_wrap: bool = false;
    section_line: SectionLine = SectionLine::Alone;
    sort_by: SortBy = SortBy::Name;
    sort_descending: bool = false;
    /// Files the side panel does not show, as in `.gitignore`.
    excluded: Vec<String> = Vec::new();

    // ---- the look
    appearance: Appearance = Appearance::System;
    light_theme: String = "BoltText Light".into();
    dark_theme: String = "BoltText Dark".into();
    interface_zoom: f32 = 1.0;
    hide_scrollbar: bool = false;
    smooth_scrolling: bool = true;
    /// The caret slides to its next place.
    caret_glide: bool = true;
    /// What is selected has a handle at both ends.
    selection_ends: bool = true;
    /// Panels, menus and cards come and go softly.
    animations: bool = true;
    /// Markdown.
    text_font: String = theme::UI.into();
    text_size: f32 = 17.0;
    /// Against the size of the letters.
    line_height: f32 = 1.7;
    /// How wide the column of text is, in points.
    text_width: f32 = 740.0;
    /// Code and plain text.
    code_font: String = theme::MONO.into();
    code_size: f32 = 14.0;
    wrap: bool = true;
    line_numbers: bool = true;

    // ---- writing
    /// Marks of Markdown are hidden until the caret comes to them.
    live: bool = true;
    /// The line being written stays in the middle.
    typewriter: bool = false;
    /// Only the paragraph being written is bright.
    focus: bool = false;
    pair_brackets: bool = true;
    pair_quotes: bool = true;
    pair_marks: bool = true;
    tab_size: usize = 4;
    /// The Tab key writes a tab, not spaces.
    real_tabs: bool = false;
    right_to_left: bool = false;
    /// A task with all its parts done is done itself.
    link_tasks: bool = false;
    code_numbers: bool = false;
    wrap_code: bool = true;
    /// "Type / to insert…" in an empty paragraph.
    insert_hint: bool = true;
    link_popup: bool = true;
    spelling: bool = false;
    /// Empty: those of Windows.
    spelling_languages: Vec<String> = Vec::new();

    // ---- files
    auto_save: bool = false;
    /// Seconds.
    auto_save_delay: f32 = 5.0;
    /// "LF", "CRLF" or nothing: as the system.
    new_ending: Option<String> = None;
    new_charset: String = "UTF-8".into();
    guess_charset: bool = true;
    last_line: LastLine = LastLine::Keep;
    search_hidden: bool = false;
    search_ignored: bool = false;
    search_excluded: Vec<String> = Vec::new();

    // ---- Markdown
    bullet: String = "-".into();
    /// "." or ")".
    number_mark: String = ".".into();
    loose_lists: bool = false;
    /// "---", "+++", ";;;" or "{".
    front_matter: String = "---".into();
    /// `H~2~O`, `x^2^`.
    sub_sup: bool = false;
    /// `==marker==`
    highlight_marks: bool = true;
    footnotes: bool = true;
    /// `$x$` and `$$`.
    math: bool = true;
    alerts: bool = true;
    html: bool = true;
    /// `[[Note]]`, `[[Note|words]]`
    wiki_links: bool = true;
    diagrams: bool = true;

    // ---- pictures and export
    picture_to: PictureTo = PictureTo::Stay;
    picture_folder: String = "assets".into();
    /// The folder stands beside the text, not where all pictures go.
    picture_beside: bool = true;
    picture_script: String = String::new();
    export_css: String = String::new();
    pandoc: String = String::new();
}

impl Global for Settings {}

impl Settings {
    pub fn load(folder: &Path) -> Self {
        let file = folder.join("settings.json");
        let stamp = Stamp::of(&file).ok();
        let unread = !is_readable(&file, SHORTLY);
        let mut this: Self = if unread { Self::default() } else { read_kindly(&file) };
        (this.folder, this.stamp, this.unread) = (folder.to_path_buf(), stamp.filter(|_| !unread), unread);
        this.change_looks();
        // A file written by hand may hold anything.
        this.text_size = this.text_size.clamp(9.0, 48.0);
        this.code_size = this.code_size.clamp(8.0, 48.0);
        this.text_width = this.text_width.clamp(320.0, 4000.0);
        this.interface_zoom = this.interface_zoom.clamp(0.75, 2.0);
        this.tab_size = this.tab_size.clamp(1, 16);
        this.sidebar_width = this.sidebar_width.clamp(160.0, 640.0);
        this.toc_width = this.toc_width.clamp(140.0, 640.0);
        this.line_height = this.line_height.clamp(1.1, 2.6);
        this.auto_save_delay = this.auto_save_delay.clamp(0.5, 600.0);
        this
    }

    /// Until 0.4 the program came in Paper and Ink, and until 0.5 the icons came to the left edge. All of it is still there to
    /// be chosen.
    fn change_looks(&mut self) {
        if self.looks < 1 {
            for (theme, old, new) in
                [(&mut self.light_theme, "Paper", "BoltText Light"), (&mut self.dark_theme, "Ink", "BoltText Dark")]
            {
                if theme == old {
                    *theme = new.into();
                }
            }
        }
        if self.looks < 2 && self.rail == Rail::Edge {
            self.rail = Rail::Bottom;
        }
        self.looks = LOOKS;
    }

    pub fn is_russian(&self) -> bool {
        match self.language.as_deref() {
            Some(language) => language.starts_with("ru"),
            None => crate::i18n::system_locale().is_some_and(|l| l.to_lowercase().starts_with("ru")),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.folder.join("settings.json")
    }

    /// Where the settings, the keys, the session and the drafts are.
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// Changes the settings, writes them down and shows the change at once.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    adjust(cx, change);
    theme::apply(cx);
}

/// The same for what has nothing to do with the look.
pub fn adjust(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut settings = cx.global::<Settings>().clone();
    change(&mut settings);
    crate::i18n::set_russian(settings.is_russian());
    cx.set_global(settings);
    // Turning the wheel to change the size makes many changes: the last one is written.
    let writing = cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(400)).await;
        cx.update(keep);
    });
    cx.set_global(Writing(Some(writing)));
}

struct Writing(Option<Task<()>>);

impl Global for Writing {}

/// Writes the settings down if they have changed.
pub fn keep(cx: &mut App) {
    if crate::desk::leave::is_standing(cx) {
        return;
    }
    if cx.global::<Settings>().unread {
        // What stands in the file is worth more than what was chosen since without it.
        return;
    }
    if cx.global::<Settings>().folder().as_os_str().is_empty() {
        // Settings that were never read from anywhere, as in a test, belong nowhere.
        return;
    }
    if cx.has_global::<Writing>() && cx.global_mut::<Writing>().0.take().is_some() {
        let settings = cx.global::<Settings>();
        let file = settings.file();
        if Stamp::of(&file).ok() != settings.stamp {
            lay_aside_if_damaged(&file);
        }
        write(&file, settings);
        cx.global_mut::<Settings>().stamp = Stamp::of(&file).ok();
    }
}

/// Another program held the file while this one started: it is read as soon as that lets go.
pub fn read_when_possible(cx: &mut App) {
    if !cx.global::<Settings>().unread {
        return;
    }
    cx.spawn(async move |cx| {
        while cx.update(|cx| {
            follow_file(cx);
            cx.global::<Settings>().unread
        }) {
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    })
    .detach();
}

/// Somebody may have written into the file by hand: what stands there is in force from now on.
pub fn follow_file(cx: &mut App) {
    let settings = cx.global::<Settings>();
    let (file, old) = (settings.file(), settings.stamp);
    let now = Stamp::of(&file).ok();
    // One that makes no sense may be half written. What is in force stays so.
    if now.is_none() || now == old || !is_json(&file) {
        return;
    }
    let settings = Settings::load(settings.folder());
    // What was still to be written is older than that.
    cx.set_global(Writing(None));
    crate::i18n::set_russian(settings.is_russian());
    cx.set_global(settings);
    theme::apply(cx);
}

/// Paths as they stand in the session. A name may have letters no text has: an old archive on Linux is full of them. One
/// such name must not keep the whole session from being written.
mod any_path {
    use std::path::PathBuf;

    use serde::{Deserialize as _, Deserializer, Serializer};

    use crate::platform::{path_of, word_of};

    pub mod list {
        use super::*;

        pub fn serialize<S: Serializer>(paths: &[PathBuf], to: S) -> Result<S::Ok, S::Error> {
            to.collect_seq(paths.iter().map(|path| word_of(path)))
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<PathBuf>, D::Error> {
            Ok(Vec::<String>::deserialize(from)?.iter().map(|word| path_of(word)).collect())
        }
    }

    pub mod maybe {
        use super::*;

        pub fn serialize<S: Serializer>(path: &Option<PathBuf>, to: S) -> Result<S::Ok, S::Error> {
            match path {
                Some(path) => to.serialize_some(&word_of(path)),
                None => to.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<PathBuf>, D::Error> {
            Ok(Option::<String>::deserialize(from)?.map(|word| path_of(&word)))
        }
    }
}

/// What was open when the program was closed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Files and folders, the latest first.
    #[serde(with = "any_path::list")]
    pub recent: Vec<PathBuf>,
    /// The names of commands chosen from the list of all, the latest first.
    pub commands: Vec<String>,
    /// The one used last stands last.
    pub windows: Vec<WindowState>,
    /// The version of the program that has written it. Until 0.5 none was named.
    pub version: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    #[serde(with = "any_path::list")]
    pub folders: Vec<PathBuf>,
    pub files: Vec<OpenFile>,
    pub active: usize,
    /// Left, top, width, height in points; maximized.
    pub place: Option<([f32; 4], bool)>,
}

impl WindowState {
    /// A window without anything in it need not come again.
    pub fn is_worth_it(&self) -> bool {
        !self.files.is_empty() || !self.folders.is_empty()
    }
}

/// A tab. What was not saved lies in a file of its own among the drafts.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenFile {
    #[serde(with = "any_path::maybe")]
    pub path: Option<PathBuf>,
    pub draft: Option<String>,
    /// The file as it was when the draft was begun, see `mark_of`.
    pub stamp: Option<String>,
    pub charset: Option<String>,
    /// The file begins with a byte order mark.
    pub bom: bool,
    /// It has bytes that are no letters. They stand in the draft as signs of their own and go back as they were.
    pub kept: bool,
    pub ending: Option<String>,
    pub language: Option<String>,
    pub caret: usize,
    pub line: usize,
    pub reading: bool,
    pub preview: bool,
}

/// A stamp as the session remembers it. It is only ever compared with another one.
pub fn mark_of(stamp: Stamp) -> String {
    serde_json::to_string(&stamp).unwrap_or_default()
}

impl Session {
    pub fn load(folder: &Path) -> Self {
        // When nothing tells any more what lay where, the texts themselves are still there. So is one that was written when
        // the program ended before the session could speak of it. An older one only waits to be thrown away.
        let read = Self::read(folder);
        let since = read.as_ref().filter(|(_, whole)| *whole).and_then(|_| written(&folder.join("session.json")));
        let mut this = read.unwrap_or_default().0;
        let known = this.drafts();
        let strays: Vec<OpenFile> = all_drafts(folder, since)
            .into_iter()
            .filter(|f| !known.contains(f.draft.as_deref().unwrap_or("")))
            .collect();
        if !strays.is_empty() {
            match this.windows.last_mut() {
                Some(window) => window.files.extend(strays),
                None => this.windows.push(WindowState { files: strays, ..WindowState::default() }),
            }
        }
        this
    }

    /// The session, and whether all of it could be understood. Nothing: there is none, or it cannot be read.
    fn read(folder: &Path) -> Option<(Self, bool)> {
        let value = read::<serde_json::Value>(&folder.join("session.json"))?;
        if value.get("windows").is_some() {
            return Some(match serde_json::from_value(value.clone()) {
                Ok(whole) => (whole, true),
                Err(_) => {
                    lay_aside(&folder.join("session.json"));
                    (Self::by_parts(&value), false)
                }
            });
        }
        // BoltText 0.1 had one window.
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct First {
            folder: Option<PathBuf>,
            files: Vec<OpenFile>,
            active: usize,
            recent: Vec<PathBuf>,
            window: Option<([f32; 4], bool)>,
        }
        let first: First = serde_json::from_value(value).ok()?;
        let window = WindowState {
            folders: first.folder.into_iter().collect(),
            files: first.files,
            active: first.active,
            place: first.window,
        };
        Some((Self { recent: first.recent, windows: vec![window], ..Self::default() }, true))
    }

    /// All that makes sense of one that does not as a whole, such as that of a later BoltText.
    fn by_parts(value: &serde_json::Value) -> Self {
        fn list<T: DeserializeOwned>(value: Option<&serde_json::Value>) -> Vec<T> {
            let all = value.and_then(|v| v.as_array()).into_iter().flatten();
            all.filter_map(|one| serde_json::from_value(one.clone()).ok()).collect()
        }
        let windows = value.get("windows").and_then(|v| v.as_array()).into_iter().flatten().map(|window| WindowState {
            folders: list::<String>(window.get("folders")).iter().map(|f| crate::platform::path_of(f)).collect(),
            files: list(window.get("files")),
            ..WindowState::default()
        });
        Self {
            recent: list::<String>(value.get("recent")).iter().map(|f| crate::platform::path_of(f)).collect(),
            commands: list(value.get("commands")),
            windows: windows.collect(),
            version: value.get("version").and_then(|v| v.as_str()).unwrap_or_default().into(),
        }
    }

    /// The names of the drafts it speaks of.
    pub fn drafts(&self) -> HashSet<&str> {
        self.windows.iter().flat_map(|w| &w.files).filter_map(|f| f.draft.as_deref()).collect()
    }

    /// Whether it lies on the disk now.
    pub fn save(&self, folder: &Path) -> bool {
        write(&folder.join("session.json"), self)
    }
}

fn written(file: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

/// Every draft there is that was written after `since`, the oldest first, as pages without a name.
fn all_drafts(folder: &Path, since: Option<std::time::SystemTime>) -> Vec<OpenFile> {
    let entries = std::fs::read_dir(folder.join("drafts")).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let (name, meta) = (entry.file_name().to_string_lossy().into_owned(), entry.metadata().ok()?);
            // One that begins with a dot was not written to its end.
            let whole = meta.is_file() && meta.len() > 0 && !name.starts_with('.');
            (whole && meta.modified().ok() > since).then(|| (meta.modified().ok(), name))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| OpenFile { draft: Some(name), ..OpenFile::default() }).collect()
}

/// The bytes of a file of ours. Another program, one that looks for viruses for instance, may hold it for a moment:
/// that is no reason to believe there is nothing in it.
pub fn read_patiently(file: &Path) -> std::io::Result<Vec<u8>> {
    read_for(file, SHORTLY)
}

/// So long one may wait for a file of ours before there is a window.
const SHORTLY: Duration = Duration::from_millis(200);

/// The same with another patience.
pub fn read_for(file: &Path, patience: Duration) -> std::io::Result<Vec<u8>> {
    let start = std::time::Instant::now();
    loop {
        match std::fs::read(file) {
            Err(error) if error.kind() != ErrorKind::NotFound && start.elapsed() < patience => {
                std::thread::sleep(Duration::from_millis(20));
            }
            done => return done,
        }
    }
}

/// Whether one can look into a file, or it is not there at all.
pub fn is_readable(file: &Path, patience: Duration) -> bool {
    read_for(file, patience).map_or_else(|error| error.kind() == ErrorKind::NotFound, |_| true)
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    // Notepad may have put a mark in front.
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).ok()
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let parsed = parse(&read_patiently(file).ok()?);
    if parsed.is_none() {
        lay_aside(file);
    }
    parsed
}

/// Reads all that can be read: one value that means nothing does not cost the others.
fn read_kindly<T: Default + DeserializeOwned>(file: &Path) -> T {
    use serde_json::{Map, Value};
    let Some(all) = read::<Value>(file) else { return T::default() };
    if let Ok(whole) = serde_json::from_value(all.clone()) {
        return whole;
    }
    lay_aside(file);
    let Value::Object(all) = all else { return T::default() };
    let reads = |name: &String, value: &Value| {
        serde_json::from_value::<T>(Value::Object(Map::from_iter([(name.clone(), value.clone())]))).is_ok()
    };
    let good: Map<_, _> = all.into_iter().filter(|(name, value)| reads(name, value)).collect();
    serde_json::from_value(Value::Object(good)).unwrap_or_default()
}

/// A file that cannot be read as it should be is going to be written anew. What somebody wrote there by hand stays
/// beside it: "settings.damaged.json".
pub fn lay_aside(file: &Path) {
    let _ = std::fs::copy(file, file.with_extension("damaged.json"));
}

/// The same for a file that is only looked at before it is written.
pub fn lay_aside_if_damaged(file: &Path) {
    if file.exists() && !is_json(file) {
        lay_aside(file);
    }
}

fn is_json(file: &Path) -> bool {
    read_patiently(file).is_ok_and(|bytes| parse::<serde_json::Value>(&bytes).is_some())
}

fn write<T: Serialize>(file: &Path, value: &T) -> bool {
    let Ok(text) = serde_json::to_vec_pretty(value) else { return false };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let written = bolttext_core::file::write_whole(file, &text);
    if let Err(error) = &written {
        eprintln!("Could not write {}: {error}", file.display());
    }
    written.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_or_broken_file_does_no_harm() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), r#"{ "text_size": 900, "unknown": 1 }"#).unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!((settings.text_size, settings.tab_size), (48.0, 4));
        std::fs::write(dir.path().join("settings.json"), "{ broken").unwrap();
        assert_eq!(Settings::load(dir.path()).text_size, 17.0);
        let aside = std::fs::read_to_string(dir.path().join("settings.damaged.json")).unwrap();
        assert_eq!(aside, "{ broken", "what was written by hand is not lost");
    }

    #[test]
    fn one_wrong_value_does_not_cost_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let text = "\u{FEFF}{ \"text_size\": 21, \"appearance\": \"pink\", \"tab_size\": \"two\", \"wrap\": false }";
        std::fs::write(dir.path().join("settings.json"), text).unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!((settings.text_size, settings.wrap), (21.0, false));
        assert_eq!((settings.appearance, settings.tab_size), (Appearance::System, 4));
    }

    #[test]
    fn the_new_look_comes_once_and_only_to_those_who_chose_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let worn = |text: &str| {
            std::fs::write(dir.path().join("settings.json"), text).unwrap();
            let settings = Settings::load(dir.path());
            // What is written from now on says that it is new.
            write(&settings.file(), &settings);
            let again = Settings::load(dir.path());
            assert_eq!((&settings.light_theme, &settings.dark_theme), (&again.light_theme, &again.dark_theme));
            (settings.light_theme, settings.dark_theme)
        };
        let both = |light: &str, dark: &str| (light.to_string(), dark.to_string());
        assert_eq!(worn(r#"{ "light_theme": "Paper", "dark_theme": "Ink" }"#), both("BoltText Light", "BoltText Dark"));
        assert_eq!(worn(r#"{ "light_theme": "Sage", "dark_theme": "Ink" }"#), both("Sage", "BoltText Dark"));
        assert_eq!(worn("{}"), both("BoltText Light", "BoltText Dark"));
        // Somebody went back to the old ones.
        let back = r#"{ "light_theme": "Paper", "dark_theme": "Ink", "looks": 1 }"#;
        assert_eq!(worn(back), both("Paper", "Ink"));
    }

    #[test]
    fn the_icons_go_to_the_bottom_once() {
        let dir = tempfile::tempdir().unwrap();
        let rail = |text: &str| {
            std::fs::write(dir.path().join("settings.json"), text).unwrap();
            Settings::load(dir.path()).rail
        };
        assert_eq!(rail("{}"), Rail::Bottom);
        assert_eq!(rail(r#"{ "rail": "edge", "looks": 1 }"#), Rail::Bottom, "it was the usual place");
        assert_eq!(rail(r#"{ "rail": "edge", "looks": 2 }"#), Rail::Edge, "somebody wants it there");
        assert_eq!(rail(r#"{ "rail": "always" }"#), Rail::Always);
        assert_eq!(rail(r#"{ "rail": "hidden" }"#), Rail::Hidden);
    }

    #[test]
    fn drafts_outlive_a_damaged_session() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("drafts")).unwrap();
        std::fs::write(dir.path().join("drafts/1-1.txt"), "написанное").unwrap();
        std::fs::write(dir.path().join("drafts/.1-2.txt.1.bolttext"), "напис").unwrap();
        for damaged in [Some("{ \"windows\": ["), Some(""), Some("{ \"windows\": 5 }"), None] {
            match damaged {
                Some(text) => std::fs::write(dir.path().join("session.json"), text).unwrap(),
                None => std::fs::remove_file(dir.path().join("session.json")).unwrap(),
            }
            let session = Session::load(dir.path());
            let drafts: Vec<_> = session.windows.iter().flat_map(|w| &w.files).map(|f| f.draft.as_deref()).collect();
            assert_eq!(drafts, [Some("1-1.txt")], "{damaged:?}");
        }
    }

    #[test]
    fn a_draft_the_session_does_not_speak_of_yet_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("drafts")).unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(60);
        std::fs::write(dir.path().join("drafts/1-1.txt"), "давно не нужен").unwrap();
        let file = std::fs::File::options().write(true).open(dir.path().join("drafts/1-1.txt")).unwrap();
        file.set_modified(old).unwrap();
        assert!(Session::default().save(dir.path()));
        assert!(Session::load(dir.path()).windows.is_empty(), "what the session has outlived is not wanted");
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.path().join("drafts/1-2.txt"), "последнее").unwrap();
        assert_eq!(Session::load(dir.path()).drafts(), HashSet::from(["1-2.txt"]));
    }

    #[test]
    fn one_odd_entry_does_not_cost_the_whole_session() {
        let dir = tempfile::tempdir().unwrap();
        let text = r#"{ "recent": ["C:/x.txt", 7], "windows": [{ "folders": ["C:/a"], "place": "left",
            "files": [{ "path": "C:/a/b.md", "caret": "end" }, { "path": "C:/a/c.md", "caret": 3 }] }] }"#;
        std::fs::write(dir.path().join("session.json"), text).unwrap();
        let session = Session::load(dir.path());
        assert_eq!((session.recent.len(), session.windows[0].folders.len()), (1, 1));
        assert_eq!(session.windows[0].files.len(), 1);
        assert!(dir.path().join("session.damaged.json").exists(), "what was not understood is kept");
    }

    /// Such names come out of old archives.
    #[test]
    fn a_name_that_is_no_text_is_kept_too() {
        #[cfg(windows)]
        let name: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x41, 0xD800, 0x2E, 0x6D]);
        #[cfg(unix)]
        let name: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0x41, 0xFF, 0x2E, 0x6D]);
        let path = std::env::temp_dir().join(name);
        let dir = tempfile::tempdir().unwrap();
        let file = OpenFile { path: Some(path.clone()), ..OpenFile::default() };
        let window = WindowState { files: vec![file], ..WindowState::default() };
        let session = Session { recent: vec![path.clone()], windows: vec![window], ..Session::default() };
        assert!(session.save(dir.path()));
        if cfg!(unix) {
            assert_eq!(Session::load(dir.path()).recent, [path]);
        }
    }

    #[cfg(windows)]
    #[gpui_kit::test]
    fn settings_nobody_can_read_yet_are_not_written_over(cx: &mut gpui_kit::TestAppContext) {
        use std::os::windows::fs::OpenOptionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{ "text_size": 21 }"#).unwrap();
        let held = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        let settings = Settings::load(dir.path());
        assert!(settings.unread && settings.text_size == 17.0);
        cx.update(|cx| {
            crate::theme::init(cx);
            cx.set_global(settings);
            adjust(cx, |s| s.wrap = false);
            keep(cx);
        });
        drop(held);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{ "text_size": 21 }"#);
        cx.update(|cx| {
            follow_file(cx);
            assert_eq!((cx.global::<Settings>().text_size, cx.global::<Settings>().unread), (21.0, false));
        });
    }

    #[test]
    fn the_session_of_the_first_bolttext_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{ "folder": "C:/a", "files": [{ "path": "C:/a/b.md", "caret": 5 }], "active": 0, "recent": ["C:/x.txt"],
            "window": [[1.0, 2.0, 900.0, 700.0], false] }"#;
        std::fs::write(dir.path().join("session.json"), old).unwrap();
        let session = Session::load(dir.path());
        assert_eq!((session.recent.len(), session.windows.len(), session.windows[0].files[0].caret), (1, 1, 5));
        assert_eq!(session.windows[0].folders, [PathBuf::from("C:/a")]);
        assert!(session.save(dir.path()));
        assert_eq!(Session::load(dir.path()).windows[0].place, session.windows[0].place);
    }
}

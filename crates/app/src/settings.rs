//! What the person has chosen, and what was open last time. Two small JSON files.

use std::{
    collections::HashSet,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{App, Global, Task};
use letterpin_core::file::Stamp;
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

/// The strip of icons at the left edge while the side panel is closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Rail {
    /// It comes when the pointer goes to the edge.
    #[default]
    Edge,
    Always,
    Hidden,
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
            #[serde(skip)]
            folder: PathBuf,
            /// The file as it was when it was read or written last.
            #[serde(skip)]
            stamp: Option<Stamp>,
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { $($name: $value,)* folder: PathBuf::new(), stamp: None }
            }
        }
    };
}

settings! {
    // ---- the window
    /// "ru", "en" or nothing: as the system.
    language: Option<String> = None;
    /// The program stays awake when its window is closed, so that the next file opens at once.
    stay_ready: bool = true;
    startup: Startup = Startup::Last;
    startup_folder: String = String::new();
    files_in_new_window: bool = false;
    folders_in_new_window: bool = false;
    /// Files are opened for reading only.
    open_for_reading: bool = false;
    rail: Rail = Rail::Edge;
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
    sort_by: SortBy = SortBy::Name;
    sort_descending: bool = false;
    /// Files the side panel does not show, as in `.gitignore`.
    excluded: Vec<String> = Vec::new();

    // ---- the look
    appearance: Appearance = Appearance::System;
    light_theme: String = "Paper".into();
    dark_theme: String = "Ink".into();
    interface_zoom: f32 = 1.0;
    hide_scrollbar: bool = false;
    smooth_scrolling: bool = true;
    /// The caret slides to its next place.
    caret_glide: bool = true;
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
        let mut this: Self = read_kindly(&file);
        (this.folder, this.stamp) = (folder.to_path_buf(), stamp);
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

/// What was open when the program was closed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Files and folders, the latest first.
    pub recent: Vec<PathBuf>,
    /// The one used last stands last.
    pub windows: Vec<WindowState>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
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
        Self::read(folder).unwrap_or_else(|| {
            // Nothing tells any more what lay where. The texts themselves are still there.
            let window = WindowState { files: all_drafts(folder), ..WindowState::default() };
            Self { windows: vec![window].into_iter().filter(WindowState::is_worth_it).collect(), ..Self::default() }
        })
    }

    /// Nothing: there is no session, or it cannot be read.
    fn read(folder: &Path) -> Option<Self> {
        let value = read::<serde_json::Value>(&folder.join("session.json"))?;
        if value.get("windows").is_some() {
            return serde_json::from_value(value).ok();
        }
        // Letterpin 0.1 had one window.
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
        Some(Self { recent: first.recent, windows: vec![window] })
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

/// Every draft there is, the oldest first, as pages without a name.
fn all_drafts(folder: &Path) -> Vec<OpenFile> {
    let entries = std::fs::read_dir(folder.join("drafts")).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let (name, meta) = (entry.file_name().to_string_lossy().into_owned(), entry.metadata().ok()?);
            // One that begins with a dot was not written to its end.
            (meta.is_file() && meta.len() > 0 && !name.starts_with('.')).then(|| (meta.modified().ok(), name))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| OpenFile { draft: Some(name), ..OpenFile::default() }).collect()
}

/// The bytes of a file of ours. Another program, one that looks for viruses for instance, may hold it for a moment:
/// that is no reason to believe there is nothing in it.
pub fn read_patiently(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(file) {
            Err(error) if error.kind() != ErrorKind::NotFound && tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            done => return done,
        }
    }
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
    let written = letterpin_core::file::write_whole(file, &text);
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
    fn drafts_outlive_a_damaged_session() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("drafts")).unwrap();
        std::fs::write(dir.path().join("drafts/1-1.txt"), "написанное").unwrap();
        std::fs::write(dir.path().join("drafts/.1-2.txt.1.letterpin"), "напис").unwrap();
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
    fn the_session_of_the_first_letterpin_is_read() {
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

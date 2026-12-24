//! What the person has chosen, and what was open last time. Two small JSON files.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{App, Global, Task};
use serde::{Deserialize, Serialize};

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
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { $($name: $value,)* folder: PathBuf::new() }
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
        let mut this: Self = read(&folder.join("settings.json")).unwrap_or_default();
        this.folder = folder.to_path_buf();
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
        write(&settings.file(), settings);
    }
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
    pub charset: Option<String>,
    /// The file begins with a byte order mark.
    pub bom: bool,
    pub ending: Option<String>,
    pub language: Option<String>,
    pub caret: usize,
    pub line: usize,
    pub reading: bool,
    pub preview: bool,
}

impl Session {
    pub fn load(folder: &Path) -> Self {
        let Some(value) = read::<serde_json::Value>(&folder.join("session.json")) else { return Self::default() };
        if value.get("windows").is_some() {
            return serde_json::from_value(value).unwrap_or_default();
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
        let first: First = serde_json::from_value(value).unwrap_or_default();
        let window = WindowState {
            folders: first.folder.into_iter().collect(),
            files: first.files,
            active: first.active,
            place: first.window,
        };
        Self { recent: first.recent, windows: vec![window] }
    }

    pub fn save(&self, folder: &Path) {
        write(&folder.join("session.json"), self);
    }
}

fn read<T: for<'a> Deserialize<'a>>(file: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

fn write<T: Serialize>(file: &Path, value: &T) {
    let Ok(text) = serde_json::to_vec_pretty(value) else { return };
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Err(error) = letterpin_core::file::write_whole(file, &text) {
        eprintln!("Could not write {}: {error}", file.display());
    }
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
        session.save(dir.path());
        assert_eq!(Session::load(dir.path()).windows[0].place, session.windows[0].place);
    }
}

//! The window: tabs, what is beside them and the commands that belong to no single text.
//!
//! - `title`, `rail`, `tabs`, `status`, `strip`: the frame around the text
//! - `sidebar`, `toc`: the panel with files and finding, the contents of the text
//! - `menu`, `ask`: menus, questions, the palette
//! - `files`, `reading`, `keeping`, `export`: opening, saving, what is written down for the next time

mod ask;
mod dropping;
mod export;
mod files;
mod find_bar;
pub mod gallery;
mod guide;
mod keeping;
mod links;
mod menu;
mod rail;
pub mod reading;
mod sidebar;
mod status;
mod strip;
mod tabs;
mod tidy;
mod title;
mod toc;
mod welcome;

use std::{
    collections::HashMap,
    hash::{Hash as _, Hasher as _},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use bolttext_core::{
    Charset, LineEnding, file,
    file::{Opened, SaveError, Stamp},
    html,
    kinds::FileKind,
    links as addresses,
    search::Query,
};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, ExternalPaths, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render, ScrollEvent,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, actions,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenuExt as _, PopupMenu},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

pub use self::menu::{CARD, bind};
use self::{
    ask::{Act, Answer},
    find_bar::FindBar,
    gallery::Gallery,
    sidebar::Sidebar,
    strip::Strip,
    toc::Contents,
};
use crate::{
    card::{self, Sign, Tone},
    desk,
    editor::{Editor, EditorEvent},
    hex::HexView,
    i18n::{self, quoted, t},
    light::{Light, Spot},
    motion, page_icon,
    palette::{Choice, Mode, Palette, PaletteEvent, What},
    picture::{self, PictureView},
    settings::{self, Appearance, OpenFile, Rail, SectionLine, Settings, WindowState},
    theme::{self, look, u},
    ui::name_of,
};

actions!(
    bolttext,
    [
        New,
        NewWindow,
        Open,
        OpenFolder,
        AddFolder,
        CloseFolder,
        FindFile,
        SearchRecent,
        ClearRecent,
        Save,
        SaveAs,
        SaveAll,
        ToggleAutoSave,
        Reload,
        MoveFile,
        RenameFile,
        RevealFile,
        RevealInSidebar,
        CopyPath,
        Import,
        ExportHtml,
        ExportPdf,
        ExportOther,
        Print,
        Preferences,
        CloseTab,
        CloseOtherTabs,
        CloseWindow,
        Quit,
        Find,
        FindNext,
        FindPrevious,
        Replace,
        ShowSearch,
        MinimizeWindow,
        ToggleOnTop,
        LargerInterface,
        SmallerInterface,
        NormalInterface,
        FullScreen,
        FollowSystem,
        PickTheme,
        ToggleAppearance,
        ShowCommands,
        ToggleReading,
        ToggleLive,
        ToggleTypewriter,
        ToggleFocusMode,
        ToggleSidebar,
        ShowFiles,
        ToggleTabBar,
        ToggleToc,
        ToggleIcons,
        ToggleHandles,
        ReloadImages,
        ToggleWrap,
        ToggleNumbers,
        Larger,
        Smaller,
        NormalSize,
        Wider,
        Narrower,
        FoldOutline,
        UnfoldOutline,
        ToggleDirection,
        ToggleSpelling,
        NextTab,
        PreviousTab,
        ReopenTab,
        Tab1,
        Tab2,
        Tab3,
        Tab4,
        Tab5,
        Tab6,
        Tab7,
        Tab8,
        Tab9,
        Tab10,
        GoToLine,
        GoToHeading,
        ShowLinksHere,
        PickLanguage,
        TurnIntoMarkdown,
        LayOutJson,
        JsonInOneLine,
        PickCharset,
        EndingCrlf,
        EndingLf,
        PickLastLine,
        PickTextFont,
        PickCodeFont,
        ShowGuide,
        ShowMarkdownHelp,
        ShowKeys,
        OpenSettingsFile,
        ShowNews,
        CheckForUpdates,
        ReportProblem,
        About,
        ShowMenu,
        KeepTab,
        CloseSavedTabs,
        CloseAllTabs,
        TabToNewWindow,
        Dismiss
    ]
);

pub enum Page {
    Text(Entity<Editor>),
    Bytes(Entity<HexView>),
    Picture(Entity<PictureView>),
}

pub struct Tab {
    id: usize,
    page: Page,
    _events: Option<Subscription>,
    /// The name of its draft and the version of the text that lies there.
    draft: Option<(String, u64)>,
    /// Only looked at: the next file chosen in the panel takes its place.
    preview: bool,
    /// Our own words about BoltText: nothing to keep.
    guide: Option<SharedString>,
    strip: Option<Strip>,
    /// Saves by itself after a while.
    saving: Option<Task<()>>,
    /// Its file went from the disk while the text was as it stood there: the version of the text then.
    lost: Option<u64>,
    /// When it came into the row, if somebody sees that.
    born: Option<Instant>,
}

impl Tab {
    fn path(&self, cx: &App) -> Option<PathBuf> {
        match &self.page {
            Page::Text(editor) => editor.read(cx).file.path.clone(),
            Page::Bytes(view) => Some(view.read(cx).path.clone()),
            Page::Picture(view) => view.read(cx).path().cloned(),
        }
    }

    fn title(&self, cx: &App) -> SharedString {
        if let Some(title) = &self.guide {
            return title.clone();
        }
        if let Some(path) = self.path(cx) {
            return name_of(&path);
        }
        let Page::Text(editor) = &self.page else { return SharedString::default() };
        // A page without a file is called by its first words.
        let editor = editor.read(cx);
        let first = editor.rope().slice(..editor.rope().floor_char_boundary(editor.rope().len().min(600))).to_string();
        let words = first.lines().map(|line| if editor.is_markdown() { words_of(line) } else { line.trim().into() });
        match words.into_iter().find(|words| words.chars().any(char::is_alphanumeric)) {
            Some(words) => words.chars().take(32).collect::<String>().trim_end().to_string().into(),
            None => t("Untitled", "Без названия").into(),
        }
    }

    fn is_changed(&self, cx: &App) -> bool {
        self.guide.is_none() && matches!(&self.page, Page::Text(editor) if editor.read(cx).is_changed())
    }

    fn is_reading(&self, cx: &App) -> bool {
        matches!(&self.page, Page::Text(editor) if editor.read(cx).reading)
    }

    fn focus(&self, cx: &App) -> FocusHandle {
        match &self.page {
            Page::Text(editor) => editor.read(cx).focus.clone(),
            Page::Bytes(view) => view.read(cx).focus.clone(),
            Page::Picture(view) => view.read(cx).focus.clone(),
        }
    }
}

/// What to open and where to go in it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Request {
    pub path: PathBuf,
    /// Counted from zero; the column in bytes.
    pub place: Option<(usize, usize)>,
    pub charset: Option<Charset>,
    /// As text, whatever is in it.
    pub as_text: bool,
    /// Only to look at, see `Tab::preview`.
    pub preview: bool,
    /// If there is no such file, it is a new one.
    pub create: bool,
    /// Shown while the keys stay in the side panel.
    pub aside: bool,
}

impl Request {
    pub fn new(path: PathBuf) -> Self {
        Self { path, ..Self::default() }
    }
}

pub struct Workspace {
    window: AnyWindowHandle,
    focus: FocusHandle,
    tabs: Vec<Tab>,
    active: usize,
    /// The tab that is being carried along the row, and where the tabs stand.
    held: Option<tabs::Held>,
    places: motion::Places,
    /// A tab and where it stood in the window, for the moment in which the row is drawn anew.
    stood: Option<(usize, f32)>,
    line: Option<motion::Line>,
    /// The menu of a tab is open: its hint would lie over it.
    tab_menu: bool,
    next_id: usize,
    closed: Vec<PathBuf>,
    pub sidebar: Entity<Sidebar>,
    coming: rail::Coming,
    contents: Entity<Contents>,
    find: Option<Entity<FindBar>>,
    /// What was looked for last.
    last_find: Option<Query>,
    palette: Option<(Entity<Palette>, Subscription)>,
    menu: Option<Entity<PopupMenu>>,
    /// It was open when its button was pressed.
    menu_pressed: bool,
    /// A picture of the text that is looked at alone.
    viewer: Option<(Entity<PictureView>, Subscription)>,
    gallery: Option<(Entity<Gallery>, Subscription)>,
    /// The themes on their way out.
    going: Option<Entity<Gallery>>,
    /// What the session says about this window.
    state: WindowState,
    /// What was open last time and is not read yet, by its place among the tabs.
    pending: Vec<(usize, OpenFile)>,
    opening: Option<SharedString>,
    keeping: Option<Task<()>>,
    /// Its texts were let go: what the session says about it is true, not what is here.
    asleep: bool,
    /// It has not heard yet what is to be opened in it.
    is_new: bool,
    /// Since when somebody looks at it. What it has opened by itself then stands in its place at once.
    since: Instant,
    /// Drafts can't be written, and the person has been told.
    without_drafts: bool,
    /// The person has said that what cannot be kept may be lost.
    may_lose: bool,
    /// Texts on their way to the disk, and how each is to be saved once more after that.
    writing: HashMap<EntityId, Option<files::Saving>>,
    /// The answers to what was asked last.
    #[cfg(test)]
    question: Rc<Vec<Answer>>,
    /// Files and folders that are getting another name just now.
    moving: Vec<PathBuf>,
    /// Stamps a question was already asked about.
    asked: HashMap<PathBuf, Option<Stamp>>,
    on_top: bool,
    /// What the system was told last that this window is called.
    called: std::cell::RefCell<String>,
    /// What the counter in the title counts, and the card under it.
    counts: title::Counts,
    /// What becomes of the files that are carried over the page just now.
    dropping: Option<SharedString>,
    /// The light of an update, while it lasts.
    light: Option<Entity<Light>>,
    /// Where the button of an update is, if there is one.
    offer_at: Rc<std::cell::Cell<Option<Spot>>>,
    /// The pointer is on it.
    on_offer: bool,
    _watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(state: WindowState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let folders = state.folders.iter().filter(|f| f.is_dir()).cloned().collect();
        let sidebar = cx.new(|cx| Sidebar::new(folders, window, cx));
        let contents = cx.new(|_| Contents::default());
        let mut subscriptions = vec![
            cx.subscribe_in(&sidebar, window, |this, _, event, window, cx| this.sidebar_said(event, window, cx)),
            cx.observe_window_appearance(window, |_, _, cx| theme::apply(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    desk::used(window.window_handle(), cx);
                    settings::follow_file(cx);
                    this.look_at_disk(window, cx);
                    this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
                    if let Some(editor) = this.editor() {
                        editor.update(cx, |editor, cx| editor.come_back(cx));
                    }
                } else {
                    this.keep_soon(cx);
                }
                cx.notify();
            }),
        ];
        subscriptions.push(Self::hear_keys(window, cx));
        subscriptions.push(cx.observe_window_bounds(window, |this, window, cx| {
            let bounds = window.window_bounds();
            let maximized = matches!(bounds, gpui_kit::WindowBounds::Maximized(_));
            let at = bounds.get_bounds();
            let numbers = [at.origin.x, at.origin.y, at.size.width, at.size.height].map(f32::from);
            this.state.place = Some((numbers, maximized));
            cx.notify();
        }));
        let watch = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let going = this.update_in(cx, |this, window, cx| {
                    if window.is_window_active() {
                        this.look_at_disk(window, cx);
                        this.sidebar.update(cx, |sidebar, cx| sidebar.look_again(cx));
                        if let Some(editor) = this.editor() {
                            editor.update(cx, |editor, cx| editor.look_at_links(cx));
                        }
                    }
                });
                if going.is_err() {
                    return;
                }
            }
        });
        Self {
            window: window.window_handle(),
            focus: cx.focus_handle(),
            tabs: Vec::new(),
            active: 0,
            held: None,
            places: Default::default(),
            stood: None,
            tab_menu: false,
            line: None,
            next_id: 1,
            closed: Vec::new(),
            sidebar,
            coming: rail::Coming::default(),
            menu_pressed: false,
            contents,
            find: None,
            last_find: None,
            palette: None,
            menu: None,
            viewer: None,
            gallery: None,
            going: None,
            state,
            pending: Vec::new(),
            opening: None,
            keeping: None,
            asleep: false,
            is_new: true,
            since: Instant::now(),
            without_drafts: false,
            may_lose: false,
            writing: HashMap::new(),
            moving: Vec::new(),
            #[cfg(test)]
            question: Rc::default(),
            asked: HashMap::new(),
            on_top: false,
            called: Default::default(),
            counts: title::Counts::default(),
            dropping: None,
            light: None,
            offer_at: Default::default(),
            on_offer: false,
            _watch: watch,
            _subscriptions: subscriptions,
        }
    }

    /// Lets a light shine over the whole window.
    pub fn shine(&mut self, light: Light, cx: &mut Context<Self>) {
        self.light = Some(cx.new(|_| light));
        cx.notify();
    }

    /// The button of an update glows up. This is over when it has begun.
    pub fn glow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Task<()> {
        if self.light(cx).is_some() || cx.reduce_motion() {
            return gpui_kit::Task::ready(());
        }
        let button = self.offer_at.get();
        // The next program gets a picture of the window without the light. It is not waited for longer than a hand notices.
        const LONGEST: Duration = Duration::from_millis(80);
        #[cfg(windows)]
        let look = {
            let hwnd = crate::win::handle(window);
            move || crate::win::pixels(hwnd)
        };
        #[cfg(unix)]
        let look = {
            let frame = crate::light::Frame::next(window);
            #[cfg(target_os = "macos")]
            let hwnd = crate::win::handle(window);
            #[cfg(target_os = "macos")]
            let (number, wide) =
                (crate::win::stand::number(hwnd), crate::frame::room(window).width * window.scale_factor());
            #[cfg(target_os = "macos")]
            let buttons = crate::win::stand::buttons(hwnd, f32::from(wide).round() as u32);
            window.refresh();
            move || {
                let own = frame.wait(LONGEST)?;
                #[cfg(target_os = "macos")]
                let own = desk::leave::with_buttons(own, number, buttons);
                Some(own)
            }
        };
        cx.spawn(async move |this, cx| {
            let own = desk::leave::in_time(LONGEST, cx, look).await.flatten();
            let _ = this.update(cx, |this, cx| this.shine(Light::glows(button, own), cx));
        })
    }

    /// Where the button of an update is.
    pub fn offer_place(&self) -> Option<Spot> {
        self.offer_at.get()
    }

    pub fn light(&self, cx: &App) -> Option<Entity<Light>> {
        self.light.clone().filter(|light| !light.read(cx).is_over())
    }

    pub fn burst(&mut self, cx: &mut Context<Self>) {
        if let Some(light) = &self.light {
            light.update(cx, |light, cx| light.burst(cx));
        }
    }

    #[cfg(target_os = "macos")]
    pub fn covers_anew(&mut self, old: &crate::light::Picture, cx: &mut Context<Self>) {
        if let Some(light) = &self.light {
            light.update(cx, |light, cx| light.covers_anew(old, cx));
        }
    }

    /// Nothing comes of it.
    pub fn ebb(&mut self, cx: &mut Context<Self>) {
        if let Some(light) = &self.light {
            light.update(cx, |light, cx| light.ebb(cx));
        }
    }

    /// It has been open for a moment, and what changes in it now is seen.
    fn is_in_use(&self) -> bool {
        self.since.elapsed() > Duration::from_millis(700)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_path(&self, cx: &App) -> Option<PathBuf> {
        self.active_tab()?.path(cx)
    }

    pub fn editor(&self) -> Option<&Entity<Editor>> {
        match &self.active_tab()?.page {
            Page::Text(editor) => Some(editor),
            _ => None,
        }
    }

    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    /// There is a text to be seen, and it is not here yet: a file that is being opened, or the one in front of the last time.
    pub fn waits_for_text(&self) -> bool {
        self.opening.is_some() || self.tabs.is_empty() && !self.pending.is_empty()
    }

    /// Only the beginning of the file in front is here so far.
    pub fn is_filling(&self, cx: &App) -> bool {
        self.editor().is_some_and(|editor| editor.read(cx).is_filling())
    }

    /// Says something in the corner.
    pub fn say(&self, tone: Tone, text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        card::say(tone, text, window, cx);
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        // A file may come from outside while a question is asked. The keys belong to the question.
        if window.has_active_dialog(cx) || self.palette.is_some() {
            return;
        }
        let focus = self.active_tab().map_or(self.focus.clone(), |tab| tab.focus(cx));
        window.focus(&focus, cx);
    }

    fn editor_said(
        &mut self,
        editor: &Entity<Editor>,
        event: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ours = self.editor() == Some(editor);
        match event {
            EditorEvent::Edited | EditorEvent::Moved => {
                let edited = matches!(event, EditorEvent::Edited);
                if edited
                    && let Some(at) = self.tabs.iter().position(|t| matches!(&t.page, Page::Text(e) if e == editor))
                {
                    if editor.read(cx).is_changed() {
                        // Somebody writes in it: from now on these are his words, and nothing of them is to be lost.
                        (self.tabs[at].preview, self.tabs[at].guide) = (false, None);
                    }
                    self.save_later(at, window, cx);
                    self.keep_soon(cx);
                }
                if ours {
                    self.contents.update(cx, |_, cx| cx.notify());
                    self.set_title(window, cx);
                    self.tell_sidebar(cx);
                }
                cx.notify();
            }
            EditorEvent::Say(text) => self.say(Tone::Note, text.clone(), window, cx),
            EditorEvent::OpenLink(address) => self.open_link(address.clone(), window, cx),
            EditorEvent::Look(source) if ours => self.look_at(source.clone(), window, cx),
            EditorEvent::Look(_) => {}
        }
    }

    /// Shows a picture over the text.
    fn look_at(&mut self, source: picture::Source, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| PictureView::new(source, true, cx));
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
        let closed = cx.subscribe_in(&view, window, |this, _, _: &picture::Closed, window, cx| {
            this.viewer = None;
            this.focus_page(window, cx);
            cx.notify();
        });
        self.viewer = Some((view, closed));
        cx.notify();
    }

    /// Follows a link of a text. Whoever wrote the text may be a stranger: a link never starts a program. Pages and
    /// letters go to the browser, a file is opened here and shown, whatever it is.
    fn open_link(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        if is_for_browser(&address) {
            return cx.open_url(&address);
        }
        let note = addresses::call(&address).map(|(name, heading)| (name, heading.map(html::anchor)));
        let (file, heading) = note.clone().unwrap_or_else(|| {
            address.split_once('#').map_or((address.as_str(), None), |(f, h)| (f, Some(html::plain(h))))
        });
        if file.is_empty() {
            let line = editor
                .read(cx)
                .doc()
                .and_then(|doc| addresses::place(doc, editor.read(cx).rope(), &heading.unwrap_or_default()));
            if let Some(line) = line {
                editor.update(cx, |editor, cx| editor.go_to(line, 0, cx));
            }
            return;
        }
        if note.is_some() {
            return self.go_to_note(file, heading, window, cx);
        }
        let nowhere = format!("{}: {file}", t("There is no such file", "Такого файла нет"));
        let Some(path) = editor.read(cx).local(file).filter(|path| !is_device(path)) else {
            return self.say(Tone::Failed, nowhere, window, cx);
        };
        let here = editor.read(cx).file.path.as_deref().and_then(computer_of);
        match computer_of(&path).filter(|there| here.as_ref() != Some(there)) {
            None => self.go_to_file(path, heading, nowhere, true, window, cx),
            Some(there) => {
                // Windows would tell that computer who is asking, just to see whether the file is there.
                let name = quoted(&there);
                let title = format!("{} {name}?", t("Open a file from the computer", "Открыть файл с компьютера"));
                let body = format!(
                    "{}\n{}",
                    path.display(),
                    t(
                        "The link leads into the network, and Windows will introduce you there. Open it if you trust this document.",
                        "Ссылка ведёт в сеть, и Windows назовёт там ваше имя. Открывайте, если доверяете этому документу.",
                    )
                );
                let act: Act = Rc::new(move |this, window, cx| {
                    this.go_to_file(path.clone(), heading.clone(), nowhere.clone(), false, window, cx);
                });
                self.ask(Sign::Careful, title, body, vec![Answer::costly(t("Open", "Открыть"), act)], window, cx);
            }
        }
    }
}

/// The words of a line of Markdown without its marks: what one would read aloud.
fn words_of(line: &str) -> String {
    let mut rest = line.trim_start().trim_start_matches(['#', '>', ' ']);
    // The sign of an item, and the box of a task.
    if let Some(after) = rest.strip_prefix(['-', '*', '+']).filter(|after| after.starts_with(' ')) {
        rest = after.trim_start();
    }
    for sign in ["[ ] ", "[x] ", "[X] "] {
        rest = rest.strip_prefix(sign).unwrap_or(rest);
    }
    let mut words = String::with_capacity(rest.len());
    let mut signs = rest.chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            // The words of a link stay, its address goes.
            ']' if signs.peek() == Some(&'(') => {
                let mut depth = 0;
                for inside in signs.by_ref() {
                    depth += (inside == '(') as i32 - (inside == ')') as i32;
                    if depth == 0 {
                        break;
                    }
                }
            }
            '|' => words.push(' '),
            '*' | '`' | '[' | ']' | '~' | '=' => {}
            '!' if signs.peek() == Some(&'[') => {}
            _ => words.push(sign),
        }
    }
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an address goes to the program of the person that opens addresses. Only these kinds do: others may start
/// something.
fn is_for_browser(address: &str) -> bool {
    let kind = |kind: &str| address.get(..kind.len()).is_some_and(|start| start.eq_ignore_ascii_case(kind));
    kind("https://") || kind("http://") || kind("mailto:")
}

/// `\\.\` leads to disks, ports and pipes, not to files.
fn is_device(path: &Path) -> bool {
    path.to_string_lossy().replace('/', "\\").starts_with(r"\\.\")
}

/// The computer in the network a path leads to: `server` of `\\server\folder\file`. Only Windows has such paths.
fn computer_of(path: &Path) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let path = path.to_string_lossy().replace('/', "\\");
    let rest = match path.strip_prefix(r"\\?\") {
        // Only a long way to write a path with the letter of a disk.
        Some(long) if long.as_bytes().get(1) == Some(&b':') => return None,
        Some(long) => long.strip_prefix(r"UNC\").unwrap_or(long),
        None => path.strip_prefix(r"\\")?,
    };
    rest.split('\\').next().filter(|name| !name.is_empty()).map(str::to_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    async fn links_go_where_they_lead(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        desk.new_page("# A\n\nтекст\n\n# A\n");
        desk.settle();
        desk.with(|this, window, cx| this.open_link("#a-1".into(), window, cx));
        desk.settle();
        assert_eq!(desk.text(), "# A\n\nтекст\n\n|# A\n");
        // Nobody asks another computer for anything before the person has said so.
        #[cfg(windows)]
        {
            desk.with(|this, window, cx| this.open_link("//no.invalid/share/a.md".into(), window, cx));
            desk.settle();
            assert!(desk.with(|_, window, cx| window.has_active_dialog(cx)));
            desk.press("escape");
            assert_eq!(desk.with(|this, _, _| this.tabs.len()), 1);
        }
    }

    #[gpui_kit::test]
    async fn the_panel_makes_room_for_the_themes(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        // A large interface makes the same window a narrow one.
        let shown = |desk: &mut crate::tests::Desk, zoom: f32| {
            desk.with(|this, window, cx| {
                settings::change(cx, |s| (s.sidebar, s.interface_zoom) = (true, zoom));
                this.has_sidebar(window, cx)
            })
        };
        assert!(shown(&mut desk, 1.0) && shown(&mut desk, 2.0));
        desk.with(|this, window, cx| this.open_gallery(window, cx));
        assert!(shown(&mut desk, 1.0) && !shown(&mut desk, 2.0));
        desk.with(|this, window, cx| this.close_gallery(window, cx));
        assert!(shown(&mut desk, 2.0), "it is only out of the way");
    }

    #[gpui_kit::test]
    async fn what_is_beside_the_text_takes_its_part_of_the_window(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        desk.new_page("# A\n\n# B\n");
        desk.settle();
        desk.with(|this, window, cx| {
            let width = f32::from(crate::frame::room(window).width);
            let of = |panel, themes, contents| this.divide(panel, themes, contents, window, cx);
            let (alone, panel, themes) = (of(false, false, true), of(true, false, true), of(false, true, true));
            assert_eq!((alone.left, alone.right), (0.0, width));
            assert_eq!((panel.left, panel.right), (Settings::default().sidebar_width, width));
            assert_eq!((themes.left, themes.right), (0.0, width - gallery::size(width).1));
            assert!(panel.text > alone.text && themes.text <= alone.text);
            // At the first moment all of it is where it was, and in the end where it belongs.
            let slide = Slide::default().add(alone, panel, 1.0);
            assert_eq!((panel.left + slide.left, panel.text + slide.text), (alone.left, alone.text));
            assert_eq!(slide.right, 0.0, "what stands at the other side stays there");
            assert_eq!(Slide::default().add(alone, panel, 0.0).text, 0.0);
        });
    }

    #[gpui_kit::test]
    async fn a_shortcut_closes_the_menu_that_is_open(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut desk = crate::tests::open(dir.path(), &[], cx).await;
        desk.new_page("текст");
        desk.with(|this, window, cx| this.open_menu(window, cx));
        desk.settle();
        assert!(desk.with(|this, _, _| this.menu.is_some()));
        desk.press("ctrl-f");
        desk.settle();
        assert!(desk.with(|this, _, _| this.menu.is_none() && this.find.is_some()));
    }

    #[test]
    fn a_page_is_called_by_its_words() {
        for (line, words) in [
            ("# Заголовок", "Заголовок"),
            ("- [ ] купить *хлеб*", "купить хлеб"),
            ("[сайт](https://example.com/a_(b)) и ещё", "сайт и ещё"),
            ("| Имя | Возраст |", "Имя Возраст"),
            ("|  |  |", ""),
            ("![Холмы](a.svg)", "Холмы"),
            ("2 * 2 = 4", "2 2 4"),
            ("snake_case остаётся", "snake_case остаётся"),
            ("> **Важно:** `код`", "Важно: код"),
        ] {
            assert_eq!(words_of(line), words, "{line}");
        }
    }

    #[test]
    fn a_link_starts_no_program() {
        for good in ["https://a.b", "HTTP://a.b/c?d=e", "mailto:a@b.c"] {
            assert!(is_for_browser(good), "{good}");
        }
        for bad in ["file:///C:/a.exe", "javascript:alert(1)", "ms-msdt:/id", "C:/a.bat", "a.lnk", "https", "привет"]
        {
            assert!(!is_for_browser(bad), "{bad}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_path_tells_which_computer_it_leads_to() {
        let of = |path: &str| computer_of(Path::new(path));
        assert_eq!(of(r"\\Server\share\a.md").as_deref(), Some("server"));
        assert_eq!(of("//server/share/a.md").as_deref(), Some("server"));
        assert_eq!(of(r"\\?\UNC\server\share\a.md").as_deref(), Some("server"));
        assert_eq!((of(r"C:\a.md"), of(r"\\?\C:\a.md"), of("a/b.md"), of("/a/b.md")), (None, None, None, None));
        assert!(
            is_device(Path::new(r"\\.\COM1")) && is_device(Path::new("//./pipe/x")) && !is_device(Path::new(r"C:\.\a"))
        );
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.active_tab().map_or(self.focus.clone(), |tab| tab.focus(cx))
    }
}

impl Workspace {
    fn page(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.active_tab().map(|t| &t.page) {
            Some(Page::Text(editor)) => {
                let shown = editor.clone();
                div()
                    .id("text")
                    .size_full()
                    .child(editor.clone())
                    .context_menu(move |menu, window, cx| {
                        let menu = menu::note_open(menu, cx);
                        menu::editor_menu(menu, &shown, window, cx)
                    })
                    .into_any_element()
            }
            Some(Page::Bytes(view)) => view.clone().into_any_element(),
            Some(Page::Picture(view)) => view.clone().into_any_element(),
            // GPUI draws every new window once before it hears what is to be opened in it. Nobody sees that.
            None if self.is_new => div().into_any_element(),
            None if !self.pending.is_empty() || self.opening.is_some() => div().into_any_element(),
            None => self.welcome(cx).into_any_element(),
        }
    }
}

/// The height of the line with the title. The panel at the left begins under it.
const TITLE: f32 = 34.0;
/// The row of tabs.
const TABS: f32 = 31.0;
/// The line at the bottom.
const STATUS: f32 = 25.0;
/// The strip with the large icons.
const RAIL: f32 = 42.0;
/// How much of the window the strip takes beside the open panel.
fn strip_beside(settings: &Settings) -> f32 {
    if settings.rail == Rail::Bottom { 0.0 } else { RAIL }
}

/// The text keeps so much when the themes come beside it.
const LEAST: f32 = 340.0;

/// What stands beside the text just now. The settings only say what is wanted: a narrow window has no room for all.
#[derive(Clone, Copy)]
struct Shown {
    sidebar: bool,
    contents: bool,
}

/// How the window is divided, in points of the screen.
#[derive(Clone, Copy)]
struct Division {
    /// Where the sheet with the text begins and where it ends. The panel is at its left, the themes are at its right.
    left: f32,
    right: f32,
    /// The contents stand in it, too.
    contents: bool,
    /// What is left for the page itself.
    room: f32,
    /// Where the column of text begins, from the left edge of the window.
    text: f32,
}

/// How far things are drawn from where they belong, while something beside them comes or goes.
#[derive(Clone, Copy, Default)]
struct Slide {
    /// What stands at the left edge of the sheet, and at the right.
    left: f32,
    right: f32,
    text: f32,
}

impl Slide {
    /// `was`: how the window is divided without what is coming, or with what is going; `part`: how much of that is left.
    fn add(self, was: Division, now: Division, part: f32) -> Self {
        Self {
            left: self.left + (was.left - now.left) * part,
            right: self.right + (was.right - now.right) * part,
            text: self.text + (was.text - now.text) * part,
        }
    }
}

impl Workspace {
    /// The panel makes room for the themes: they are to be judged by the text.
    fn has_sidebar(&self, window: &Window, cx: &App) -> bool {
        let settings = cx.global::<Settings>();
        let width = f32::from(crate::frame::room(window).width) / settings.interface_zoom;
        let left = width - strip_beside(settings) - settings.sidebar_width - gallery::size(width).1;
        settings.sidebar && (self.gallery.is_none() || left >= LEAST)
    }

    /// How the window is divided with the panel, the themes and the contents, or without them.
    fn divide(&self, panel: bool, themes: bool, contents: bool, window: &Window, cx: &App) -> Division {
        let settings = cx.global::<Settings>();
        let zoom = settings.interface_zoom;
        let width = f32::from(crate::frame::room(window).width);
        // The strip of icons stands beside the panel, and by itself only for those who want it there.
        let strip = if panel || settings.rail == Rail::Always { strip_beside(settings) * zoom } else { 0.0 };
        let left = strip + if panel { settings.sidebar_width * zoom } else { 0.0 };
        // The themes stand beside the text too: it is what they are judged by. Where they would leave too little of it they
        // lie over it.
        let beside = width - if themes { gallery::size(width / zoom).1 * zoom } else { 0.0 };
        let right = if beside - left >= LEAST * zoom { beside } else { width };
        // The contents give way before the text has to.
        let column = settings.toc_width * zoom;
        let contents = contents && self.contents.read(cx).has_any(cx) && right - left - column > 480.0;
        let room = right - left - if contents { column } else { 0.0 };
        let page = left + if contents && !settings.toc_right { column } else { 0.0 };
        let text = match self.active_tab().map(|tab| &tab.page) {
            Some(Page::Text(editor)) if editor.read(cx).is_live() => {
                crate::editor::place::column(room, settings.text_width * zoom).0
            }
            // Code begins at the edge.
            Some(Page::Text(_)) => 0.0,
            // Everything else stands in the middle.
            _ => room / 2.0,
        };
        Division { left, right, contents, room, text: page + text }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let settings = cx.global::<Settings>().clone();
        let zoom = settings.interface_zoom;
        let (open, themes, toc) = (self.has_sidebar(window, cx), self.gallery.is_some(), settings.toc);
        let now = self.divide(open, themes, toc, window, cx);
        // How much of each is there. The text is laid out once, for the room it is going to have, and what is on its way
        // only moves the finished picture of it.
        let panel = motion::panel("panel-there", open, window, cx);
        let gallery = motion::panel("themes-there", themes, window, cx);
        let column = motion::panel("contents-there", toc, window, cx);
        let rest = |there: bool, part: f32| if there { 1.0 - part } else { part };
        let slide = Slide::default()
            .add(self.divide(!open, themes, toc, window, cx), now, rest(open, panel))
            .add(self.divide(open, !themes, toc, window, cx), now, rest(themes, gallery))
            .add(self.divide(open, themes, !toc, window, cx), now, rest(toc, column));
        let is_moving = slide.text.abs() > 0.5;
        let find = motion::over("find", self.find.clone(), window, cx);
        if let Some(editor) = self.editor().cloned() {
            // Whoever looks at one paragraph only does not want to know what it belongs to.
            let heading = !settings.focus
                && match settings.section_line {
                    SectionLine::Alone => !now.contents,
                    SectionLine::Always => true,
                    SectionLine::Never => false,
                };
            // The text makes room for the field as it comes, and takes it back as it goes.
            let bar = find.as_ref().map_or(0.0, |find| (find.what.read(cx).height() * zoom * find.part).round());
            editor.update(cx, |editor, _| {
                editor.slide(if is_moving { slide.text.round() } else { 0.0 });
                editor.show_section(heading, now.room);
                editor.make_room_for_bar(bar);
            });
        }
        let beside = open || settings.rail == Rail::Always;
        let shown = Shown { sidebar: open, contents: now.contents };
        let contents = now.contents.then(|| {
            let shift = if settings.toc_right { slide.right } else { slide.left };
            let column = self.contents_column(cx).left(px(shift)).opacity(column);
            // On their way they lie over a text that is on its way, too.
            column.when(is_moving, |column| column.bg(look.paper)).into_any_element()
        });
        let (left, right) = if settings.toc_right { (None, contents) } else { (contents, None) };
        let root = div()
            .id("bolttext")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(look.paper)
            .text_color(look.ink)
            .track_focus(&self.focus)
            .key_context("BoltText");
        let is_text = self.editor().is_some();
        let dropping = self.drop_layer(window, cx);
        let page = self.page(cx);
        // What lies over the window, or is on its way out.
        let viewer = motion::over("viewer", self.viewer.as_ref().map(|viewer| viewer.0.clone()), window, cx);
        let palette = motion::over("palette", self.palette.as_ref().map(|palette| palette.0.clone()), window, cx);
        // The row of tabs makes the text begin further down. The text goes there; it does not jump.
        let row = motion::panel("tab-row-there", self.has_tab_row(cx), window, cx);
        let row = if self.is_in_use() { row } else { f32::from(self.has_tab_row(cx) as u8) };
        let lift = u(TABS).to_pixels(window.rem_size()) * if self.has_tab_row(cx) { row - 1.0 } else { row };
        let room = (now.right - now.left) / zoom;
        // The icons in the line at the bottom. When the panel comes they are under it, and the words go to the left.
        let at_the_bottom = settings.rail == Rail::Bottom;
        let icons = if at_the_bottom { rail::ACROSS * (1.0 - panel) } else { 0.0 };
        if let Some(find) = &self.find {
            find.update(cx, |find, _| find.set_room(now.room / zoom));
        }
        let sheet = div()
            .absolute()
            .top_0()
            .left(px(now.left))
            .w(px(now.right - now.left))
            .h_full()
            .flex()
            .flex_col()
            .pt(u(TITLE))
            .bg(look.paper)
            .children(self.tab_row(slide.left, room, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    // On its way under the row of tabs the text goes neither over that nor over the line at the bottom.
                    .when(lift != px(0.0) && !is_moving, |place| place.overflow_hidden())
                    .child(
                        div()
                            .size_full()
                            .relative()
                            .top(lift)
                            .flex()
                            .children(left)
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    // A text on its way may still stand where the panel is going to be.
                                    .when(!is_moving, |page| page.overflow_hidden())
                                    .on_drag_move(cx.listener(|this, event, _, cx| this.carried_over(event, cx)))
                                    .child(
                                        div()
                                            .relative()
                                            .size_full()
                                            .when(is_moving && !is_text, |page| page.left(px(slide.text)))
                                            .child(page),
                                    )
                                    .children(dropping)
                                    .children(find.map(|find| {
                                        // In a narrow window it takes what there is.
                                        let edge = u(if room < 480.0 { 10.0 } else { 20.0 });
                                        let place =
                                            div().absolute().top(u(10.0)).left(edge).right(edge).flex().justify_end();
                                        let bar = menu::floating(find.part, find.leaves, find.what);
                                        let bar = bar.shadow(look.shadow_of(find.part));
                                        place.child(div().w(u(430.0)).max_w_full().child(bar))
                                    })),
                            )
                            .children(right),
                    ),
            )
            .children(self.strip(cx))
            .child(self.status_bar(room, slide, icons, window, cx));
        // They are still seen while they go.
        if themes || gallery == 0.0 {
            self.going = None;
        }
        let shown_themes = self.gallery.as_ref().map(|(gallery, _)| gallery.clone()).or_else(|| self.going.clone());
        let gallery_width = gallery::size(f32::from(crate::frame::room(window).width) / zoom).1 * zoom;
        if self.light.as_ref().is_some_and(|light| light.read(cx).is_over()) {
            self.light = None;
        }
        let light = self.light.clone();
        menu::listen(root, cx)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if event.modifiers.secondary(cx) && this.editor().is_some() {
                    let up = f32::from(event.delta.pixel_delta(px(20.0)).y) > 0.0;
                    this.resize_text(if up { 1.0 } else { -1.0 }, cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.dropped(paths.paths(), window, cx)))
            .child(sheet)
            .children(self.side_of_window(panel, shown, &settings, cx))
            .when(open, |root| root.child(self.sidebar_edge(now.left, cx)))
            .when(!beside && settings.rail == Rail::Edge, |root| root.child(self.coming_rail(shown, window, cx)))
            .when(at_the_bottom, |root| root.child(self.icons_at_the_bottom(shown, cx)))
            .children(viewer.map(|viewer| {
                let over = div().absolute().top(u(TITLE)).left_0().right_0().bottom_0().opacity(viewer.part);
                let gone = viewer.leaves.then(|| div().absolute().inset_0().occlude());
                over.child(viewer.what).children(gone)
            }))
            .children(shown_themes.map(|themes_panel| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(-gallery_width * (1.0 - gallery)))
                    .child(themes_panel)
                    // Nothing can be chosen from what goes away.
                    .when(!themes, |going| going.child(div().absolute().inset_0().occlude()))
            }))
            .child(self.title_bar(window, cx))
            .children(self.open_menu_layer(window, cx))
            .children(palette.map(|palette| {
                div()
                    .absolute()
                    .inset_0()
                    // The window can be used again while it goes.
                    .when(!palette.leaves, |layer| layer.occlude())
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(u(72.0))
                    .px(u(16.0))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
                    )
                    .child(div().w(u(620.0)).max_w_full().child(
                        menu::floating(palette.part, palette.leaves, palette.what).shadow(look.shadow_of(palette.part)),
                    ))
            }))
            // Over all that, and over the menus too.
            .children(light.map(|light| gpui_kit::deferred(div().absolute().inset_0().child(light)).with_priority(9)))
    }
}

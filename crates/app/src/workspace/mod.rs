//! The window: tabs, what is beside them and the commands that belong to no single text.
//!
//! - `title`, `rail`, `tabs`, `status`, `strip`: the frame around the text
//! - `sidebar`, `toc`: the panel with files and finding, the contents of the text
//! - `menu`, `ask`: menus, questions, the palette
//! - `files`, `keeping`, `export`: opening, saving, what is written down for the next time

mod ask;
mod export;
mod files;
mod find_bar;
pub mod gallery;
mod guide;
mod keeping;
mod menu;
mod rail;
mod sidebar;
mod status;
mod strip;
mod tabs;
mod title;
mod toc;
mod welcome;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use bolttext_core::{
    Charset, LineEnding, file,
    file::{Opened, SaveError, Stamp},
    html,
    kinds::FileKind,
};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId,
    ExternalPaths, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    Render, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    actions,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenuExt as _, PopupMenu},
        notification::Notification,
    },
    div, ease_out_quint, img,
    prelude::FluentBuilder as _,
    px,
};

pub use self::menu::bind;
use self::{
    ask::{Act, Weight},
    find_bar::FindBar,
    gallery::Gallery,
    sidebar::Sidebar,
    strip::Strip,
    toc::Contents,
};
use crate::{
    desk,
    editor::{Editor, EditorEvent},
    hex::HexView,
    i18n::{self, quoted, t},
    palette::{Choice, Mode, Palette, PaletteEvent, What},
    picture::{self, PictureView},
    settings::{self, Appearance, OpenFile, Rail, Settings, WindowState},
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
        PickLanguage,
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
    guide: Option<&'static str>,
    strip: Option<Strip>,
    /// Saves by itself after a while.
    saving: Option<Task<()>>,
    /// Its file went from the disk while the text was as it stood there: the version of the text then.
    lost: Option<u64>,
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
        if let Some(title) = self.guide {
            return title.into();
        }
        if let Some(path) = self.path(cx) {
            return name_of(&path);
        }
        let Page::Text(editor) = &self.page else { return SharedString::default() };
        // A page without a file is called by its first line.
        let editor = editor.read(cx);
        let first = editor.rope().slice(..editor.rope().floor_char_boundary(editor.rope().len().min(400))).to_string();
        let line = first
            .lines()
            .map(|l| l.trim_matches(|c: char| c.is_whitespace() || "#*_>`-".contains(c)))
            .find(|l| !l.is_empty());
        line.map_or_else(|| t("Untitled", "Без названия").into(), |l| l.chars().take(32).collect::<String>().into())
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
    next_id: usize,
    closed: Vec<PathBuf>,
    pub sidebar: Entity<Sidebar>,
    sidebar_moved: usize,
    coming: rail::Coming,
    contents: Entity<Contents>,
    find: Option<Entity<FindBar>>,
    palette: Option<(Entity<Palette>, Subscription)>,
    menu: Option<Entity<PopupMenu>>,
    /// A picture of the text that is looked at alone.
    viewer: Option<(Entity<PictureView>, Subscription)>,
    gallery: Option<(Entity<Gallery>, Subscription)>,
    /// What the session says about this window.
    state: WindowState,
    /// What was open last time and is not read yet, by its place among the tabs.
    pending: Vec<(usize, OpenFile)>,
    opening: Option<SharedString>,
    keeping: Option<Task<()>>,
    /// Its texts were let go: what the session says about it is true, not what is here.
    asleep: bool,
    /// Drafts can't be written, and the person has been told.
    without_drafts: bool,
    /// The person has said that what cannot be kept may be lost.
    may_lose: bool,
    /// Texts on their way to the disk, and how each is to be saved once more after that.
    writing: HashMap<EntityId, Option<files::Saving>>,
    /// Stamps a question was already asked about.
    asked: HashMap<PathBuf, Option<Stamp>>,
    on_top: bool,
    /// What the counter in the title counts, and the card under it.
    counts: title::Counts,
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
                } else {
                    this.keep_soon(cx);
                }
                cx.notify();
            }),
        ];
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
            next_id: 1,
            closed: Vec::new(),
            sidebar,
            sidebar_moved: 0,
            coming: rail::Coming::default(),
            contents,
            find: None,
            palette: None,
            menu: None,
            viewer: None,
            gallery: None,
            state,
            pending: Vec::new(),
            opening: None,
            keeping: None,
            asleep: false,
            without_drafts: false,
            may_lose: false,
            writing: HashMap::new(),
            asked: HashMap::new(),
            on_top: false,
            counts: title::Counts::default(),
            _watch: watch,
            _subscriptions: subscriptions,
        }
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

    pub fn say(&self, text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::new().message(text), cx);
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
                    self.tabs[at].preview &= !self.tabs[at].is_changed(cx);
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
            EditorEvent::Say(text) => self.say(text.clone(), window, cx),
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
        let (file, heading) =
            address.split_once('#').map_or((address.as_str(), None), |(f, h)| (f, Some(h.to_string())));
        if file.is_empty() {
            let wanted = bolttext_core::html::plain(&heading.unwrap_or_default());
            let line = editor.read(cx).doc().and_then(|doc| {
                line_of(doc.headings.iter().map(|heading| (heading.title.as_str(), heading.line)), &wanted)
            });
            if let Some(line) = line {
                editor.update(cx, |editor, cx| editor.go_to(line, 0, cx));
            }
            return;
        }
        let nowhere = format!("{}: {file}", t("There is no such file", "Такого файла нет"));
        let Some(path) = editor.read(cx).local(file).filter(|path| !is_device(path)) else {
            return self.say(nowhere, window, cx);
        };
        let here = editor.read(cx).file.path.as_deref().and_then(computer_of);
        match computer_of(&path).filter(|there| here.as_ref() != Some(there)) {
            None => self.go_to_file(path, nowhere, window, cx),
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
                    this.go_to_file(path.clone(), nowhere.clone(), window, cx);
                });
                self.ask(title, body, vec![(t("Open", "Открыть"), Weight::Danger, act)], window, cx);
            }
        }
    }

    /// The disk is asked on another thread: it may be far away.
    fn go_to_file(&mut self, path: PathBuf, nowhere: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let asked = path.clone();
            let (there, folder) = cx.background_spawn(async move { (asked.exists(), asked.is_dir()) }).await;
            let _ = this.update_in(cx, |this, window, cx| match there {
                false => this.say(nowhere, window, cx),
                true if folder => cx.reveal_path(&path),
                true => this.open(vec![Request::new(path)], window, cx),
            });
        })
        .detach();
    }
}

/// The line of the heading a link names as GitHub does, and as an exported page does. The second of one name is `name-1`.
fn line_of<'a>(headings: impl IntoIterator<Item = (&'a str, usize)>, wanted: &str) -> Option<usize> {
    let wanted = wanted.to_lowercase();
    let mut seen: HashMap<String, usize> = HashMap::new();
    headings.into_iter().find_map(|(title, line)| {
        let name = html::anchor(title);
        let mut own = name.clone();
        while seen.contains_key(&own) {
            let again = seen.entry(name.clone()).or_default();
            *again += 1;
            own = format!("{name}-{again}");
        }
        seen.insert(own.clone(), 0);
        (own == wanted).then_some(line)
    })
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

    #[test]
    fn a_link_finds_the_heading_it_names() {
        let headings = [("A", 0), ("Два слова", 2), ("A", 4), ("A-1", 6), ("A", 8)];
        let line = |wanted: &str| line_of(headings, wanted);
        assert_eq!((line("a"), line("a-1"), line("a-1-1"), line("a-2")), (Some(0), Some(4), Some(6), Some(8)));
        assert_eq!((line("два-слова"), line("A"), line("a-3"), line("")), (Some(2), Some(0), None, None));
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
                    .context_menu(move |menu, window, cx| menu::editor_menu(menu, &shown, window, cx))
                    .into_any_element()
            }
            Some(Page::Bytes(view)) => view.clone().into_any_element(),
            Some(Page::Picture(view)) => view.clone().into_any_element(),
            None if !self.pending.is_empty() || self.opening.is_some() => div().into_any_element(),
            None => self.welcome(cx).into_any_element(),
        }
    }
}

/// The height of the line with the title. The panel at the left begins under it.
const TITLE: f32 = 34.0;
/// The line at the bottom.
const STATUS: f32 = 25.0;
/// The strip with the large icons.
const RAIL: f32 = 42.0;
/// The text keeps so much when the themes come beside it.
const LEAST: f32 = 340.0;

/// What stands beside the text just now. The settings only say what is wanted: a narrow window has no room for all.
#[derive(Clone, Copy)]
struct Shown {
    sidebar: bool,
    contents: bool,
}

impl Workspace {
    /// The panel makes room for the themes: they are to be judged by the text.
    fn has_sidebar(&self, window: &Window, cx: &App) -> bool {
        let settings = cx.global::<Settings>();
        let width = f32::from(crate::frame::room(window).width) / settings.interface_zoom;
        let left = width - RAIL - settings.sidebar_width - gallery::size(width).1;
        settings.sidebar && (self.gallery.is_none() || left >= LEAST)
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let settings = cx.global::<Settings>().clone();
        let zoom = settings.interface_zoom;
        let (open, width) = (self.has_sidebar(window, cx), settings.sidebar_width * zoom);
        // The strip of icons stands beside the panel, and by itself only for those who want it there.
        let beside = open || settings.rail == Rail::Always;
        let strip = if beside { RAIL * zoom } else { 0.0 };
        // The text is laid out once for the room it is going to have, and not for every step of the panel.
        let window_width = f32::from(crate::frame::room(window).width);
        // The themes stand beside the text too: it is what they are judged by.
        let gallery =
            self.gallery.as_ref().map(|(gallery, _)| (gallery.clone(), gallery::size(window_width / zoom).1 * zoom));
        let room = window_width - strip - if open { width } else { 0.0 };
        // Where they would leave too little of it they lie over it.
        let beside_themes = room - gallery.as_ref().map_or(0.0, |g| g.1);
        let room = if beside_themes >= LEAST * zoom { beside_themes } else { room };
        // The contents give way before the text has to.
        let contents = settings.toc && self.contents.read(cx).has_any(cx) && room - settings.toc_width * zoom > 480.0;
        let shown = Shown { sidebar: open, contents };
        let contents = contents.then(|| self.contents_column(cx).into_any_element());
        let (left, right) = if settings.toc_right { (None, contents) } else { (contents, None) };
        let root = div()
            .id("bolttext")
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .bg(look.paper)
            .text_color(look.ink)
            .track_focus(&self.focus)
            .key_context("BoltText");
        let page = self.page(cx);
        let sheet = div()
            .relative()
            .flex_none()
            .w(px(room))
            .h_full()
            .flex()
            .flex_col()
            .pt(u(TITLE))
            .bg(look.paper)
            .when(beside, |sheet| sheet.border_l_1().border_color(look.line))
            .children(self.tab_row(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children(left)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .drag_over::<ExternalPaths>(move |style, _, _, cx| style.bg(theme::look(cx).hover))
                            .child(page)
                            .children(
                                self.find.clone().map(|find| div().absolute().top(u(10.0)).right(u(20.0)).child(find)),
                            ),
                    )
                    .children(right),
            )
            .children(self.strip(cx))
            .child(self.status_bar(cx))
            .when(open, |sheet| sheet.child(self.sidebar_edge(cx)));
        menu::listen(root, cx)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if event.modifiers.secondary(cx) && this.editor().is_some() {
                    let up = f32::from(event.delta.pixel_delta(px(20.0)).y) > 0.0;
                    this.resize_text(if up { 1.0 } else { -1.0 }, cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.dropped(paths.paths(), window, cx)))
            .child(self.side_of_window(shown, &settings, cx))
            .child(sheet)
            .when(!beside && settings.rail == Rail::Edge, |root| root.child(self.coming_rail(shown, cx)))
            .children(
                self.viewer
                    .as_ref()
                    .map(|(view, _)| div().absolute().top(u(TITLE)).left_0().right_0().bottom_0().child(view.clone())),
            )
            .children(gallery.map(|(gallery, width)| {
                let motion = Animation::new(Duration::from_millis(170)).with_easing(ease_out_quint());
                div().absolute().top_0().bottom_0().child(gallery).with_animation(
                    "gallery-comes",
                    motion,
                    move |panel, part| panel.right(px(-width * (1.0 - part))),
                )
            }))
            .child(self.title_bar(window, cx))
            .children(self.open_menu_layer(cx))
            .children(self.palette.as_ref().map(|p| p.0.clone()).map(|palette| {
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(u(72.0))
                    .px(u(16.0))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
                    )
                    .child(menu::appear("palette", palette))
            }))
    }
}

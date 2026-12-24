//! The window: tabs, what is beside them and the commands that belong to no single text.

mod export;
mod files;
mod find_bar;
mod menu;
mod sidebar;
mod status;
mod title;
mod welcome;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use folio_core::{
    Charset, LineEnding, file,
    file::{Opened, SaveError, Stamp},
    html,
    kinds::FileKind,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Render, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task, Window, actions,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        menu::ContextMenuExt as _,
        notification::Notification,
    },
    div, img,
    prelude::FluentBuilder as _,
    px,
};

pub use self::menu::bind;
use self::{find_bar::FindBar, sidebar::Sidebar};
use crate::{
    editor::{Editor, EditorEvent, keys},
    hex::HexView,
    i18n::{self, t},
    palette::{Choice, Mode, Palette, PaletteEvent, What},
    settings::{self, OpenFile, Session, Settings},
    theme::{self, look, u},
    ui::name_of,
};

actions!(
    folio,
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
        About,
        Dismiss
    ]
);

pub enum Page {
    Text(Entity<Editor>),
    Bytes(Entity<HexView>),
    Picture(PathBuf, FocusHandle),
}

pub struct Tab {
    id: usize,
    page: Page,
    _events: Option<Subscription>,
    /// The name of its draft and the version of the text that lies there.
    draft: Option<(String, u64)>,
}

impl Tab {
    fn path(&self, cx: &App) -> Option<PathBuf> {
        match &self.page {
            Page::Text(editor) => editor.read(cx).file.path.clone(),
            Page::Bytes(view) => Some(view.read(cx).path.clone()),
            Page::Picture(path, _) => Some(path.clone()),
        }
    }

    fn title(&self, cx: &App) -> SharedString {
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
        matches!(&self.page, Page::Text(editor) if editor.read(cx).is_changed())
    }

    fn focus(&self, cx: &App) -> FocusHandle {
        match &self.page {
            Page::Text(editor) => editor.read(cx).focus.clone(),
            Page::Bytes(view) => view.read(cx).focus.clone(),
            Page::Picture(_, focus) => focus.clone(),
        }
    }
}

/// What to open and where to go in it.
#[derive(Clone, Default)]
pub struct Request {
    pub path: PathBuf,
    /// Counted from zero; the column in bytes.
    pub place: Option<(usize, usize)>,
    pub charset: Option<Charset>,
    /// As text, whatever is in it.
    pub as_text: bool,
}

impl Request {
    pub fn new(path: PathBuf) -> Self {
        Self { path, ..Self::default() }
    }
}

pub struct Workspace {
    focus: FocusHandle,
    tabs: Vec<Tab>,
    active: usize,
    next_id: usize,
    closed: Vec<PathBuf>,
    pub sidebar: Entity<Sidebar>,
    sidebar_moved: usize,
    find: Option<Entity<FindBar>>,
    palette: Option<(Entity<Palette>, Subscription)>,
    /// The look before themes were tried on.
    before_themes: Option<Settings>,
    session: Session,
    /// What was open last time and is not read yet, by its place among the tabs.
    pending: Vec<(usize, OpenFile)>,
    /// Where the settings, the session and the drafts are.
    folder: PathBuf,
    opening: Option<SharedString>,
    keeping: Option<Task<()>>,
    /// So many drafts have been written: each has a name of its own.
    drafts: usize,
    /// Stamps a question was already asked about.
    asked: HashMap<PathBuf, Stamp>,
    _watch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(folder: PathBuf, session: Session, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let root = session.folder.clone().filter(|f| f.is_dir());
        let sidebar = cx.new(|cx| Sidebar::new(root, window, cx));
        let mut subscriptions = vec![
            cx.subscribe_in(&sidebar, window, |this, _, event, window, cx| this.sidebar_said(event, window, cx)),
            cx.observe_window_appearance(window, |_, _, cx| theme::apply(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look_at_disk(window, cx);
                    this.sidebar.update(cx, |sidebar, cx| sidebar.refresh(cx));
                } else {
                    this.keep_soon(cx);
                }
            }),
        ];
        subscriptions.push(cx.observe_window_bounds(window, |this, window, cx| {
            let bounds = window.window_bounds();
            let maximized = matches!(bounds, gpui_kit::WindowBounds::Maximized(_));
            let at = bounds.get_bounds();
            let numbers = [at.origin.x, at.origin.y, at.size.width, at.size.height].map(f32::from);
            this.session.window = Some((numbers, maximized));
            cx.notify();
        }));
        let watch = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let going = this.update_in(cx, |this, window, cx| {
                    if window.is_window_active() {
                        this.look_at_disk(window, cx);
                    }
                });
                if going.is_err() {
                    return;
                }
            }
        });
        Self {
            focus: cx.focus_handle(),
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            closed: Vec::new(),
            sidebar,
            sidebar_moved: 0,
            find: None,
            palette: None,
            before_themes: None,
            session,
            pending: Vec::new(),
            folder,
            opening: None,
            keeping: None,
            drafts: 0,
            asked: HashMap::new(),
            _watch: watch,
            _subscriptions: subscriptions,
        }
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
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

    // ---- tabs ----------------------------------------------------------------------------------

    fn listen_to(&self, page: &Page, window: &mut Window, cx: &mut Context<Self>) -> Option<Subscription> {
        match page {
            Page::Text(editor) => Some(cx.subscribe_in(editor, window, Self::editor_said)),
            _ => None,
        }
    }

    fn add(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let events = self.listen_to(&page, window, cx);
        let tab = Tab { id: self.next_id, page, _events: events, draft: None };
        self.next_id += 1;
        // An untouched empty page gives its place to what is opened.
        let blank =
            matches!(self.active_tab().map(|t| &t.page), Some(Page::Text(editor)) if editor.read(cx).is_blank());
        if blank {
            self.tabs[self.active] = tab;
        } else {
            let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
            self.tabs.insert(at, tab);
            self.active = at;
        }
        self.show(self.active, window, cx);
        self.active
    }

    pub fn show(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = at.min(self.tabs.len().saturating_sub(1));
        self.focus_page(window, cx);
        self.tell_sidebar(cx);
        if let (Some(find), Some(editor)) = (&self.find, self.editor()) {
            let editor = editor.clone();
            find.update(cx, |find, cx| find.look_in(editor, cx));
        }
        self.set_title(window, cx);
        self.keep_soon(cx);
        cx.notify();
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.active_tab().map_or(self.focus.clone(), |tab| tab.focus(cx));
        window.focus(&focus, cx);
    }

    fn set_title(&self, window: &mut Window, cx: &App) {
        let title = self.active_tab().map_or_else(|| "Folio".into(), |tab| format!("{} — Folio", tab.title(cx)));
        window.set_window_title(&title);
    }

    fn tell_sidebar(&self, cx: &mut Context<Self>) {
        let (path, editor) = (self.active_tab().and_then(|t| t.path(cx)), self.editor().cloned());
        self.sidebar.update(cx, |sidebar, cx| sidebar.follow(path, editor, cx));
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
                if ours {
                    self.sidebar.update(cx, |_, cx| cx.notify());
                    self.set_title(window, cx);
                }
                if matches!(event, EditorEvent::Edited) {
                    self.keep_soon(cx);
                }
                cx.notify();
            }
            EditorEvent::Say(text) => self.say(text.clone(), window, cx),
            EditorEvent::OpenLink(address) => self.open_link(address.clone(), window, cx),
        }
    }

    fn open_link(&mut self, address: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        if address.starts_with("https://") || address.starts_with("http://") || address.starts_with("mailto:") {
            return cx.open_url(&address);
        }
        let (file, heading) =
            address.split_once('#').map_or((address.as_str(), None), |(f, h)| (f, Some(h.to_string())));
        if file.is_empty() {
            // A heading of this text, by its name as GitHub writes it.
            let wanted = heading.unwrap_or_default();
            let line = editor
                .read(cx)
                .doc()
                .and_then(|d| d.headings.iter().find(|h| anchor(&h.title) == wanted).map(|h| h.line));
            if let Some(line) = line {
                editor.update(cx, |editor, cx| editor.go_to(line, 0, cx));
            }
            return;
        }
        match editor.read(cx).local(file).filter(|p| p.exists()) {
            Some(path) if path.is_dir() => cx.reveal_path(&path),
            Some(path) => self.open(vec![Request::new(path)], window, cx),
            None => self.say(format!("{}: {file}", t("There is no such file", "Такого файла нет")), window, cx),
        }
    }

    pub fn new_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = Page::Text(cx.new(Editor::empty));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        let events = self.listen_to(&page, window, cx);
        self.tabs.insert(at, Tab { id: self.next_id, page, _events: events, draft: None });
        self.next_id += 1;
        self.show(at, window, cx);
    }

    fn close(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(at) else { return };
        let empty = matches!(&tab.page, Page::Text(editor) if editor.read(cx).is_blank());
        if !tab.is_changed(cx) || empty {
            return self.close_now(at, window, cx);
        }
        self.show(at, window, cx);
        let id = self.tabs[at].id;
        let title = format!("{} «{}»?", t("Save changes to", "Сохранить изменения в"), self.tabs[at].title(cx));
        let body =
            t("Without saving, what you have written here is lost.", "Если не сохранить, написанное здесь пропадёт.");
        self.ask(
            title,
            body,
            vec![
                (
                    t("Don’t save", "Не сохранять"),
                    Weight::Danger,
                    Rc::new(move |this, window, cx| this.close_id(id, window, cx)),
                ),
                (
                    t("Save", "Сохранить"),
                    Weight::Main,
                    Rc::new(move |this, window, cx| {
                        this.save(
                            false,
                            Some(Rc::new(move |this, window, cx| this.close_id(id, window, cx))),
                            window,
                            cx,
                        );
                    }),
                ),
            ],
            window,
            cx,
        );
    }

    fn close_id(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.tabs.iter().position(|t| t.id == id) {
            self.close_now(at, window, cx);
        }
    }

    fn close_now(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tabs.remove(at);
        if let Some(path) = tab.path(cx) {
            self.closed.retain(|p| *p != path);
            self.closed.push(path);
        }
        if at < self.active || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.tabs.is_empty() {
            self.find = None;
        }
        self.show(self.active, window, cx);
    }

    /// Asks a question. The last answer is the one Enter gives.
    fn ask(
        &mut self,
        title: String,
        body: impl Into<SharedString>,
        answers: Vec<(&'static str, Weight, Act)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, body): (SharedString, SharedString) = (title.into(), body.into());
        let this = cx.entity().downgrade();
        let answers = Rc::new(answers);
        window.open_dialog(cx, move |dialog, _, cx| {
            let look = look(cx).clone();
            // The main one stands first, as in Windows' own questions, and has the focus.
            let buttons = answers.iter().enumerate().rev().map(|(n, (label, weight, act))| {
                let (act, this) = (act.clone(), this.clone());
                let button = Button::new(("answer", n)).label(*label).on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let _ = this.update(cx, |this, cx| {
                        this.focus_page(window, cx);
                        act(this, window, cx);
                    });
                });
                match weight {
                    Weight::Main => button.primary(),
                    Weight::Danger => button.ghost().text_color(look.red),
                    Weight::Plain => button.ghost(),
                }
            });
            let buttons: Vec<Button> = buttons.collect();
            let (enter, back) = ((answers.last().map(|a| a.2.clone()), this.clone()), this.clone());
            dialog
                .title(div().text_size(u(16.0)).child(title.clone()))
                .w(px(440.0))
                .close_button(false)
                .child(div().text_color(look.soft).text_size(u(14.0)).line_height(u(21.0)).child(body.clone()))
                .on_ok(move |_, window, cx| {
                    let (act, this) = (enter.0.clone(), enter.1.clone());
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.focus_page(window, cx);
                            if let Some(act) = act {
                                act(this, window, cx);
                            }
                        });
                    });
                    true
                })
                .on_cancel(move |_, window, cx| {
                    let this = back.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.focus_page(window, cx));
                    });
                    true
                })
                .footer(
                    div().flex().w_full().justify_end().gap(u(8.0)).children(buttons).child(
                        Button::new("cancel")
                            .ghost()
                            .label(t("Cancel", "Отмена"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }

    // ---- the palette ---------------------------------------------------------------------------

    fn open_palette(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.as_ref().is_some_and(|(p, _)| p.read(cx).mode == mode) {
            return self.close_palette(true, window, cx);
        }
        if mode == Mode::Themes {
            self.before_themes = Some(cx.global::<Settings>().clone());
        }
        let choices = self.choices(mode, cx);
        self.set_palette(mode, choices, window, cx);
    }

    fn set_palette(&mut self, mode: Mode, choices: Vec<Choice>, window: &mut Window, cx: &mut Context<Self>) {
        let palette = cx.new(|cx| Palette::new(mode, choices, window, cx));
        let events = cx.subscribe_in(&palette, window, Self::palette_said);
        if mode == Mode::Files
            && let Some(root) = self.sidebar.read(cx).root()
        {
            // The files of a large folder are gathered while the field is open already.
            let (weak, open) = (palette.downgrade(), self.open_choices(cx));
            cx.spawn(async move |_, cx| {
                let folder = root.clone();
                let files = cx.background_spawn(async move { folio_core::search::files(&folder, 60_000) }).await;
                let _ = weak.update(cx, |palette, cx| {
                    let mut all = open;
                    let seen: std::collections::HashSet<PathBuf> = all
                        .iter()
                        .filter_map(|c| if let What::Open(p) = &c.what { Some(p.clone()) } else { None })
                        .collect();
                    all.extend(
                        files.into_iter().filter(|f| !seen.contains(f)).map(|f| menu::file_choice(&f, Some(&root))),
                    );
                    palette.set_choices(all, cx);
                });
            })
            .detach();
        }
        self.palette = Some((palette, events));
        cx.notify();
    }

    fn close_palette(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_none() {
            return;
        }
        if let Some(before) = self.before_themes.take().filter(|_| back) {
            cx.set_global(before);
            theme::apply(cx);
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    fn palette_said(&mut self, _: &Entity<Palette>, event: &PaletteEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PaletteEvent::Closed => self.close_palette(true, window, cx),
            PaletteEvent::Switch(mode) => {
                let choices = self.choices(*mode, cx);
                self.set_palette(*mode, choices, window, cx);
            }
            PaletteEvent::Seen(What::Theme(name, dark)) => {
                let mut settings = cx.global::<Settings>().clone();
                menu::put_theme(&mut settings, name, *dark);
                cx.set_global(settings);
                theme::apply(cx);
            }
            PaletteEvent::Seen(_) => {}
            PaletteEvent::Chosen(what) => {
                let what = what.clone();
                self.close_palette(false, window, cx);
                self.do_chosen(what, window, cx);
            }
        }
    }

    fn do_chosen(&mut self, what: What, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            What::Run(action) => window.defer(cx, move |window, cx| window.dispatch_action(action, cx)),
            What::Open(path) => self.open(vec![Request::new(path)], window, cx),
            What::Line(line) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.go_to(line, 0, cx));
                }
            }
            What::Theme(name, dark) => settings::change(cx, |s| menu::put_theme(s, name, dark)),
            What::Language(language) => {
                if let Some(editor) = self.editor() {
                    editor.clone().update(cx, |editor, cx| editor.set_language(language, cx));
                }
            }
            What::Charset(charset) => self.read_again(charset, window, cx),
            What::Font { code, name } => {
                settings::change(cx, |s| *(if code { &mut s.code_font } else { &mut s.text_font }) = name.to_string())
            }
        }
    }

    // ---- keeping everything --------------------------------------------------------------------

    /// Before long everything is written down, on another thread. While somebody types this happens again and
    /// again, so a power cut takes a few seconds of work at most.
    fn keep_soon(&mut self, cx: &mut Context<Self>) {
        if self.keeping.is_some() {
            return;
        }
        // Hundreds of megabytes are not written every other second.
        let length = |tab: &Tab| match &tab.page {
            Page::Text(editor) if editor.read(cx).is_changed() => editor.read(cx).rope().len(),
            _ => 0,
        };
        let wait = Duration::from_millis(2000 + self.tabs.iter().map(length).sum::<usize>() as u64 / 10_000);
        self.keeping = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok((drafts, unsaved)) = this.update(cx, |this, cx| (this.folder.join("drafts"), this.unsaved(cx)))
            else {
                return;
            };
            let written = cx.background_spawn(async move { write_drafts(&drafts, unsaved) }).await;
            let _ = this.update(cx, |this, cx| {
                this.keeping = None;
                this.note_down(written, cx);
                if !this.unsaved(cx).is_empty() {
                    this.keep_soon(cx);
                }
            });
        }));
    }

    /// The texts whose drafts are not what is on the screen.
    fn unsaved(&mut self, cx: &App) -> Vec<Unsaved> {
        let mut unsaved = Vec::new();
        for tab in &self.tabs {
            let Page::Text(editor) = &tab.page else { continue };
            let editor = editor.read(cx);
            let kept = tab.draft.as_ref().is_some_and(|draft| draft.1 == editor.version());
            if !kept && !editor.is_blank() && (editor.is_changed() || editor.file.path.is_none()) {
                // Always a new file: the last draft stays whole until this one is there.
                self.drafts += 1;
                let name = format!("{}-{}.txt", std::process::id(), self.drafts);
                unsaved.push(Unsaved { tab: tab.id, name, version: editor.version(), rope: editor.rope().clone() });
            }
        }
        unsaved
    }

    /// Writes down what is open, at once: the window can be closed at any moment without a question.
    pub fn keep(&mut self, cx: &mut Context<Self>) {
        self.keeping = None;
        let written = write_drafts(&self.folder.join("drafts"), self.unsaved(cx));
        self.note_down(written, cx);
    }

    fn note_down(&mut self, written: Vec<Unsaved>, cx: &mut Context<Self>) {
        for draft in written {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == draft.tab) {
                tab.draft = Some((draft.name, draft.version));
            }
        }
        let mut files = Vec::new();
        for (number, tab) in self.tabs.iter_mut().enumerate() {
            if number == self.active {
                self.session.active = files.len();
            }
            let (path, changed) = (tab.path(cx), tab.is_changed(cx));
            let Page::Text(editor) = &tab.page else {
                files.push(OpenFile { path, ..OpenFile::default() });
                continue;
            };
            let editor = editor.read(cx);
            if editor.is_blank() {
                continue;
            }
            if !changed && path.is_some() {
                tab.draft = None;
            }
            files.push(OpenFile {
                path,
                draft: tab.draft.as_ref().map(|d| d.0.clone()),
                charset: Some(editor.file.charset.name().into()),
                bom: editor.file.charset.bom,
                ending: Some(editor.file.ending.name().into()),
                language: Some(editor.language().name().into()),
                caret: editor.caret(),
                line: editor.top_line(),
            });
        }
        // What has not been read again yet is not forgotten either.
        files.extend(self.pending.iter().map(|(_, file)| file.clone()));
        self.session.active = self.session.active.min(files.len().saturating_sub(1));
        self.session.files = files;
        self.session.folder = self.sidebar.read(cx).root();
        self.session.save(&self.folder);
        // Drafts nobody needs any more.
        let used: Vec<&str> = self.session.files.iter().filter_map(|f| f.draft.as_deref()).collect();
        for entry in std::fs::read_dir(self.folder.join("drafts")).into_iter().flatten().flatten() {
            if !used.contains(&&*entry.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// As if the window had just been opened after `session`.
    #[cfg(test)]
    pub fn forget_everything(&mut self, session: Session, cx: &mut Context<Self>) {
        self.tabs.clear();
        self.active = 0;
        self.session = session;
        cx.notify();
    }

    /// Before the window is gone.
    pub fn finish(&mut self, cx: &mut Context<Self>) {
        self.keep(cx);
        settings::keep(cx);
    }
}

/// A text on its way into the folder of drafts.
struct Unsaved {
    tab: usize,
    name: String,
    version: u64,
    rope: ropey::Rope,
}

/// Gives back the ones that were written.
fn write_drafts(folder: &Path, mut unsaved: Vec<Unsaved>) -> Vec<Unsaved> {
    if !unsaved.is_empty() {
        let _ = std::fs::create_dir_all(folder);
        unsaved
            .retain(|draft| file::save(&folder.join(&draft.name), &draft.rope, Charset::UTF8, LineEnding::Lf).is_ok());
    }
    unsaved
}

/// How an answer looks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Weight {
    Main,
    Danger,
    Plain,
}

type Act = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// The name a heading has in an address.
fn anchor(title: &str) -> String {
    title
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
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
            Some(Page::Picture(path, focus)) => div()
                .size_full()
                .track_focus(focus)
                .flex()
                .items_center()
                .justify_center()
                .p(u(32.0))
                .child(
                    img(Arc::<Path>::from(path.as_path()))
                        .max_w_full()
                        .max_h_full()
                        .object_fit(gpui_kit::ObjectFit::ScaleDown),
                )
                .into_any_element(),
            None if !self.pending.is_empty() || self.opening.is_some() => div().into_any_element(),
            None => self.welcome(cx).into_any_element(),
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx).clone();
        let settings = cx.global::<Settings>();
        let (open, width) = (settings.sidebar, settings.sidebar_width * settings.interface_zoom);
        let root = div()
            .id("folio")
            .size_full()
            .flex()
            .flex_col()
            .bg(look.chrome)
            .text_color(look.ink)
            .track_focus(&self.focus)
            .key_context("Folio");
        let page = self.page(cx);
        let title = self.title_bar(window, cx);
        let status = self.status_bar(cx);
        let handle = self.sidebar_edge(cx);
        menu::listen(root, cx)
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if event.modifiers.control && this.editor().is_some() {
                    let up = f32::from(event.delta.pixel_delta(px(20.0)).y) > 0.0;
                    this.resize_text(if up { 1.0 } else { -1.0 }, cx);
                    cx.stop_propagation();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.dropped(paths.paths(), window, cx)))
            .child(title)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(sidebar::slide(open, width, self.sidebar_moved, self.sidebar.clone()))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(!open, |sheet| sheet.ml(u(8.0)))
                            .mr(u(8.0))
                            .bg(look.paper)
                            .border_1()
                            .border_color(look.line)
                            .rounded(u(10.0))
                            .overflow_hidden()
                            .drag_over::<ExternalPaths>(move |style, _, _, cx| {
                                style.border_color(theme::look(cx).accent)
                            })
                            .child(page)
                            .children(
                                self.find.clone().map(|find| div().absolute().top(u(10.0)).right(u(20.0)).child(find)),
                            )
                            .when(open, |sheet| sheet.child(handle)),
                    ),
            )
            .child(status)
            .when_some(self.palette.as_ref().map(|p| p.0.clone()), |root, palette| {
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt(u(72.0))
                        .px(u(16.0))
                        .on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(|this, _, window, cx| this.close_palette(true, window, cx)),
                        )
                        .child(menu::appear("palette", palette)),
                )
            })
    }
}

//! What the commands of the window do, and the menus: the large one, that of a text and that of a tab.

use bolttext_core::syntax::Language;
use gpui_kit::{
    Div, KeyBinding, Stateful,
    assets::IconName,
    component::{Icon, menu::PopupMenuItem, tooltip::Tooltip},
};

use super::*;
use crate::{
    commands::{self, Entry, Place},
    editor::spelling::suggestions,
    motion::Over,
    page_icon,
    settings::{Appearance, Rail},
    ui::{icon, place_of},
    win,
};

/// Opened by the browser of the person, and only when he asks for them. BoltText itself goes online for its own updates alone (`crate::update`).
const PROBLEMS: &str = "https://github.com/Piwqust/BoltText/issues/new/choose";

pub fn bind(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some("BoltText"))]);
    find_bar::bind(cx);
    sidebar::bind(cx);
    picture::bind(cx);
    crate::palette::bind(cx);
    super::gallery::bind(cx);
}

pub(super) fn listen(root: Stateful<Div>, cx: &mut Context<Workspace>) -> Stateful<Div> {
    macro_rules! on {
        ($root:expr; $($action:ident => |$this:ident, $window:ident, $cx:ident| $body:expr),* $(,)?) => {
            $root$(.on_action(cx.listener(
                |$this: &mut Workspace, _: &$action, $window: &mut Window, $cx: &mut Context<Workspace>| {
                    let _ = (&$this, &$window, &$cx);
                    $body
                },
            )))*
        };
    }
    let root = on!(root;
        New => |this, window, cx| this.new_page(window, cx),
        NewWindow => |this, window, cx| this.new_window(window, cx),
        Open => |this, window, cx| this.choose_files(window, cx),
        OpenFolder => |this, window, cx| this.choose_folder(false, window, cx),
        AddFolder => |this, window, cx| this.choose_folder(true, window, cx),
        CloseFolder => |this, window, cx| this.sidebar.update(cx, |sidebar, cx| sidebar.set_roots(Vec::new(), cx)),
        FindFile => |this, window, cx| this.open_palette(Mode::Files, window, cx),
        SearchRecent => |this, window, cx| this.open_palette(Mode::Recent, window, cx),
        ClearRecent => |this, window, cx| { desk::forget(None, cx); cx.notify() },
        Save => |this, window, cx| this.save(false, None, window, cx),
        SaveAs => |this, window, cx| this.save(true, None, window, cx),
        SaveAll => |this, window, cx| this.save_all(window, cx),
        ToggleAutoSave => |this, window, cx| settings::change(cx, |s| s.auto_save = !s.auto_save),
        Reload => |this, window, cx| this.reload(window, cx),
        MoveFile => |this, window, cx| this.move_file(window, cx),
        RenameFile => |this, window, cx| this.rename_file(window, cx),
        RevealFile => |this, window, cx| if let Some(path) = this.active_path(cx) { cx.reveal_path(&path) },
        RevealInSidebar => |this, window, cx| if let Some(path) = this.active_path(cx) {
            this.go_to_side(sidebar::Side::Files, window, cx);
            this.sidebar.update(cx, |sidebar, cx| sidebar.reveal(&path, cx));
        },
        CopyPath => |this, window, cx| if let Some(path) = this.active_path(cx) {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(path.display().to_string()));
        },
    );
    let root = on!(root;
        Import => |this, window, cx| this.import(window, cx),
        ExportHtml => |this, window, cx| this.export_html(window, cx),
        ExportPdf => |this, window, cx| this.export_pdf(window, cx),
        ExportOther => |this, window, cx| this.export_other(window, cx),
        Print => |this, window, cx| this.print(window, cx),
        Preferences => |this, window, cx| crate::preferences::open(crate::preferences::Page::General, window, cx),
        ShowKeys => |this, window, cx| crate::preferences::open(crate::preferences::Page::Keys, window, cx),
        CloseTab => |this, window, cx| this.close(this.active, window, cx),
        CloseOtherTabs => |this, window, cx| this.close_many(this.active_tab().map(|t| t.id), window, cx),
        CloseSavedTabs => |this, window, cx| this.close_many(None, window, cx),
        CloseAllTabs => |this, window, cx| this.close_all(window, cx),
        KeepTab => |this, window, cx| this.keep_tab(cx),
        TabToNewWindow => |this, window, cx| this.tab_to_new_window(window, cx),
        ShowMenu => |this, window, cx| this.open_menu(window, cx),
        CloseWindow => |this, window, cx| window.defer(cx, desk::close),
        // Not by way of the window: it could not be asked then what is to be written down.
        Quit => |this, window, cx| cx.defer(desk::quit),
        Find => |this, window, cx| this.open_find(false, window, cx),
        Replace => |this, window, cx| this.open_find(true, window, cx),
        FindNext => |this, window, cx| this.find_next(true, window, cx),
        FindPrevious => |this, window, cx| this.find_next(false, window, cx),
        ShowSearch => |this, window, cx| this.go_to_side(sidebar::Side::Search, window, cx),
        Dismiss => |this, window, cx| if this.leave_menus(window, cx) {
        } else if this.find.is_some() || this.is_marking_found(cx) {
            this.close_find(window, cx)
        } else if this.gallery.is_some() {
            this.close_gallery(window, cx)
        } else if std::mem::take(&mut this.counts.card) {
            cx.notify()
        } else {
            cx.propagate()
        },
    );
    let root = on!(root;
        MinimizeWindow => |this, window, cx| window.minimize_window(),
        ToggleOnTop => |this, window, cx| {
            this.on_top = !this.on_top;
            win::keep_on_top(win::handle(window), this.on_top);
        },
        LargerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = next_zoom(s.interface_zoom, true)),
        SmallerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = next_zoom(s.interface_zoom, false)),
        NormalInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = 1.0),
        FullScreen => |this, window, cx| window.toggle_fullscreen(),
        FollowSystem => |this, window, cx| {
            let now = if look(cx).dark { Appearance::Dark } else { Appearance::Light };
            settings::change(cx, |s| s.appearance = if s.appearance == Appearance::System { now } else { Appearance::System });
        },
        PickTheme => |this, window, cx| this.open_gallery(window, cx),
        ToggleAppearance => |this, window, cx| {
            let dark = look(cx).dark;
            settings::change(cx, |s| s.appearance = if dark { Appearance::Light } else { Appearance::Dark });
        },
        ShowCommands => |this, window, cx| this.open_palette(Mode::Commands, window, cx),
        ToggleReading => |this, window, cx| this.toggle_reading(cx),
        ToggleLive => |this, window, cx| this.toggle_live(cx),
        ToggleTypewriter => |this, window, cx| settings::change(cx, |s| s.typewriter = !s.typewriter),
        ToggleFocusMode => |this, window, cx| settings::change(cx, |s| s.focus = !s.focus),
        ToggleSidebar => |this, window, cx| { this.toggle_sidebar(cx); this.focus_page(window, cx) },
        ShowFiles => |this, window, cx| this.go_to_side(sidebar::Side::Files, window, cx),
        ToggleTabBar => |this, window, cx| settings::change(cx, |s| s.tab_bar = !s.tab_bar),
        ToggleToc => |this, window, cx| settings::change(cx, |s| s.toc = !s.toc),
        ToggleIcons => |this, window, cx| {
            // The strip may be on its way out just now.
            this.coming = Default::default();
            settings::change(cx, |s| s.rail = if s.rail == Rail::Hidden { Rail::Bottom } else { Rail::Hidden });
        },
        ToggleHandles => |this, window, cx| settings::change(cx, |s| s.selection_ends = !s.selection_ends),
        ReloadImages => |this, window, cx| this.reload_pictures(window, cx),
    );
    let root = on!(root;
        ToggleWrap => |this, window, cx| settings::change(cx, |s| s.wrap = !s.wrap),
        ToggleNumbers => |this, window, cx| settings::change(cx, |s| s.line_numbers = !s.line_numbers),
        Larger => |this, window, cx| this.resize_text(1.0, cx),
        Smaller => |this, window, cx| this.resize_text(-1.0, cx),
        NormalSize => |this, window, cx| settings::change(cx, |s| {
            let usual = Settings::default();
            (s.text_size, s.code_size, s.text_width) = (usual.text_size, usual.code_size, usual.text_width);
        }),
        Wider => |this, window, cx| settings::change(cx, |s| s.text_width = (s.text_width + 60.0).min(1800.0)),
        Narrower => |this, window, cx| settings::change(cx, |s| s.text_width = (s.text_width - 60.0).max(420.0)),
        FoldOutline => |this, window, cx| this.contents.update(cx, |contents, cx| contents.fold_all(true, cx)),
        UnfoldOutline => |this, window, cx| this.contents.update(cx, |contents, cx| contents.fold_all(false, cx)),
        ToggleDirection => |this, window, cx| settings::change(cx, |s| s.right_to_left = !s.right_to_left),
        ToggleSpelling => |this, window, cx| settings::change(cx, |s| s.spelling = !s.spelling),
        NextTab => |this, window, cx| if !this.tabs.is_empty() { this.show((this.active + 1) % this.tabs.len(), window, cx) },
        PreviousTab => |this, window, cx| if !this.tabs.is_empty() {
            this.show((this.active + this.tabs.len() - 1) % this.tabs.len(), window, cx)
        },
        ReopenTab => |this, window, cx| if let Some(path) = this.closed.pop() { this.open(vec![Request::new(path)], window, cx) },
        GoToLine => |this, window, cx| this.open_palette(Mode::Line, window, cx),
        GoToHeading => |this, window, cx| this.open_palette(Mode::Headings, window, cx),
        ShowLinksHere => |this, window, cx| if this.active_path(cx).is_some() { this.open_palette(Mode::Links, window, cx) },
        PickLanguage => |this, window, cx| this.open_palette(Mode::Languages, window, cx),
        TurnIntoMarkdown => |this, window, cx| if let Some(editor) = this.editor().cloned() {
            let markdown = Language::all().into_iter().find(|language| language.is_markdown());
            editor.update(cx, |editor, cx| markdown.into_iter().for_each(|markdown| editor.set_language(markdown, cx)));
        },
        LayOutJson => |this, window, cx| this.tidy_json(true, window, cx),
        JsonInOneLine => |this, window, cx| this.tidy_json(false, window, cx),
        PickCharset => |this, window, cx| this.open_palette(Mode::Charsets, window, cx),
        PickLastLine => |this, window, cx| this.open_palette(Mode::LastLine, window, cx),
        PickTextFont => |this, window, cx| this.pick_font(false, window, cx),
        PickCodeFont => |this, window, cx| this.pick_font(true, window, cx),
        EndingLf => |this, window, cx| this.set_ending(LineEnding::Lf, cx),
        EndingCrlf => |this, window, cx| this.set_ending(LineEnding::CrLf, cx),
    );
    macro_rules! tab_keys {
        ($($action:ident $number:literal),*) => { on!(root; $($action => |this, window, cx| if $number <= this.tabs.len() { this.show($number - 1, window, cx) }),*) };
    }
    let root = tab_keys!(Tab1 1, Tab2 2, Tab3 3, Tab4 4, Tab5 5, Tab6 6, Tab7 7, Tab8 8, Tab9 9, Tab10 10);
    on!(root;
        ShowGuide => |this, window, cx| this.open_guide(guide::Guide::BoltText, window, cx),
        ShowMarkdownHelp => |this, window, cx| this.open_guide(guide::Guide::Markdown, window, cx),
        OpenSettingsFile => |this, window, cx| {
            settings::change(cx, |_| ());
            settings::keep(cx);
            let file = cx.global::<Settings>().file();
            this.open(vec![Request::new(file)], window, cx);
        },
        ShowNews => |this, window, cx| this.show_news(window, cx),
        CheckForUpdates => |this, window, cx| crate::update::ask(cx),
        ReportProblem => |this, window, cx| cx.open_url(PROBLEMS),
        About => |this, window, cx| this.about(window, cx),
    )
}

/// The menu of the right button that is on the screen. The kit opens it, and nobody else would know of it.
#[derive(Default)]
struct OnScreen(Option<gpui_kit::WeakEntity<PopupMenu>>);

impl gpui_kit::Global for OnScreen {}

/// Remembers a menu of the right button until it closes.
pub(super) fn note_open(menu: PopupMenu, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let this = cx.weak_entity();
    cx.set_global(OnScreen(Some(this)));
    cx.subscribe_self(|_, _: &gpui_kit::DismissEvent, cx| cx.set_global(OnScreen(None))).detach();
    menu
}

/// A key that is meant for the program and not for the menu: letters, arrows and Enter walk through that.
fn is_for_the_program(key: &gpui_kit::Keystroke) -> bool {
    let function = key.key.len() > 1 && key.key.starts_with('f') && key.key[1..].parse::<u8>().is_ok();
    // Shift+F10 opens the menu itself.
    key.modifiers.control || key.modifiers.alt || key.modifiers.platform || function && !key.modifiers.shift
}

/// What there is to work with just now. One rule for the large menu, for that of the right button and for the list of
/// commands.
#[derive(Clone, Copy, Default)]
pub(super) struct Now {
    text: bool,
    markdown: bool,
    json: bool,
    /// The text may be changed.
    writing: bool,
    selected: bool,
    undo: bool,
    redo: bool,
    /// It is a file, whatever is in it.
    file: bool,
    tabs: usize,
    preview: bool,
    unsaved: bool,
    folder: bool,
    recent: bool,
    closed: bool,
}

impl Now {
    fn of(editor: &Editor) -> Self {
        Self {
            text: true,
            markdown: editor.is_markdown(),
            json: editor.language().name() == "JSON",
            writing: !editor.reading && !editor.file.readonly && !editor.is_filling(),
            selected: editor.has_selection(),
            undo: editor.can_undo(),
            redo: editor.can_redo(),
            file: editor.file.path.is_some(),
            ..Self::default()
        }
    }

    /// Whether it has anything to do with a text of this kind. What has not is left out of the menus.
    fn belongs(&self, command: &commands::Command) -> bool {
        match command.place {
            _ if !self.text => true,
            Place::Markdown => self.markdown,
            Place::Code => !self.markdown,
            _ => match command.id {
                "view.source" | "view.reload-images" | "go.heading" | "view.fold-outline" | "view.unfold-outline" => {
                    self.markdown
                }
                "text.json-apart" | "text.json-line" => self.json,
                "text.markdown" => !self.markdown,
                _ => true,
            },
        }
    }

    /// Why a command that belongs here can do nothing just now, in a few words.
    fn why(&self, command: &commands::Command) -> Option<&'static str> {
        Some(match command.id {
            "edit.undo" if self.text => t("Nothing to undo", "Отменять нечего"),
            "edit.redo" if self.text => t("Nothing to redo", "Повторять нечего"),
            "file.save-all" => t("Everything is saved", "Всё уже сохранено"),
            "file.close-folder" => t("No folder is open", "Папка не открыта"),
            "file.search-recent" | "file.clear-recent" => t("Nothing was opened yet", "Вы ещё ничего не открывали"),
            "tabs.reopen" => t("No tab was closed", "Закрытых вкладок нет"),
            "tabs.keep" => t("This tab stays anyway", "Эта вкладка и так останется"),
            "file.close-other-tabs" | "tabs.next" | "tabs.previous" => {
                t("There is one tab only", "Вкладка только одна")
            }
            "file.move"
            | "file.rename"
            | "file.reveal"
            | "file.reveal-in-sidebar"
            | "file.copy-path"
            | "file.reload"
            | "go.links"
                if self.tabs > 0 =>
            {
                t("Save the file first", "Сначала сохраните файл")
            }
            _ if !self.text => t("Open a text first", "Сначала откройте текст"),
            _ if !self.belongs(command) => t("Works in Markdown files", "Работает в файлах Markdown"),
            "edit.copy" | "edit.copy-rich" | "edit.copy-html" => t("Select some text first", "Сначала выделите текст"),
            "edit.cut" if self.writing => t("Select some text first", "Сначала выделите текст"),
            _ if !self.writing => t("This text is only for reading", "Этот текст открыт только для чтения"),
            _ => return None,
        })
    }

    /// Whether this command can do anything.
    pub(super) fn allows(&self, command: &commands::Command) -> bool {
        let here = match command.place {
            Place::Window => true,
            Place::Text => self.text,
            Place::Markdown => self.markdown,
            Place::Code => self.text && !self.markdown,
        };
        here && match command.id {
            "edit.undo" => self.undo,
            "edit.redo" => self.redo,
            "edit.cut" => self.writing && self.selected,
            "edit.copy" | "edit.copy-rich" | "edit.copy-html" => self.selected,
            "edit.select-all" | "edit.select-word" | "edit.select-line" | "edit.copy-table" => true,
            "view.fold" | "view.fold-all" | "view.unfold-all" => true,
            "edit.replace" => self.writing,
            // Everything else that is done in a text changes it.
            _ if command.place != Place::Window => self.writing,
            "file.save" | "file.save-as" | "file.print" => self.text,
            "file.export-html" | "file.export-pdf" | "file.export-pandoc" => self.text,
            "edit.find" | "edit.find-next" | "edit.find-previous" | "go.line" | "view.reading" => self.text,
            "text.language" | "text.encoding" | "text.crlf" | "text.lf" => self.text,
            "view.source" | "view.reload-images" | "go.heading" => self.markdown,
            "view.fold-outline" | "view.unfold-outline" => self.markdown,
            // A log is laid out in another tab, which can be done where one only reads too.
            "text.json-apart" | "text.json-line" => self.json,
            "text.markdown" => self.text && !self.markdown,
            "file.reload" => self.text && self.file,
            "file.move" | "file.rename" | "file.reveal" | "go.links" => self.file,
            "file.reveal-in-sidebar" | "file.copy-path" => self.file,
            "file.save-all" => self.unsaved,
            "file.close-folder" => self.folder,
            "file.search-recent" | "file.clear-recent" => self.recent,
            "file.close-tab" | "tabs.close-all" | "tabs.close-saved" | "tabs.to-window" => self.tabs > 0,
            "file.close-other-tabs" | "tabs.next" | "tabs.previous" => self.tabs > 1,
            "tabs.keep" => self.preview,
            "tabs.reopen" => self.closed,
            id => match id.strip_prefix("tabs.").and_then(|number| number.parse::<usize>().ok()) {
                Some(number) => number <= self.tabs,
                None => true,
            },
        }
    }
}

/// The picture at the beginning of a row.
#[derive(Clone)]
pub(super) enum Sign {
    None,
    Icon(IconName),
    /// The icon of this file.
    File(PathBuf),
}

/// How large it is, and how far the words are from it.
const SIGN: f32 = 15.0;
const BESIDE_SIGN: f32 = 9.0;

/// A row of a menu. The rows of the kit give way in a menu that is higher than the window, and their keys do not end on one
/// line.
pub(super) struct Row {
    label: SharedString,
    sign: Sign,
    key: SharedString,
    /// Whether it is switched on. Nothing: no row of this menu is, and no room is kept for the marks.
    on: Option<bool>,
    /// Nothing can be done with it now, and why.
    idle: bool,
    why: Option<&'static str>,
}

impl Row {
    pub(super) fn new(label: impl Into<SharedString>, sign: Sign) -> Self {
        Self { label: label.into(), sign, key: SharedString::default(), on: None, idle: false, why: None }
    }

    pub(super) fn key(self, key: SharedString) -> Self {
        Self { key, ..self }
    }

    pub(super) fn idle(self, idle: bool) -> Self {
        Self { idle, ..self }
    }

    /// What it does is still to be said.
    pub(super) fn item(self) -> PopupMenuItem {
        let Self { label, sign, key, on, idle, why } = self;
        let (marks, on) = (on.is_some(), on == Some(true));
        let spoken = match (on, why) {
            (true, _) => format!("{label}, {}", t("on", "включено")).into(),
            (_, Some(why)) => format!("{label}. {why}").into(),
            _ => label.clone(),
        };
        let row = PopupMenuItem::element(move |_, cx| {
            let look = look(cx);
            let ink = match (on, idle) {
                (true, false) => look.accent,
                (_, true) => look.soft.opacity(0.5),
                _ => look.soft,
            };
            let sign = match &sign {
                Sign::None => None,
                Sign::Icon(name) => Some(icon(*name, SIGN).text_color(ink).into_any_element()),
                Sign::File(path) => Some(page_icon::of_file(path, 16.0)),
            };
            let place = div().w(u(SIGN)).mr(u(BESIDE_SIGN)).flex_none().flex().justify_center().children(sign);
            div()
                .id("row")
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .child(place)
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .when(!key.is_empty(), |row| {
                    let ink = if idle { look.soft.opacity(0.5) } else { look.soft };
                    row.child(div().flex_none().pl(u(20.0)).text_size(u(12.0)).text_color(ink).child(key.clone()))
                })
                .when(marks, |row| {
                    let check = icon(IconName::Check, 14.0).text_color(ink);
                    row.child(div().w(u(14.0)).ml(u(12.0)).flex_none().when(on, |place| place.child(check)))
                })
                .when_some(why, |row, why| row.tooltip(move |window, cx| Tooltip::new(why).build(window, cx)))
        });
        row.accessibility_label(spoken).disabled(idle)
    }

    /// It does the same as a key. `focus`: where it is to be done.
    pub(super) fn does(self, action: Box<dyn gpui_kit::Action>, focus: FocusHandle) -> PopupMenuItem {
        self.item().on_click(move |_, window, cx| {
            window.focus(&focus, cx);
            window.dispatch_action(action.boxed_clone(), cx);
        })
    }
}

/// The row of a command.
fn command_row(
    command: &commands::Command,
    on: Option<bool>,
    now: Now,
    focus: &FocusHandle,
    cx: &App,
) -> PopupMenuItem {
    let idle = !now.allows(command);
    let why = if idle { now.why(command) } else { None };
    let row = Row::new(command.title(), Sign::Icon(command.icon)).key(commands::shown_key(command, cx));
    Row { on, idle, why, ..row }.does(command.action(), focus.clone())
}

/// A row that opens another menu. The kit draws it, and it has to look like ours.
fn more_row(name: IconName, tint: gpui_kit::Hsla, label: &'static str, inside: Entity<PopupMenu>) -> PopupMenuItem {
    // Four points stand between them already.
    let sign = Icon::empty().path(name.path()).size(u(SIGN)).mr(u(BESIDE_SIGN - 4.0)).text_color(tint);
    PopupMenuItem::submenu(label, inside).icon(sign)
}

/// How much of the last row is seen in a menu that goes on: more than half, or its letters would hide under the edge.
const LAST: f32 = 0.7;

/// How high a menu may be. One that does not fit ends in the middle of a row: so one sees that it goes on. `rows`: a
/// line between two rows is `false`. `rem`: the size of the letters all sizes of a menu are counted in.
fn height_of(rows: impl Iterator<Item = bool>, most: f32, rem: f32) -> f32 {
    let (mut y, mut cut) = (0.25 * rem, most);
    for is_row in rows {
        let height = if is_row { 1.625 * rem } else { 2.0 + 0.25 * rem };
        if is_row && y + height * LAST <= most {
            cut = y + height * LAST;
        }
        y += height + 0.125 * rem;
    }
    if y + 0.125 * rem <= most { most } else { cut }
}

/// What a menu has to know. It is gathered before the menu is built, while the window can still be asked.
struct Facts {
    /// Switches that are on, by the names of their commands.
    on: Vec<&'static str>,
    now: Now,
    recent: Vec<PathBuf>,
    /// Where the commands are to be done.
    focus: FocusHandle,
    view: gpui_kit::WeakEntity<Workspace>,
    /// The height there is for a menu.
    most: f32,
}

/// The menus that are all about Markdown. In another text they say how to come to it.
const OF_MARKDOWN: [&str; 2] = ["paragraph", "format"];

/// A line of a menu as it is for the text that is open.
#[derive(Clone, Copy)]
enum Line {
    Entry(&'static Entry),
    /// Turns the text into Markdown, so that the rest of this menu can be used.
    Markdown,
}

impl Facts {
    /// Whether nothing in this menu can be done.
    fn is_idle(&self, list: &[Entry]) -> bool {
        list.iter().all(|entry| match entry {
            Entry::Do(id) => commands::by_id(id).is_none_or(|command| !self.now.allows(command)),
            Entry::More(_, _, _, inside) => self.is_idle(inside),
            Entry::Line => true,
            Entry::Recent => self.recent.is_empty(),
        })
    }

    /// The lines of this menu that mean anything for the text that is open.
    fn lines(&self, group: Option<&str>, list: &'static [Entry]) -> Vec<Line> {
        let of_markdown = group.is_some_and(|group| OF_MARKDOWN.contains(&group));
        let belongs = |id: &str| commands::by_id(id).is_some_and(|c| c.is_here() && self.now.belongs(c));
        let is_here = |entry: &&Entry| match entry {
            Entry::Do(id) => of_markdown || belongs(id),
            Entry::More(_, _, _, inside) => {
                of_markdown || inside.iter().any(|entry| !matches!(entry, Entry::Do(id) if !belongs(id)))
            }
            _ => true,
        };
        let mut lines = Vec::new();
        if of_markdown && self.now.text && !self.now.markdown {
            lines.extend([Line::Markdown, Line::Entry(&Entry::Line)]);
        }
        for entry in list.iter().filter(is_here) {
            // Lines only between others.
            let after_line = matches!(lines.last(), None | Some(Line::Entry(Entry::Line)));
            if !(after_line && matches!(entry, Entry::Line)) {
                lines.push(Line::Entry(entry));
            }
        }
        if matches!(lines.last(), Some(Line::Entry(Entry::Line))) {
            lines.pop();
        }
        lines
    }

    /// `marks`: something in this menu is switched on.
    fn row(&self, command: &commands::Command, marks: bool, cx: &App) -> PopupMenuItem {
        let on = marks.then(|| self.on.contains(&command.id));
        command_row(command, on, self.now, &self.focus, cx)
    }

    /// The menu of a list of commands. `group`: its name, if it is one of the large ones.
    fn menu(
        self: &Rc<Self>,
        group: Option<&str>,
        list: &'static [Entry],
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<PopupMenu> {
        let facts = self.clone();
        let lines = self.lines(group, list);
        let rows = lines.iter().flat_map(|line| match line {
            Line::Entry(Entry::Recent) => vec![true; self.recent.len().max(1)],
            Line::Entry(entry) => vec![!matches!(entry, Entry::Line)],
            Line::Markdown => vec![true],
        });
        let high = height_of(rows, self.most, window.rem_size().into());
        PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = menu.min_w(window.rem_size() * 16.0).max_h(px(high)).scrollable(true);
            facts.fill(menu, lines, window, cx)
        })
    }

    fn fill(
        self: &Rc<Self>,
        menu: PopupMenu,
        lines: Vec<Line>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let marks = lines.iter().any(|line| matches!(line, Line::Entry(Entry::Do(id)) if self.on.contains(id)));
        let do_it = |menu: PopupMenu, id: &str, cx: &App| match commands::by_id(id) {
            Some(command) => menu.item(self.row(command, marks, cx)),
            None => menu,
        };
        lines.into_iter().fold(menu, |menu, line| match line {
            Line::Markdown => do_it(menu, "text.markdown", cx),
            Line::Entry(Entry::Line) => menu.separator(),
            Line::Entry(Entry::Do(id)) => do_it(menu, id, cx),
            Line::Entry(Entry::More(sign, english, russian, inside)) => {
                let (idle, soft) = (self.is_idle(inside), look(cx).soft);
                let tint = if idle { soft.opacity(0.5) } else { soft };
                let more = more_row(*sign, tint, t(english, russian), self.menu(None, inside, window, cx));
                menu.item(more.disabled(idle))
            }
            Line::Entry(Entry::Recent) if self.recent.is_empty() => {
                menu.item(Row::new(t("Nothing yet", "Пока ничего"), Sign::None).idle(true).item())
            }
            Line::Entry(Entry::Recent) => self.recent.iter().fold(menu, |menu, path| {
                let (view, open) = (self.view.clone(), path.clone());
                let title = format!("{}  —  {}", name_of(path), place_of(path));
                // Asking the disk what it is could take its time: a folder has no ending.
                let is_file = path.extension().is_some();
                let sign = if is_file { Sign::File(path.clone()) } else { Sign::Icon(IconName::Folder) };
                menu.item(Row::new(title, sign).item().on_click(move |_, window, cx| {
                    let request = Request::new(open.clone());
                    let _ = view.update(cx, |this, cx| this.open(vec![request], window, cx));
                }))
            }),
        })
    }
}

/// What the right button offers in a text.
pub(super) fn editor_menu(
    menu: PopupMenu,
    shown: &Entity<Editor>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let editor = shown.read(cx);
    let (now, focus, reading) = (Now::of(editor), editor.focus.clone(), editor.reading);
    let keys = focus.clone();
    let put = |menu: PopupMenu, id: &str, cx: &App| match commands::by_id(id) {
        Some(command) => menu.item(command_row(command, None, now, &keys, cx)),
        None => menu.separator(),
    };
    let mistake = editor.mistake_here().filter(|_| !reading);
    let most = crate::frame::room(window).height - px(40.0);
    let menu = menu.action_context(focus.clone()).max_h(most).scrollable(true);
    let menu = match mistake {
        Some((range, word)) => spelling_menu(menu, shown, range, word, cx),
        None => menu,
    };
    let first: &[&str] = if now.markdown {
        &["edit.cut", "edit.copy", "edit.paste", "edit.copy-rich", "edit.copy-html", "edit.paste-plain", ""]
    } else {
        &["edit.cut", "edit.copy", "edit.paste", ""]
    };
    let menu = first.iter().fold(menu, |menu, id| put(menu, id, cx));
    let menu = if reading {
        menu
    } else if now.markdown {
        let state = Rc::new(shown.read(cx).format_state());
        let tint = look(cx).soft;
        let mut make = |menu: PopupMenu, group: &'static str, list: &'static [&'static str]| {
            let (focus, state) = (focus.clone(), state.clone());
            let marks = list.iter().any(|id| state.is_on(id) == Some(true));
            let inside = PopupMenu::build(window, cx, |menu, _, cx| {
                list.iter().fold(menu, |menu, id| match commands::by_id(id) {
                    Some(command) => {
                        let on = marks.then(|| state.is_on(id) == Some(true));
                        menu.item(command_row(command, on, now, &focus, cx))
                    }
                    None => menu.separator(),
                })
            });
            menu.item(more_row(commands::group_icon(group), tint, commands::group_title(group), inside))
        };
        let menu = make(
            menu,
            "format",
            &[
                "format.strong",
                "format.emphasis",
                "format.underline",
                "format.strike",
                "format.highlight",
                "format.code",
                "format.math",
                "",
                "format.link",
                "format.image",
                "",
                "format.clear",
            ],
        );
        let menu = make(
            menu,
            "paragraph",
            &[
                "paragraph.heading-1",
                "paragraph.heading-2",
                "paragraph.heading-3",
                "paragraph.plain",
                "",
                "paragraph.bullet-list",
                "paragraph.ordered-list",
                "paragraph.task-list",
                "",
                "paragraph.quote",
                "paragraph.code",
                "paragraph.math",
                "paragraph.table",
                "paragraph.rule",
            ],
        );
        let menu = menu.separator();
        let above = Box::new(crate::editor::keys::ParagraphBefore);
        let label = t("New paragraph above", "Новый абзац выше");
        let row = Row::new(label, Sign::Icon(IconName::ArrowUpToLine)).idle(!now.writing);
        let menu = menu.item(row.does(above, focus.clone()));
        ["edit.create-paragraph", "edit.duplicate", "edit.delete-paragraph", ""]
            .iter()
            .fold(menu, |menu, id| put(menu, id, cx))
    } else {
        let menu = if now.json { put(put(menu, "text.json-apart", cx), "", cx) } else { menu };
        ["edit.comment", "edit.copy-line-down", "edit.delete-line", ""].iter().fold(menu, |menu, id| put(menu, id, cx))
    };
    ["edit.find", "edit.select-all"].iter().fold(menu, |menu, id| put(menu, id, cx))
}

/// Better words for a mistake, and what to do if it is none.
fn spelling_menu(
    menu: PopupMenu,
    editor: &Entity<Editor>,
    range: std::ops::Range<usize>,
    word: String,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let words = suggestions(&word, cx);
    let menu =
        if words.is_empty() {
            menu.item(Row::new(t("No suggestions", "Нет вариантов"), Sign::None).idle(true).item())
        } else {
            words.into_iter().fold(menu, |menu, better| {
                let (editor, range) = (editor.clone(), range.clone());
                let row = Row::new(better.clone(), Sign::Icon(IconName::SpellCheck));
                menu.item(row.item().on_click(move |_, _, cx| {
                    editor.update(cx, |editor, cx| editor.put_word(range.clone(), &better, cx))
                }))
            })
        };
    let accept = |label: &'static str, sign: IconName, for_good: bool| {
        let (editor, word) = (editor.clone(), word.clone());
        Row::new(label, Sign::Icon(sign))
            .item()
            .on_click(move |_, _, cx| editor.update(cx, |editor, cx| editor.accept_word(word.clone(), for_good, cx)))
    };
    menu.separator()
        .item(accept(t("Add to the dictionary", "Добавить в словарь"), IconName::BookMarked, true))
        .item(accept(t("Ignore word", "Пропускать это слово"), IconName::X, false))
        .separator()
}

/// What the right button offers on a tab, which is in front by then.
pub(super) fn tab_menu(menu: PopupMenu, now: Now, focus: FocusHandle, cx: &App) -> PopupMenu {
    let list = [
        "file.close-tab",
        "file.close-other-tabs",
        "tabs.close-saved",
        "tabs.close-all",
        "tabs.reopen",
        "",
        "tabs.keep",
        "tabs.to-window",
        "view.reading",
        "",
        "file.rename",
        "file.copy-path",
        "file.reveal",
        "file.reveal-in-sidebar",
    ];
    list.iter().fold(menu.action_context(focus.clone()), |menu, id| match commands::by_id(id) {
        Some(command) => menu.item(command_row(command, None, now, &focus, cx)),
        None => menu.separator(),
    })
}

/// The next size of the interface: whole tenths, so that 100 % is met on every way.
fn next_zoom(zoom: f32, up: bool) -> f32 {
    let tenths = zoom * 10.0;
    let next = if up { (tenths + 0.01).floor() + 1.0 } else { (tenths - 0.01).ceil() - 1.0 };
    (next / 10.0).clamp(0.75, 2.0)
}

/// The corners of a card over the window.
pub const CARD: f32 = 13.0;

/// What lies over the window comes down a little as it gets clear, and what leaves goes back only half as far. Nothing can be
/// pressed in it any more then.
pub(super) fn floating(part: f32, leaves: bool, content: impl IntoElement) -> Div {
    let way = if leaves { 3.0 } else { 7.0 };
    div()
        .relative()
        .min_w_0()
        .rounded(u(CARD))
        .opacity(part)
        .top(px(-way * (1.0 - part)))
        .child(content)
        .when(leaves, |gone| gone.child(div().absolute().inset_0().occlude()))
}

impl Workspace {
    fn facts(&self, most: f32, cx: &mut Context<Self>) -> Facts {
        let settings = cx.global::<Settings>();
        let editor = self.editor().map(|e| e.read(cx));
        let ending = editor.map(|e| e.file.ending);
        let switches = [
            ("file.auto-save", settings.auto_save),
            ("window.on-top", self.on_top),
            ("theme.follow-system", settings.appearance == Appearance::System),
            ("view.reading", self.active_tab().is_some_and(|t| t.is_reading(cx))),
            ("view.source", editor.is_some_and(|e| e.is_markdown() && !e.is_live())),
            ("view.typewriter", settings.typewriter),
            ("view.focus", settings.focus),
            ("view.sidebar", settings.sidebar),
            ("view.tab-bar", settings.tab_bar),
            ("view.toc", settings.toc),
            ("view.icons", settings.rail != Rail::Hidden),
            ("view.handles", settings.selection_ends),
            ("view.wrap", settings.wrap),
            ("view.line-numbers", settings.line_numbers),
            ("view.spelling", settings.spelling),
            ("view.direction", settings.right_to_left),
            ("text.crlf", ending == Some(LineEnding::CrLf)),
            ("text.lf", ending == Some(LineEnding::Lf)),
        ];
        let state = editor.filter(|e| e.is_markdown()).map(|e| e.format_state());
        let written = commands::COMMANDS.iter().map(|c| c.id);
        let written = written.filter(|id| state.as_ref().is_some_and(|s| s.is_on(id) == Some(true)));
        Facts {
            on: switches.into_iter().filter(|s| s.1).map(|s| s.0).chain(written).collect(),
            now: self.now(cx),
            recent: cx.global::<desk::Desk>().recent.iter().take(12).cloned().collect(),
            focus: self.focus_handle(cx),
            view: cx.entity().downgrade(),
            most,
        }
    }

    /// What there is to work with.
    pub(super) fn now(&self, cx: &App) -> Now {
        self.now_in(self.active, cx)
    }

    /// The same as it is when that tab stands in front.
    pub(super) fn now_in(&self, at: usize, cx: &App) -> Now {
        let tab = self.tabs.get(at);
        let editor =
            tab.and_then(|tab| if let Page::Text(text) = &tab.page { Some(Now::of(text.read(cx))) } else { None });
        Now {
            file: tab.is_some_and(|tab| tab.path(cx).is_some()),
            tabs: self.tabs.len(),
            preview: tab.is_some_and(|tab| tab.preview),
            unsaved: self.tabs.iter().any(|tab| self.is_unsaved(tab, cx)),
            folder: !self.sidebar.read(cx).given().is_empty(),
            recent: !cx.global::<desk::Desk>().recent.is_empty(),
            closed: !self.closed.is_empty(),
            ..editor.unwrap_or_default()
        }
    }

    /// The menu behind the button at the top left.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A press on the button has closed it just now, as a press beside the menu does. The click must not open it again.
        let was_open = std::mem::take(&mut self.menu_pressed);
        if self.menu.take().is_some() || was_open {
            self.focus_page(window, cx);
            return cx.notify();
        }
        let most = f32::from(crate::frame::room(window).height) - TITLE * cx.global::<Settings>().interface_zoom - 8.0;
        let facts = Rc::new(self.facts(most, cx));
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            let rows = commands::MENUS.iter().map(|_| true).chain([false, true]);
            let high = height_of(rows, most, window.rem_size().into());
            // It comes in with its place, see `open_menu_layer`.
            let menu = menu.min_w(window.rem_size() * 12.0).max_h(px(high)).scrollable(true).soft(false);
            let look = look(cx).clone();
            let menu = commands::MENUS.iter().fold(menu, |menu, (group, list)| {
                let idle = facts.is_idle(list) && !(OF_MARKDOWN.contains(group) && facts.now.text);
                let tint = match *group {
                    _ if idle => look.soft.opacity(0.5),
                    "file" => look.blue,
                    "edit" => look.purple,
                    "paragraph" | "format" => look.green,
                    "theme" => look.yellow,
                    _ => look.soft,
                };
                let inside = facts.menu(Some(group), list, window, cx);
                let row = more_row(commands::group_icon(group), tint, commands::group_title(group), inside);
                menu.item(row.disabled(idle))
            });
            // Looked for more often than anything else: not a step further away than it has to be.
            match commands::by_id("file.preferences") {
                Some(command) => menu.separator().item(facts.row(command, false, cx)),
                None => menu,
            }
        });
        cx.subscribe_in(&menu, window, |this, _, _: &gpui_kit::DismissEvent, window, cx| {
            this.menu = None;
            this.focus_page(window, cx);
            cx.notify();
        })
        .detach();
        window.focus(&menu.focus_handle(cx), cx);
        self.menu = Some(menu);
        cx.notify();
    }

    pub(super) fn open_menu_layer(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Over { what, part, leaves } = motion::over("main-menu", self.menu.clone(), window, cx)?;
        let place = div().absolute().top(u(TITLE)).left(u(8.0)).child(floating(part, leaves, what));
        Some(gpui_kit::deferred(place).with_priority(2))
    }

    pub(super) fn toggle_reading(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor().cloned() {
            editor.update(cx, |editor, cx| editor.set_reading(!editor.reading, cx));
            cx.notify();
        }
    }

    pub(super) fn new_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A little beside this one, so that both can be seen.
        let bounds = window.bounds();
        let numbers = [
            f32::from(bounds.origin.x) + 32.0,
            f32::from(bounds.origin.y) + 32.0,
            f32::from(bounds.size.width),
            f32::from(bounds.size.height),
        ];
        let state = WindowState { place: Some((numbers, false)), ..WindowState::default() };
        cx.spawn(async move |_, cx| {
            if let Some((window, workspace, _)) = desk::open_window(state, Vec::new(), true, cx).await {
                let _ = window.update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.new_page(window, cx));
                });
            }
        })
        .detach();
    }

    pub(super) fn reload_pictures(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor().cloned() {
            editor.update(cx, |editor, cx| editor.reload_pictures(cx));
        }
    }

    pub(super) fn resize_text(&mut self, by: f32, cx: &mut Context<Self>) {
        let live = self.editor().is_none_or(|e| e.read(cx).is_live());
        settings::change(cx, |s| {
            if live {
                let old = s.text_size;
                s.text_size = (s.text_size + by).clamp(11.0, 40.0);
                // As many letters in a row as before.
                s.text_width = (s.text_width * s.text_size / old).round();
            } else {
                s.code_size = (s.code_size + by).clamp(9.0, 40.0);
            }
        });
    }

    pub(super) fn toggle_live(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned().filter(|e| e.read(cx).is_markdown()) else { return };
        let live = !editor.read(cx).is_live();
        editor.update(cx, |editor, cx| editor.set_live(live, cx));
        settings::change(cx, |s| s.live = live);
    }

    pub(super) fn set_ending(&mut self, ending: LineEnding, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor() {
            editor.clone().update(cx, |editor, cx| editor.set_written(None, Some(ending), cx));
        }
    }

    /// Closes or opens the panel. The keys go to the text: a field that is not drawn would swallow them.
    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        // The icons that came to the edge are beside the panel now, or were until now.
        self.coming = Default::default();
        settings::change(cx, |s| s.sidebar = !s.sidebar);
        cx.notify();
    }

    /// An icon at the edge: it opens that side of the panel, and the same icon again closes it. The keys stay in the text,
    /// unless there is a field to write into.
    pub(super) fn turn_side(&mut self, side: sidebar::Side, window: &mut Window, cx: &mut Context<Self>) {
        if cx.global::<Settings>().sidebar && self.sidebar.read(cx).side == side {
            self.toggle_sidebar(cx);
            return self.focus_page(window, cx);
        }
        self.go_to_side(side, window, cx);
        if side == sidebar::Side::Files {
            self.focus_page(window, cx);
        }
    }

    /// A key: that side is there afterwards, and the keys are in it. From the files the same key leads back.
    pub(super) fn go_to_side(&mut self, side: sidebar::Side, window: &mut Window, cx: &mut Context<Self>) {
        let open = cx.global::<Settings>().sidebar;
        let sidebar = self.sidebar.read(cx);
        if open && side == sidebar::Side::Files && sidebar.side == side && sidebar.focus.contains_focused(window, cx) {
            return self.focus_page(window, cx);
        }
        if !open {
            self.toggle_sidebar(cx);
        }
        let selected = self.editor().map(|e| e.read(cx)).filter(|e| e.has_selection()).map(|e| e.selected_text());
        self.focus_page(window, cx);
        self.sidebar.update(cx, |sidebar, cx| sidebar.show(side, selected.filter(|s| !s.contains('\n')), window, cx));
    }

    pub(super) fn open_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        let find = match &self.find {
            Some(find) => find.clone(),
            None => {
                let find = cx.new(|cx| FindBar::new(editor.clone(), self.last_find.as_ref(), window, cx));
                cx.subscribe_in(&find, window, |this, _, _: &find_bar::Closed, window, cx| this.close_find(window, cx))
                    .detach();
                self.find = Some(find.clone());
                find
            }
        };
        find.update(cx, |find, cx| find.open(editor, replace, window, cx));
        cx.notify();
    }

    /// The places found are still marked, though the field is closed.
    fn is_marking_found(&self, cx: &App) -> bool {
        self.editor().is_some_and(|editor| !editor.read(cx).query.text.is_empty())
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = self.find.take() {
            find.update(cx, |find, _| find.leave());
            self.last_find = find.read(cx).query(cx).or(self.last_find.take());
        } else if !self.is_marking_found(cx) {
            return;
        }
        {
            for tab in &self.tabs {
                if let Page::Text(editor) = &tab.page {
                    editor.update(cx, |editor, cx| editor.stop_finding(cx));
                }
            }
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    fn find_next(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor().cloned() else { return };
        // What was looked for last is looked for again, without the field in the way.
        if let Some(query) = self.last_find.clone().filter(|_| self.find.is_none() && !self.is_marking_found(cx)) {
            return editor.update(cx, |editor, cx| editor.find_from_caret(query, forward, cx));
        }
        if self.find.is_none() && !self.is_marking_found(cx) {
            // Nothing is being looked for yet: here is where one says what.
            return self.open_find(false, window, cx);
        }
        editor.update(cx, |editor, cx| editor.find_next(forward, cx));
    }

    /// Closes any menu there is: something else is about to happen. Whether there was one.
    pub(crate) fn leave_menus(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let right = cx.try_global::<OnScreen>().and_then(|menu| menu.0.as_ref()?.upgrade());
        if let Some(menu) = &right {
            cx.set_global(OnScreen(None));
            menu.update(cx, |_, cx| cx.emit(gpui_kit::DismissEvent));
        }
        let had = self.menu.take().is_some() || right.is_some();
        if had {
            self.focus_page(window, cx);
            cx.notify();
        }
        had
    }

    /// A shortcut that is pressed while a menu is open is meant for the program.
    pub(super) fn hear_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let (ours, this) = (window.window_handle(), cx.entity().downgrade());
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == ours && is_for_the_program(&event.keystroke) {
                let _ = this.update(cx, |this, cx| this.leave_menus(window, cx));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_that_does_not_fit_ends_in_the_middle_of_a_row() {
        let rows = |count: usize| std::iter::repeat_n(true, count);
        // Ten rows of 26 points with 2 between them and 4 around them.
        assert_eq!(height_of(rows(10), 400.0, 16.0), 400.0);
        let high = height_of(rows(10), 200.0, 16.0);
        assert!((160.0..=200.0).contains(&high) && ((high - 4.0) % 28.0 - 26.0 * LAST).abs() < 0.01, "{high}");
        // A line is no place to end.
        assert_eq!(height_of([true, false, true].into_iter(), 36.0, 16.0), 4.0 + 26.0 * LAST);
    }

    #[test]
    fn the_interface_grows_and_shrinks_by_way_of_its_usual_size() {
        let mut zoom = 0.75;
        let mut seen = Vec::new();
        for _ in 0..14 {
            zoom = next_zoom(zoom, true);
            seen.push(zoom);
        }
        assert!(seen.contains(&1.0) && zoom == 2.0, "{seen:?}");
        for _ in 0..14 {
            zoom = next_zoom(zoom, false);
        }
        assert_eq!(zoom, 0.75);
    }

    #[test]
    fn whatever_cannot_be_done_says_why() {
        let text = Now { text: true, writing: true, file: true, tabs: 1, ..Now::default() };
        let read = Now { writing: false, ..text };
        for now in [Now::default(), text, read, Now { markdown: true, ..text }, Now { markdown: true, ..read }] {
            for command in commands::COMMANDS.iter().filter(|c| now.belongs(c) && !now.allows(c)) {
                // Those have no row in any menu.
                if !command.id.starts_with("tabs.") && !command.id.starts_with("text.markdown") {
                    assert!(now.why(command).is_some(), "{}", command.id);
                }
            }
        }
        let of = |id: &str| commands::by_id(id).unwrap();
        assert!(
            !text.belongs(of("edit.copy-html"))
                && !text.belongs(of("text.json-apart"))
                && !text.belongs(of("go.heading"))
        );
        assert!(Now { json: true, ..text }.belongs(of("text.json-apart")) && text.belongs(of("edit.copy")));
    }

    #[test]
    fn what_can_be_done_depends_on_what_is_there() {
        let allowed = |now: Now, id: &str| now.allows(commands::by_id(id).unwrap());
        let nothing = Now::default();
        for id in ["file.save", "edit.cut", "edit.undo", "format.strong", "edit.comment", "file.rename", "tabs.1"] {
            assert!(!allowed(nothing, id), "{id}");
        }
        for id in ["file.new-tab", "file.open", "file.preferences", "file.quit", "theme.choose", "text.font"] {
            assert!(allowed(nothing, id), "{id}");
        }
        let code = Now { text: true, writing: true, tabs: 2, ..nothing };
        assert!(allowed(code, "edit.comment") && allowed(code, "file.export-html") && allowed(code, "tabs.2"));
        assert!(!allowed(code, "format.strong") && !allowed(code, "tabs.3") && !allowed(code, "edit.copy"));
        let read = Now { text: true, markdown: true, selected: true, ..nothing };
        assert!(allowed(read, "edit.copy") && !allowed(read, "edit.cut") && !allowed(read, "format.strong"));
    }
}

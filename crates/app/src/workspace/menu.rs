//! What the commands of the window do, and the menus: the large one, that of a text and that of a tab.

use gpui_kit::{
    Animation, AnimationExt as _, Div, KeyBinding, Stateful, component::menu::PopupMenuItem, ease_out_quint,
};

use super::{ask::put_theme, *};
use crate::{
    commands::{self, Entry, Place},
    editor::spelling::suggestions,
    settings::Appearance,
    ui::place_of,
    win,
};

pub fn bind(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some("Letterpin"))]);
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
            this.show_side(sidebar::Side::Files, window, cx);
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
        CloseAllTabs => |this, window, cx| {
            this.close_many(None, window, cx);
            this.close(0, window, cx);
        },
        KeepTab => |this, window, cx| this.keep_tab(cx),
        TabToNewWindow => |this, window, cx| this.tab_to_new_window(window, cx),
        ShowMenu => |this, window, cx| this.open_menu(window, cx),
        CloseWindow => |this, window, cx| window.defer(cx, desk::close),
        Quit => |this, window, cx| window.defer(cx, |_, cx| desk::quit(cx)),
        Find => |this, window, cx| this.open_find(false, window, cx),
        Replace => |this, window, cx| this.open_find(true, window, cx),
        FindNext => |this, window, cx| this.find_next(true, cx),
        FindPrevious => |this, window, cx| this.find_next(false, cx),
        ShowSearch => |this, window, cx| this.show_side(sidebar::Side::Search, window, cx),
        Dismiss => |this, window, cx| if this.find.is_some() {
            this.close_find(window, cx)
        } else if this.gallery.is_some() {
            this.close_gallery(window, cx)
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
        LargerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = (s.interface_zoom + 0.1).min(2.0)),
        SmallerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = (s.interface_zoom - 0.1).max(0.75)),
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
        ShowFiles => |this, window, cx| this.show_side(sidebar::Side::Files, window, cx),
        ToggleTabBar => |this, window, cx| settings::change(cx, |s| s.tab_bar = !s.tab_bar),
        ToggleToc => |this, window, cx| settings::change(cx, |s| s.toc = !s.toc),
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
        PickLanguage => |this, window, cx| this.open_palette(Mode::Languages, window, cx),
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
        ShowGuide => |this, window, cx| this.open_guide(guide::Guide::Letterpin, window, cx),
        ShowMarkdownHelp => |this, window, cx| this.open_guide(guide::Guide::Markdown, window, cx),
        OpenSettingsFile => |this, window, cx| {
            settings::change(cx, |_| ());
            settings::keep(cx);
            let file = cx.global::<Settings>().file();
            this.open(vec![Request::new(file)], window, cx);
        },
        About => |this, window, cx| this.about(window, cx),
    )
}

/// What a menu has to know. It is gathered before the menu is built, while the window can still be asked.
struct Facts {
    /// Switches that are on, by the names of their commands.
    on: Vec<&'static str>,
    /// Commands that can do nothing now.
    idle: Vec<&'static str>,
    recent: Vec<PathBuf>,
    theme: &'static str,
    view: gpui_kit::WeakEntity<Workspace>,
}

fn entries(
    mut menu: PopupMenu,
    list: &'static [Entry],
    facts: &Rc<Facts>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for entry in list {
        menu = match entry {
            Entry::Line => menu.separator(),
            Entry::Do(id) => {
                let Some(command) = commands::by_id(id).filter(|c| c.is_here()) else { continue };
                menu.menu_with_check_and_disabled(
                    command.title(),
                    facts.on.contains(id),
                    command.action(),
                    facts.idle.contains(id),
                )
            }
            Entry::More(english, russian, inside) => {
                let facts = facts.clone();
                menu.submenu(t(english, russian), window, cx, move |menu, window, cx| {
                    entries(menu, inside, &facts, window, cx)
                })
            }
            Entry::Recent if facts.recent.is_empty() => {
                menu.item(PopupMenuItem::new(t("Nothing yet", "Пока ничего")).disabled(true))
            }
            Entry::Recent => facts.recent.iter().fold(menu, |menu, path| {
                let (view, open) = (facts.view.clone(), path.clone());
                let title = format!("{}  —  {}", name_of(path), place_of(path));
                menu.item(PopupMenuItem::new(title).on_click(move |_, window, cx| {
                    let request = Request::new(open.clone());
                    let _ = view.update(cx, |this, cx| this.open(vec![request], window, cx));
                }))
            }),
            Entry::Themes { dark } => theme::all().filter(|entry| entry.dark == *dark).fold(menu, |menu, entry| {
                let item = PopupMenuItem::new(entry.title).checked(entry.name == facts.theme);
                menu.item(item.on_click(move |_, _, cx| settings::change(cx, |s| put_theme(s, entry.name, entry.dark))))
            }),
        };
    }
    menu
}

/// What the right button offers in a text.
pub(super) fn editor_menu(
    menu: PopupMenu,
    shown: &Entity<Editor>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let editor = shown.read(cx);
    let (selected, markdown, focus) = (editor.has_selection(), editor.is_markdown(), editor.focus.clone());
    let reading = editor.reading;
    let put = |menu: PopupMenu, id: &str, enabled: bool| match commands::by_id(id) {
        Some(command) => menu.menu_with_disabled(command.title(), command.action(), !enabled),
        None => menu,
    };
    let mistake = editor.mistake_here().filter(|_| !reading);
    let most = crate::frame::room(window).height - px(40.0);
    let menu = menu.action_context(focus.clone()).max_h(most).scrollable(true);
    let menu = match mistake {
        Some((range, word)) => spelling_menu(menu, shown, range, word, cx),
        None => menu,
    };
    let menu = put(menu, "edit.cut", selected && !reading);
    let menu = put(menu, "edit.copy", selected);
    let menu = put(menu, "edit.paste", !reading);
    let menu = if markdown {
        let menu = put(menu, "edit.copy-rich", selected);
        let menu = put(menu, "edit.copy-html", selected);
        put(menu, "edit.paste-plain", !reading)
    } else {
        menu
    };
    let menu = menu.separator();
    let menu = if reading {
        menu
    } else if markdown {
        let state = Rc::new(shown.read(cx).format_state());
        let make = |list: &'static [&'static str]| {
            let (focus, state) = (focus.clone(), state.clone());
            move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
                list.iter().fold(menu.action_context(focus.clone()), |menu, id| match commands::by_id(id) {
                    Some(command) => {
                        let on = state.is_on(id) == Some(true);
                        menu.menu_with_check(command.title(), on, command.action())
                    }
                    None => menu.separator(),
                })
            }
        };
        let format = make(&[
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
        ]);
        let block = make(&[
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
        ]);
        let menu = menu
            .submenu(commands::group_title("format"), window, cx, format)
            .submenu(commands::group_title("paragraph"), window, cx, block)
            .separator();
        let above = Box::new(crate::editor::keys::ParagraphBefore);
        let menu = menu.menu(t("New paragraph above", "Новый абзац выше"), above);
        let menu = put(menu, "edit.create-paragraph", true);
        let menu = put(menu, "edit.duplicate", true);
        put(menu, "edit.delete-paragraph", true).separator()
    } else {
        let menu = put(menu, "edit.comment", true);
        let menu = put(menu, "edit.copy-line-down", true);
        put(menu, "edit.delete-line", true).separator()
    };
    let menu = put(menu, "edit.find", true);
    put(menu, "edit.select-all", true)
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
            menu.item(PopupMenuItem::new(t("No better word found", "Похожих слов нет")).disabled(true))
        } else {
            words.into_iter().fold(menu, |menu, better| {
                let (editor, range) = (editor.clone(), range.clone());
                menu.item(PopupMenuItem::new(better.clone()).on_click(move |_, _, cx| {
                    editor.update(cx, |editor, cx| editor.put_word(range.clone(), &better, cx))
                }))
            })
        };
    let accept = |label: &'static str, for_good: bool| {
        let (editor, word) = (editor.clone(), word.clone());
        PopupMenuItem::new(label)
            .on_click(move |_, _, cx| editor.update(cx, |editor, cx| editor.accept_word(word.clone(), for_good, cx)))
    };
    menu.separator()
        .item(accept(t("Add to the dictionary", "Добавить в словарь"), true))
        .item(accept(t("Skip this word", "Пропускать это слово"), false))
        .separator()
}

/// What the right button offers on a tab.
pub(super) fn tab_menu(menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>) -> PopupMenu {
    menu.menu(t("Close", "Закрыть"), Box::new(CloseTab))
        .menu(t("Close others", "Закрыть остальные"), Box::new(CloseOtherTabs))
        .menu(t("Close saved", "Закрыть сохранённые"), Box::new(CloseSavedTabs))
        .menu(t("Close all", "Закрыть все"), Box::new(CloseAllTabs))
        .menu(t("Reopen closed tab", "Вернуть закрытую вкладку"), Box::new(ReopenTab))
        .separator()
        .menu(t("Move to a new window", "Перенести в новое окно"), Box::new(TabToNewWindow))
        .menu(t("Reading mode", "Режим чтения"), Box::new(ToggleReading))
        .separator()
        .menu(t("Rename…", "Переименовать…"), Box::new(RenameFile))
        .menu(t("Copy path", "Скопировать путь"), Box::new(CopyPath))
        .menu(t("Show in Explorer", "Показать в проводнике"), Box::new(RevealFile))
        .menu(t("Show in the side panel", "Показать в боковой панели"), Box::new(RevealInSidebar))
}

/// Comes in softly.
pub(super) fn appear(id: &'static str, content: impl IntoElement) -> impl IntoElement {
    div().child(content).with_animation(
        id,
        Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()),
        |el, part| el.opacity(part).mt(px(-6.0 * (1.0 - part))),
    )
}

impl Workspace {
    fn facts(&self, cx: &mut Context<Self>) -> Facts {
        let settings = cx.global::<Settings>();
        let editor = self.editor().map(|e| e.read(cx));
        let markdown = editor.is_some_and(|e| e.is_markdown());
        let ending = editor.map(|e| e.file.ending);
        let path = self.active_path(cx).is_some();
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
            ("view.wrap", settings.wrap),
            ("view.line-numbers", settings.line_numbers),
            ("view.spelling", settings.spelling),
            ("view.direction", settings.right_to_left),
            ("text.crlf", ending == Some(LineEnding::CrLf)),
            ("text.lf", ending == Some(LineEnding::Lf)),
        ];
        let idle = |command: &&'static commands::Command| {
            let of_text = command.place != Place::Window
                || matches!(command.group(), "text")
                || matches!(command.id, "file.save" | "file.save-as" | "view.reading" | "view.reload-images")
                || matches!(command.id, "edit.find" | "edit.find-next" | "edit.find-previous" | "edit.replace");
            let of_markdown = command.place == Place::Markdown
                || matches!(command.id, "view.source" | "file.export-html" | "file.export-pdf" | "file.export-pandoc")
                || command.id == "file.print";
            let of_file = matches!(command.id, "file.move" | "file.rename" | "file.reveal" | "file.copy-path");
            let no_folder = command.id == "file.close-folder" && self.sidebar.read(cx).given().is_empty();
            of_text && editor.is_none()
                || of_markdown && !markdown
                || command.place == Place::Code && markdown
                || of_file && !path
                || no_folder
        };
        let state = editor.filter(|e| e.is_markdown()).map(|e| e.format_state());
        let written = commands::COMMANDS.iter().map(|c| c.id);
        let written = written.filter(|id| state.as_ref().is_some_and(|s| s.is_on(id) == Some(true)));
        Facts {
            on: switches.into_iter().filter(|s| s.1).map(|s| s.0).chain(written).collect(),
            idle: commands::COMMANDS.iter().filter(idle).map(|c| c.id).collect(),
            recent: cx.global::<desk::Desk>().recent.iter().take(12).cloned().collect(),
            theme: look(cx).name,
            view: cx.entity().downgrade(),
        }
    }

    /// The menu behind the button at the top left.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.focus_page(window, cx);
            return cx.notify();
        }
        let (facts, focus) = (Rc::new(self.facts(cx)), self.focus_handle(cx));
        let most = crate::frame::room(window).height - px(60.0);
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            commands::MENUS.iter().fold(menu.min_w(px(170.0)), |menu, (group, list)| {
                let (facts, focus) = (facts.clone(), focus.clone());
                menu.submenu(commands::group_title(group), window, cx, move |menu, window, cx| {
                    let menu = menu.action_context(focus.clone()).min_w(px(260.0)).max_h(most).scrollable(true);
                    entries(menu, list, &facts, window, cx)
                })
            })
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

    pub(super) fn open_menu_layer(&self, _: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let menu = self.menu.clone()?;
        let place = div().absolute().top(u(TITLE)).left(u(8.0)).child(appear("main-menu", menu));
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

    fn set_ending(&mut self, ending: LineEnding, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor() {
            editor.clone().update(cx, |editor, cx| editor.set_written(None, Some(ending), cx));
        }
    }

    /// Closes or opens the panel. The keys go to the text: a field that is not drawn would swallow them.
    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_moved += 1;
        // The icons that came to the edge are beside the panel now, or were until now.
        self.coming = Default::default();
        settings::change(cx, |s| s.sidebar = !s.sidebar);
        cx.notify();
    }

    pub(super) fn show_side(&mut self, side: sidebar::Side, window: &mut Window, cx: &mut Context<Self>) {
        let open = cx.global::<Settings>().sidebar;
        if open && self.sidebar.read(cx).side == side && !self.sidebar.read(cx).focus.contains_focused(window, cx) {
            // The same button again closes the panel.
            self.toggle_sidebar(cx);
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
                let find = cx.new(|cx| FindBar::new(editor.clone(), window, cx));
                cx.subscribe_in(&find, window, |this, _, _: &find_bar::Closed, window, cx| this.close_find(window, cx))
                    .detach();
                self.find = Some(find.clone());
                find
            }
        };
        find.update(cx, |find, cx| find.open(editor, replace, window, cx));
        cx.notify();
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            for tab in &self.tabs {
                if let Page::Text(editor) = &tab.page {
                    editor.update(cx, |editor, cx| editor.stop_finding(cx));
                }
            }
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    fn find_next(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor() {
            editor.clone().update(cx, |editor, cx| editor.find_next(forward, cx));
        }
    }
}

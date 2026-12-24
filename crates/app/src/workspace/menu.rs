//! Every command once: its name, its key, what it does. The palette, the keys and the buttons all come here.

use std::path::Path;

use folio_core::syntax::Language;
use gpui_kit::{Animation, AnimationExt as _, Div, KeyBinding, Stateful, component::menu::PopupMenu, ease_out_quint};

use super::*;
use crate::{
    commands,
    settings::Appearance,
    ui::{file_icon, place_of},
};

pub fn bind(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some("Folio"))]);
    find_bar::bind(cx);
    crate::palette::bind(cx);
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
        NewWindow => |this, window, cx| this.not_yet(window, cx),
        Open => |this, window, cx| this.choose_files(false, window, cx),
        OpenFolder => |this, window, cx| this.choose_files(true, window, cx),
        AddFolder => |this, window, cx| this.not_yet(window, cx),
        CloseFolder => |this, window, cx| this.sidebar.update(cx, |sidebar, cx| sidebar.set_root(None, cx)),
        FindFile => |this, window, cx| this.open_palette(Mode::Files, window, cx),
        SearchRecent => |this, window, cx| this.not_yet(window, cx),
        ClearRecent => |this, window, cx| { this.session.recent.clear(); this.keep_soon(cx); cx.notify() },
        Save => |this, window, cx| this.save(false, None, window, cx),
        SaveAs => |this, window, cx| this.save(true, None, window, cx),
        SaveAll => |this, window, cx| this.save_all(window, cx),
        ToggleAutoSave => |this, window, cx| settings::change(cx, |s| s.auto_save = !s.auto_save),
        Reload => |this, window, cx| this.reload(window, cx),
        MoveFile => |this, window, cx| this.not_yet(window, cx),
        RenameFile => |this, window, cx| this.not_yet(window, cx),
        RevealFile => |this, window, cx| if let Some(path) = this.active_tab().and_then(|t| t.path(cx)) { cx.reveal_path(&path) },
        RevealInSidebar => |this, window, cx| this.not_yet(window, cx),
        CopyPath => |this, window, cx| if let Some(path) = this.active_tab().and_then(|t| t.path(cx)) {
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
        CloseOtherTabs => |this, window, cx| {
            for at in (0..this.tabs.len()).rev() {
                if at != this.active && !this.tabs[at].is_changed(cx) {
                    this.close_now(at, window, cx);
                }
            }
        },
        CloseWindow => |this, window, cx| this.not_yet(window, cx),
        Quit => |this, window, cx| this.not_yet(window, cx),
        Find => |this, window, cx| this.open_find(false, window, cx),
        Replace => |this, window, cx| this.open_find(true, window, cx),
        FindNext => |this, window, cx| this.find_next(true, cx),
        FindPrevious => |this, window, cx| this.find_next(false, cx),
        ShowSearch => |this, window, cx| this.show_side(sidebar::Side::Search, window, cx),
        Dismiss => |this, window, cx| if this.find.is_some() { this.close_find(window, cx) } else { cx.propagate() },
    );
    let root = on!(root;
        MinimizeWindow => |this, window, cx| window.minimize_window(),
        ToggleOnTop => |this, window, cx| this.not_yet(window, cx),
        LargerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = (s.interface_zoom + 0.1).min(2.0)),
        SmallerInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = (s.interface_zoom - 0.1).max(0.75)),
        NormalInterface => |this, window, cx| settings::change(cx, |s| s.interface_zoom = 1.0),
        FullScreen => |this, window, cx| window.toggle_fullscreen(),
        FollowSystem => |this, window, cx| {
            let now = if look(cx).dark { Appearance::Dark } else { Appearance::Light };
            settings::change(cx, |s| s.appearance = if s.appearance == Appearance::System { now } else { Appearance::System });
        },
        PickTheme => |this, window, cx| this.open_palette(Mode::Themes, window, cx),
        ToggleAppearance => |this, window, cx| {
            let dark = look(cx).dark;
            settings::change(cx, |s| s.appearance = if dark { Appearance::Light } else { Appearance::Dark });
        },
        ShowCommands => |this, window, cx| this.open_palette(Mode::Commands, window, cx),
        ToggleReading => |this, window, cx| this.not_yet(window, cx),
        ToggleLive => |this, window, cx| this.toggle_live(cx),
        ToggleTypewriter => |this, window, cx| settings::change(cx, |s| s.typewriter = !s.typewriter),
        ToggleFocusMode => |this, window, cx| settings::change(cx, |s| s.focus = !s.focus),
        ToggleSidebar => |this, window, cx| this.toggle_sidebar(cx),
        ShowFiles => |this, window, cx| this.show_side(sidebar::Side::Files, window, cx),
        ToggleTabBar => |this, window, cx| settings::change(cx, |s| s.tab_bar = !s.tab_bar),
        ToggleToc => |this, window, cx| this.show_side(sidebar::Side::Outline, window, cx),
        ReloadImages => |this, window, cx| this.not_yet(window, cx),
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
        FoldOutline => |this, window, cx| this.not_yet(window, cx),
        UnfoldOutline => |this, window, cx| this.not_yet(window, cx),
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
        PickLastLine => |this, window, cx| this.not_yet(window, cx),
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
        ShowGuide => |this, window, cx| this.not_yet(window, cx),
        ShowMarkdownHelp => |this, window, cx| this.not_yet(window, cx),
        OpenSettingsFile => |this, window, cx| {
            settings::change(cx, |_| ());
            settings::keep(cx);
            let file = cx.global::<Settings>().file();
            this.open(vec![Request::new(file)], window, cx);
        },
        About => |this, window, cx| this.not_yet(window, cx),
    )
}

pub(super) fn put_theme(settings: &mut Settings, name: &str, dark: bool) {
    if dark {
        settings.dark_theme = name.into();
        settings.appearance = Appearance::Dark;
    } else {
        settings.light_theme = name.into();
        settings.appearance = Appearance::Light;
    }
}

pub(super) fn file_choice(path: &Path, root: Option<&Path>) -> Choice {
    let inside = root
        .and_then(|root| path.parent()?.strip_prefix(root).ok())
        .map(|p| SharedString::from(p.display().to_string()));
    Choice {
        detail: inside.unwrap_or_else(|| place_of(path)),
        icon: Some(file_icon(FileKind::of(path))),
        ..Choice::new(name_of(path), What::Open(path.to_path_buf()))
    }
}

/// What the right button offers in a text.
pub(super) fn editor_menu(
    menu: PopupMenu,
    editor: &Entity<Editor>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let editor = editor.read(cx);
    let (selected, markdown, focus) = (editor.has_selection(), editor.is_markdown(), editor.focus.clone());
    let menu = menu
        .action_context(focus.clone())
        .menu_with_enable(t("Cut", "Вырезать"), Box::new(keys::Cut), selected)
        .menu_with_enable(t("Copy", "Копировать"), Box::new(keys::Copy), selected)
        .menu(t("Paste", "Вставить"), Box::new(keys::Paste))
        .menu(t("Paste as plain text", "Вставить как простой текст"), Box::new(keys::PastePlain))
        .separator();
    let menu = if markdown {
        let paragraph = focus.clone();
        menu.menu(t("Bold", "Жирный"), Box::new(keys::Strong))
            .menu(t("Italic", "Курсив"), Box::new(keys::Emphasis))
            .menu(t("Code", "Код"), Box::new(keys::InlineCode))
            .menu(t("Link", "Ссылка"), Box::new(keys::InsertLink))
            .submenu(t("Make it", "Сделать"), window, cx, move |menu, _, _| {
                menu.action_context(paragraph.clone())
                    .menu(t("Heading 1", "Заголовок 1"), Box::new(keys::Heading1))
                    .menu(t("Heading 2", "Заголовок 2"), Box::new(keys::Heading2))
                    .menu(t("Heading 3", "Заголовок 3"), Box::new(keys::Heading3))
                    .menu(t("Plain paragraph", "Обычный абзац"), Box::new(keys::Paragraph))
                    .separator()
                    .menu(t("Bulleted list", "Список"), Box::new(keys::BulletList))
                    .menu(t("Numbered list", "Нумерованный список"), Box::new(keys::NumberList))
                    .menu(t("Task list", "Список задач"), Box::new(keys::TaskList))
                    .separator()
                    .menu(t("Quote", "Цитата"), Box::new(keys::Quote))
                    .menu(t("Code block", "Блок кода"), Box::new(keys::CodeBlock))
                    .menu(t("Table", "Таблица"), Box::new(keys::InsertTable))
            })
            .separator()
    } else {
        menu.menu(t("Comment lines", "Закомментировать строки"), Box::new(keys::ToggleComment)).separator()
    };
    menu.menu(t("Find", "Найти"), Box::new(Find)).menu(t("Select all", "Выделить всё"), Box::new(keys::SelectAll))
}

/// What the right button offers on a tab.
pub(super) fn tab_menu(menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>) -> PopupMenu {
    menu.menu(t("Close", "Закрыть"), Box::new(CloseTab))
        .menu(t("Close other tabs", "Закрыть остальные вкладки"), Box::new(CloseOtherTabs))
        .menu(t("Open the closed tab again", "Вернуть закрытую вкладку"), Box::new(ReopenTab))
        .separator()
        .menu(t("Show in Explorer", "Показать в проводнике"), Box::new(RevealFile))
        .menu(t("Copy path", "Скопировать путь"), Box::new(CopyPath))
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
    pub(super) fn not_yet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.say(t("Not there yet", "Этого пока нет"), window, cx);
    }

    pub(super) fn open_choices(&self, cx: &App) -> Vec<Choice> {
        let mut paths: Vec<PathBuf> = self.tabs.iter().filter_map(|t| t.path(cx)).collect();
        paths.extend(self.session.recent.iter().filter(|p| !paths.contains(p)).cloned().collect::<Vec<_>>());
        let here = self.active_tab().and_then(|t| t.path(cx));
        paths.retain(|p| Some(p) != here.as_ref());
        paths.iter().map(|p| file_choice(p, None)).collect()
    }

    pub(super) fn choices(&self, mode: Mode, cx: &App) -> Vec<Choice> {
        match mode {
            Mode::Commands => commands::COMMANDS
                .iter()
                .map(|command| Choice {
                    detail: commands::group_title(command.group()).into(),
                    icon: Some(command.icon),
                    key: commands::shown_key(command, cx),
                    ..Choice::new(command.title(), What::Run(command.action()))
                })
                .collect(),
            Mode::Files => self.open_choices(cx),
            Mode::Headings => {
                let Some(doc) = self.editor().and_then(|e| e.read(cx).doc().cloned()) else { return Vec::new() };
                let headings = doc.headings.iter().map(|h| Choice {
                    detail: "#".repeat(h.level as usize).into(),
                    ..Choice::new(h.title.clone(), What::Line(h.line))
                });
                headings.collect()
            }
            Mode::Line => Vec::new(),
            Mode::Themes => theme::all()
                .map(|entry| Choice {
                    detail: if entry.dark { t("dark", "тёмная") } else { t("light", "светлая") }.into(),
                    swatch: Some([entry.paper, entry.ink, entry.accent]),
                    current: entry.name == look(cx).name,
                    ..Choice::new(entry.title, What::Theme(entry.name, entry.dark))
                })
                .collect(),
            Mode::Languages => {
                let now = self.editor().map(|e| e.read(cx).language());
                let each = |l: Language| Choice {
                    current: Some(l) == now,
                    ..Choice::new(crate::ui::name_of_language(l), What::Language(l))
                };
                Language::all().into_iter().map(each).collect()
            }
            Mode::Charsets => {
                let now = self.editor().map(|e| e.read(cx).file.charset.name());
                Charset::offered()
                    .map(|c| Choice { current: Some(c.name()) == now, ..Choice::new(c.name(), What::Charset(c)) })
                    .collect()
            }
            Mode::Fonts => Vec::new(),
        }
    }

    pub(super) fn pick_font(&mut self, code: bool, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let now = if code { settings.code_font.clone() } else { settings.text_font.clone() };
        let mut names = cx.text_system().all_font_names();
        names.retain(|n| !n.starts_with('.') && !n.starts_with('@'));
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        let ours: &[&str] = if code { &[theme::MONO] } else { &[theme::UI, theme::SERIF] };
        names.retain(|n| !ours.contains(&n.as_str()));
        let all = ours.iter().map(|n| n.to_string()).chain(names);
        let choices = all.map(|name| Choice {
            current: name == now,
            detail: if ours.contains(&name.as_str()) {
                t("comes with Folio", "идёт вместе с Folio").into()
            } else {
                SharedString::default()
            },
            ..Choice::new(name.clone(), What::Font { code, name: name.into() })
        });
        self.set_palette(Mode::Fonts, choices.collect(), window, cx);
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

    pub(super) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_moved += 1;
        settings::change(cx, |s| s.sidebar = !s.sidebar);
        cx.notify();
    }

    fn show_side(&mut self, side: sidebar::Side, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.global::<Settings>().sidebar {
            self.toggle_sidebar(cx);
        }
        let selected = self.editor().map(|e| e.read(cx)).filter(|e| e.has_selection()).map(|e| e.selected_text());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_have_the_addresses_github_gives_them() {
        assert_eq!(super::super::anchor("Как устроен `Folio`?"), "как-устроен-folio");
    }
}

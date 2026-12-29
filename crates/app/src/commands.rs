//! Every command once: its name in the settings, its words, its keys, where it stands in the menus. The menus, the
//! palette, the page of keys and the tooltips all come from here.

mod sayings;

use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
    rc::Rc,
};

use gpui_kit::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, Keystroke, OperatingSystem, SharedString,
    assets::IconName,
};

use crate::{editor::keys as e, i18n::t, platform, settings, workspace as w};

/// Where a command works. A key may mean one thing in a Markdown text and another elsewhere.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    /// Anywhere in the window.
    Window,
    /// In any text.
    Text,
    Markdown,
    /// In a text that is no Markdown.
    Code,
}

impl Place {
    fn context(self) -> &'static str {
        match self {
            Self::Window => "BoltText",
            Self::Text => "Editor",
            Self::Markdown => "Editor && Markdown",
            Self::Code => "Editor && !Markdown",
        }
    }

    /// Whether a key can only do one of the two.
    pub fn meets(self, other: Self) -> bool {
        !matches!((self, other), (Self::Markdown, Self::Code) | (Self::Code, Self::Markdown))
    }
}

pub struct Command {
    /// "file.save": the name in `keys.json`.
    pub id: &'static str,
    english: &'static str,
    russian: &'static str,
    pub icon: IconName,
    pub place: Place,
    /// Its keys on Windows and Linux, see `keys`.
    pub usual: &'static [&'static str],
    make: fn() -> Box<dyn Action>,
}

impl Command {
    pub fn title(&self) -> &'static str {
        t(self.english, self.russian)
    }

    /// In English and in Russian.
    pub fn titles(&self) -> (&'static str, &'static str) {
        (self.english, self.russian)
    }

    /// Whatever else it may be called: its name in the other language and words of other programs. Never shown.
    pub fn sayings(&self) -> String {
        format!("{} {} {}", self.english, self.russian, sayings::of(self.id))
    }

    pub fn action(&self) -> Box<dyn Action> {
        (self.make)()
    }

    /// The keys it has until the person chooses others. The last is the one that is shown.
    pub fn keys(&self) -> Vec<String> {
        if cfg!(target_os = "macos") { mac_keys(self) } else { self.usual.iter().map(|k| k.to_string()).collect() }
    }

    /// Whether this system can do it at all.
    pub fn is_here(&self) -> bool {
        match self.id {
            "window.on-top" => platform::can_keep_on_top(),
            // It stands at the top of the screen.
            "view.menu" => !cfg!(target_os = "macos"),
            _ => true,
        }
    }

    /// "file", "edit" and so on.
    pub fn group(&self) -> &'static str {
        self.id.split('.').next().unwrap_or_default()
    }
}

/// The picture of a whole menu.
pub fn group_icon(group: &str) -> IconName {
    match group {
        "file" => IconName::File,
        "edit" => IconName::Pencil,
        "paragraph" => IconName::Pilcrow,
        "format" => IconName::Bold,
        "window" => IconName::AppWindow,
        "theme" => IconName::Palette,
        "view" => IconName::Eye,
        _ => IconName::CircleQuestionMark,
    }
}

pub fn group_title(group: &str) -> &'static str {
    match group {
        "file" => t("File", "Файл"),
        "edit" => t("Edit", "Правка"),
        "paragraph" => t("Paragraph", "Абзац"),
        "format" => t("Format", "Формат"),
        "window" => t("Window", "Окно"),
        "theme" => t("Theme", "Тема"),
        "view" => t("View", "Вид"),
        "tabs" => t("Tabs", "Вкладки"),
        "go" => t("Go", "Переход"),
        "text" => t("Text", "Текст"),
        _ => t("Help", "Справка"),
    }
}

macro_rules! commands {
    ($($id:literal $icon:ident $place:ident [$($key:literal)*] $action:expr, $english:literal, $russian:literal;)*) => {
        pub static COMMANDS: &[Command] = &[$(Command {
            id: $id,
            english: $english,
            russian: $russian,
            icon: IconName::$icon,
            place: Place::$place,
            usual: &[$($key),*],
            make: || Box::new($action),
        }),*];
    };
}

commands! {
    "file.new-tab" FilePlus Window ["ctrl-t"] w::New, "New tab", "Новая вкладка";
    "file.new-window" AppWindow Window ["ctrl-n"] w::NewWindow, "New window", "Новое окно";
    "file.open" File Window ["ctrl-o"] w::Open, "Open file…", "Открыть файл…";
    "file.open-folder" FolderOpen Window ["ctrl-shift-o"] w::OpenFolder, "Open folder…", "Открыть папку…";
    "file.add-folder" FolderPlus Window [] w::AddFolder, "Add folder…", "Добавить папку…";
    "file.close-folder" FolderX Window [] w::CloseFolder, "Close folder", "Закрыть папку";
    "file.quick-open" FileSearch Window ["ctrl-p"] w::FindFile, "Find file…", "Найти файл…";
    "file.search-recent" RotateCcwClock Window [] w::SearchRecent, "Search recent…", "Найти в недавних…";
    "file.clear-recent" Eraser Window [] w::ClearRecent, "Clear recent", "Очистить недавние";
    "file.save" Save Window ["ctrl-s"] w::Save, "Save", "Сохранить";
    "file.save-as" SavePen Window ["ctrl-shift-s"] w::SaveAs, "Save as…", "Сохранить как…";
    "file.save-all" SaveAll Window ["ctrl-alt-s"] w::SaveAll, "Save all", "Сохранить всё";
    "file.auto-save" TimerReset Window [] w::ToggleAutoSave, "Save automatically", "Автосохранение";
    "file.reload" RefreshCw Window ["f5"] w::Reload, "Reload from disk", "Загрузить с диска";
    "file.move" FolderInput Window [] w::MoveFile, "Move to…", "Переместить…";
    "file.rename" PencilLine Window ["f2"] w::RenameFile, "Rename…", "Переименовать…";
    "file.reveal" ExternalLink Window [] w::RevealFile, "Show in folder", "Показать в папке";
    "file.reveal-in-sidebar" FolderTree Window [] w::RevealInSidebar, "Show in side panel", "Показать в боковой панели";
    "file.copy-path" Copy Window [] w::CopyPath, "Copy path", "Скопировать путь";
    "file.import" FileInput Window [] w::Import, "Import…", "Импорт…";
    "file.export-html" FileCode Window [] w::ExportHtml, "Export to HTML…", "Экспорт в HTML…";
    "file.export-pdf" FileText Window ["ctrl-alt-e"] w::ExportPdf, "Export to PDF…", "Экспорт в PDF…";
    "file.export-pandoc" FileOutput Window [] w::ExportOther, "Export to another format…", "Экспорт в другой формат…";
    "file.print" Printer Window [] w::Print, "Print…", "Печать…";
    "file.preferences" Settings Window ["ctrl-,"] w::Preferences, "Settings…", "Настройки…";
    "file.close-tab" X Window ["ctrl-f4" "ctrl-w"] w::CloseTab, "Close tab", "Закрыть вкладку";
    "file.close-other-tabs" CopyX Window [] w::CloseOtherTabs, "Close other tabs", "Закрыть остальные вкладки";
    "file.close-window" SquareX Window ["ctrl-shift-w"] w::CloseWindow, "Close window", "Закрыть окно";
    "file.quit" LogOut Window ["ctrl-q"] w::Quit, "Quit", "Выход";

    "edit.undo" Undo2 Text ["ctrl-z"] e::Undo, "Undo", "Отменить";
    "edit.redo" Redo2 Text ["ctrl-shift-z" "ctrl-y"] e::Redo, "Redo", "Повторить";
    "edit.cut" Scissors Text ["shift-delete" "ctrl-x"] e::Cut, "Cut", "Вырезать";
    "edit.copy" Copy Text ["ctrl-insert" "ctrl-c"] e::Copy, "Copy", "Копировать";
    "edit.paste" ClipboardPaste Text ["shift-insert" "ctrl-v"] e::Paste, "Paste", "Вставить";
    "edit.copy-rich" Paintbrush Markdown ["ctrl-shift-c"] e::CopyRich, "Copy as rich text", "Копировать с оформлением";
    "edit.copy-html" CodeXml Markdown [] e::CopyHtml, "Copy as HTML", "Копировать как HTML";
    "edit.copy-table" Sheet Markdown [] e::CopyTable, "Copy table as CSV", "Копировать таблицу как CSV";
    "edit.paste-plain" ClipboardType Text ["ctrl-shift-v"] e::PastePlain, "Paste as plain text", "Вставить как простой текст";
    "edit.select-all" ScanText Text ["ctrl-a"] e::SelectAll, "Select all", "Выделить всё";
    "edit.duplicate" CopyPlus Markdown ["ctrl-alt-d"] e::DuplicateBlock, "Duplicate paragraph", "Дублировать абзац";
    "edit.create-paragraph" CornerDownLeft Markdown ["ctrl-shift-n"] e::CreateParagraph, "New paragraph below", "Новый абзац ниже";
    "edit.delete-paragraph" Trash Markdown ["ctrl-shift-d"] e::DeleteBlock, "Delete paragraph", "Удалить абзац";
    "edit.find" Search Window ["ctrl-f"] w::Find, "Find", "Найти";
    "edit.find-next" ArrowDown Window ["f3"] w::FindNext, "Find next", "Найти следующее";
    "edit.find-previous" ArrowUp Window ["shift-f3"] w::FindPrevious, "Find previous", "Найти предыдущее";
    "edit.replace" Replace Window ["ctrl-r" "ctrl-h"] w::Replace, "Replace", "Заменить";
    "edit.find-in-folder" TextSearch Window ["ctrl-shift-f"] w::ShowSearch, "Search in folder", "Найти в папке";
    "edit.comment" Code Text ["ctrl-/"] e::ToggleComment, "Toggle comment", "Закомментировать или вернуть";
    "edit.line-up" ArrowUp Text ["alt-up"] e::MoveLineUp, "Move line up", "Сдвинуть строку вверх";
    "edit.line-down" ArrowDown Text ["alt-down"] e::MoveLineDown, "Move line down", "Сдвинуть строку вниз";
    "edit.copy-line-up" CopyPlus Text ["shift-alt-up"] e::CopyLineUp, "Duplicate line up", "Дублировать строку выше";
    "edit.copy-line-down" CopyPlus Text ["shift-alt-down"] e::CopyLineDown, "Duplicate line down", "Дублировать строку ниже";
    "edit.caret-above" ChevronUp Text ["ctrl-alt-up"] e::CaretAbove, "Add caret above", "Ещё один курсор выше";
    "edit.caret-below" ChevronDown Text ["ctrl-alt-down"] e::CaretBelow, "Add caret below", "Ещё один курсор ниже";
    "edit.caret-lines" TextCursor Text ["shift-alt-i"] e::CaretInEveryLine, "Caret in every selected line", "Курсор в каждой выделенной строке";
    "edit.select-same" WholeWord Text ["alt-j"] e::SelectSame, "Select the next same word", "Выделить следующее такое же слово";
    "edit.select-every-same" ScanText Text ["ctrl-f2"] e::SelectEverySame, "Select every same word", "Выделить все такие же слова";
    "edit.delete-line" Trash Code ["ctrl-shift-k"] e::DeleteLine, "Delete line", "Удалить строку";
    "edit.select-word" ScanText Code ["ctrl-d"] e::SelectWord, "Select word, then the next same one", "Выделить слово, затем следующее такое же";
    "edit.select-line" ScanText Code ["ctrl-l"] e::SelectLine, "Select line", "Выделить строку";

    "paragraph.heading-1" Heading1 Markdown ["ctrl-alt-1"] e::Heading1, "Heading 1", "Заголовок 1";
    "paragraph.heading-2" Heading2 Markdown ["ctrl-alt-2"] e::Heading2, "Heading 2", "Заголовок 2";
    "paragraph.heading-3" Heading3 Markdown ["ctrl-alt-3"] e::Heading3, "Heading 3", "Заголовок 3";
    "paragraph.heading-4" Heading4 Markdown ["ctrl-alt-4"] e::Heading4, "Heading 4", "Заголовок 4";
    "paragraph.heading-5" Heading5 Markdown ["ctrl-alt-5"] e::Heading5, "Heading 5", "Заголовок 5";
    "paragraph.heading-6" Heading6 Markdown ["ctrl-alt-6"] e::Heading6, "Heading 6", "Заголовок 6";
    "paragraph.promote" ArrowUp Markdown ["ctrl-alt-="] e::Promote, "Promote heading", "Повысить заголовок";
    "paragraph.demote" ArrowDown Markdown ["ctrl-alt--"] e::Demote, "Demote heading", "Понизить заголовок";
    "paragraph.section-up" ArrowUpToLine Markdown ["ctrl-shift-up"] e::SectionUp, "Move section up", "Поднять раздел";
    "paragraph.section-down" ArrowDownToLine Markdown ["ctrl-shift-down"] e::SectionDown, "Move section down", "Опустить раздел";
    "paragraph.table" Table Markdown ["ctrl-shift-t"] e::InsertTable, "Table", "Таблица";
    "paragraph.table-from-text" TableProperties Markdown [] e::TableFromText, "Turn text into a table", "Сделать из текста таблицу";
    "paragraph.code" Braces Markdown ["ctrl-shift-k"] e::CodeBlock, "Code block", "Блок кода";
    "paragraph.quote" Quote Markdown ["ctrl-shift-q"] e::Quote, "Quote", "Цитата";
    "paragraph.note" Info Markdown [] e::AlertNote, "Note", "Заметка";
    "paragraph.tip" Lightbulb Markdown [] e::AlertTip, "Tip", "Совет";
    "paragraph.important" MessageSquareWarning Markdown [] e::AlertImportant, "Important", "Важно";
    "paragraph.warning" TriangleAlert Markdown [] e::AlertWarning, "Warning", "Внимание";
    "paragraph.caution" OctagonAlert Markdown [] e::AlertCaution, "Caution", "Осторожно";
    "paragraph.math" Sigma Markdown ["ctrl-alt-n"] e::MathBlock, "Formula block", "Блок формулы";
    "paragraph.html" CodeXml Markdown ["ctrl-alt-h"] e::HtmlBlock, "HTML block", "Блок HTML";
    "paragraph.ordered-list" ListOrdered Markdown ["ctrl-shift-7"] e::NumberList, "Numbered list", "Нумерованный список";
    "paragraph.bullet-list" List Markdown ["ctrl-shift-8"] e::BulletList, "Bulleted list", "Маркированный список";
    "paragraph.task-list" ListTodo Markdown ["ctrl-shift-9" "ctrl-alt-x"] e::TaskList, "Task list", "Список задач";
    "paragraph.loose-list" ListTree Markdown ["ctrl-alt-l"] e::LooseList, "Space between items", "Пустые строки между пунктами";
    "paragraph.finished-down" ListChecks Markdown [] e::FinishedDown, "Move finished tasks down", "Опустить выполненные";
    "paragraph.plain" Pilcrow Markdown ["ctrl-shift-0"] e::Paragraph, "Paragraph", "Обычный абзац";
    "paragraph.rule" Minus Markdown ["ctrl-shift-u"] e::InsertRule, "Divider", "Разделитель";
    "paragraph.front-matter" FileSliders Markdown ["ctrl-alt-y"] e::FrontMatter, "Front matter", "Свойства документа";
    "paragraph.toggle-task" SquareCheckBig Markdown ["ctrl-space"] e::ToggleTask, "Check off task", "Отметить задачу";

    "format.strong" Bold Markdown ["ctrl-b"] e::Strong, "Bold", "Жирный";
    "format.emphasis" Italic Markdown ["ctrl-i"] e::Emphasis, "Italic", "Курсив";
    "format.underline" Underline Markdown ["ctrl-u"] e::Underline, "Underline", "Подчёркнутый";
    "format.superscript" Superscript Markdown [] e::Superscript, "Superscript", "Верхний индекс";
    "format.subscript" Subscript Markdown [] e::Subscript, "Subscript", "Нижний индекс";
    "format.highlight" Highlighter Markdown ["ctrl-shift-h"] e::Highlight, "Highlight", "Маркер";
    "format.code" Code Markdown ["ctrl-`"] e::InlineCode, "Code", "Код";
    "format.math" Sigma Markdown ["ctrl-shift-m"] e::InlineMath, "Inline formula", "Формула в строке";
    "format.strike" Strikethrough Markdown ["ctrl-d"] e::Strike, "Strikethrough", "Зачёркнутый";
    "format.link" Link Markdown ["ctrl-l"] e::InsertLink, "Link", "Ссылка";
    "format.image" Image Markdown ["ctrl-shift-i"] e::InsertImage, "Image", "Картинка";
    "format.clear" RemoveFormatting Markdown ["ctrl-shift-r"] e::ClearFormat, "Clear formatting", "Убрать оформление";

    "window.minimize" Minimize Window ["ctrl-m"] w::MinimizeWindow, "Minimize", "Свернуть";
    "window.on-top" Pin Window [] w::ToggleOnTop, "Always on top", "Поверх всех окон";
    "window.zoom-in" ZoomIn Window [] w::LargerInterface, "Zoom in", "Увеличить интерфейс";
    "window.zoom-out" ZoomOut Window [] w::SmallerInterface, "Zoom out", "Уменьшить интерфейс";
    "window.zoom-reset" Scan Window [] w::NormalInterface, "Reset zoom", "Обычный размер интерфейса";
    "window.full-screen" Maximize Window ["f11"] w::FullScreen, "Full screen", "На весь экран";

    "theme.follow-system" Monitor Window [] w::FollowSystem, "Follow system", "Как в системе";
    "theme.choose" Palette Window [] w::PickTheme, "Choose a theme…", "Выбрать тему…";
    "theme.switch" SunMoon Window [] w::ToggleAppearance, "Switch light/dark", "Переключить светлую и тёмную";

    "view.menu" Menu Window ["f10"] w::ShowMenu, "Menu", "Меню";
    "view.commands" ListFilter Window ["f1" "ctrl-shift-p"] w::ShowCommands, "All commands", "Все команды";
    "view.reading" BookOpen Window ["ctrl-alt-r"] w::ToggleReading, "Reading mode", "Режим чтения";
    "view.source" CodeXml Window ["ctrl-e"] w::ToggleLive, "Markdown source", "Исходный текст";
    "view.typewriter" TextCursorInput Window ["ctrl-shift-g"] w::ToggleTypewriter, "Typewriter mode", "Режим печатной машинки";
    "view.focus" Focus Window ["ctrl-shift-j"] w::ToggleFocusMode, "Focus mode", "Фокус на абзаце";
    "view.sidebar" PanelLeft Window ["ctrl-j"] w::ToggleSidebar, "Side panel", "Боковая панель";
    "view.files" Folder Window ["ctrl-shift-e"] w::ShowFiles, "Files", "Файлы";
    "view.tab-bar" PanelTop Window ["ctrl-shift-b"] w::ToggleTabBar, "Tabs", "Вкладки";
    "view.toc" TableOfContents Window ["ctrl-k"] w::ToggleToc, "Contents", "Оглавление";
    "view.icons" PanelBottom Window [] w::ToggleIcons, "Panel icons", "Значки панели";
    "view.handles" GitCommitHorizontal Window [] w::ToggleHandles, "Handles on selected text", "Ручки у выделенного текста";
    "view.reload-images" ImageUp Window [] w::ReloadImages, "Reload images", "Обновить картинки";
    "view.wrap" TextWrap Window ["alt-z"] w::ToggleWrap, "Wrap long lines", "Переносить длинные строки";
    "view.line-numbers" Hash Window [] w::ToggleNumbers, "Line numbers", "Номера строк";
    "view.larger" AArrowUp Window ["ctrl-+" "ctrl-="] w::Larger, "Larger text", "Текст крупнее";
    "view.smaller" AArrowDown Window ["ctrl--"] w::Smaller, "Smaller text", "Текст мельче";
    "view.normal-size" ALargeSmall Window ["ctrl-0"] w::NormalSize, "Reset text size", "Обычный размер текста";
    "view.wider" ChevronsLeftRight Window [] w::Wider, "Wider column", "Колонка шире";
    "view.narrower" ChevronsRightLeft Window [] w::Narrower, "Narrower column", "Колонка уже";
    "view.fold-outline" ChevronsDownUp Window [] w::FoldOutline, "Collapse contents", "Свернуть оглавление";
    "view.unfold-outline" ChevronsUpDown Window [] w::UnfoldOutline, "Expand contents", "Развернуть оглавление";
    "view.fold" ChevronDown Markdown ["ctrl-shift-["] e::FoldSection, "Fold this section", "Свернуть раздел";
    "view.fold-all" ChevronsDownUp Markdown ["ctrl-alt-["] e::FoldAll, "Fold all sections", "Свернуть все разделы";
    "view.unfold-all" ChevronsUpDown Markdown ["ctrl-alt-]"] e::UnfoldAll, "Unfold all sections", "Развернуть все разделы";
    "view.direction" ArrowLeftRight Window [] w::ToggleDirection, "Right-to-left text", "Текст справа налево";
    "view.spelling" SpellCheck Window [] w::ToggleSpelling, "Check spelling", "Проверять правописание";

    "tabs.next" ArrowRight Window ["ctrl-pagedown" "ctrl-tab"] w::NextTab, "Next tab", "Следующая вкладка";
    "tabs.previous" ArrowLeft Window ["ctrl-pageup" "ctrl-shift-tab"] w::PreviousTab, "Previous tab", "Предыдущая вкладка";
    "tabs.keep" Pin Window [] w::KeepTab, "Keep tab open", "Закрепить вкладку";
    "tabs.close-saved" ListX Window [] w::CloseSavedTabs, "Close saved tabs", "Закрыть сохранённые вкладки";
    "tabs.close-all" CopyX Window [] w::CloseAllTabs, "Close all tabs", "Закрыть все вкладки";
    "tabs.to-window" AppWindow Window [] w::TabToNewWindow, "Move tab to a new window", "Перенести вкладку в новое окно";
    "tabs.reopen" RotateCcw Window ["ctrl-alt-t"] w::ReopenTab, "Reopen closed tab", "Вернуть закрытую вкладку";
    "tabs.1" Hash Window ["ctrl-1"] w::Tab1, "Tab 1", "Вкладка 1";
    "tabs.2" Hash Window ["ctrl-2"] w::Tab2, "Tab 2", "Вкладка 2";
    "tabs.3" Hash Window ["ctrl-3"] w::Tab3, "Tab 3", "Вкладка 3";
    "tabs.4" Hash Window ["ctrl-4"] w::Tab4, "Tab 4", "Вкладка 4";
    "tabs.5" Hash Window ["ctrl-5"] w::Tab5, "Tab 5", "Вкладка 5";
    "tabs.6" Hash Window ["ctrl-6"] w::Tab6, "Tab 6", "Вкладка 6";
    "tabs.7" Hash Window ["ctrl-7"] w::Tab7, "Tab 7", "Вкладка 7";
    "tabs.8" Hash Window ["ctrl-8"] w::Tab8, "Tab 8", "Вкладка 8";
    "tabs.9" Hash Window ["ctrl-9"] w::Tab9, "Tab 9", "Вкладка 9";
    "tabs.10" Hash Window [] w::Tab10, "Tab 10", "Вкладка 10";

    "go.line" Hash Window ["ctrl-g"] w::GoToLine, "Go to line…", "Перейти к строке…";
    "go.heading" Heading Window ["ctrl-shift-l"] w::GoToHeading, "Go to heading…", "Перейти к заголовку…";
    "go.links" Link Window ["ctrl-alt-b"] w::ShowLinksHere, "What links here…", "Что ссылается сюда…";

    "text.language" Braces Window [] w::PickLanguage, "File type…", "Тип файла…";
    "text.markdown" FileType Window [] w::TurnIntoMarkdown, "Turn on Markdown for this file", "Включить Markdown для этого файла";
    "text.json-apart" UnfoldVertical Window [] w::LayOutJson, "Lay out JSON line by line", "Разложить JSON по строкам";
    "text.json-line" FoldVertical Window [] w::JsonInOneLine, "Put JSON in one line", "Собрать JSON в одну строку";
    "text.encoding" Languages Window [] w::PickCharset, "Encoding…", "Кодировка…";
    "text.crlf" CornerDownLeft Window [] w::EndingCrlf, "Line endings: CRLF (Windows)", "Концы строк: CRLF (Windows)";
    "text.lf" ArrowDown Window [] w::EndingLf, "Line endings: LF (Linux and Mac)", "Концы строк: LF (Linux и Mac)";
    "text.trailing-newline" CornerDownLeft Window [] w::PickLastLine, "End of file…", "Конец файла…";
    "text.font" Type Window [] w::PickTextFont, "Text font…", "Шрифт текста…";
    "text.code-font" Type Window [] w::PickCodeFont, "Code font…", "Шрифт кода…";

    "help.guide" CircleQuestionMark Window [] w::ShowGuide, "How to use BoltText", "Как пользоваться BoltText";
    "help.markdown" FileType Window [] w::ShowMarkdownHelp, "Markdown cheat sheet", "Шпаргалка по Markdown";
    "help.keys" Keyboard Window [] w::ShowKeys, "Keyboard shortcuts", "Сочетания клавиш";
    "help.news" Sparkles Window [] w::ShowNews, "What’s new", "Что нового";
    "help.update" Download Window [] w::CheckForUpdates, "Check for updates", "Проверить обновления";
    "help.report" Bug Window [] w::ReportProblem, "Report a problem", "Сообщить о проблеме";
    "help.settings-file" FileBraces Window [] w::OpenSettingsFile, "Open the settings file", "Открыть файл настроек";
    "help.about" Info Window [] w::About, "About BoltText", "О программе";
}

/// A line of a menu.
pub enum Entry {
    Do(&'static str),
    Line,
    /// Its picture, its words in both languages, and what is in it.
    More(IconName, &'static str, &'static str, &'static [Entry]),
    /// Files and folders opened lately.
    Recent,
}

use Entry::{Do, Line, More, Recent};

/// The menus in the order MarkText has them.
pub static MENUS: &[(&str, &[Entry])] = &[
    (
        "file",
        &[
            Do("file.new-tab"),
            Do("file.new-window"),
            Line,
            Do("file.open"),
            Do("file.open-folder"),
            Do("file.quick-open"),
            Do("file.add-folder"),
            Do("file.close-folder"),
            More(
                IconName::RotateCcwClock,
                "Open recent",
                "Недавние",
                &[Recent, Line, Do("file.search-recent"), Do("file.clear-recent")],
            ),
            Line,
            Do("file.save"),
            Do("file.save-as"),
            Do("file.save-all"),
            Do("file.auto-save"),
            Do("file.reload"),
            Line,
            Do("file.move"),
            Do("file.rename"),
            Do("file.reveal"),
            Do("file.copy-path"),
            Line,
            Do("file.import"),
            More(
                IconName::FileOutput,
                "Export",
                "Экспорт",
                &[Do("file.export-html"), Do("file.export-pdf"), Do("file.export-pandoc")],
            ),
            Do("file.print"),
            Line,
            Do("file.close-tab"),
            Do("tabs.reopen"),
            Do("file.close-window"),
            Do("file.quit"),
        ],
    ),
    (
        "edit",
        &[
            Do("edit.undo"),
            Do("edit.redo"),
            Line,
            Do("edit.cut"),
            Do("edit.copy"),
            Do("edit.paste"),
            Line,
            Do("edit.copy-rich"),
            Do("edit.copy-html"),
            Do("edit.copy-table"),
            Do("edit.paste-plain"),
            Line,
            Do("edit.select-all"),
            More(
                IconName::TextCursor,
                "Several carets",
                "Несколько курсоров",
                &[
                    Do("edit.caret-above"),
                    Do("edit.caret-below"),
                    Do("edit.caret-lines"),
                    Line,
                    Do("edit.select-same"),
                    Do("edit.select-every-same"),
                ],
            ),
            Line,
            Do("edit.duplicate"),
            Do("edit.create-paragraph"),
            Do("edit.delete-paragraph"),
            Line,
            Do("edit.find"),
            Do("edit.find-next"),
            Do("edit.find-previous"),
            Do("edit.replace"),
            Do("edit.find-in-folder"),
            Line,
            More(
                IconName::CornerDownRight,
                "Go to",
                "Перейти",
                &[Do("go.line"), Do("go.heading"), Do("go.links"), Line, Do("tabs.next"), Do("tabs.previous")],
            ),
            More(IconName::CornerDownLeft, "Line endings", "Концы строк", &[Do("text.crlf"), Do("text.lf")]),
            Do("text.encoding"),
            Do("text.language"),
            More(IconName::Braces, "JSON", "JSON", &[Do("text.json-apart"), Do("text.json-line")]),
        ],
    ),
    (
        "paragraph",
        &[
            Do("paragraph.heading-1"),
            Do("paragraph.heading-2"),
            Do("paragraph.heading-3"),
            Do("paragraph.heading-4"),
            Do("paragraph.heading-5"),
            Do("paragraph.heading-6"),
            Line,
            Do("paragraph.promote"),
            Do("paragraph.demote"),
            Do("paragraph.section-up"),
            Do("paragraph.section-down"),
            Line,
            Do("paragraph.table"),
            Do("paragraph.table-from-text"),
            Do("paragraph.code"),
            Do("paragraph.quote"),
            More(
                IconName::Info,
                "Alerts",
                "Врезки",
                &[
                    Do("paragraph.note"),
                    Do("paragraph.tip"),
                    Do("paragraph.important"),
                    Do("paragraph.warning"),
                    Do("paragraph.caution"),
                ],
            ),
            Do("paragraph.math"),
            Do("paragraph.html"),
            Line,
            Do("paragraph.ordered-list"),
            Do("paragraph.bullet-list"),
            Do("paragraph.task-list"),
            Do("paragraph.loose-list"),
            Do("paragraph.finished-down"),
            Line,
            Do("paragraph.plain"),
            Do("paragraph.rule"),
            Do("paragraph.front-matter"),
        ],
    ),
    (
        "format",
        &[
            Do("format.strong"),
            Do("format.emphasis"),
            Do("format.underline"),
            Line,
            Do("format.superscript"),
            Do("format.subscript"),
            Do("format.highlight"),
            Line,
            Do("format.code"),
            Do("format.math"),
            Line,
            Do("format.strike"),
            Do("format.link"),
            Do("format.image"),
            Line,
            Do("format.clear"),
        ],
    ),
    (
        "window",
        &[
            Do("window.minimize"),
            Do("window.on-top"),
            Line,
            Do("window.zoom-in"),
            Do("window.zoom-out"),
            Do("window.zoom-reset"),
            Line,
            Do("window.full-screen"),
        ],
    ),
    ("theme", &[Do("theme.follow-system"), Do("theme.switch"), Do("theme.choose")]),
    (
        "view",
        &[
            Do("view.commands"),
            Line,
            Do("view.reading"),
            Do("view.source"),
            Do("view.typewriter"),
            Do("view.focus"),
            Line,
            Do("view.larger"),
            Do("view.smaller"),
            Do("view.normal-size"),
            Line,
            Do("view.sidebar"),
            Do("view.tab-bar"),
            Do("view.toc"),
            Do("view.icons"),
            Do("view.handles"),
            Line,
            Do("view.fold"),
            Do("view.fold-all"),
            Do("view.unfold-all"),
            Line,
            Do("view.wrap"),
            Do("view.line-numbers"),
            Do("view.spelling"),
            Do("view.direction"),
            Do("view.reload-images"),
        ],
    ),
    (
        "help",
        &[
            Do("help.guide"),
            Do("help.markdown"),
            Do("help.keys"),
            Line,
            Do("help.news"),
            Do("help.update"),
            Do("help.report"),
            Do("help.about"),
        ],
    ),
];

/// What most people come for, in the order they are likely to: these stand first in the list of all commands. Those of a
/// text with something selected come before the others there.
const OFTEN: &[&str] = &[
    "file.quick-open",
    "edit.find",
    "edit.find-in-folder",
    "file.save-as",
    "view.source",
    "view.reading",
    "view.sidebar",
    "view.toc",
    "go.heading",
    "go.line",
    "theme.choose",
    "file.export-pdf",
    "file.preferences",
];
const OFTEN_SELECTED: &[&str] =
    &["format.strong", "format.emphasis", "format.highlight", "format.link", "edit.copy-rich", "edit.select-same"];

/// All commands for the list of them: `lately` used ones, those that are likely, and then all others as the menus have them.
pub fn in_order(lately: &[String], selected: bool) -> Vec<&'static Command> {
    let likely = OFTEN_SELECTED.iter().filter(|_| selected).chain(OFTEN).copied();
    let mut all: Vec<&Command> = Vec::with_capacity(COMMANDS.len());
    for command in lately.iter().map(String::as_str).chain(likely).filter_map(by_id).chain(COMMANDS) {
        if command.is_here() && !all.iter().any(|c| c.id == command.id) {
            all.push(command);
        }
    }
    all
}

pub fn by_id(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

pub fn by_action(action: &dyn Action) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.action().partial_eq(action))
}

/// The keys of a Mac that are not those of Windows with ⌘ in place of Ctrl: what macOS keeps for itself (⌘H, ⇧⌘Q, ⌥⌘D, ⌘Space),
/// what everybody knows there (⌘G, ⌃⌘F), and digits with Shift, which are signs on many keyboards.
const MAC: &[(&str, &[&str])] = &[
    ("file.close-tab", &["cmd-w"]),
    ("edit.redo", &["cmd-shift-z"]),
    ("edit.cut", &["cmd-x"]),
    ("edit.copy", &["cmd-c"]),
    ("edit.paste", &["cmd-v"]),
    ("edit.duplicate", &["cmd-alt-shift-d"]),
    ("edit.find-next", &["cmd-g"]),
    ("edit.find-previous", &["cmd-shift-g"]),
    ("edit.replace", &["cmd-alt-f"]),
    ("edit.select-same", &["cmd-alt-g"]),
    ("edit.select-every-same", &["ctrl-cmd-g"]),
    ("paragraph.section-up", &["ctrl-cmd-up"]),
    ("paragraph.section-down", &["ctrl-cmd-down"]),
    ("paragraph.quote", &["cmd-alt-q"]),
    ("paragraph.html", &["cmd-alt-j"]),
    ("paragraph.ordered-list", &["cmd-alt-o"]),
    ("paragraph.bullet-list", &["cmd-alt-u"]),
    ("paragraph.task-list", &["cmd-alt-x"]),
    ("paragraph.plain", &["cmd-alt-0"]),
    ("paragraph.toggle-task", &["ctrl-enter"]),
    ("format.code", &["ctrl-`"]),
    ("window.full-screen", &["ctrl-cmd-f"]),
    ("view.menu", &[]),
    ("view.typewriter", &["cmd-alt-t"]),
    ("view.fold", &["cmd-alt-["]),
    ("view.fold-all", &["cmd-alt-{"]),
    ("view.unfold-all", &["cmd-alt-]"]),
    ("tabs.next", &["cmd-}", "ctrl-tab"]),
    ("tabs.previous", &["cmd-{", "ctrl-shift-tab"]),
    ("tabs.reopen", &["cmd-alt-shift-t"]),
    ("go.line", &["ctrl-g"]),
];

/// The keys a command has on a Mac.
pub fn mac_keys(command: &Command) -> Vec<String> {
    match MAC.iter().find(|(id, _)| *id == command.id) {
        Some((_, keys)) => keys.iter().map(|k| k.to_string()).collect(),
        None => command.usual.iter().map(|k| for_mac(k)).collect(),
    }
}

/// A key of Windows as a Mac has it: ⌘ in place of Ctrl, and ⌥ where whole words are meant.
pub fn for_mac(key: &str) -> String {
    match key.rsplit('-').next() {
        Some("tab" | "space") => key.to_string(),
        Some("left" | "right" | "backspace" | "delete") => key.replace("ctrl-", "alt-"),
        _ => key.replace("ctrl-", "cmd-"),
    }
}

/// What does on a Mac what this key does on Windows: the key of the same command, or the same one with ⌘.
pub fn same_on_mac(key: &str) -> String {
    let command = COMMANDS.iter().find(|c| c.usual.contains(&key));
    command.and_then(|c| mac_keys(c).pop()).unwrap_or_else(|| for_mac(key))
}

/// The same key on this system.
pub fn here(key: &str) -> String {
    if cfg!(target_os = "macos") { for_mac(key) } else { key.to_string() }
}

/// The same, for a key that is bound for good: GPUI wants its name for as long as the program runs. There are a few dozen.
pub fn here_for_good(key: &'static str) -> &'static str {
    if cfg!(target_os = "macos") { Box::leak(for_mac(key).into_boxed_str()) } else { key }
}

/// The system the keys are written for.
pub fn system() -> OperatingSystem {
    if cfg!(windows) {
        OperatingSystem::Windows
    } else if cfg!(target_os = "macos") {
        OperatingSystem::Mac
    } else {
        OperatingSystem::Linux
    }
}

/// "ctrl-shift-s" as a key press.
pub fn stroke(key: &str) -> Option<Keystroke> {
    Keystroke::parse_with_os(key, system()).ok()
}

/// Keys that move the cursor in every text on a Mac, besides those that Windows has too.
const FIXED_ON_MAC: &[&str] = &[
    "cmd-left",
    "cmd-right",
    "cmd-up",
    "cmd-down",
    "cmd-shift-left",
    "cmd-shift-right",
    "cmd-shift-up",
    "cmd-shift-down",
    "cmd-backspace",
];

/// Whether a key moves the cursor or edits the text, see `editor::keys::bind`. A command with it would never be heard, or
/// one could not write any more.
pub fn is_fixed(key: &str) -> bool {
    const FIXED: &[&str] = &[
        "ctrl-left",
        "ctrl-right",
        "ctrl-up",
        "ctrl-down",
        "ctrl-home",
        "ctrl-end",
        "ctrl-shift-left",
        "ctrl-shift-right",
        "ctrl-shift-home",
        "ctrl-shift-end",
        "ctrl-backspace",
        "ctrl-delete",
        "ctrl-enter",
        "ctrl-shift-enter",
        "ctrl-[",
        "ctrl-]",
    ];
    let more = if cfg!(target_os = "macos") { FIXED_ON_MAC } else { &[] };
    let mut fixed = FIXED.iter().map(|key| here(key)).chain(more.iter().map(|key| key.to_string()));
    stroke(key).is_some_and(|key| fixed.any(|fixed| stroke(&fixed).as_ref() == Some(&key)))
}

/// The keys the person has chosen, by the name of the command. An empty list: no key at all.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Keys(pub BTreeMap<String, Vec<String>>);

impl Global for Keys {}

impl Keys {
    pub fn of(&self, command: &Command) -> Vec<String> {
        match self.0.get(command.id) {
            Some(keys) => keys.clone(),
            None => command.keys(),
        }
    }

    /// The other command that has this key where `command` works.
    pub fn taken(&self, command: &Command, key: &str) -> Option<&'static Command> {
        let same = |a: &str, b: &str| stroke(a).is_some_and(|a| stroke(b) == Some(a));
        // What works in the window gives way to what works in a text.
        COMMANDS
            .iter()
            .filter(|c| c.id != command.id && c.place.meets(command.place))
            .filter(|c| (c.place == Place::Window) == (command.place == Place::Window))
            .find(|c| self.of(c).iter().any(|k| same(k, key)))
    }

    /// What lies in the folder of the settings, and whether it makes no sense and nobody has been told so yet: a copy beside it
    /// says that somebody has.
    pub fn load(folder: &Path) -> (Self, bool) {
        let file = folder.join("keys.json");
        let Ok(bytes) = settings::read_patiently(&file) else { return Default::default() };
        // Notepad may have put a mark in front.
        let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes));
        let makes_sense =
            text.trim().is_empty() || serde_json::from_str::<BTreeMap<String, serde_json::Value>>(&text).is_ok();
        let told = || std::fs::read(file.with_extension("damaged.json")).is_ok_and(|copy| copy == bytes);
        (Self::read(&text), !makes_sense && !told())
    }

    /// As it stands in `keys.json`: `{ "file.save": "ctrl-s" }`, several keys as a list, "" for none.
    pub fn read(text: &str) -> Self {
        let Ok(serde_json::Value::Object(all)) = serde_json::from_str(text) else { return Self::default() };
        let list = |value: serde_json::Value| -> Option<Vec<String>> {
            match value {
                serde_json::Value::String(key) if key.is_empty() => Some(Vec::new()),
                serde_json::Value::String(key) => Some(vec![key]),
                serde_json::Value::Array(keys) => keys.into_iter().map(|k| k.as_str().map(String::from)).collect(),
                _ => None,
            }
        };
        let good = |keys: &Vec<String>| keys.iter().all(|k| stroke(k).is_some());
        let known = all.into_iter().filter(|(id, _)| by_id(id).is_some());
        Self(known.filter_map(|(id, value)| Some((id, list(value).filter(good)?))).collect())
    }

    pub fn write(&self) -> String {
        let value = |keys: &Vec<String>| match keys.as_slice() {
            [] => serde_json::Value::from(""),
            [one] => serde_json::Value::from(one.as_str()),
            many => serde_json::Value::from(many.to_vec()),
        };
        let all: serde_json::Map<_, _> = self.0.iter().map(|(id, keys)| (id.clone(), value(keys))).collect();
        serde_json::to_string_pretty(&all).unwrap_or_default()
    }
}

/// What a key does. One with a sign on it is meant by its place too: with the Russian keyboard on, the key of the comma
/// writes б, and Ctrl with it is still the same shortcut.
#[derive(Default)]
pub struct Bindings {
    places: Vec<KeyBinding>,
    signs: Vec<KeyBinding>,
}

impl Bindings {
    pub fn put(&mut self, key: &str, action: &dyn Action, context: &str, cx: &App) {
        let context = KeyBindingContextPredicate::parse(context).map(Rc::new).ok();
        let load = |place| KeyBinding::load(key, action.boxed_clone(), context.clone(), place, None, cx).ok();
        let is_sign = |key: &str| key.chars().count() == 1 && !key.chars().all(char::is_alphabetic);
        // A Mac sees to that itself.
        if !cfg!(target_os = "macos") && stroke(key).is_some_and(|stroke| is_sign(&stroke.key)) {
            self.places.extend(load(true));
        }
        self.signs.extend(load(false));
    }

    /// Later ones win: where a sign has a key of its own on this keyboard, that is the one.
    pub fn bind(self, cx: &mut App) {
        cx.bind_keys(self.places.into_iter().chain(self.signs));
    }
}

/// The keyboards the keys are bound for. Another one adds its own; going back and forth between two adds nothing.
#[derive(Default)]
struct Keyboards(HashSet<String>);

impl Global for Keyboards {}

/// The keys follow when somebody switches to another keyboard.
pub fn follow_keyboard(cx: &mut App) {
    cx.on_keyboard_layout_change(|cx| {
        let id = cx.keyboard_layout().id().to_string();
        if cx.default_global::<Keyboards>().0.insert(id) {
            let keys = cx.try_global::<Keys>().cloned().unwrap_or_default();
            crate::editor::keys::bind_signs(cx);
            put_in_force(&keys, cx);
        }
    })
    .detach();
}

/// Puts the keys in force, in place of the ones before.
pub fn bind(keys: Keys, cx: &mut App) {
    let mut before = Bindings::default();
    // Later ones win. What was in force before is taken back first.
    if let Some(old) = cx.try_global::<Keys>().cloned() {
        for command in COMMANDS {
            for key in old.of(command) {
                before.put(&key, &gpui_kit::NoAction, command.place.context(), cx);
            }
        }
    }
    before.bind(cx);
    let id = cx.keyboard_layout().id().to_string();
    cx.set_global(Keyboards(HashSet::from([id])));
    put_in_force(&keys, cx);
    cx.set_global(keys);
}

fn put_in_force(keys: &Keys, cx: &mut App) {
    let mut bindings = Bindings::default();
    for of_window in [true, false] {
        for command in COMMANDS.iter().filter(|c| (c.place == Place::Window) == of_window) {
            let all = keys.of(command);
            // Our own menus show the last one that is bound, and the menu bar of a Mac shows the first.
            let shown = all.last().filter(|_| cfg!(target_os = "macos") && all.len() > 1);
            for key in shown.into_iter().chain(&all) {
                bindings.put(key, &*command.action(), command.place.context(), cx);
            }
        }
    }
    bindings.bind(cx);
}

/// The key of a command as it is written on the keyboard.
pub fn shown_key(command: &Command, cx: &App) -> SharedString {
    let keys = cx.try_global::<Keys>().map_or_else(|| Keys::default().of(command), |keys| keys.of(command));
    keys.last().map(|key| written(key)).unwrap_or_default()
}

pub fn written(key: &str) -> SharedString {
    match stroke(key) {
        Some(stroke) => gpui_kit::component::kbd::Kbd::format(&stroke).into(),
        None => key.to_string().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_stands_alone() {
        let ids: HashSet<&str> = COMMANDS.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), COMMANDS.len());
        for command in COMMANDS {
            assert!(command.keys().iter().all(|k| stroke(k).is_some()), "{}", command.id);
            assert_ne!(group_title(command.group()), "", "{}", command.id);
            assert_eq!(by_action(&*command.action()).map(|c| c.id), Some(command.id));
        }
    }

    #[test]
    fn every_command_has_its_picture() {
        use gpui_kit::AssetSource as _;
        for command in COMMANDS {
            let found = crate::ui::Assets.load(&command.icon.path());
            assert!(found.is_ok_and(|picture| picture.is_some()), "{} is to be listed in ui.rs", command.id);
        }
    }

    #[test]
    fn no_key_is_given_twice() {
        let keys = Keys::default();
        for command in COMMANDS {
            for key in command.keys() {
                assert!(!is_fixed(&key), "{} {key}", command.id);
                assert_eq!(keys.taken(command, &key).map(|c| c.id), None, "{} {key}", command.id);
            }
        }
    }

    #[test]
    fn the_keys_of_a_mac_are_its_own() {
        assert!(MAC.iter().all(|(id, _)| by_id(id).is_some()));
        let mut all: Vec<(&Command, Keystroke)> = Vec::new();
        for command in COMMANDS {
            for key in mac_keys(command) {
                let stroke = Keystroke::parse_with_os(&key, OperatingSystem::Mac).expect(&key);
                // Hiding, hiding others, signing out, Spotlight, the Dock.
                assert!(
                    !["cmd-h", "cmd-alt-h", "cmd-shift-q", "cmd-space", "cmd-alt-d"].contains(&key.as_str()),
                    "{key}"
                );
                assert!(!FIXED_ON_MAC.contains(&key.as_str()), "{} {key} moves the cursor", command.id);
                let window = command.place == Place::Window;
                let same = |c: &Command| (c.place == Place::Window) == window && c.place.meets(command.place);
                let other = all.iter().find(|(c, s)| *s == stroke && same(c));
                assert_eq!(other.map(|(c, _)| c.id), None, "{} {key}", command.id);
                all.push((command, stroke));
            }
        }
        assert_eq!(["ctrl-s", "ctrl-shift-left", "ctrl-tab"].map(for_mac), ["cmd-s", "alt-shift-left", "ctrl-tab"]);
    }

    #[test]
    fn menus_speak_of_commands_that_exist() {
        fn check(entries: &[Entry], seen: &mut Vec<&'static str>) {
            for entry in entries {
                match entry {
                    Do(id) => {
                        assert!(by_id(id).is_some(), "{id}");
                        seen.push(id);
                    }
                    More(_, _, _, inside) => check(inside, seen),
                    _ => {}
                }
            }
        }
        let mut seen = Vec::new();
        MENUS.iter().for_each(|(group, entries)| {
            assert!(COMMANDS.iter().any(|c| c.group() == *group), "{group}");
            check(entries, &mut seen);
        });
        assert_eq!(seen.iter().collect::<HashSet<_>>().len(), seen.len(), "nothing stands in two places");
    }

    #[test]
    fn what_was_used_lately_stands_first() {
        let ids = |lately: &[&str], selected| {
            let lately: Vec<String> = lately.iter().map(|id| id.to_string()).collect();
            in_order(&lately, selected).iter().map(|c| c.id).collect::<Vec<_>>()
        };
        let all = ids(&["view.wrap", "gone.long-ago", "edit.find"], false);
        assert_eq!(all[..3], ["view.wrap", "edit.find", "file.quick-open"]);
        assert_eq!(all.len(), COMMANDS.iter().filter(|c| c.is_here()).count(), "each of them once");
        assert_eq!(ids(&[], true)[0], "format.strong");
        assert!(OFTEN.iter().chain(OFTEN_SELECTED).all(|id| by_id(id).is_some()));
    }

    #[test]
    fn damaged_keys_are_told_of_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("keys.json");
        assert_eq!(Keys::load(dir.path()), (Keys::default(), false), "there are none");
        std::fs::write(&file, "\u{FEFF}{ \"file.save\": \"f7\" }").unwrap();
        let (keys, damaged) = Keys::load(dir.path());
        assert_eq!((keys.of(by_id("file.save").unwrap()), damaged), (vec!["f7".to_string()], false));
        for text in ["{ \"file.save\": \"f7\"", "[1]"] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Keys::load(dir.path()), (Keys::default(), true), "{text}");
            settings::lay_aside(&file);
            assert_eq!(std::fs::read_to_string(dir.path().join("keys.damaged.json")).unwrap(), text);
            assert_eq!(Keys::load(dir.path()), (Keys::default(), false), "{text}");
        }
    }

    #[test]
    fn chosen_keys_are_kept() {
        let text = r#"{ "file.save": "ctrl-alt-shift-s", "edit.find": "", "edit.undo": ["f7", "ctrl-z"], "no.such": "a", "file.open": 5 }"#;
        let keys = Keys::read(text);
        assert_eq!(keys.0.len(), 3);
        assert_eq!(keys.of(by_id("edit.find").unwrap()), Vec::<String>::new());
        assert_eq!(keys.of(by_id("file.open").unwrap()), [here("ctrl-o")]);
        assert_eq!(Keys::read(&keys.write()), keys);
        assert_eq!(
            keys.taken(by_id("file.save").unwrap(), "f7").map(|c| c.id),
            None,
            "a text and a window may share a key"
        );
        assert_eq!(keys.taken(by_id("edit.redo").unwrap(), "f7").map(|c| c.id), Some("edit.undo"));
    }
}

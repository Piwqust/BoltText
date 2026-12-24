//! Every setting once: where it stands, its words, and how it is read and written.

use super::Page;
use crate::{
    controls::Range,
    i18n::t,
    settings::{Appearance, LastLine, PictureTo, Rail, Settings, SortBy, Startup},
};

/// English and Russian.
pub type Words = (&'static str, &'static str);

pub enum Control {
    Switch(fn(&Settings) -> bool, fn(&mut Settings, bool)),
    /// One of several.
    Choice(&'static [Words], fn(&Settings) -> usize, fn(&mut Settings, usize)),
    /// One of a few, side by side.
    Segments(&'static [Words], fn(&Settings) -> usize, fn(&mut Settings, usize)),
    Number(Range, fn(&Settings) -> f32, fn(&mut Settings, f32)),
    /// Several words with commas between them.
    List(Words, fn(&Settings) -> &Vec<String>, fn(&mut Settings, Vec<String>)),
    /// A path; the button beside it looks for a folder or for a file.
    Path {
        folder: bool,
        hint: Words,
        get: fn(&Settings) -> String,
        set: fn(&mut Settings, String),
    },
    /// Cards of the light or the dark themes.
    Themes {
        dark: bool,
    },
    /// A font of this computer; for code or for text.
    Font {
        code: bool,
    },
    Charset,
    /// Languages the speller of Windows has dictionaries for.
    Spelling,
    /// A style sheet, several lines.
    Css,
    /// Where all of this is written.
    File,
    /// Getting ready when the person signs in. Windows keeps this, not the settings.
    SignIn,
    /// Which files open in Letterpin. Windows keeps this too.
    Defaults,
}

pub struct Row {
    pub page: Page,
    pub group: Words,
    pub name: Words,
    /// "" where the name says it all.
    pub about: Words,
    pub control: Control,
    /// Whether it means anything now.
    pub counts: fn(&Settings) -> bool,
}

impl Row {
    pub fn name(&self) -> &'static str {
        t(self.name.0, self.name.1)
    }

    /// In both languages: somebody may know the word from another program.
    pub fn fits(&self, query: &str) -> bool {
        let page = self.page.words();
        let all = [self.name.0, self.name.1, self.about.0, self.about.1, self.group.0, self.group.1, page.0, page.1];
        let all = all.join(" ").to_lowercase();
        query.split_whitespace().all(|word| all.contains(&word.to_lowercase()))
    }

    /// Whether this system has it.
    pub fn is_here(&self) -> bool {
        !matches!(self.control, Control::Defaults) || crate::win::can_be_default()
    }

    /// Takes this setting from `from`.
    pub fn copy(&self, from: &Settings, to: &mut Settings) {
        match &self.control {
            Control::Switch(get, set) => set(to, get(from)),
            Control::Choice(_, get, set) | Control::Segments(_, get, set) => set(to, get(from)),
            Control::Number(_, get, set) => set(to, get(from)),
            Control::Path { get, set, .. } => set(to, get(from)),
            Control::List(_, get, set) => set(to, get(from).clone()),
            Control::Themes { dark: true } => to.dark_theme = from.dark_theme.clone(),
            Control::Themes { dark: false } => to.light_theme = from.light_theme.clone(),
            Control::Font { code: true } => to.code_font = from.code_font.clone(),
            Control::Font { code: false } => to.text_font = from.text_font.clone(),
            Control::Charset => to.new_charset = from.new_charset.clone(),
            Control::Spelling => to.spelling_languages = from.spelling_languages.clone(),
            Control::Css => to.export_css = from.export_css.clone(),
            Control::File | Control::SignIn | Control::Defaults => {}
        }
    }
}

const NONE: Words = ("", "");

const fn always(_: &Settings) -> bool {
    true
}

const fn row(page: Page, group: Words, name: Words, about: Words, control: Control) -> Row {
    Row { page, group, name, about, control, counts: always }
}

impl Row {
    const fn only(mut self, counts: fn(&Settings) -> bool) -> Self {
        self.counts = counts;
        self
    }
}

macro_rules! switch {
    ($field:ident) => {
        Control::Switch(|s| s.$field, |s, on| s.$field = on)
    };
}

macro_rules! number {
    ($field:ident, $from:literal, $to:literal, $step:literal, $unit:literal) => {
        Control::Number(Range::new($from, $to, $step, $unit), |s| s.$field, |s, v| s.$field = v)
    };
}

/// One value of a setting for each of the words.
macro_rules! one_of {
    ($kind:ident $field:ident [$($words:expr => $value:expr),* $(,)?]) => {
        Control::$kind(
            &[$($words),*],
            |s| [$($value),*].iter().position(|v| *v == s.$field).unwrap_or(0),
            |s, n| s.$field = [$($value),*].into_iter().nth(n).unwrap_or_else(|| Settings::default().$field),
        )
    };
}

const LANGUAGE: Words = ("Language", "Язык");
const START: Words = ("Start", "Запуск");
const OPENING: Words = ("Opening", "Открытие");
const PANEL: Words = ("Side panel", "Боковая панель");
const CONTENTS: Words = ("Table of contents", "Оглавление");
const FILE: Words = ("Settings file", "Файл настроек");
const THEME: Words = ("Theme", "Тема");
const WINDOW: Words = ("Window", "Окно");
const MOTION: Words = ("Motion", "Движение");
const TEXT: Words = ("Text", "Текст");
const CODE: Words = ("Code and plain text", "Код и простой текст");
const VIEW: Words = ("View", "Вид");
const TYPING: Words = ("Typing", "Набор");
const TAB: Words = ("Tab key", "Клавиша Tab");
const BLOCKS: Words = ("Code blocks", "Блоки кода");
const HINTS: Words = ("Hints", "Подсказки");
const SPELLING: Words = ("Spelling", "Правописание");
const SAVING: Words = ("Saving", "Сохранение");
const NEW: Words = ("New files", "Новые файлы");
const CHARSET: Words = ("Encoding", "Кодировка");
const SEARCH: Words = ("Search in folder", "Поиск в папке");
const WRITING: Words = ("How Letterpin writes", "Как пишет Letterpin");
const MARKS: Words = ("Beyond plain Markdown", "Дополнения к Markdown");
const PICTURES: Words = ("Pictures", "Картинки");
const EXPORT: Words = ("Export", "Экспорт");

pub static ROWS: &[Row] = &[
    // ---- general
    row(
        Page::General,
        LANGUAGE,
        ("Interface language", "Язык интерфейса"),
        NONE,
        one_of!(Choice language [
            ("As in Windows", "Как в Windows") => None,
            ("Русский", "Русский") => Some("ru".to_string()),
            ("English", "English") => Some("en".to_string()),
        ]),
    ),
    row(
        Page::General,
        START,
        ("When Letterpin starts", "При запуске"),
        NONE,
        one_of!(Choice startup [
            ("Open what was open", "Открыть, что было открыто") => Startup::Last,
            ("Open a folder", "Открыть папку") => Startup::Folder,
            ("Start with a blank page", "Начать с чистой страницы") => Startup::Blank,
        ]),
    ),
    row(
        Page::General,
        START,
        ("Folder", "Папка"),
        NONE,
        Control::Path {
            folder: true,
            hint: ("Not chosen", "Не выбрана"),
            get: |s| s.startup_folder.clone(),
            set: |s, v| s.startup_folder = v,
        },
    )
    .only(|s| s.startup == Startup::Folder),
    row(
        Page::General,
        START,
        ("Keep ready after closing", "Оставаться наготове"),
        (
            "The closed window leaves Letterpin in memory, so the next file opens at once.",
            "После закрытия окна Letterpin остаётся в памяти, и следующий файл открывается сразу.",
        ),
        switch!(stay_ready),
    ),
    row(
        Page::General,
        START,
        ("Start with Windows", "Готовиться при входе в Windows"),
        (
            "The first file of the day opens at once too. No window appears.",
            "Тогда и первый файл за день откроется сразу. Окно не появляется.",
        ),
        Control::SignIn,
    )
    .only(|s| s.stay_ready),
    row(
        Page::General,
        START,
        ("Files that open in Letterpin", "Какие файлы открывать в Letterpin"),
        ("Windows keeps this list.", "Этот список хранит Windows."),
        Control::Defaults,
    ),
    row(
        Page::General,
        OPENING,
        ("Open files for", "Открывать файлы для"),
        NONE,
        one_of!(Segments open_for_reading [("Editing", "Правки") => false, ("Reading", "Чтения") => true]),
    ),
    row(Page::General, OPENING, ("Files in a new window", "Файлы — в новом окне"), NONE, switch!(files_in_new_window)),
    row(
        Page::General,
        OPENING,
        ("Folders in a new window", "Папки — в новом окне"),
        NONE,
        switch!(folders_in_new_window),
    ),
    row(Page::General, OPENING, ("Show tabs", "Показывать вкладки"), NONE, switch!(tab_bar)),
    row(
        Page::General,
        OPENING,
        ("Preview tab", "Одна вкладка для просмотра"),
        (
            "A file chosen in the side panel takes the place of the one before, until you write in it.",
            "Файл из боковой панели встаёт на место предыдущего, пока вы в нём ничего не изменили.",
        ),
        switch!(preview_tabs),
    ),
    row(Page::General, PANEL, ("Show the side panel", "Показывать боковую панель"), NONE, switch!(sidebar)),
    row(
        Page::General,
        PANEL,
        ("List open files", "Список открытых файлов"),
        ("When tabs are not shown.", "Когда вкладки не показаны."),
        switch!(opened_files),
    )
    .only(|s| !s.tab_bar),
    row(
        Page::General,
        PANEL,
        ("Follow the open file", "Следовать за открытым файлом"),
        ("The tree unfolds down to it.", "Дерево раскрывается до него."),
        switch!(reveal_active),
    ),
    row(
        Page::General,
        PANEL,
        ("Sort files by", "Сортировать файлы"),
        NONE,
        one_of!(Choice sort_by [
            ("Name", "По имени") => SortBy::Name,
            ("Date created", "По дате создания") => SortBy::Created,
            ("Date changed", "По дате изменения") => SortBy::Modified,
        ]),
    ),
    row(Page::General, PANEL, ("In reverse order", "В обратном порядке"), NONE, switch!(sort_descending)),
    row(
        Page::General,
        PANEL,
        ("Hide these files", "Не показывать"),
        ("Names and patterns as in .gitignore, with commas.", "Имена и шаблоны, как в .gitignore, через запятую."),
        Control::List(("node_modules, *.tmp", "node_modules, *.tmp"), |s| &s.excluded, |s, v| s.excluded = v),
    ),
    row(Page::General, CONTENTS, ("Show beside the text", "Показывать рядом с текстом"), NONE, switch!(toc)),
    row(
        Page::General,
        CONTENTS,
        ("Side", "Сторона"),
        NONE,
        one_of!(Segments toc_right [("Left", "Слева") => false, ("Right", "Справа") => true]),
    ),
    row(Page::General, CONTENTS, ("Wrap long headings", "Переносить длинные заголовки"), NONE, switch!(toc_wrap)),
    row(
        Page::General,
        FILE,
        ("Settings file", "Где лежат настройки"),
        ("They can be copied to another computer.", "Их можно перенести на другой компьютер."),
        Control::File,
    ),
    // ---- appearance
    row(
        Page::Look,
        THEME,
        ("Colours", "Цвета"),
        NONE,
        one_of!(Segments appearance [
            ("As in Windows", "Как в Windows") => Appearance::System,
            ("Light", "Светлые") => Appearance::Light,
            ("Dark", "Тёмные") => Appearance::Dark,
        ]),
    ),
    row(Page::Look, THEME, ("Light theme", "Светлая тема"), NONE, Control::Themes { dark: false }),
    row(Page::Look, THEME, ("Dark theme", "Тёмная тема"), NONE, Control::Themes { dark: true }),
    row(
        Page::Look,
        WINDOW,
        ("Interface size", "Размер интерфейса"),
        NONE,
        Control::Number(
            Range::new(75.0, 200.0, 5.0, "%"),
            |s| (s.interface_zoom * 100.0).round(),
            |s, v| s.interface_zoom = v / 100.0,
        ),
    ),
    row(Page::Look, WINDOW, ("Hide the scroll bar", "Скрывать полосу прокрутки"), NONE, switch!(hide_scrollbar)),
    row(
        Page::Look,
        WINDOW,
        ("Icons on the left", "Значки слева"),
        (
            "Files, finding, contents, theme, settings. Beside an open panel they are always there.",
            "Файлы, поиск, оглавление, тема, настройки. Рядом с открытой панелью они видны всегда.",
        ),
        one_of!(Choice rail [
            ("Appear at the edge", "Всплывают у края") => Rail::Edge,
            ("Always shown", "Видны всегда") => Rail::Always,
            ("Hidden", "Спрятаны") => Rail::Hidden,
        ]),
    ),
    row(
        Page::Look,
        MOTION,
        ("Animation", "Анимация"),
        ("Panels, menus and cards come and go softly.", "Панели, меню и карточки появляются мягко."),
        switch!(animations),
    ),
    row(
        Page::Look,
        MOTION,
        ("Animated cursor", "Плавный курсор"),
        (
            "It slides to its next place. A selection never waits for it.",
            "Скользит к новому месту. При выделении не отстаёт.",
        ),
        switch!(caret_glide),
    )
    .only(|s| s.animations),
    row(Page::Look, MOTION, ("Smooth scrolling", "Плавная прокрутка"), NONE, switch!(smooth_scrolling)),
    row(Page::Look, TEXT, ("Font", "Шрифт"), NONE, Control::Font { code: false }),
    row(Page::Look, TEXT, ("Size", "Размер"), NONE, number!(text_size, 9.0, 48.0, 1.0, "px")),
    row(Page::Look, TEXT, ("Line height", "Высота строки"), NONE, number!(line_height, 1.1, 2.6, 0.1, "")),
    row(
        Page::Look,
        TEXT,
        ("Text width", "Ширина колонки"),
        ("Text no wider than this is easier to read.", "Текст не шире этого легче читать."),
        number!(text_width, 320.0, 4000.0, 20.0, "px"),
    ),
    row(Page::Look, CODE, ("Font", "Шрифт"), NONE, Control::Font { code: true }),
    row(Page::Look, CODE, ("Size", "Размер"), NONE, number!(code_size, 8.0, 48.0, 1.0, "px")),
    row(Page::Look, CODE, ("Wrap long lines", "Переносить длинные строки"), NONE, switch!(wrap)),
    row(Page::Look, CODE, ("Line numbers", "Номера строк"), NONE, switch!(line_numbers)),
    // ---- editing
    row(
        Page::Writing,
        VIEW,
        ("Hide Markdown syntax", "Скрывать разметку Markdown"),
        (
            "They come out when the caret stands beside them. Otherwise the source is shown.",
            "Знаки появляются, когда рядом курсор. Иначе показывается исходник.",
        ),
        switch!(live),
    ),
    row(
        Page::Writing,
        VIEW,
        ("Typewriter mode", "Печатная машинка"),
        ("The line you write stays in the middle.", "Строка, которую вы пишете, остаётся посередине."),
        switch!(typewriter),
    ),
    row(
        Page::Writing,
        VIEW,
        ("Focus mode", "Фокус на абзаце"),
        ("All other paragraphs turn pale.", "Остальные абзацы бледнеют."),
        switch!(focus),
    ),
    row(Page::Writing, VIEW, ("Text from right to left", "Текст справа налево"), NONE, switch!(right_to_left)),
    row(Page::Writing, TYPING, ("Close brackets", "Закрывать скобки"), NONE, switch!(pair_brackets)),
    row(Page::Writing, TYPING, ("Close quotes", "Закрывать кавычки"), NONE, switch!(pair_quotes)),
    row(
        Page::Writing,
        TYPING,
        ("Close Markdown syntax", "Закрывать знаки Markdown"),
        ("Stars, underscores, backticks.", "Звёздочки, подчёркивания, обратные апострофы."),
        switch!(pair_marks),
    ),
    row(
        Page::Writing,
        TYPING,
        ("Tick a task when all its parts are done", "Отмечать задачу, когда готовы все её части"),
        NONE,
        switch!(link_tasks),
    ),
    row(
        Page::Writing,
        TAB,
        ("Indent", "Отступ"),
        NONE,
        Control::Number(Range::new(1.0, 16.0, 1.0, ""), |s| s.tab_size as f32, |s, v| s.tab_size = v as usize),
    ),
    row(
        Page::Writing,
        TAB,
        ("Insert a tab, not spaces", "Вставлять табуляцию, а не пробелы"),
        NONE,
        switch!(real_tabs),
    ),
    row(Page::Writing, BLOCKS, ("Line numbers", "Номера строк"), NONE, switch!(code_numbers)),
    row(Page::Writing, BLOCKS, ("Wrap long lines", "Переносить длинные строки"), NONE, switch!(wrap_code)),
    row(
        Page::Writing,
        HINTS,
        ("“Type / to insert” in an empty line", "«Нажмите / для вставки» в пустой строке"),
        NONE,
        switch!(insert_hint),
    ),
    row(Page::Writing, HINTS, ("Buttons at a link", "Кнопки у ссылки"), NONE, switch!(link_popup)),
    row(
        Page::Writing,
        SPELLING,
        ("Check spelling", "Проверять правописание"),
        (
            "With the dictionaries of Windows. The text stays on this computer.",
            "По словарям Windows. Текст не покидает компьютер.",
        ),
        switch!(spelling),
    ),
    row(
        Page::Writing,
        SPELLING,
        ("Languages", "Языки"),
        ("None chosen: those of Windows.", "Если не выбраны — как в Windows."),
        Control::Spelling,
    )
    .only(|s| s.spelling),
    // ---- files
    row(
        Page::Files,
        SAVING,
        ("Save automatically", "Автосохранение"),
        (
            "Without it nothing is lost either: Letterpin keeps drafts.",
            "Без него тоже ничего не пропадёт: Letterpin хранит черновики.",
        ),
        switch!(auto_save),
    ),
    row(
        Page::Files,
        SAVING,
        ("Wait after the last letter", "Пауза после последней буквы"),
        NONE,
        number!(auto_save_delay, 0.5, 600.0, 0.5, "s"),
    )
    .only(|s| s.auto_save),
    row(
        Page::Files,
        SAVING,
        ("End of file", "Конец файла"),
        ("What to do with empty lines there when saving.", "Что делать с пустыми строками в конце при сохранении."),
        one_of!(Choice last_line [
            ("Leave as it is", "Оставить как есть") => LastLine::Keep,
            ("One line break", "Один перенос строки") => LastLine::One,
            ("No line break", "Без переноса строки") => LastLine::None,
        ]),
    ),
    row(
        Page::Files,
        NEW,
        ("Line endings", "Концы строк"),
        NONE,
        one_of!(Choice new_ending [
            ("As in Windows (CRLF)", "Как в Windows (CRLF)") => None,
            ("CRLF", "CRLF") => Some("CRLF".to_string()),
            ("LF (Linux and Mac)", "LF (Linux и Mac)") => Some("LF".to_string()),
        ]),
    ),
    row(Page::Files, NEW, ("Encoding", "Кодировка"), NONE, Control::Charset),
    row(
        Page::Files,
        CHARSET,
        ("Recognise the encoding", "Определять кодировку"),
        (
            "Old files without a mark of their encoding are read as they were written.",
            "Старые файлы без пометки о кодировке читаются так, как были записаны.",
        ),
        switch!(guess_charset),
    ),
    row(Page::Files, SEARCH, ("Search hidden files", "Искать в скрытых файлах"), NONE, switch!(search_hidden)),
    row(
        Page::Files,
        SEARCH,
        ("Search what .gitignore excludes", "Искать и в том, что исключает .gitignore"),
        NONE,
        switch!(search_ignored),
    ),
    row(
        Page::Files,
        SEARCH,
        ("Skip in search", "Не искать в"),
        ("Names and patterns, with commas.", "Имена и шаблоны через запятую."),
        Control::List(("dist, *.min.js", "dist, *.min.js"), |s| &s.search_excluded, |s, v| s.search_excluded = v),
    ),
    // ---- Markdown
    row(
        Page::Markdown,
        WRITING,
        ("List marker", "Знак списка"),
        NONE,
        one_of!(Segments bullet [
            ("-", "-") => "-".to_string(),
            ("*", "*") => "*".to_string(),
            ("+", "+") => "+".to_string(),
        ]),
    ),
    row(
        Page::Markdown,
        WRITING,
        ("Number marker", "Знак после номера"),
        NONE,
        one_of!(Segments number_mark [("1.", "1.") => ".".to_string(), ("1)", "1)") => ")".to_string()]),
    ),
    row(
        Page::Markdown,
        WRITING,
        ("Empty lines between items", "Пустые строки между пунктами"),
        NONE,
        switch!(loose_lists),
    ),
    row(
        Page::Markdown,
        WRITING,
        ("Front matter", "Свойства документа"),
        NONE,
        one_of!(Choice front_matter [
            ("YAML, between ---", "YAML, между ---") => "---".to_string(),
            ("TOML, between +++", "TOML, между +++") => "+++".to_string(),
            ("JSON, between ;;;", "JSON, между ;;;") => ";;;".to_string(),
            ("JSON in { }", "JSON в { }") => "{".to_string(),
        ]),
    ),
    row(Page::Markdown, MARKS, ("Highlight", "Маркер"), ("==words==", "==слова=="), switch!(highlight_marks)),
    row(
        Page::Markdown,
        MARKS,
        ("Above and below the line", "Верхний и нижний индексы"),
        ("x^2^ and H~2~O", "x^2^ и H~2~O"),
        switch!(sub_sup),
    ),
    row(
        Page::Markdown,
        MARKS,
        ("Footnotes", "Сноски"),
        ("[^1] in the text, [^1]: below", "[^1] в тексте, [^1]: внизу"),
        switch!(footnotes),
    ),
    row(Page::Markdown, MARKS, ("Formulas", "Формулы"), ("$x^2$ and $$ … $$", "$x^2$ и $$ … $$"), switch!(math)),
    row(
        Page::Markdown,
        MARKS,
        ("Alerts", "Врезки"),
        ("> [!NOTE], [!TIP], [!WARNING]…", "> [!NOTE], [!TIP], [!WARNING]…"),
        switch!(alerts),
    ),
    row(
        Page::Markdown,
        MARKS,
        ("Diagrams", "Схемы"),
        ("Code blocks mermaid, flowchart, sequence…", "Блоки кода mermaid, flowchart, sequence…"),
        switch!(diagrams),
    ),
    row(
        Page::Markdown,
        MARKS,
        ("HTML in the text", "HTML в тексте"),
        ("<kbd>, <u>, <br>…", "<kbd>, <u>, <br>…"),
        switch!(html),
    ),
    // ---- pictures and export
    row(
        Page::Pictures,
        PICTURES,
        ("When a picture is dropped in", "Картинка, которую бросили в текст"),
        NONE,
        one_of!(Choice picture_to [
            ("Leave it where it is", "Остаётся, где лежит") => PictureTo::Stay,
            ("Copy it to a folder", "Копируется в папку") => PictureTo::Folder,
            ("Hand it to a program", "Отдаётся программе") => PictureTo::Script,
        ]),
    ),
    row(
        Page::Pictures,
        PICTURES,
        ("Folder for pictures", "Папка для картинок"),
        (
            "Pictures from the clipboard always go there. ${filename} is the name of the document.",
            "Картинки из буфера обмена всегда попадают туда. ${filename} — имя документа.",
        ),
        Control::Path {
            folder: true,
            hint: ("assets", "assets"),
            get: |s| s.picture_folder.clone(),
            set: |s, v| s.picture_folder = v,
        },
    ),
    row(
        Page::Pictures,
        PICTURES,
        ("The folder stands beside the document", "Папка лежит рядом с документом"),
        ("Otherwise all pictures go to one place.", "Иначе все картинки собираются в одном месте."),
        switch!(picture_beside),
    ),
    row(
        Page::Pictures,
        PICTURES,
        ("Program", "Программа"),
        (
            "It gets the path of the picture and prints its address.",
            "Она получает путь к картинке и печатает её адрес.",
        ),
        Control::Path {
            folder: false,
            hint: ("Not chosen", "Не выбрана"),
            get: |s| s.picture_script.clone(),
            set: |s, v| s.picture_script = v,
        },
    )
    .only(|s| s.picture_to == PictureTo::Script),
    row(
        Page::Pictures,
        EXPORT,
        ("Pandoc", "Pandoc"),
        (
            "Writes and reads Word, EPUB, LaTeX and others. Empty: Letterpin looks for it itself.",
            "Пишет и читает Word, EPUB, LaTeX и другие форматы. Если пусто, Letterpin найдёт его сам.",
        ),
        Control::Path {
            folder: false,
            hint: ("Found by itself", "Ищется сам"),
            get: |s| s.pandoc.clone(),
            set: |s, v| s.pandoc = v,
        },
    ),
    row(
        Page::Pictures,
        EXPORT,
        ("Custom style for exported pages", "Свой стиль для экспорта"),
        ("CSS, or the path of a file with it.", "CSS или путь к файлу с ним."),
        Control::Css,
    ),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn all(settings: &Settings) -> serde_json::Map<String, serde_json::Value> {
        match serde_json::to_value(settings).unwrap() {
            serde_json::Value::Object(all) => all,
            _ => unreachable!(),
        }
    }

    /// Settings in which nothing is as it was.
    fn other() -> Settings {
        let mut other = Settings::default();
        for row in ROWS {
            match &row.control {
                Control::Switch(get, set) => {
                    let on = get(&other);
                    set(&mut other, !on);
                }
                Control::Choice(words, get, set) | Control::Segments(words, get, set) => {
                    let now = get(&other);
                    set(&mut other, (now + 1) % words.len());
                }
                Control::Number(range, get, set) => {
                    let now = get(&other);
                    set(&mut other, range.next(now, true));
                }
                Control::Path { set, .. } => set(&mut other, "x".into()),
                Control::List(_, _, set) => set(&mut other, vec!["a".into(), "b".into()]),
                Control::Themes { dark: true } => other.dark_theme = "Moss".into(),
                Control::Themes { dark: false } => other.light_theme = "Sage".into(),
                Control::Font { code: true } => other.code_font = "Consolas".into(),
                Control::Font { code: false } => other.text_font = "Arial".into(),
                Control::Charset => other.new_charset = "Windows-1251".into(),
                Control::Spelling => other.spelling_languages = vec!["ru-RU".into()],
                Control::Css => other.export_css = "p {}".into(),
                Control::File | Control::SignIn | Control::Defaults => {}
            }
        }
        other
    }

    #[test]
    fn every_setting_can_be_changed() {
        let (usual, other) = (all(&Settings::default()), all(&other()));
        let same: BTreeSet<&str> = usual.iter().filter(|(k, v)| other[*k] == **v).map(|(k, _)| k.as_str()).collect();
        // These are set by dragging an edge.
        assert_eq!(same, BTreeSet::from(["sidebar_width", "toc_width"]));
    }

    #[test]
    fn every_setting_goes_back() {
        let (usual, mut changed) = (Settings::default(), other());
        ROWS.iter().for_each(|row| row.copy(&usual, &mut changed));
        assert_eq!(all(&changed), all(&usual));
    }

    #[test]
    fn values_of_a_choice_are_all_different() {
        for row in ROWS {
            if let Control::Choice(words, get, set) | Control::Segments(words, get, set) = &row.control {
                for n in 0..words.len() {
                    let mut settings = Settings::default();
                    set(&mut settings, n);
                    assert_eq!(get(&settings), n, "{}", row.name.0);
                }
            }
        }
    }

    #[test]
    fn a_setting_is_found_in_both_languages() {
        let names = |query: &str| ROWS.iter().filter(|r| r.fits(query)).map(|r| r.name.0).collect::<Vec<_>>();
        assert!(names("шрифт").len() == 2 && names("FONT").len() >= 2);
        assert_eq!(names("pandoc"), ["Pandoc"]);
        assert_eq!(names("скоб закрыв"), ["Close brackets"]);
        assert!(names("нет такого").is_empty());
    }
}

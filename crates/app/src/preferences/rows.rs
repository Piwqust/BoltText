//! Every setting once: where it stands, its words, and how it is read and written.

use bolttext_core::wish::Wish;

use super::Page;
use crate::{
    controls::Range,
    i18n::t,
    settings::{Appearance, LastLine, PictureTo, Rail, SectionLine, Settings, SortBy, Startup},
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
    /// The light and the dark theme, and a button that shows all of them.
    Themes,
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
    /// Which files open in BoltText. Windows keeps this too.
    Defaults,
}

pub struct Row {
    pub page: Page,
    pub group: Words,
    pub name: Words,
    /// "" where the name says it all.
    pub about: Words,
    pub control: Control,
    /// Other words for it, in both languages. Never shown.
    pub says: &'static str,
    /// Whether it means anything now.
    pub counts: fn(&Settings) -> bool,
}

impl Row {
    pub fn name(&self) -> &'static str {
        t(self.name.0, self.name.1)
    }

    /// How well it answers a wish. In both languages: somebody may know the word from another program.
    pub fn rank(&self, wish: &Wish) -> Option<u32> {
        let page = self.page.words();
        wish.rank(&[
            (self.name.0, 100),
            (self.name.1, 100),
            (self.says, 66),
            (self.group.0, 45),
            (self.group.1, 45),
            (self.about.0, 40),
            (self.about.1, 40),
            (page.0, 30),
            (page.1, 30),
        ])
    }

    /// Whether somebody has changed it.
    pub fn is_changed(&self, now: &Settings) -> bool {
        let usual = Settings::default();
        match &self.control {
            Control::Switch(get, _) => get(now) != get(&usual),
            Control::Choice(_, get, _) | Control::Segments(_, get, _) => get(now) != get(&usual),
            Control::Number(_, get, _) => get(now) != get(&usual),
            Control::Path { get, .. } => get(now) != get(&usual),
            Control::List(_, get, _) => get(now) != get(&usual),
            Control::Themes => (&now.light_theme, &now.dark_theme) != (&usual.light_theme, &usual.dark_theme),
            Control::Font { code: true } => now.code_font != usual.code_font,
            Control::Font { code: false } => now.text_font != usual.text_font,
            Control::Charset => now.new_charset != usual.new_charset,
            Control::Spelling => now.spelling_languages != usual.spelling_languages,
            Control::Css => now.export_css != usual.export_css,
            Control::File | Control::SignIn | Control::Defaults => false,
        }
    }

    /// What it is unless somebody changes it, for a hint. "" where that cannot be said in a word or two.
    pub fn usual(&self) -> String {
        let usual = Settings::default();
        match &self.control {
            Control::Switch(get, _) if get(&usual) => t("on", "включено").into(),
            Control::Switch(..) => t("off", "выключено").into(),
            Control::Choice(words, get, _) | Control::Segments(words, get, _) => {
                words.get(get(&usual)).map_or_else(String::new, |w| t(w.0, w.1).into())
            }
            Control::Number(range, get, _) => {
                let unit = if range.unit == "s" { t("s", "с") } else { range.unit };
                format!("{} {unit}", range.write(get(&usual))).trim().into()
            }
            Control::Font { code: true } => usual.code_font,
            Control::Font { code: false } => usual.text_font,
            Control::Charset => usual.new_charset,
            _ => String::new(),
        }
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
            Control::Themes => {
                (to.light_theme, to.dark_theme) = (from.light_theme.clone(), from.dark_theme.clone());
            }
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
    Row { page, group, name, about, control, says: "", counts: always }
}

impl Row {
    const fn only(mut self, counts: fn(&Settings) -> bool) -> Self {
        self.counts = counts;
        self
    }

    const fn says(mut self, words: &'static str) -> Self {
        self.says = words;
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
const UPDATES: Words = ("Updates", "Обновления");
const OPENING: Words = ("Opening", "Открытие");
const PANEL: Words = ("Side panel", "Боковая панель");
const CONTENTS: Words = ("Contents", "Оглавление");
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
const WRITING: Words = ("How BoltText writes", "Как пишет BoltText");
const MARKS: Words = ("Beyond plain Markdown", "Дополнения к Markdown");
const PICTURES: Words = ("Images", "Картинки");
const EXPORT: Words = ("Export", "Экспорт");

pub static ROWS: &[Row] = &[
    // ---- general
    row(
        Page::General,
        LANGUAGE,
        ("Interface language", "Язык интерфейса"),
        NONE,
        one_of!(Choice language [
            ("Follow system", "Как в системе") => None,
            ("Русский", "Русский") => Some("ru".to_string()),
            ("English", "English") => Some("en".to_string()),
        ]),
    )
    .says("translation russian english перевод русский английский"),
    row(
        Page::General,
        START,
        ("On startup", "При запуске"),
        NONE,
        one_of!(Choice startup [
            ("Reopen last session", "Как в прошлый раз") => Startup::Last,
            ("Open a folder", "Открыть папку") => Startup::Folder,
            ("Blank page", "Начать с чистой страницы") => Startup::Blank,
        ]),
    )
    .says("session restore begin open tabs сеанс сессия восстановить вкладки открывать начало"),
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
        ("Keep running after closing", "Не выгружать после закрытия"),
        (
            "BoltText stays in memory so the next file opens instantly.",
            "BoltText остаётся в памяти, и следующий файл открывается сразу.",
        ),
        switch!(stay_ready),
    )
    .says("background tray fast memory quit exit фон фоне трей быстро память совсем выход"),
    row(
        Page::General,
        START,
        ("Start with Windows", "Запускать вместе с Windows"),
        (
            "So even the first file opens instantly. No window appears.",
            "Тогда и первый файл за день откроется сразу. Окно не появляется.",
        ),
        Control::SignIn,
    )
    .says("autostart login boot автозапуск автозагрузка включении компьютера")
    .only(|s| s.stay_ready),
    row(
        Page::General,
        START,
        ("Default app for files", "Программа по умолчанию"),
        ("Windows manages this list.", "Этим списком управляет Windows."),
        Control::Defaults,
    )
    .says("association extension txt md json ассоциация расширения открывать двойной щелчок"),
    row(
        Page::General,
        UPDATES,
        ("Look for new versions", "Искать новые версии"),
        (
            "Twice a day BoltText asks GitHub. It never goes online for anything else.",
            "Дважды в день BoltText спрашивает GitHub. Ни за чем другим он в сеть не выходит.",
        ),
        switch!(updates),
    )
    .says("upgrade online internet github обновлять обновления интернет сеть"),
    row(
        Page::General,
        OPENING,
        ("Open files in", "Открывать файлы"),
        NONE,
        one_of!(Segments open_for_reading [("Edit mode", "Для правки") => false, ("Reading mode", "Для чтения") => true]),
    )
    .says("view only просмотр случайно"),
    row(Page::General, OPENING, ("Files in a new window", "Файлы — в новом окне"), NONE, switch!(files_in_new_window)),
    row(
        Page::General,
        OPENING,
        ("Folders in a new window", "Папки — в новом окне"),
        NONE,
        switch!(folders_in_new_window),
    ),
    row(Page::General, OPENING, ("Show tabs", "Показывать вкладки"), NONE, switch!(tab_bar))
    .says("hide скрыть спрятать"),
    row(
        Page::General,
        OPENING,
        ("Preview tab", "Одна вкладка для просмотра"),
        (
            "A file clicked in the side panel replaces the previous one until you edit it.",
            "Файл из боковой панели встаёт на место предыдущего, пока вы его не правили.",
        ),
        switch!(preview_tabs),
    )
    .says("italic temporary курсив временная"),
    row(Page::General, PANEL, ("Show the side panel", "Показывать боковую панель"), NONE, switch!(sidebar))
    .says("sidebar explorer files hide скрыть файлы дерево"),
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
        ("Reveal the open file", "Показывать открытый файл в дереве"),
        ("The tree expands to show it.", "Дерево раскрывается до него."),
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
            ("Date modified", "По дате изменения") => SortBy::Modified,
        ]),
    ),
    row(Page::General, PANEL, ("In reverse order", "В обратном порядке"), NONE, switch!(sort_descending)),
    row(
        Page::General,
        PANEL,
        ("Hide these files", "Не показывать"),
        (
            "Names and patterns as in .gitignore, separated by commas.",
            "Имена и шаблоны, как в .gitignore, через запятую.",
        ),
        Control::List(("node_modules, *.tmp", "node_modules, *.tmp"), |s| &s.excluded, |s, v| s.excluded = v),
    )
    .says("exclude ignore скрыть исключить"),
    row(Page::General, CONTENTS, ("Show beside the text", "Показывать рядом с текстом"), NONE, switch!(toc))
    .says("outline headings toc содержание заголовки структура"),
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
        CONTENTS,
        ("Current heading above the text", "Текущий заголовок над текстом"),
        ("Stays at the top edge while you read its section.", "Остаётся у верхнего края, пока вы читаете его раздел."),
        one_of!(Choice section_line [
            ("When contents are hidden", "Когда нет оглавления") => SectionLine::Alone,
            ("Always", "Всегда") => SectionLine::Always,
            ("Never", "Никогда") => SectionLine::Never,
        ]),
    )
    .says("sticky section закреплённый раздел"),
    row(
        Page::General,
        FILE,
        ("Settings file", "Где лежат настройки"),
        ("They can be copied to another computer.", "Их можно перенести на другой компьютер."),
        Control::File,
    )
    .says("backup export transfer json перенести копия"),
    // ---- appearance
    row(
        Page::Look,
        THEME,
        ("Colors", "Цвета"),
        NONE,
        one_of!(Segments appearance [
            ("Follow system", "Как в системе") => Appearance::System,
            ("Light", "Светлые") => Appearance::Light,
            ("Dark", "Тёмные") => Appearance::Dark,
        ]),
    )
    .says("dark light night mode тёмный светлый ночной режим ночь тема"),
    row(
        Page::Look,
        THEME,
        ("Themes", "Темы"),
        (
            "One for light, one for dark. You choose them next to your own text.",
            "Одна светлая, одна тёмная. Выбираются рядом с вашим текстом.",
        ),
        Control::Themes,
    )
    .says("colours colors skin dark night цвета оформление тёмная ночь фон"),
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
    )
    .says("zoom scale bigger smaller larger buttons масштаб крупнее мельче больше меньше кнопки мелко"),
    row(Page::Look, WINDOW, ("Hide the scrollbar", "Скрывать полосу прокрутки"), NONE, switch!(hide_scrollbar))
    .says("scroll скролл ползунок"),
    row(
        Page::Look,
        WINDOW,
        ("Panel icons", "Значки панели"),
        ("Files, search, contents, theme, settings.", "Файлы, поиск, оглавление, тема, настройки."),
        one_of!(Choice rail [
            ("At the bottom", "Внизу") => Rail::Bottom,
            ("On the left", "Слева") => Rail::Always,
            ("Appear at the left edge", "Всплывают слева") => Rail::Edge,
            ("Hidden", "Спрятаны") => Rail::Hidden,
        ]),
    )
    .says("rail buttons strip bottom left кнопки полоса слева внизу снизу иконки"),
    row(
        Page::Look,
        MOTION,
        ("Animation", "Анимация"),
        ("Panels, menus and cards fade in and out.", "Панели, меню и карточки появляются мягко."),
        switch!(animations),
    )
    .says("motion effects reduce lag эффекты плавность отключить"),
    row(
        Page::Look,
        MOTION,
        ("Animated cursor", "Плавный курсор"),
        ("Glides to its new place. Never lags while you select.", "Скользит к новому месту. При выделении не отстаёт."),
        switch!(caret_glide),
    )
    .says("caret smooth каретка")
    .only(|s| s.animations),
    row(Page::Look, MOTION, ("Smooth scrolling", "Плавная прокрутка"), NONE, switch!(smooth_scrolling))
    .says("wheel колесо скролл"),
    row(Page::Look, TEXT, ("Font", "Шрифт"), NONE, Control::Font { code: false })
    .says("typeface letters family гарнитура буквы markdown"),
    row(Page::Look, TEXT, ("Size", "Размер"), NONE, number!(text_size, 9.0, 48.0, 1.0, "px"))
    .says("font bigger smaller larger letters zoom шрифт крупнее мельче больше меньше буквы мелко увеличить"),
    row(Page::Look, TEXT, ("Line height", "Высота строки"), NONE, number!(line_height, 1.1, 2.6, 0.1, ""))
    .says("spacing interval leading интервал межстрочный расстояние"),
    row(
        Page::Look,
        TEXT,
        ("Text width", "Ширина колонки"),
        ("Shorter lines are easier to read.", "Короткие строки легче читать."),
        number!(text_width, 320.0, 4000.0, 20.0, "px"),
    )
    .says("column margins wider narrower поля шире уже текста"),
    row(Page::Look, CODE, ("Font", "Шрифт"), NONE, Control::Font { code: true })
    .says("typeface monospace family моноширинный гарнитура буквы json"),
    row(Page::Look, CODE, ("Size", "Размер"), NONE, number!(code_size, 8.0, 48.0, 1.0, "px"))
    .says("font bigger smaller larger letters zoom шрифт крупнее мельче больше меньше буквы мелко увеличить json txt"),
    row(Page::Look, CODE, ("Wrap long lines", "Переносить длинные строки"), NONE, switch!(wrap))
    .says("word break json перенос слов"),
    row(Page::Look, CODE, ("Line numbers", "Номера строк"), NONE, switch!(line_numbers))
    .says("gutter hide нумерация скрыть"),
    // ---- editing
    row(
        Page::Writing,
        VIEW,
        ("Formatted Markdown", "Markdown с оформлением"),
        (
            "Marks appear only where the cursor is. When off, you see the plain source.",
            "Знаки разметки видны только рядом с курсором. Если выключить, показывается исходный текст.",
        ),
        switch!(live),
    )
    .says("source wysiwyg formatted preview исходник оформление знаки решётки звёздочки"),
    row(
        Page::Writing,
        VIEW,
        ("Typewriter mode", "Режим печатной машинки"),
        ("The line you write stays in the middle.", "Строка, которую вы пишете, остаётся посередине."),
        switch!(typewriter),
    ),
    row(
        Page::Writing,
        VIEW,
        ("Focus mode", "Фокус на абзаце"),
        ("All other paragraphs are dimmed.", "Остальные абзацы бледнеют."),
        switch!(focus),
    )
    .says("dim concentrate сосредоточиться приглушить"),
    row(
        Page::Writing,
        VIEW,
        ("Handles on selected text", "Ручки у выделенного текста"),
        ("Pull one to select more or less.", "Потяните за ручку, чтобы выделить больше или меньше."),
        switch!(selection_ends),
    )
    .says("selection marker balls pins ends выделение шарики края"),
    row(Page::Writing, VIEW, ("Right-to-left text", "Текст справа налево"), NONE, switch!(right_to_left)),
    row(Page::Writing, TYPING, ("Auto-close brackets", "Закрывать скобки автоматически"), NONE, switch!(pair_brackets)),
    row(Page::Writing, TYPING, ("Auto-close quotes", "Закрывать кавычки автоматически"), NONE, switch!(pair_quotes)),
    row(
        Page::Writing,
        TYPING,
        ("Auto-close Markdown syntax", "Закрывать знаки Markdown автоматически"),
        ("Asterisks, underscores, backticks.", "Звёздочки, подчёркивания, обратные апострофы."),
        switch!(pair_marks),
    ),
    row(
        Page::Writing,
        TYPING,
        ("Check off a task when all its subtasks are done", "Отмечать задачу, когда готовы все её подзадачи"),
        NONE,
        switch!(link_tasks),
    ),
    row(
        Page::Writing,
        TAB,
        ("Indent width", "Ширина отступа"),
        NONE,
        Control::Number(Range::new(1.0, 16.0, 1.0, ""), |s| s.tab_size as f32, |s, v| s.tab_size = v as usize),
    )
    .says("tab spaces size пробелы размер табуляции"),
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
        ("“Type / to insert…” in an empty line", "«Нажмите / для вставки…» в пустой строке"),
        NONE,
        switch!(insert_hint),
    ),
    row(Page::Writing, HINTS, ("Show buttons on links", "Кнопки у ссылок"), NONE, switch!(link_popup)),
    row(
        Page::Writing,
        SPELLING,
        ("Check spelling", "Проверять правописание"),
        (
            "Uses the system’s dictionaries. The text stays on this computer.",
            "По словарям системы. Текст не покидает компьютер.",
        ),
        switch!(spelling),
    )
    .says("typos errors grammar ошибки опечатки орфография подчёркивать красным"),
    row(
        Page::Writing,
        SPELLING,
        ("Languages", "Языки"),
        ("None chosen: the same as in the system.", "Если не выбраны — как в системе."),
        Control::Spelling,
    )
    .only(|s| s.spelling),
    // ---- files
    row(
        Page::Files,
        SAVING,
        ("Save automatically", "Автосохранение"),
        ("Even when off, nothing is lost: BoltText keeps drafts.", "Даже без него ничего не пропадёт: есть черновики."),
        switch!(auto_save),
    )
    .says("autosave itself сохранять само автоматически"),
    row(
        Page::Files,
        SAVING,
        ("Delay after typing", "Задержка после набора"),
        NONE,
        number!(auto_save_delay, 0.5, 600.0, 0.5, "s"),
    )
    .only(|s| s.auto_save),
    row(
        Page::Files,
        SAVING,
        ("End of file", "Конец файла"),
        (
            "What to do with empty lines at the end when saving.",
            "Что делать с пустыми строками в конце при сохранении.",
        ),
        one_of!(Choice last_line [
            ("Leave as is", "Оставить как есть") => LastLine::Keep,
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
            ("Follow system", "Как в системе") => None,
            ("CRLF (Windows)", "CRLF (Windows)") => Some("CRLF".to_string()),
            ("LF (Linux and Mac)", "LF (Linux и Mac)") => Some("LF".to_string()),
        ]),
    )
    .says("newline eol перенос перевод строки"),
    row(Page::Files, NEW, ("Encoding", "Кодировка"), NONE, Control::Charset),
    row(
        Page::Files,
        CHARSET,
        ("Recognize the encoding", "Определять кодировку"),
        (
            "Guesses the encoding of old files that don’t declare it. When off, they are read as UTF-8.",
            "Угадывает кодировку старых файлов, где она не указана. Если выключить, они читаются как UTF-8.",
        ),
        switch!(guess_charset),
    )
    .says("charset cyrillic windows-1251 кракозябры иероглифы крякозябры"),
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
        ("Names and patterns, separated by commas.", "Имена и шаблоны через запятую."),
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
        ("Superscript and subscript", "Верхний и нижний индексы"),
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
    row(
        Page::Markdown,
        MARKS,
        ("Links to notes by name", "Ссылки на заметки по имени"),
        ("[[Note]] and [[Note|words]], as in Obsidian", "[[Заметка]] и [[Заметка|слова]], как в Obsidian"),
        switch!(wiki_links),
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
        ("When you drop an image", "При вставке картинки"),
        NONE,
        one_of!(Choice picture_to [
            ("Leave in place", "Оставить на месте") => PictureTo::Stay,
            ("Copy to folder", "Копировать в папку") => PictureTo::Folder,
            ("Run a program", "Запустить программу") => PictureTo::Script,
        ]),
    )
    .says("paste screenshot copy изображение скриншот фото перетащить"),
    row(
        Page::Pictures,
        PICTURES,
        ("Folder for images", "Папка для картинок"),
        (
            "Images from the clipboard always go there. ${filename} is the name of the document.",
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
        ("Keep the folder next to the document", "Папка лежит рядом с документом"),
        ("Otherwise all images go to one place.", "Иначе все картинки собираются в одном месте."),
        switch!(picture_beside),
    ),
    row(
        Page::Pictures,
        PICTURES,
        ("Program", "Программа"),
        (
            "It gets the path of the image and returns its address.",
            "Она получает путь к картинке и возвращает её адрес.",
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
            "Writes and reads Word, EPUB, LaTeX and others. Leave empty to detect it.",
            "Пишет и читает Word, EPUB, LaTeX и другие форматы. Если пусто, BoltText найдёт его сам.",
        ),
        Control::Path {
            folder: false,
            hint: ("Detected automatically", "Определяется сам"),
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
    )
    .says("css pdf html design оформление"),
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
                Control::Themes => (other.light_theme, other.dark_theme) = ("Sage".into(), "Moss".into()),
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
        // Two are set by dragging an edge, and one only says how old the file is.
        assert_eq!(same, BTreeSet::from(["looks", "sidebar_width", "toc_width"]));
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

    /// The names of what is found, the best first.
    fn names(query: &str) -> Vec<&'static str> {
        let wish = Wish::new(query);
        let mut found: Vec<(u32, &str)> = ROWS.iter().filter_map(|r| Some((r.rank(&wish)?, r.name.0))).collect();
        found.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        found.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn a_setting_is_found_in_both_languages() {
        assert!(names("шрифт")[..2] == ["Font", "Font"] && names("FONT")[..2] == ["Font", "Font"]);
        assert_eq!(names("pandoc")[0], "Pandoc");
        assert_eq!(names("скоб закрыв")[0], "Auto-close brackets");
        assert_eq!(names("интернет")[0], "Look for new versions");
        assert!(names("такого тут нигде").is_empty());
    }

    /// People write what they want, not what it is called. It has to be among the first three.
    #[test]
    fn a_setting_is_found_by_a_wish() {
        for (query, name) in [
            ("крупнее буквы", "Size"),
            ("крупнее", "Interface size"),
            ("мелкий текст", "Size"),
            ("масштаб", "Interface size"),
            ("ночной режим", "Colors"),
            ("тёмная", "Themes"),
            ("dark mode", "Colors"),
            ("автозапуск", "Start with Windows"),
            ("autosave", "Save automatically"),
            ("сохранять само", "Save automatically"),
            ("кракозябры", "Recognize the encoding"),
            ("опечатки", "Check spelling"),
            ("межстрочный интервал", "Line height"),
            ("поля шире", "Text width"),
            ("нумерация", "Line numbers"),
            ("иконки слева", "Panel icons"),
            ("работать в фоне", "Keep running after closing"),
            ("исходник", "Formatted Markdown"),
            ("ibhbyf jncnegf", "Indent width"),
            ("анмация", "Animation"),
        ] {
            let found = names(query);
            assert!(found.iter().take(3).any(|n| *n == name), "{query}: {:?}", &found[..found.len().min(5)]);
        }
    }

    #[test]
    fn what_was_changed_is_known() {
        let usual = Settings::default();
        assert!(ROWS.iter().all(|row| !row.is_changed(&usual)));
        let other = other();
        let own = |row: &&Row| !matches!(row.control, Control::File | Control::SignIn | Control::Defaults);
        assert!(ROWS.iter().filter(own).all(|row| row.is_changed(&other)));
    }
}

//! What people call things who do not know what they are called here: words of other programs and plain wishes, in both
//! languages. They are never shown. A word that stands in the title already need not be repeated.

const SAYINGS: &[(&str, &str)] = &[
    ("file.new-tab", "create document note blank создать документ заметку чистый лист пустой"),
    ("file.new-window", "second another создать второе ещё"),
    ("file.open", "load browse загрузить выбрать документ"),
    ("file.open-folder", "directory project vault workspace каталог проект"),
    ("file.add-folder", "directory project каталог проект вторая ещё"),
    ("file.close-folder", "directory project remove каталог проект убрать"),
    ("file.quick-open", "go to file search name перейти поиск имя искать"),
    ("file.search-recent", "history last история последние"),
    ("file.clear-recent", "history delete forget история удалить стереть забыть"),
    ("file.save", "write store keep записать"),
    ("file.save-as", "copy duplicate another name копия другим именем"),
    ("file.auto-save", "automatic itself сам само автоматически"),
    ("file.reload", "refresh revert disk обновить откатить вернуть"),
    ("file.move", "another folder перенести другую папку"),
    ("file.rename", "name title имя название"),
    ("file.reveal", "explorer finder location проводник где лежит расположение"),
    ("file.reveal-in-sidebar", "tree locate дерево найти"),
    ("file.copy-path", "address location адрес расположение"),
    ("file.import", "word docx epub convert pandoc ворд преобразовать"),
    ("file.export-html", "web page site browser сайт страница браузер поделиться share"),
    ("file.export-pdf", "print share печать поделиться"),
    ("file.export-pandoc", "word docx epub latex odt convert ворд преобразовать поделиться"),
    ("file.print", "printer paper распечатать принтер бумага"),
    ("file.preferences", "options preferences configuration параметры опции конфигурация"),
    ("file.quit", "exit close program end закрыть программу завершить выйти"),
    ("edit.undo", "back вернуть назад отмена"),
    ("edit.redo", "again forward вернуть заново вперёд"),
    ("edit.copy-rich", "word formatted ворд почта форматирование"),
    ("edit.copy-table", "excel spreadsheet sheets эксель"),
    ("edit.paste-plain", "without formatting без форматирования оформления"),
    ("edit.duplicate", "copy block копия блок повторить"),
    ("edit.find", "search look поиск искать"),
    ("edit.replace", "substitute change all замена поменять"),
    ("edit.find-in-folder", "search files grep everywhere поиск искать везде во всех файлах"),
    ("edit.comment", "slash remark комментарий"),
    ("edit.caret-above", "multiple cursors several мультикурсор несколько"),
    ("edit.caret-below", "multiple cursors several мультикурсор несколько"),
    ("edit.caret-lines", "multiple cursors several мультикурсор несколько"),
    ("edit.select-same", "multiple cursors occurrence мультикурсор вхождение"),
    ("edit.select-every-same", "multiple cursors occurrences мультикурсор вхождения"),
    ("edit.delete-line", "remove стереть убрать"),
    ("paragraph.heading-1", "h1 title заголовок большой"),
    ("paragraph.heading-2", "h2 подзаголовок"),
    ("paragraph.heading-3", "h3 подзаголовок"),
    ("paragraph.promote", "larger level крупнее уровень"),
    ("paragraph.demote", "smaller level мельче уровень"),
    ("paragraph.section-up", "chapter reorder move глава переставить подвинуть"),
    ("paragraph.section-down", "chapter reorder move глава переставить подвинуть"),
    ("paragraph.table", "grid cells rows columns insert сетка ячейки вставить"),
    ("paragraph.table-from-text", "csv tsv convert excel преобразовать"),
    ("paragraph.code", "fence listing program листинг программа"),
    ("paragraph.quote", "blockquote citation"),
    ("paragraph.math", "equation latex katex уравнение математика"),
    ("paragraph.ordered-list", "1 2 3 enumeration числа по порядку"),
    ("paragraph.bullet-list", "points dots пункты точки"),
    ("paragraph.task-list", "todo checkbox checklist галочки чеклист дела туду"),
    ("paragraph.finished-down", "todo done sort completed готовые сделанные вниз"),
    ("paragraph.rule", "horizontal line separator линия черта полоса"),
    ("paragraph.front-matter", "yaml metadata properties метаданные шапка"),
    ("paragraph.toggle-task", "todo done checkbox tick галочка готово выполнено"),
    ("format.strong", "strong heavy полужирный выделить"),
    ("format.emphasis", "slanted наклонный"),
    ("format.highlight", "marker colour yellow выделить цветом жёлтый"),
    ("format.strike", "cross out перечеркнуть вычеркнуть"),
    ("format.link", "url hyperlink address гиперссылка адрес"),
    ("format.image", "picture photo insert изображение фото рисунок вставить"),
    ("format.clear", "plain remove styles очистить форматирование стили"),
    ("window.on-top", "pin above закрепить сверху"),
    ("window.zoom-in", "bigger scale larger крупнее масштаб больше кнопки"),
    ("window.zoom-out", "smaller scale мельче масштаб меньше кнопки"),
    ("window.zoom-reset", "scale 100 масштаб"),
    ("window.full-screen", "maximize f11 развернуть полноэкранный"),
    ("theme.choose", "change сменить поменять colours colors skin appearance цвета оформление внешний вид"),
    ("theme.switch", "dark night mode тёмный ночной режим ночь"),
    ("theme.follow-system", "auto dark night авто автоматически тёмная ночь"),
    ("view.commands", "palette search палитра поиск"),
    ("view.reading", "preview view only просмотр читать без правки"),
    ("view.source", "raw code marks formatted код разметка знаки оформление"),
    ("view.focus", "dim concentrate сосредоточиться приглушить"),
    ("view.icons", "rail strip buttons left bottom hide иконки кнопки полоска слева внизу убрать скрыть спрятать"),
    ("view.handles", "selection balls marker ends hide выделение шарики маркер края убрать скрыть"),
    ("view.sidebar", "files tree explorer hide show файлы дерево скрыть показать"),
    ("view.files", "tree explorer дерево"),
    ("view.toc", "outline headings structure заголовки структура содержание"),
    ("view.wrap", "break перенос строк"),
    ("view.larger", "bigger font size zoom шрифт размер больше увеличить буквы"),
    ("view.smaller", "font size zoom шрифт размер меньше уменьшить буквы"),
    ("view.normal-size", "font 100 шрифт сбросить"),
    ("view.wider", "text width margins ширина текста поля"),
    ("view.narrower", "text width margins ширина текста поля"),
    ("view.spelling", "typos mistakes errors grammar ошибки опечатки орфография грамматика"),
    ("text.markdown", "format formatting md оформление разметка форматирование текст"),
    ("tabs.keep", "pin"),
    ("tabs.reopen", "undo restore last открыть снова восстановить последнюю"),
    ("tabs.to-window", "detach split отдельно"),
    ("go.line", "number jump номер"),
    ("go.heading", "section outline раздел оглавление"),
    ("go.links", "backlinks references обратные упоминания"),
    (
        "text.json-apart",
        "format pretty print beautify tidy indent jsonl отформатировать красиво причесать читать удобно развернуть",
    ),
    ("text.json-line", "minify compact compress сжать свернуть компактно"),
    ("text.language", "syntax highlighting language colours язык подсветка синтаксис"),
    ("text.encoding", "charset utf-8 windows-1251 krakozyabry кракозябры иероглифы крякозябры"),
    ("text.crlf", "newline eol перевод строки переносы"),
    ("text.lf", "newline eol перевод строки переносы"),
    ("text.font", "typeface letters гарнитура буквы"),
    ("text.code-font", "typeface monospace моноширинный гарнитура буквы"),
    ("help.guide", "manual documentation tutorial инструкция справка помощь"),
    ("help.markdown", "syntax help синтаксис разметка помощь"),
    ("help.keys", "hotkeys bindings горячие клавиши хоткеи"),
    ("help.news", "changelog version версия изменения обновление"),
    ("help.update", "upgrade new version latest github обновить обновиться новая версия последняя"),
    ("help.report", "bug feedback mistake баг ошибка отзыв"),
    ("help.about", "version версия"),
];

/// Those of a command.
pub fn of(id: &str) -> &'static str {
    SAYINGS.iter().find(|(of, _)| *of == id).map_or("", |(_, words)| words)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bolttext_core::wish::Wish;

    use super::*;
    use crate::commands::{COMMANDS, by_id};

    #[test]
    fn they_belong_to_commands_that_exist() {
        assert!(SAYINGS.iter().all(|(id, words)| by_id(id).is_some() && !words.is_empty()));
        assert_eq!(SAYINGS.iter().map(|(id, _)| id).collect::<HashSet<_>>().len(), SAYINGS.len());
    }

    /// What people really type, and the command they mean. It has to be among the first three.
    #[test]
    fn wishes_find_their_commands() {
        for (query, id) in [
            ("крупнее", "view.larger"),
            ("увеличить шрифт", "view.larger"),
            ("bigger font", "view.larger"),
            ("тёмная", "theme.switch"),
            ("ночной режим", "theme.switch"),
            ("сменить тему", "theme.choose"),
            ("распечатать", "file.print"),
            ("в ворд", "file.export-pandoc"),
            ("кракозябры", "text.encoding"),
            ("опечатки", "view.spelling"),
            ("проводник", "file.reveal"),
            ("горячие клавиши", "help.keys"),
            ("чеклист", "paragraph.task-list"),
            ("todo", "paragraph.task-list"),
            ("вернуть закрытую", "tabs.reopen"),
            ("параметры", "file.preferences"),
            ("отформатировать json", "text.json-apart"),
            ("pretty json", "text.json-apart"),
            ("options", "file.preferences"),
            ("содержание", "view.toc"),
            ("backlinks", "go.links"),
            ("искать везде", "edit.find-in-folder"),
            ("cj[hfybnm", "file.save"),
            ("ысфкуы", "help.none"),
            ("нйти файл", "file.quick-open"),
            ("настрйоки", "file.preferences"),
        ] {
            let wish = Wish::new(query);
            let mut found: Vec<(u32, &str)> = COMMANDS
                .iter()
                .filter_map(|c| {
                    let (english, russian) = c.titles();
                    Some((wish.rank(&[(english, 95), (russian, 100), (of(c.id), 66)])?, c.id))
                })
                .collect();
            found.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
            let first: Vec<&str> = found.iter().take(3).map(|(_, id)| *id).collect();
            if id == "help.none" {
                assert!(found.is_empty(), "{query}: {first:?}");
            } else {
                assert!(first.contains(&id), "{query}: {first:?}");
            }
        }
    }
}

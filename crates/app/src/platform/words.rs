//! What is called differently elsewhere. The texts stand in the program as they are for Windows; `i18n::t` looks here for
//! what macOS or Linux say instead.

/// On Windows, on macOS, on Linux.
type Words = [&'static str; 3];

#[rustfmt::skip]
#[cfg(any(not(windows), test))]
const TEXTS: &[Words] = &[
    ["As in Windows", "As in macOS", "As in the system"],
    ["Как в Windows", "Как в macOS", "Как в системе"],
    ["Light by day, dark by night, as in Windows", "Light by day, dark by night, as in macOS",
     "Light by day, dark by night, as in the system"],
    ["Светлая или тёмная, как сейчас в Windows", "Светлая или тёмная, как сейчас в macOS",
     "Светлая или тёмная, как сейчас в системе"],
    ["Show in Explorer", "Show in Finder", "Show in the file manager"],
    ["Показать в проводнике", "Показать в Finder", "Показать в файловом менеджере"],
    ["It goes to the recycle bin.", "It goes to the Trash.", "It goes to the trash."],
    ["Окажется в корзине Windows, оттуда можно вернуть.", "Окажется в Корзине, оттуда можно вернуть.",
     "Окажется в корзине, оттуда можно вернуть."],
    ["Windows does not take this name", "A file can’t have this name", "A file can’t have this name"],
    ["Windows не примет такое имя", "Такое имя не подойдёт", "Такое имя не подойдёт"],
    ["Start with Windows", "Get ready at login", "Get ready at login"],
    ["Готовиться при входе в Windows", "Готовиться при входе в систему", "Готовиться при входе в систему"],
    ["Windows keeps this list.", "Makes Letterpin the program for Markdown, plain text, logs, JSON and YAML.",
     "Makes Letterpin the program for all kinds of text it knows."],
    ["Этот список хранит Windows.", "Letterpin станет программой для Markdown, простого текста, логов, JSON и YAML.",
     "Letterpin станет программой для всех видов текста, которые знает."],
    ["Open the list…", "Open with Letterpin", "Open with Letterpin"],
    ["Открыть список…", "Открывать в Letterpin", "Открывать в Letterpin"],
    ["With the dictionaries of Windows. The text stays on this computer.",
     "With the dictionaries of macOS. The text stays on this computer.",
     "With the Hunspell dictionaries of the system. The text stays on this computer."],
    ["По словарям Windows. Текст не покидает компьютер.", "По словарям macOS. Текст не покидает компьютер.",
     "По словарям Hunspell, которые есть в системе. Текст не покидает компьютер."],
    ["None chosen: those of Windows.", "None chosen: those of macOS.", "None chosen: the language of the system and English."],
    ["Если не выбраны — как в Windows.", "Если не выбраны — как в macOS.", "Если не выбраны — язык системы и английский."],
    ["As in Windows (CRLF)", "As in macOS (LF)", "As in Linux (LF)"],
    ["Как в Windows (CRLF)", "Как в macOS (LF)", "Как в Linux (LF)"],
    ["Open  Ctrl+click", "Open  ⌘-click", "Open  Ctrl+click"],
    ["Открыть  Ctrl+щелчок", "Открыть  ⌘ и щелчок", "Открыть  Ctrl+щелчок"],
    ["is needed for writing: add Ctrl or Alt.", "is needed for writing: add ⌘, ⌃ or ⌥.",
     "is needed for writing: add Ctrl or Alt."],
    ["нужна для набора текста: добавьте Ctrl или Alt.", "нужна для набора текста: добавьте ⌘, ⌃ или ⌥.",
     "нужна для набора текста: добавьте Ctrl или Alt."],
];

#[cfg(windows)]
pub fn here(text: &'static str) -> &'static str {
    text
}

#[cfg(not(windows))]
pub fn here(text: &'static str) -> &'static str {
    let ours = if cfg!(target_os = "macos") { 1 } else { 2 };
    TEXTS.iter().find(|words| words[0] == text).map_or(text, |words| words[ours])
}

/// The pages of help for this system. Keys stand in them as `Ctrl+Shift+P`.
pub fn guide(text: &str) -> String {
    match std::env::consts::OS {
        "macos" => for_mac(text),
        "linux" => text.replace("in Explorer", "in the file manager").replace("в Проводнике", "в файловом менеджере"),
        _ => text.to_string(),
    }
}

fn for_mac(text: &str) -> String {
    let words = [
        ("in Explorer", "in the Finder"),
        ("в Проводнике", "в Finder"),
        ("the recycle bin", "the Trash"),
        ("**File → Quit**", "**Letterpin → Quit Letterpin**"),
        ("**Файл → Выход**", "**Letterpin → Завершить Letterpin**"),
        ("`Ctrl`", "`⌘`"),
    ];
    let text = words.iter().fold(text.to_string(), |text, (theirs, ours)| text.replace(theirs, ours));
    let mut out = String::with_capacity(text.len());
    // Every other part stands between two backticks.
    for (n, part) in text.split('`').enumerate() {
        if n > 0 {
            out.push('`');
        }
        if n % 2 == 1 && part.starts_with("Ctrl+") { out.push_str(&mac_key(part)) } else { out.push_str(part) }
    }
    let menu = |line: &str| {
        if line.starts_with("- **The menu**") {
            "- **The menu** is at the top of the screen.".to_string()
        } else if line.starts_with("- **Меню**") {
            "- **Меню** — вверху экрана.".to_string()
        } else {
            line.to_string()
        }
    };
    out.split('\n').map(menu).collect::<Vec<_>>().join("\n")
}

/// `Ctrl+R` replaces on Windows, and ⌥⌘F does on a Mac: the key of the same command.
fn mac_key(key: &str) -> String {
    let ours = crate::commands::same_on_mac(&key.to_lowercase().replace('+', "-"));
    let mut signs = String::new();
    let (mut rest, mut held) = (ours.as_str(), Vec::new());
    while let Some((modifier, after)) = rest.split_once('-').filter(|(m, _)| matches!(*m, "ctrl" | "alt" | "shift" | "cmd"))
    {
        held.push(modifier);
        rest = after;
    }
    for (modifier, sign) in [("ctrl", '⌃'), ("alt", '⌥'), ("shift", '⇧'), ("cmd", '⌘')] {
        signs.extend(held.contains(&modifier).then_some(sign));
    }
    signs + &if rest.chars().count() == 1 { rest.to_uppercase() } else { rest[..1].to_uppercase() + &rest[1..] }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn sources(folder: &Path, all: &mut String) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.ends_with("platform") {
                sources(&path, all);
            } else if path.extension().is_some_and(|e| e == "rs") {
                all.push_str(&std::fs::read_to_string(&path).unwrap());
            }
        }
    }

    #[test]
    fn the_list_speaks_of_texts_that_are_there() {
        let mut all = String::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        for [windows, mac, linux] in TEXTS {
            assert!(all.contains(&format!("\"{windows}\"")), "nobody says “{windows}” any more");
            assert!(!mac.contains("Windows") && !mac.contains("Ctrl") && !linux.contains("Windows"));
        }
    }

    #[test]
    fn the_guide_of_a_mac_names_its_keys() {
        assert_eq!(for_mac("Press `Ctrl+Shift+P` or `F1`, `Ctrl+Tab`, `Ctrl`."), "Press `⇧⌘P` or `F1`, `⌃Tab`, `⌘`.");
        for text in [
            include_str!("../../assets/guide/letterpin.en.md"),
            include_str!("../../assets/guide/letterpin.ru.md"),
        ] {
            let ours = for_mac(text);
            for word in ["Ctrl", "Explorer", "Проводник", "F10", "recycle"] {
                assert!(!ours.contains(word), "{word}");
            }
            assert_eq!(ours.lines().count(), text.lines().count());
        }
    }
}

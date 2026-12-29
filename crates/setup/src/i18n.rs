//! The installer speaks English and Russian, as BoltText does. A text stands in both languages where it is used.

#[cfg(not(test))]
static RUSSIAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// Tests run beside each other, and each has a language of its own.
#[cfg(test)]
thread_local!(static RUSSIAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

#[cfg(not(test))]
pub fn set_russian(on: bool) {
    RUSSIAN.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(not(test))]
pub fn is_russian() -> bool {
    RUSSIAN.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
pub fn set_russian(on: bool) {
    RUSSIAN.set(on);
}

#[cfg(test)]
pub fn is_russian() -> bool {
    RUSSIAN.get()
}

/// The text in the language of the installer.
pub fn t(english: &'static str, russian: &'static str) -> &'static str {
    if is_russian() { russian } else { english }
}

/// The same for a sentence with something put into it: `say!("in {folder}", "в {folder}")`.
#[macro_export]
macro_rules! say {
    ($english:literal, $russian:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        $(let $name = $value;)*
        if $crate::i18n::is_russian() { format!($russian) } else { format!($english) }
    }};
}

/// The word that goes with this number: файл, файла, файлов.
pub fn word_for(count: usize, english: [&'static str; 2], russian: [&'static str; 3]) -> &'static str {
    if !is_russian() {
        return english[(count != 1) as usize];
    }
    match (count % 10, count % 100) {
        (1, n) if n != 11 => russian[0],
        (2..=4, n) if !(12..=14).contains(&n) => russian[1],
        _ => russian[2],
    }
}

/// Whether the menus of Windows speak Russian.
pub fn windows_is_russian() -> bool {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut names, mut length) = (0, [0u16; 256], 256);
    let done = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names.as_mut_ptr(), &mut length) };
    done != 0 && String::from_utf16_lossy(&names[..2]).eq_ignore_ascii_case("ru")
}

/// 48 МБ, 1,8 МБ, 640 КБ. The number and its unit stay on one line.
pub fn size(bytes: u64) -> String {
    let kilo = bytes as f64 / 1024.0;
    let (number, unit) = match kilo {
        k if k >= 1024.0 * 1024.0 => (k / 1024.0 / 1024.0, t("GB", "ГБ")),
        k if k >= 1024.0 => (k / 1024.0, t("MB", "МБ")),
        k => (k.max(1.0), t("KB", "КБ")),
    };
    let text = if number < 10.0 && (number - number.round()).abs() >= 0.05 {
        format!("{number:.1}")
    } else {
        format!("{}", number.round() as u64)
    };
    format!("{}\u{a0}{unit}", if is_russian() { text.replace('.', ",") } else { text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_words_agree() {
        set_russian(true);
        let texts = |n| word_for(n, ["text", "texts"], ["текст", "текста", "текстов"]);
        assert_eq!([1, 2, 5, 11, 21, 112].map(texts), ["текст", "текста", "текстов", "текстов", "текст", "текстов"]);
        assert_eq!(size(48 << 20), "48\u{a0}МБ");
        assert_eq!(size(1_887_437), "1,8\u{a0}МБ");
        assert_eq!(size(12), "1\u{a0}КБ");
        assert_eq!(say!("in {place}", "в {place}", place = "папке"), "в папке");
        set_russian(false);
        assert_eq!((texts(1), texts(2)), ("text", "texts"));
        assert_eq!(size(1_887_437), "1.8\u{a0}MB");
        assert_eq!(size(3 << 30), "3\u{a0}GB");
    }
}

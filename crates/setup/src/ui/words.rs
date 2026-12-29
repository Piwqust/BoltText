//! What the window says. Few words, and those of a person.

use bolttext_setup::{
    i18n::{is_russian, size, t, word_for},
    say,
    state::Data,
};

pub fn title() -> &'static str {
    t("BoltText Setup", "Установка BoltText")
}

pub fn percent(number: u32) -> String {
    if is_russian() { format!("{number}\u{a0}%") } else { format!("{number}%") }
}

/// "0.6.0 → 0.7.0", or what is to be known of a first one: "0.7.0, 48 МБ".
pub fn versions(installed: Option<&str>, ours: Option<&str>, bytes: u64) -> String {
    match (installed, ours) {
        (Some(installed), Some(ours)) if installed != ours => format!("{installed}\u{a0}→\u{a0}{ours}"),
        (Some(version), _) => version.into(),
        (None, Some(ours)) => format!("{ours}, {}", size(bytes)),
        (None, None) => String::new(),
    }
}

/// What lies among the settings and is nowhere else.
pub fn drafts(data: Data) -> Option<String> {
    let count = data.drafts;
    let word = word_for(count, ["text", "texts"], ["текст", "текста", "текстов"]);
    let never_saved = word_for(count, ["was", "were"], ["несохранённый", "несохранённых", "несохранённых"]);
    (count > 0).then(|| {
        say!(
            "{count} {word} among the drafts {never_saved} never saved.",
            "Среди черновиков {count}\u{a0}{never_saved} {word}."
        )
    })
}

/// "Файлы .md и .txt".
pub fn endings(endings: &[&str]) -> String {
    endings.join(t(" and ", " и\u{a0}"))
}

#[cfg(test)]
mod tests {
    use bolttext_setup::i18n::set_russian;

    use super::*;

    #[test]
    fn sentences_agree_with_their_numbers() {
        let data = |drafts| Data { bytes: 1, drafts };
        assert_eq!(drafts(data(0)), None);
        set_russian(false);
        assert_eq!(drafts(data(1)).unwrap(), "1 text among the drafts was never saved.");
        assert_eq!(versions(None, Some("0.7.0"), 48 << 20), "0.7.0, 48\u{a0}MB");
        assert_eq!(versions(Some("0.6.0"), Some("0.7.0"), 1), "0.6.0\u{a0}→\u{a0}0.7.0");
        assert_eq!(versions(Some("0.7.0"), Some("0.7.0"), 1), "0.7.0");
    }
}

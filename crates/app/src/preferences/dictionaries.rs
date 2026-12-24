//! The dictionaries of the speller, called by their languages.

use std::collections::BTreeMap;

use gpui_kit::SharedString;

#[derive(Clone, PartialEq, Debug)]
pub struct Dictionary {
    /// "ru-RU"
    pub id: String,
    pub title: SharedString,
}

/// Windows has twenty kinds of English with the same words in them. One dictionary of a language is enough, two where
/// they are written differently.
pub fn offered(all: Vec<String>) -> Vec<Dictionary> {
    let mut by_language: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in all {
        let language = id.split(['-', '_']).next().unwrap_or(&id).to_lowercase();
        by_language.entry(language).or_default().push(id);
    }
    let mut out = Vec::new();
    for (language, ids) in by_language {
        // Elsewhere a dictionary may be of a language and of no country.
        let country =
            |id: &str| id.rsplit_once(['-', '_']).map_or(String::new(), |(_, country)| country.to_uppercase());
        let usual = |id: &&String| {
            let country = country(id);
            (country.is_empty() || country == language.to_uppercase())
                || matches!((language.as_str(), country.as_str()), ("en", "US" | "GB") | ("pt", "BR"))
        };
        let mut kept: Vec<&String> = ids.iter().filter(usual).collect();
        if kept.is_empty() {
            kept.extend(ids.first());
        }
        let several = kept.len() > 1;
        out.extend(kept.into_iter().map(|id| {
            let name = name_of(id).unwrap_or_else(|| id.clone());
            let title = if several && !country(id).is_empty() { format!("{name} ({})", country(id)) } else { name };
            Dictionary { id: id.clone(), title: title.into() }
        }));
    }
    out
}

/// The name of a language in that language: "Русский".
fn name_of(id: &str) -> Option<String> {
    let name = crate::win::language_name(id)?;
    let mut letters = name.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_dictionary_for_a_language_is_enough() {
        let all = ["en-029", "en-AU", "en-GB", "en-US", "ru-MO", "ru-RU", "uk-UA", "de-AT", "de-CH"];
        let offered = offered(all.map(String::from).to_vec());
        let ids: Vec<&str> = offered.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["de-AT", "en-GB", "en-US", "ru-RU", "uk-UA"]);
        let titles: Vec<&str> = offered.iter().map(|d| d.title.as_ref()).collect();
        assert_eq!(titles[1..4], ["English (GB)", "English (US)", "Русский"]);
    }
}

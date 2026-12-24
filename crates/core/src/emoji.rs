//! Finding an emoji by its name.

/// A picture and the name that stands for it in a text: `:smile:`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Emoji {
    pub sign: &'static str,
    pub name: &'static str,
}

/// The emoji whose names begin with these letters, then those that have them somewhere.
pub fn find(query: &str, most: usize) -> Vec<Emoji> {
    let query = query.to_lowercase();
    let mut found: Vec<(usize, usize, Emoji)> = Vec::new();
    // Windows draws the flags of countries as two letters.
    let is_country = |sign: &str| sign.starts_with(|c| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c));
    for emoji in emojis::iter().filter(|e| !is_country(e.as_str())) {
        let best = emoji
            .shortcodes()
            .filter_map(|name| {
                let at = name.find(&query)?;
                let begins = at == 0 || name[..at].ends_with('_');
                Some((if at == 0 { 0 } else { 2 - begins as usize }, name.len(), name))
            })
            .min();
        // Its long name helps too: "party popper" is written :tada:.
        let other = || {
            let name = emoji.shortcode()?;
            let begins = emoji.name().split([' ', '-']).any(|word| word.to_lowercase().starts_with(&query));
            begins.then_some((3, name.len(), name))
        };
        if let Some((rank, length, name)) = best.or_else(other) {
            found.push((rank, length, Emoji { sign: emoji.as_str(), name }));
        }
    }
    found.sort_by_key(|(rank, length, _)| (*rank, *length));
    found.into_iter().take(most).map(|(.., emoji)| emoji).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_begin_so_stand_first() {
        let names = |query: &str| find(query, 40).iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(names("smil")[0], "smile");
        assert!(names("cat").contains(&"smile_cat"));
        assert!(names("popper").contains(&"tada"));
        assert_eq!(names("no such thing"), [""; 0]);
        assert_eq!(find("tada", 1), [Emoji { sign: "🎉", name: "tada" }]);
    }
}
